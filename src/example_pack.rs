//! Example packs: the downloadable archive of a built **Example case**
//! (docs/examples.md#example-packs, docs/adr/0003).
//!
//! A pack is a gzip-compressed POSIX ustar archive of the built example
//! directory, written so the same input always gives the same bytes. The app
//! lists the packs in the pinned [catalogue](CATALOGUE_JSON), downloads one on
//! request, verifies its size and SHA-256 against the pinned values before
//! reading a single entry, and unpacks it into a fresh directory that replaces
//! nothing until it is complete.

use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The pinned catalogue, compiled into the app (`examples/catalogue.json`).
pub const CATALOGUE_JSON: &str = include_str!("../examples/catalogue.json");
/// Test-only: replaces everything before the file name of each pack's URL
/// (for example `http://127.0.0.1:8000/`), so a local server can stand in for
/// GitHub. The pinned size and SHA-256 still apply.
pub const URL_OVERRIDE_ENV: &str = "FLUIDCRAFT_EXAMPLES_URL";
/// Where release assets are downloaded from: `<RELEASE_URL>/v<version>/<file>`.
pub const RELEASE_URL: &str = "https://github.com/daggerboardco/fluidcraft/releases/download";
/// Why a release asset answers 401/403/404: the release that carries it is not
/// published yet (see docs/examples.md).
pub const UNPUBLISHED_NOTICE: &str = "Example packs are attached to Fluidcraft's GitHub \
    Releases, and this example is not published for this version of Fluidcraft yet.";
/// The file in an installed example that records the catalogue entry it came from.
pub const INSTALLED_MARKER: &str = ".fluidcraft-example.json";

/// Unpacking limits; a pinned pack is far below them.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Largest archive accepted for download, bytes.
    pub pack: u64,
    /// Most entries (files and directories).
    pub entries: usize,
    /// Most bytes of file content in total.
    pub unpacked: u64,
    /// Deepest path, in components.
    pub depth: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            pack: 512 << 20,
            entries: 256,
            unpacked: 1 << 30,
            depth: 8,
        }
    }
}

/// One example the app offers: what is shown and what pins its download.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub description: String,
    /// The pack's version; the app's version it was released with.
    pub version: String,
    pub url: String,
    /// Archive size in bytes.
    pub size: u64,
    /// Lowercase hex SHA-256 of the archive.
    pub sha256: String,
}

/// `examples/catalogue.json` and each pack's manifest (a one-entry catalogue).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalogue {
    pub format: u32,
    pub examples: Vec<Entry>,
}

fn safe_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
        && !text.starts_with(['.', '-'])
}

/// `http://` is accepted only for a loopback test server.
/// The authority must be exactly `127.0.0.1`, `localhost` or `[::1]`, each
/// with an optional numeric port: no user information (`@`), no other host.
fn loopback_http(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    if authority.contains('@') {
        return false;
    }
    ["127.0.0.1", "localhost", "[::1]"].iter().any(|host| {
        authority.strip_prefix(host).is_some_and(|port| {
            port.is_empty()
                || port.strip_prefix(':').is_some_and(|digits| {
                    !digits.is_empty()
                        && digits.len() <= 5
                        && digits.bytes().all(|b| b.is_ascii_digit())
                })
        })
    })
}

pub(crate) fn allowed_url(url: &str) -> bool {
    (url.starts_with("https://") || loopback_http(url))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

impl Catalogue {
    pub fn parse(text: &str) -> Result<Self> {
        let catalogue: Self = serde_json::from_str(text).context("example catalogue")?;
        ensure!(catalogue.format == 1, "unsupported catalogue format");
        let mut ids = std::collections::BTreeSet::new();
        for e in &catalogue.examples {
            ensure!(safe_name(&e.id), "invalid example id `{}`", e.id);
            ensure!(ids.insert(&e.id), "duplicate example id `{}`", e.id);
            ensure!(safe_name(&e.version), "invalid version for `{}`", e.id);
            ensure!(allowed_url(&e.url), "example `{}` URL must be https", e.id);
            ensure!(
                e.size > 0 && e.size <= Limits::default().pack,
                "example `{}` size out of range",
                e.id
            );
            ensure!(
                e.sha256.len() == 64
                    && e.sha256
                        .bytes()
                        .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
                "example `{}` SHA-256 must be 64 lowercase hex digits",
                e.id
            );
            ensure!(
                safe_name(e.file_name()),
                "example `{}` URL must end in a file name",
                e.id
            );
        }
        Ok(catalogue)
    }
    /// The catalogue compiled into this build.
    pub fn pinned() -> Self {
        Self::parse(CATALOGUE_JSON).expect("examples/catalogue.json is checked by its test")
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("catalogue serializes") + "\n"
    }
    /// Adds `entry`, replacing the entry with the same id; ids stay sorted.
    pub fn upsert(&mut self, entry: Entry) {
        self.examples.retain(|e| e.id != entry.id);
        self.examples.push(entry);
        self.examples.sort_by(|a, b| a.id.cmp(&b.id));
    }
}

impl Entry {
    /// The archive's file name: the URL's last segment.
    pub fn file_name(&self) -> &str {
        self.url.rsplit('/').next().unwrap_or_default()
    }
    /// The URL to download from, honouring [`URL_OVERRIDE_ENV`].
    pub fn download_url(&self) -> String {
        self.download_url_with(std::env::var(URL_OVERRIDE_ENV).ok().as_deref())
    }
    pub fn download_url_with(&self, base: Option<&str>) -> String {
        match base.filter(|b| !b.is_empty()) {
            Some(base) => format!("{}/{}", base.trim_end_matches('/'), self.file_name()),
            None => self.url.clone(),
        }
    }
    /// The installed directory's name, `<id>-<version>`.
    pub fn dir_name(&self) -> String {
        format!("{}-{}", self.id, self.version)
    }
    /// Human-readable archive size, for example "16.3 MB".
    pub fn size_label(&self) -> String {
        size_label(self.size)
    }
}

pub fn size_label(bytes: u64) -> String {
    match bytes {
        b if b >= 1_000_000 => format!("{:.1} MB", b as f64 / 1e6),
        b if b >= 1_000 => format!("{:.0} kB", b as f64 / 1e3),
        b => format!("{b} bytes"),
    }
}

/// `$XDG_DATA_HOME/fluidcraft/examples`, else `$HOME/.local/share/…`.
pub fn examples_dir() -> Option<PathBuf> {
    examples_dir_from(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"))
}
pub fn examples_dir_from(
    xdg: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    xdg.map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            home.map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|h| h.join(".local/share"))
        })
        .map(|base| base.join("fluidcraft/examples"))
}

// ---------------------------------------------------------------- writing

const BLOCK: usize = 512;
/// Every entry's modification time: the archive never depends on when the
/// example was built or copied.
const MTIME: u64 = 0;

fn octal(field: &mut [u8], value: u64) -> Result<()> {
    let digits = field.len() - 1;
    let text = format!("{value:0digits$o}");
    ensure!(
        text.len() == digits,
        "value {value} too large for the archive"
    );
    field[..digits].copy_from_slice(text.as_bytes());
    field[digits] = 0;
    Ok(())
}

fn header(name: &str, size: u64, directory: bool) -> Result<[u8; BLOCK]> {
    let mut h = [0u8; BLOCK];
    ensure!(
        name.len() <= 100,
        "path `{name}` is longer than 100 bytes; packs keep short names"
    );
    h[..name.len()].copy_from_slice(name.as_bytes());
    octal(&mut h[100..108], if directory { 0o755 } else { 0o644 })?;
    octal(&mut h[108..116], 0)?;
    octal(&mut h[116..124], 0)?;
    octal(&mut h[124..136], size)?;
    octal(&mut h[136..148], MTIME)?;
    h[156] = if directory { b'5' } else { b'0' };
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    h[148..156].fill(b' ');
    let sum: u64 = h.iter().map(|&b| u64::from(b)).sum();
    octal(&mut h[148..155], sum)?;
    h[155] = b' ';
    Ok(h)
}

/// The files and directories under `root`, as sorted `/`-separated relative
/// paths (directories end in `/`). Links and special files are refused.
fn tree(root: &Path) -> Result<Vec<(String, PathBuf, Option<u64>)>> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf, Option<u64>)>) -> Result<()> {
        for item in std::fs::read_dir(dir).with_context(|| format!("{}", dir.display()))? {
            let path = item?.path();
            let meta = std::fs::symlink_metadata(&path)?;
            let rel = path
                .strip_prefix(root)?
                .to_str()
                .with_context(|| format!("non-UTF-8 name {}", path.display()))?
                .to_owned();
            ensure!(
                !rel.contains('\\'),
                "backslash in `{rel}`: packs use `/` only"
            );
            if meta.is_dir() {
                out.push((format!("{rel}/"), path.clone(), None));
                walk(root, &path, out)?;
            } else if meta.is_file() {
                out.push((rel, path, Some(meta.len())));
            } else {
                bail!("`{rel}` is a link or special file; packs hold files and directories only");
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, root, &mut out)?;
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// What [`write_pack`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub archive: PathBuf,
    pub manifest: PathBuf,
    pub entry: Entry,
}

/// The `example.json` fields a pack shows.
#[derive(Deserialize)]
struct Definition {
    id: String,
    title: String,
    description: String,
}

/// Packs the built example `built` (docs/examples.md#built-example) into
/// `<out>/<id>-<version>.tar.gz` and writes its manifest
/// `<out>/<id>-<version>.json`, a one-entry catalogue with its size and SHA-256.
/// The same directory contents always give the same archive bytes.
pub fn write_pack(built: &Path, out: &Path, version: &str, base_url: &str) -> Result<Written> {
    ensure!(
        safe_name(version),
        "version `{version}`: use digits, letters, `.` and `-`"
    );
    let definition: Definition = serde_json::from_slice(
        &std::fs::read(built.join("example.json"))
            .with_context(|| format!("{} is not a built example", built.display()))?,
    )
    .context("example.json")?;
    ensure!(safe_name(&definition.id), "invalid example id");
    let document = format!("{}.flc", definition.id);
    ensure!(
        built.join(&document).is_file(),
        "{} has no {document}; build the example first",
        built.display()
    );
    for leftover in ["work", ".tmp"] {
        ensure!(
            !built.join(leftover).exists(),
            "remove `{leftover}` from the built example before packing"
        );
    }
    let entries = tree(built)?;
    // The rules the unpacker applies, so every pack written can be installed.
    let limits = Limits::default();
    ensure!(entries.len() <= limits.entries, "too many files to pack");
    let mut total = 0u64;
    for (name, _, size) in &entries {
        safe_relative(name, limits.depth)?;
        ensure!(name.len() <= 100, "path `{name}` is longer than 100 bytes");
        total = total.saturating_add(size.unwrap_or(0));
    }
    ensure!(
        total <= limits.unpacked,
        "the example is larger than the unpack limit"
    );
    std::fs::create_dir_all(out)?;
    let file = format!("{}-{version}.tar.gz", definition.id);
    let archive = out.join(&file);
    let partial = out.join(format!(".{file}.partial"));
    let mut cleanup = Cleanup(vec![partial.clone()]);
    {
        let sink = std::io::BufWriter::new(std::fs::File::create(&partial)?);
        // Fixed gzip header: no name, mtime 0, unknown OS.
        let mut gz = flate2::GzBuilder::new()
            .mtime(0)
            .operating_system(255)
            .write(sink, flate2::Compression::best());
        for (name, path, size) in &entries {
            gz.write_all(&header(name, size.unwrap_or(0), size.is_none())?)?;
            if let Some(size) = size {
                let mut source = std::fs::File::open(path)?;
                let copied = std::io::copy(&mut (&mut source).take(*size), &mut gz)?;
                ensure!(copied == *size, "{name} changed while it was packed");
                let pad = (BLOCK - (*size as usize % BLOCK)) % BLOCK;
                gz.write_all(&[0; BLOCK][..pad])?;
            }
        }
        gz.write_all(&[0; BLOCK * 2])?;
        gz.finish()?
            .into_inner()
            .map_err(|e| e.into_error())?
            .sync_all()?;
    }
    let (size, sha256) = digest_file(&partial)?;
    ensure!(
        size <= limits.pack,
        "pack is larger than the download limit"
    );
    std::fs::rename(&partial, &archive)?;
    cleanup.0.clear();
    let entry = Entry {
        id: definition.id.clone(),
        title: definition.title,
        description: definition.description,
        version: version.into(),
        url: format!("{}/v{version}/{file}", base_url.trim_end_matches('/')),
        size,
        sha256,
    };
    let catalogue = Catalogue {
        format: 1,
        examples: vec![entry.clone()],
    };
    Catalogue::parse(&catalogue.to_json())?;
    let manifest = out.join(format!("{}-{version}.json", definition.id));
    std::fs::write(&manifest, catalogue.to_json())?;
    Ok(Written {
        archive,
        manifest,
        entry,
    })
}

/// Size and lowercase hex SHA-256 of a file.
pub fn digest_file(path: &Path) -> Result<(u64, String)> {
    digest(&mut std::fs::File::open(path)?)
}

/// Size and lowercase hex SHA-256 of everything `file` yields.
pub fn digest(file: &mut impl Read) -> Result<(u64, String)> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    let mut size = 0u64;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hasher.update(&buffer[..n]);
    }
    let hex = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((size, hex))
}

// ---------------------------------------------------------------- reading

fn parse_octal(field: &[u8]) -> Result<u64> {
    let text = std::str::from_utf8(field)?.trim_matches(|c| c == '\0' || c == ' ');
    if text.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(text, 8).context("bad number in archive header")
}

fn field_text(field: &[u8]) -> Result<&str> {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    std::str::from_utf8(&field[..end]).context("non-UTF-8 name in archive")
}

/// A relative path whose components are all plain names, or an error.
fn safe_relative(name: &str, depth: usize) -> Result<PathBuf> {
    let trimmed = name.strip_suffix('/').unwrap_or(name);
    ensure!(
        !trimmed.is_empty() && !trimmed.starts_with('/') && !trimmed.contains('\\'),
        "unsafe path `{name}`"
    );
    let parts: Vec<&str> = trimmed.split('/').collect();
    ensure!(parts.len() <= depth, "path `{name}` is too deep");
    for part in &parts {
        ensure!(
            !part.is_empty() && *part != "." && *part != ".." && !part.contains(':'),
            "unsafe path `{name}`"
        );
    }
    Ok(parts.iter().collect())
}

/// Unpacks a pack into `root`, which must be an existing empty directory.
/// Only regular files and directories with plain relative names are
/// accepted; links, devices, extended headers, absolute or `..` paths,
/// duplicates and anything past the [`Limits`] are refused.
pub fn unpack_into(archive: &Path, root: &Path, limits: &Limits) -> Result<()> {
    unpack_from(std::fs::File::open(archive)?, root, limits)
}

/// [`unpack_into`] from an open archive, read from its current position.
pub fn unpack_from(archive: impl Read, root: &Path, limits: &Limits) -> Result<()> {
    ensure!(
        std::fs::read_dir(root)?.next().is_none(),
        "unpack target is not empty"
    );
    let mut tar = flate2::read::GzDecoder::new(std::io::BufReader::new(archive));
    let (mut entries, mut total, mut zeros) = (0usize, 0u64, 0);
    loop {
        let mut block = [0u8; BLOCK];
        tar.read_exact(&mut block)
            .context("archive is truncated or corrupt")?;
        if block.iter().all(|&b| b == 0) {
            zeros += 1;
            if zeros == 2 {
                // Only zero padding may follow the end marker.
                let mut rest = Vec::new();
                (&mut tar).take(64 << 10).read_to_end(&mut rest)?;
                let mut more = [0u8; 1];
                ensure!(
                    rest.iter().all(|&b| b == 0) && tar.read(&mut more)? == 0,
                    "archive has data after the end of the archive"
                );
                break;
            }
            continue;
        }
        ensure!(zeros == 0, "archive has data after an end marker");
        ensure!(
            &block[257..263] == b"ustar\0" && &block[263..265] == b"00",
            "not a POSIX ustar archive"
        );
        let stored = parse_octal(&block[148..156])?;
        let mut copy = block;
        copy[148..156].fill(b' ');
        let sum: u64 = copy.iter().map(|&b| u64::from(b)).sum();
        ensure!(sum == stored, "archive header checksum mismatch");
        let prefix = field_text(&block[345..500])?;
        let name = field_text(&block[..100])?;
        let name = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}/{name}")
        };
        let size = parse_octal(&block[124..136])?;
        entries += 1;
        ensure!(entries <= limits.entries, "archive has too many entries");
        let kind = block[156];
        let rel = safe_relative(&name, limits.depth)?;
        let target = root.join(&rel);
        match kind {
            b'5' => {
                ensure!(size == 0, "directory `{name}` has content");
                match std::fs::create_dir(&target) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && target.is_dir() => {}
                    Err(e) => return Err(e).context(format!("directory `{name}`")),
                }
            }
            b'0' | 0 => {
                ensure!(!name.ends_with('/'), "file `{name}` ends in `/`");
                total = total.saturating_add(size);
                ensure!(
                    total <= limits.unpacked,
                    "archive unpacks to too many bytes"
                );
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                use std::os::unix::fs::OpenOptionsExt;
                let mut out = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o644)
                    .custom_flags(libc::O_NOFOLLOW)
                    .open(&target)
                    .with_context(|| format!("file `{name}` (duplicate or blocked)"))?;
                let copied = std::io::copy(&mut (&mut tar).take(size), &mut out)?;
                ensure!(copied == size, "archive is truncated in `{name}`");
                let pad = (BLOCK - (size as usize % BLOCK)) % BLOCK;
                std::io::copy(&mut (&mut tar).take(pad as u64), &mut std::io::sink())?;
            }
            other => bail!(
                "entry `{name}` is {}; packs hold only files and directories",
                match other {
                    b'1' => "a hard link".to_owned(),
                    b'2' => "a symbolic link".to_owned(),
                    b'3' | b'4' => "a device".to_owned(),
                    b'6' => "a FIFO".to_owned(),
                    b'x' | b'g' => "an extended header".to_owned(),
                    b'L' | b'K' => "a long-name header".to_owned(),
                    t => format!("of type `{}`", t as char),
                }
            ),
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- installing

/// Why a download did not install.
#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("Download cancelled; nothing was installed")]
    Cancelled,
    /// The server refused access (HTTP 401, 403 or 404).
    #[error("{0}")]
    Unavailable(String),
    #[error("Download failed: {0}")]
    Failed(String),
    #[error(
        "Download refused: expected {expected} bytes, received {actual}; nothing was installed"
    )]
    Size { expected: u64, actual: u64 },
    #[error("Download refused: the SHA-256 checksum does not match the pinned value; nothing was installed")]
    Checksum { expected: String, actual: String },
    #[error("Unpacking refused: {0}; nothing was installed")]
    Unpack(String),
}

/// Shared with the caller while a download runs.
#[derive(Default, Debug)]
pub struct Transfer {
    /// Bytes received so far.
    pub received: AtomicU64,
    /// Set to stop the download; nothing is installed.
    pub cancel: AtomicBool,
    /// Set once the archive is verified and unpacking has begun.
    pub unpacking: AtomicBool,
}

/// The installed example's directory, when `entry` (this exact version and
/// checksum) is installed under `dir`.
pub fn installed(entry: &Entry, dir: &Path) -> Option<PathBuf> {
    let root = dir.join(entry.dir_name());
    let marker: Entry =
        serde_json::from_slice(&std::fs::read(root.join(INSTALLED_MARKER)).ok()?).ok()?;
    (marker == *entry && root.join(format!("{}.flc", entry.id)).is_file()).then_some(root)
}

/// The document of an installed example.
pub fn document(entry: &Entry, dir: &Path) -> Option<PathBuf> {
    installed(entry, dir).map(|root| root.join(format!("{}.flc", entry.id)))
}

fn unique(dir: &Path, stem: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    dir.join(format!(".{stem}.{}-{nanos}", std::process::id()))
}

/// Removes an installed example. The directory is first renamed aside, so it
/// disappears at once even if deleting its files takes a moment.
pub fn remove(entry: &Entry, dir: &Path) -> Result<()> {
    let root = dir.join(entry.dir_name());
    ensure!(
        std::fs::symlink_metadata(&root).is_ok_and(|m| m.is_dir()),
        "{} is not downloaded",
        entry.title
    );
    let aside = unique(dir, &format!("{}.removing", entry.dir_name()));
    std::fs::rename(&root, &aside)?;
    std::fs::remove_dir_all(&aside)?;
    Ok(())
}

struct Cleanup(Vec<PathBuf>);
impl Drop for Cleanup {
    fn drop(&mut self) {
        for path in &self.0 {
            if path.is_dir() {
                let _ = std::fs::remove_dir_all(path);
            } else {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

fn unavailable(url: &str, code: u32) -> String {
    let host = url
        .split("://")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("the server");
    format!("This example is not available yet: {host} answered HTTP {code}. {UNPUBLISHED_NOTICE}")
}

/// Downloads `entry` from `url` with `curl`, checks the pinned size and
/// SHA-256, unpacks it and moves it into `dir/<id>-<version>` in one rename.
/// Any failure, mismatch or cancellation leaves nothing behind.
pub fn install(
    entry: &Entry,
    dir: &Path,
    url: &str,
    transfer: &Transfer,
) -> std::result::Result<PathBuf, DownloadError> {
    install_with(entry, dir, url, transfer, &Hooks::default())
}

/// Test points inside [`install`].
#[derive(Default)]
pub(crate) struct Hooks<'a> {
    /// After the archive's size and SHA-256 are verified, with its path.
    pub verified: Option<&'a dyn Fn(&Path)>,
    /// After it is unpacked, before it is moved into place.
    pub unpacked: Option<&'a dyn Fn()>,
}

pub(crate) fn install_with(
    entry: &Entry,
    dir: &Path,
    url: &str,
    transfer: &Transfer,
    hooks: &Hooks,
) -> std::result::Result<PathBuf, DownloadError> {
    let failed = |e: anyhow::Error| DownloadError::Failed(format!("{e:#}"));
    if let Some(root) = installed(entry, dir) {
        return Ok(root);
    }
    if !allowed_url(url) {
        return Err(DownloadError::Failed(format!(
            "refusing to download from `{url}`: only https is allowed"
        )));
    }
    std::fs::create_dir_all(dir)
        .with_context(|| format!("creating {}", dir.display()))
        .map_err(failed)?;
    let archive = unique(dir, &format!("{}.download", entry.dir_name()));
    let mut cleanup = Cleanup(vec![archive.clone()]);
    fetch(entry, url, &archive, transfer)?;
    // One open file is hashed and then unpacked, so the bytes verified are
    // the bytes unpacked even if the path is replaced in between.
    let mut file = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&archive)
            .map_err(|e| failed(e.into()))?
    };
    let (size, sha256) = digest(&mut file).map_err(failed)?;
    if size != entry.size {
        return Err(DownloadError::Size {
            expected: entry.size,
            actual: size,
        });
    }
    if sha256 != entry.sha256 {
        return Err(DownloadError::Checksum {
            expected: entry.sha256.clone(),
            actual: sha256,
        });
    }
    if let Some(hook) = hooks.verified {
        hook(&archive);
    }
    transfer.unpacking.store(true, Ordering::Relaxed);
    let partial = unique(dir, &format!("{}.partial", entry.dir_name()));
    cleanup.0.push(partial.clone());
    let unpack = (|| -> Result<()> {
        std::fs::create_dir(&partial)?;
        use std::io::Seek;
        file.rewind()?;
        unpack_from(&mut file, &partial, &Limits::default())?;
        ensure!(
            partial.join("example.json").is_file(),
            "the pack has no example.json"
        );
        ensure!(
            partial.join(format!("{}.flc", entry.id)).is_file(),
            "the pack has no {}.flc",
            entry.id
        );
        std::fs::write(
            partial.join(INSTALLED_MARKER),
            serde_json::to_vec_pretty(entry)?,
        )?;
        Ok(())
    })();
    unpack.map_err(|e| DownloadError::Unpack(format!("{e:#}")))?;
    if let Some(hook) = hooks.unpacked {
        hook();
    }
    if transfer.cancel.load(Ordering::Relaxed) {
        return Err(DownloadError::Cancelled);
    }
    let root = dir.join(entry.dir_name());
    replace_install(&partial, &root, dir).map_err(|e| failed(e.into()))?;
    Ok(root)
}

/// Moves `partial` to `root`, replacing an older copy there.
/// The older copy is set aside first and discarded only once the new copy is
/// in place; if that rename fails, the older copy is moved back.
pub(crate) fn replace_install(partial: &Path, root: &Path, dir: &Path) -> std::io::Result<()> {
    let aside = if std::fs::symlink_metadata(root).is_ok() {
        let name = root.file_name().unwrap_or_default().to_string_lossy();
        let aside = unique(dir, &format!("{name}.stale"));
        std::fs::rename(root, &aside)?;
        Some(aside)
    } else {
        None
    };
    match std::fs::rename(partial, root) {
        Ok(()) => {
            if let Some(aside) = aside {
                drop(Cleanup(vec![aside]));
            }
            Ok(())
        }
        Err(e) => {
            if let Some(aside) = aside {
                let _ = std::fs::rename(&aside, root);
            }
            Err(e)
        }
    }
}

/// Removes leftovers of downloads, unpacks and removals by processes that died.
/// Names are `.<id>-<version>.<kind>.<pid>-<nanos>` ([`unique`]); entries of
/// a live process (another instance downloading) are kept.
pub fn sweep(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for item in entries.flatten() {
        let name = item.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(rest) = name.strip_prefix('.') else {
            continue;
        };
        let Some((stem, tail)) = rest.rsplit_once('.') else {
            continue;
        };
        let kind = ["download", "partial", "stale", "removing"]
            .iter()
            .any(|k| stem.ends_with(&format!(".{k}")));
        let pid = tail
            .split_once('-')
            .and_then(|(pid, _)| pid.parse::<libc::pid_t>().ok());
        let Some(pid) = pid.filter(|_| kind) else {
            continue;
        };
        // SAFETY: kill with signal 0 only checks whether the process exists.
        let alive = pid > 0
            && (unsafe { libc::kill(pid, 0) } == 0
                || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM));
        if !alive {
            drop(Cleanup(vec![item.path()]));
        }
    }
}

/// curl's arguments for downloading `url` (at most `size` bytes) to `out`.
pub(crate) fn curl_args(url: &str, size: u64, out: &Path) -> Vec<std::ffi::OsString> {
    let protocol = if url.starts_with("https://") {
        "=https"
    } else {
        "=http"
    };
    let mut args: Vec<std::ffi::OsString> = [
        // First, or curl reads ~/.curlrc.
        "-q",
        "--silent",
        "--show-error",
        "--location",
        "--max-redirs",
        "10",
        "--proto",
        protocol,
        "--proto-redir",
        protocol,
        "--connect-timeout",
        "30",
        "--speed-limit",
        "1",
        "--speed-time",
        "60",
        "--max-filesize",
    ]
    .iter()
    .map(Into::into)
    .collect();
    args.push(size.to_string().into());
    args.push("--output".into());
    args.push(out.into());
    for a in ["--write-out", "%{http_code}", "--", url] {
        args.push(a.into());
    }
    args
}

fn fetch(
    entry: &Entry,
    url: &str,
    out: &Path,
    transfer: &Transfer,
) -> std::result::Result<(), DownloadError> {
    use std::process::{Command, Stdio};
    let mut command = Command::new("curl");
    command
        .args(curl_args(url, entry.size, out))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (mut child, mut log) = crate::run_log::spawn(&mut command).map_err(|e| {
        DownloadError::Failed(if e.kind() == std::io::ErrorKind::NotFound {
            "curl is needed to download examples and was not found on PATH".into()
        } else {
            format!("starting curl: {e}")
        })
    })?;
    let status = loop {
        let received = std::fs::metadata(out).map(|m| m.len()).unwrap_or(0);
        transfer.received.store(received, Ordering::Relaxed);
        if transfer.cancel.load(Ordering::Relaxed) || received > entry.size {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if received > entry.size {
                DownloadError::Size {
                    expected: entry.size,
                    actual: received,
                }
            } else {
                DownloadError::Cancelled
            });
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(e) => return Err(DownloadError::Failed(format!("waiting for curl: {e}"))),
        }
    };
    let mut code = String::new();
    let mut error = String::new();
    if let Some(mut s) = child.stdout.take() {
        let _ = s.read_to_string(&mut code);
    }
    if let Some(mut s) = child.stderr.take() {
        let _ = s.read_to_string(&mut error);
    }
    log.out(code.as_bytes());
    log.err(error.as_bytes());
    log.end(&status);
    let code: u32 = code.trim().parse().unwrap_or(0);
    transfer.received.store(
        std::fs::metadata(out).map(|m| m.len()).unwrap_or(0),
        Ordering::Relaxed,
    );
    if status.code() == Some(1) {
        // CURLE_UNSUPPORTED_PROTOCOL: the URL was checked, so a redirect left
        // the allowed protocol (https, or http for a loopback test server).
        return Err(DownloadError::Failed(
            "the server redirected to a protocol that is not allowed; nothing was installed".into(),
        ));
    }
    match code {
        401 | 403 | 404 => Err(DownloadError::Unavailable(unavailable(url, code))),
        200 if status.success() => Ok(()),
        _ if status.code() == Some(63) => Err(DownloadError::Size {
            expected: entry.size,
            actual: std::fs::metadata(out)
                .map(|m| m.len())
                .unwrap_or(0)
                .max(entry.size + 1),
        }),
        0 => Err(DownloadError::Failed(
            error
                .trim()
                .trim_start_matches("curl: ")
                .chars()
                .take(300)
                .collect::<String>()
                .if_empty("no response from the server"),
        )),
        code => Err(DownloadError::Failed(format!(
            "the server answered HTTP {code}"
        ))),
    }
}

trait IfEmpty {
    fn if_empty(self, fallback: &str) -> String;
}
impl IfEmpty for String {
    fn if_empty(self, fallback: &str) -> String {
        if self.is_empty() {
            fallback.into()
        } else {
            self
        }
    }
}

#[cfg(any(test, feature = "gui-tests"))]
#[doc(hidden)]
#[path = "example_pack_server.rs"]
pub mod test_server;

#[cfg(test)]
#[path = "example_pack_tests.rs"]
mod tests;
