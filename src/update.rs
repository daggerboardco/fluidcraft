//! Help → Check for updates… (docs/adr/0021): reads the release's signed
//! manifest and says what to offer. Nothing in the manifest is used until
//! its ML-DSA-87 signature checks out against the public key built into the
//! app (docs/adr/0019).
//!
//! The interface is [`decide`] (manifest, signature, key, running version and
//! install kind → [`Offer`]) and [`check`], which downloads the two files
//! first. For an AppImage install, [`install`] downloads the signed
//! manifest's AppImage, checks it against the manifest's SHA-256 and renames
//! it over the running AppImage; [`relaunch`] starts the new copy once the
//! app has closed.
use aws_lc_rs::signature::{UnparsedPublicKey, ML_DSA_87};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The only manifest format this version reads.
pub const FORMAT: u32 = 1;

/// The latest release's manifest: a plain download, no GitHub API call.
pub const MANIFEST_URL: &str =
    "https://github.com/daggerboardco/fluidcraft/releases/latest/download/latest.json";
/// Its detached ML-DSA-87 signature.
pub const SIGNATURE_URL: &str =
    "https://github.com/daggerboardco/fluidcraft/releases/latest/download/latest.json.sig";
/// All release notes.
pub const RELEASES_URL: &str = "https://github.com/daggerboardco/fluidcraft/releases";
/// The latest release's page, for installs that can't update themselves.
pub const RELEASE_PAGE_URL: &str = "https://github.com/daggerboardco/fluidcraft/releases/latest";

/// The public key built into the app (`data/update-key.pem`).
const BUILT_IN_KEY: &str = include_str!("../data/update-key.pem");

/// Upper bounds for the two downloads.
const MANIFEST_LIMIT: u64 = 1 << 20;
const SIGNATURE_LIMIT: u64 = 16 << 10;

/// An ML-DSA-87 public key (DER SubjectPublicKeyInfo, as `openssl pkey
/// -pubout -outform DER` writes it, or the raw key bytes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicKey(Vec<u8>);

impl PublicKey {
    pub fn from_der(der: &[u8]) -> Self {
        Self(der.to_vec())
    }

    /// The key in a PEM `PUBLIC KEY` block, as `openssl pkey -pubout`
    /// writes it. Text outside the block is ignored (RFC 7468).
    pub fn from_pem(text: &str) -> Option<Self> {
        const BEGIN: &str = "-----BEGIN PUBLIC KEY-----";
        const END: &str = "-----END PUBLIC KEY-----";
        let body = text.split_once(BEGIN)?.1.split_once(END)?.0;
        base64(body).filter(|der| !der.is_empty()).map(Self)
    }

    fn verifies(&self, message: &[u8], signature: &[u8]) -> bool {
        UnparsedPublicKey::new(&ML_DSA_87, &self.0)
            .verify(message, signature)
            .is_ok()
    }
}

/// Decodes standard base64 (RFC 4648), ignoring whitespace.
fn base64(text: &str) -> Option<Vec<u8>> {
    let digits: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !digits.len().is_multiple_of(4) {
        return None;
    }
    let value = |b: u8| match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(digits.len() / 4 * 3);
    let quads = digits.len() / 4;
    for (i, quad) in digits.chunks(4).enumerate() {
        let pad = quad.iter().rev().take_while(|b| **b == b'=').count();
        if pad > 2 || (pad > 0 && i + 1 != quads) {
            return None;
        }
        let mut n = 0u32;
        for &b in &quad[..4 - pad] {
            n = n << 6 | u32::from(value(b)?);
        }
        n <<= 6 * pad as u32;
        out.extend_from_slice(&n.to_be_bytes()[1..4 - pad]);
    }
    Some(out)
}

/// How this copy of Fluidcraft was installed, which decides how an update
/// is installed (ADR 0021, "How the app tells").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Install {
    /// An AppImage in a writable folder: the app can replace it.
    AppImage(PathBuf),
    /// Under `/usr`: the package manager owns the files.
    PackageManaged,
    /// Anything else, or an AppImage whose folder isn't writable.
    CantReplace,
}

impl Install {
    /// This process's install kind, from the `APPIMAGE` path the AppImage
    /// runtime sets and this executable's path. Never asks a package manager.
    pub fn detect() -> Self {
        let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from);
        let exe = std::env::current_exe().unwrap_or_default();
        Self::from_paths(appimage.as_deref(), &exe)
    }

    /// The install kind for an `APPIMAGE` path (if set) and an executable.
    pub fn from_paths(appimage: Option<&Path>, exe: &Path) -> Self {
        if let Some(image) = appimage {
            let file = image.is_absolute()
                && std::fs::symlink_metadata(image).is_ok_and(|m| m.file_type().is_file());
            let writable = image.parent().is_some_and(writable_folder);
            return if file && writable {
                Self::AppImage(image.to_path_buf())
            } else {
                Self::CantReplace
            };
        }
        if exe.starts_with("/usr") {
            Self::PackageManaged
        } else {
            Self::CantReplace
        }
    }
}

fn writable_folder(folder: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `path` is a valid NUL-terminated string for the call's duration.
    unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
}

/// One file of the release, from the signed manifest.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Download {
    pub name: String,
    pub url: String,
    pub sha256: String,
    /// Bytes.
    pub size: u64,
}

/// A newer signed version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub version: String,
    pub running: String,
    pub date: String,
    /// That version's CHANGELOG section, shown as plain text.
    pub notes: String,
    /// The AppImage download, which an AppImage install replaces itself with.
    pub download: Option<Download>,
    pub install: Install,
}

/// What the update check offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    /// No newer signed version (also for an older, replayed or pre-release
    /// manifest).
    UpToDate {
        running: String,
    },
    Update(Update),
    /// The manifest couldn't be fetched or read.
    CantCheck(Unreachable),
    /// The manifest's signature didn't check out: nothing was used.
    SignatureFailed {
        detail: String,
    },
}

/// Why the check couldn't say whether there is a newer version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unreachable {
    /// HTTP 404: no release has been published yet.
    NotPublished,
    /// The server answered with another HTTP error status.
    Http(u16),
    /// No answer: offline, refused, timed out, or the connection failed.
    Network(String),
    /// The signed manifest is one this version can't read.
    Unreadable(String),
}

#[derive(Deserialize)]
struct Manifest {
    format: u32,
    version: String,
    date: String,
    notes: String,
    downloads: Vec<Download>,
}

/// What to offer, given the downloaded manifest and its signature.
pub fn decide(
    manifest: &[u8],
    signature: &[u8],
    key: Option<&PublicKey>,
    running: &str,
    install: &Install,
) -> Offer {
    let Some(key) = key else {
        return Offer::SignatureFailed {
            detail: "this build has no update signing key".into(),
        };
    };
    if !key.verifies(manifest, signature) {
        return Offer::SignatureFailed {
            detail: format!(
                "the ML-DSA-87 signature ({} bytes) does not match the update information ({} bytes)",
                signature.len(),
                manifest.len()
            ),
        };
    }
    let unreadable = |why: String| Offer::CantCheck(Unreachable::Unreadable(why));
    let manifest: Manifest = match serde_json::from_slice(manifest) {
        Ok(manifest) => manifest,
        Err(e) => return unreadable(format!("the update information isn't valid: {e}")),
    };
    if manifest.format != FORMAT {
        return unreadable(format!(
            "the update information has format {}, and this version reads only format {FORMAT}",
            manifest.format
        ));
    }
    let signed = match semver::Version::parse(&manifest.version) {
        Ok(version) => version,
        Err(_) => {
            return unreadable(format!(
                "the update information names version `{}`, which isn't a version number",
                manifest.version
            ))
        }
    };
    let newer = semver::Version::parse(running).is_ok_and(|running| signed > running);
    if !signed.pre.is_empty() || !newer {
        return Offer::UpToDate {
            running: running.into(),
        };
    }
    Offer::Update(Update {
        version: manifest.version,
        running: running.into(),
        date: manifest.date,
        notes: manifest.notes,
        download: manifest
            .downloads
            .into_iter()
            .find(|d| d.name.ends_with(".AppImage")),
        install: install.clone(),
    })
}

/// Where the check reads the manifest, and the key it trusts.
#[derive(Clone, Debug)]
pub struct Source {
    pub manifest_url: String,
    pub signature_url: String,
    pub key: Option<PublicKey>,
}

impl Source {
    /// The release's `latest/download` address and the built-in key.
    pub fn release() -> Self {
        Self {
            manifest_url: MANIFEST_URL.into(),
            signature_url: SIGNATURE_URL.into(),
            key: PublicKey::from_pem(BUILT_IN_KEY),
        }
    }

    /// Tests only: `<base>/latest.json` and a throwaway key. Release builds
    /// have no way to change the address or the key.
    #[cfg(any(test, feature = "gui-tests"))]
    pub fn at(base: &str, key: Option<PublicKey>) -> Self {
        Self {
            manifest_url: format!("{base}/latest.json"),
            signature_url: format!("{base}/latest.json.sig"),
            key,
        }
    }
}

/// Downloads the manifest and its signature and says what to offer;
/// `None` once `cancel` is set.
pub fn check(
    source: &Source,
    running: &str,
    install: &Install,
    cancel: &AtomicBool,
) -> Option<Offer> {
    // The app's own working folder, not a test folder (see clippy.toml).
    #[allow(clippy::disallowed_methods)]
    let folder = match tempfile::tempdir() {
        Ok(folder) => folder,
        Err(e) => {
            return Some(Offer::CantCheck(Unreachable::Network(format!(
                "couldn't make a temporary folder: {e}"
            ))))
        }
    };
    let manifest = match fetch(
        &source.manifest_url,
        MANIFEST_LIMIT,
        &folder.path().join("m"),
        cancel,
    ) {
        Fetched::Body(body) => body,
        Fetched::Cancelled => return None,
        Fetched::Failed(why) => return Some(Offer::CantCheck(why)),
    };
    let signature = match fetch(
        &source.signature_url,
        SIGNATURE_LIMIT,
        &folder.path().join("s"),
        cancel,
    ) {
        Fetched::Body(body) => body,
        Fetched::Cancelled => return None,
        Fetched::Failed(Unreachable::NotPublished) => {
            return Some(Offer::SignatureFailed {
                detail: "the release has no signature file (latest.json.sig)".into(),
            })
        }
        Fetched::Failed(why) => return Some(Offer::CantCheck(why)),
    };
    Some(decide(
        &manifest,
        &signature,
        source.key.as_ref(),
        running,
        install,
    ))
}

enum Fetched {
    Body(Vec<u8>),
    Cancelled,
    Failed(Unreachable),
}

/// One small download with `curl` (as the example packs are fetched), at
/// most `limit` bytes.
fn fetch(url: &str, limit: u64, out: &Path, cancel: &AtomicBool) -> Fetched {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let failed = |why: String| Fetched::Failed(Unreachable::Network(why));
    if !crate::example_pack::allowed_url(url) {
        return failed(format!(
            "refusing to download from `{url}`: only https is allowed"
        ));
    }
    let mut command = Command::new("curl");
    command
        .args(crate::example_pack::curl_args(url, limit, out))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (mut child, mut log) = match crate::run_log::spawn(&mut command) {
        Ok(started) => started,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return failed("curl is needed to check for updates and was not found".into())
        }
        Err(e) => return failed(format!("starting curl: {e}")),
    };
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Fetched::Cancelled;
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(e) => return failed(format!("waiting for curl: {e}")),
        }
    };
    let (mut code, mut error) = (String::new(), String::new());
    if let Some(mut s) = child.stdout.take() {
        let _ = s.read_to_string(&mut code);
    }
    if let Some(mut s) = child.stderr.take() {
        let _ = s.read_to_string(&mut error);
    }
    log.out(code.as_bytes());
    log.err(error.as_bytes());
    log.end(&status);
    let code: u16 = code.trim().parse().unwrap_or(0);
    match (code, status.code()) {
        (200, Some(0)) => match std::fs::read(out) {
            Ok(body) => Fetched::Body(body),
            Err(e) => failed(format!("reading the download: {e}")),
        },
        (404, _) => Fetched::Failed(Unreachable::NotPublished),
        (_, Some(63)) => failed("the server sent more than the update information can hold".into()),
        (0, Some(5 | 6)) => {
            failed("couldn't look up the server's address; the computer may be offline".into())
        }
        (0, Some(7)) => {
            failed("couldn't connect to the server; the computer may be offline".into())
        }
        (0, Some(28)) => failed("the connection timed out".into()),
        (0, Some(1)) => failed("the server redirected to an address that isn't allowed".into()),
        (0, _) => {
            let error = error.trim().trim_start_matches("curl: ");
            failed(if error.is_empty() {
                "no answer from the server".into()
            } else {
                error.chars().take(300).collect()
            })
        }
        (code, _) => Fetched::Failed(Unreachable::Http(code)),
    }
}

// ---------------------------------------------------- download and install

/// The largest AppImage the app downloads.
const DOWNLOAD_LIMIT: u64 = 2 << 30;

/// Shared with the dialog while an update downloads.
#[derive(Default, Debug)]
pub struct Transfer {
    /// Bytes received so far.
    pub received: AtomicU64,
    /// Set to stop the download; nothing changes.
    pub cancel: AtomicBool,
}

/// Why an update wasn't installed. In every case the partial file is gone
/// and the AppImage is unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallError {
    /// Cancel was pressed.
    Cancelled,
    /// The download didn't match the signed SHA-256 (or size).
    Checksum,
    /// The download couldn't be made or written: network, server, disk.
    Failed(String),
}

/// A new hidden partial file next to `image`, made by this call and by no
/// one else: `.Fluidcraft.AppImage.<process>-<n>.part` for the install
/// script's `Fluidcraft.AppImage`. Being in the same folder, the final rename
/// stays on one file system. Whatever is already there, under any name, is
/// left alone: the name is only ever created new, never opened or removed.
fn new_partial(image: &Path) -> std::io::Result<(PathBuf, std::fs::File)> {
    use std::os::unix::fs::OpenOptionsExt;
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let name = image.file_name().unwrap_or_default().to_string_lossy();
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = image.with_file_name(format!(".{name}.{}-{n}.part", std::process::id()));
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&path);
        match opened {
            Ok(file) => return Ok((path, file)),
            // Taken (a file or a link of that name): the next number.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < u64::from(u16::MAX) => {}
            Err(e) => return Err(e),
        }
    }
}

/// Downloads the signed manifest's AppImage next to `image`, checks its size
/// and SHA-256 against the manifest, marks it executable and renames it over
/// `image`, keeping its path. The running copy keeps its mounted image until
/// it exits. Cancel and every failure delete the partial file.
pub fn install(download: &Download, image: &Path, transfer: &Transfer) -> Result<(), InstallError> {
    use std::os::unix::fs::PermissionsExt;
    let failed = |why: String| InstallError::Failed(why);
    allowed_download(download).map_err(failed)?;
    regular_file(image)?;
    let (partial, mut file) = new_partial(image)
        .map_err(|e| failed(format!("couldn't write in the AppImage's folder: {e}")))?;
    let cleanup = Partial(Some(partial.clone()));
    download_into(download, &file, transfer)?;
    // The bytes checked are the bytes renamed: the same open file.
    use std::io::Seek;
    file.rewind().map_err(|e| failed(e.to_string()))?;
    let (size, sha256) =
        crate::example_pack::digest(&mut file).map_err(|e| failed(format!("{e:#}")))?;
    if size != download.size || !sha256.eq_ignore_ascii_case(&download.sha256) {
        return Err(InstallError::Checksum);
    }
    file.set_permissions(std::fs::Permissions::from_mode(0o755))
        .and_then(|()| file.sync_all())
        .map_err(|e| failed(format!("writing the download: {e}")))?;
    drop(file);
    if transfer.cancel.load(Ordering::Relaxed) {
        return Err(InstallError::Cancelled);
    }
    regular_file(image)?;
    std::fs::rename(&partial, image)
        .map_err(|e| failed(format!("couldn't replace the AppImage: {e}")))?;
    cleanup.keep();
    if let Some(folder) = image.parent() {
        let _ = std::fs::File::open(folder).and_then(|f| f.sync_all());
    }
    Ok(())
}

/// The AppImage must still be a file (never a link) when it is replaced.
fn regular_file(image: &Path) -> Result<(), InstallError> {
    if std::fs::symlink_metadata(image).is_ok_and(|m| m.file_type().is_file()) {
        Ok(())
    } else {
        Err(InstallError::Failed(format!(
            "{} is no longer a file, so it wasn't replaced. To put Fluidcraft back there, \
             run the install command again",
            image.display()
        )))
    }
}

/// Deletes the partial file this install made, unless the install completed.
struct Partial(Option<PathBuf>);
impl Partial {
    fn keep(mut self) {
        self.0 = None;
    }
}
impl Drop for Partial {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The manifest's AppImage entry is downloaded only from https (or the
/// loopback test server), only under the file name the signed manifest
/// gives it, with a well-formed checksum and a sane size. A refusal is in
/// plain words for the dialog; what was wrong exactly goes to the log
/// (standard error).
fn allowed_download(download: &Download) -> Result<(), String> {
    let refuse = |what: &str, detail: String| {
        eprintln!("Fluidcraft: update refused: {detail}");
        Err(format!(
            "The update information {what}, so nothing was downloaded. \
             Report it with Help → Report an issue."
        ))
    };
    let name = &download.name;
    let name_ok = name.ends_with(".AppImage")
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b));
    let url = &download.url;
    if !name_ok {
        return refuse(
            "names a file that isn't an AppImage",
            format!("the file name `{name}` isn't an AppImage name"),
        );
    }
    if !crate::example_pack::allowed_url(url) || !url.ends_with(&format!("/{name}")) {
        return refuse(
            "gives a download address that isn't the AppImage's secure (https) address",
            format!("`{url}` isn't an https address of the file `{name}`"),
        );
    }
    let hex = download.sha256.len() == 64 && download.sha256.bytes().all(|b| b.is_ascii_hexdigit());
    if !hex {
        return refuse(
            "has no valid checksum for the AppImage",
            format!("the SHA-256 `{}` isn't 64 hex digits", download.sha256),
        );
    }
    if download.size == 0 || download.size > DOWNLOAD_LIMIT {
        return refuse(
            "gives a download size that can't be right",
            format!("a download size of {} bytes", download.size),
        );
    }
    Ok(())
}

/// Downloads `download.url` into the open `file` with `curl`, keeping
/// `transfer.received` current.
fn download_into(
    download: &Download,
    file: &std::fs::File,
    transfer: &Transfer,
) -> Result<(), InstallError> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let failed = |why: String| InstallError::Failed(why);
    // curl writes the body to stdout, which is the partial file this process
    // opened (no path is followed), and the HTTP status after its errors.
    // `--fail`: an error page is never written into the partial file.
    let mut args: Vec<std::ffi::OsString> =
        crate::example_pack::curl_args(&download.url, download.size, Path::new("-"))
            .into_iter()
            .map(|a| {
                if a == "%{http_code}" {
                    "%{stderr}\n%{http_code}".into()
                } else {
                    a
                }
            })
            .collect();
    // After `-q`, which must stay first.
    args.insert(1, "--fail".into());
    let output = file
        .try_clone()
        .map_err(|e| failed(format!("writing the download: {e}")))?;
    let mut command = Command::new("curl");
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(Stdio::piped());
    let (mut child, mut log) = match crate::run_log::spawn(&mut command) {
        Ok(started) => started,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(failed(
                "curl is needed to download updates and was not found".into(),
            ))
        }
        Err(e) => return Err(failed(format!("starting curl: {e}"))),
    };
    let received = || file.metadata().map(|m| m.len()).unwrap_or(0);
    let status = loop {
        let now = received();
        transfer.received.store(now, Ordering::Relaxed);
        let cancelled = transfer.cancel.load(Ordering::Relaxed);
        if cancelled || now > download.size {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if cancelled {
                InstallError::Cancelled
            } else {
                InstallError::Checksum
            });
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(e) => return Err(failed(format!("waiting for curl: {e}"))),
        }
    };
    transfer.received.store(received(), Ordering::Relaxed);
    let mut error = String::new();
    if let Some(mut s) = child.stderr.take() {
        let _ = s.read_to_string(&mut error);
    }
    log.err(error.as_bytes());
    log.end(&status);
    // The status is the line of three digits; any other line is curl's error.
    let is_code = |l: &str| l.len() == 3 && l.bytes().all(|b| b.is_ascii_digit());
    let code: u16 = error
        .lines()
        .rfind(|l| is_code(l))
        .and_then(|l| l.parse().ok())
        .unwrap_or(0);
    let error = error
        .lines()
        .filter(|l| !is_code(l) && !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    match (code, status.code()) {
        (200, Some(0)) => Ok(()),
        (_, Some(63)) => Err(InstallError::Checksum),
        (0, Some(5 | 6)) => Err(failed(
            "couldn't look up the server's address; the computer may be offline".into(),
        )),
        (0, Some(7)) => Err(failed(
            "couldn't connect to the server; the computer may be offline".into(),
        )),
        (0, Some(28)) => Err(failed("the connection timed out".into())),
        (0, Some(1)) => Err(failed(
            "the server redirected to an address that isn't allowed".into(),
        )),
        (0, Some(23)) => Err(failed(
            "couldn't write the download; the disk may be full".into(),
        )),
        (0, _) => {
            let error = error.trim().trim_start_matches("curl: ");
            Err(failed(if error.is_empty() {
                "no answer from the server".into()
            } else {
                error.chars().take(300).collect()
            }))
        }
        (code, _) => Err(failed(format!("the server answered HTTP {code}"))),
    }
}

// ----------------------------------------------------------------- restart

/// Starts the AppImage at `image` in place of this process, after the app
/// has closed (Restart now). Returns only if that failed.
///
/// The AppImage runtime keeps the old image mounted until every process
/// holding its keep-alive pipe has exited, and this process inherited that
/// pipe: the new copy gets no inherited file other than 0, 1 and 2, so the
/// old mount goes away. It starts in the folder the old copy was started
/// from (`OWD`), not inside the old mount, with the old mount's folders
/// taken out of the environment its `AppRun` extended.
pub fn relaunch(image: &Path) -> std::io::Error {
    use std::os::unix::process::CommandExt;
    relaunch_command(image, std::env::vars_os()).exec()
}

/// The command [`relaunch`] runs, for the given environment.
pub(crate) fn relaunch_command(
    image: &Path,
    env: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
) -> std::process::Command {
    use std::os::unix::process::CommandExt;
    let env: Vec<_> = env.into_iter().collect();
    let get = |key: &str| {
        env.iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| PathBuf::from(v))
    };
    let folder = get("OWD")
        .filter(|p| p.is_absolute() && p.is_dir())
        .or_else(|| get("HOME").filter(|p| p.is_absolute() && p.is_dir()))
        .unwrap_or_else(|| PathBuf::from("/"));
    let appdir = get("APPDIR");
    let mut command = std::process::Command::new(image);
    command
        .env_clear()
        .envs(relaunch_env(env, appdir.as_deref()))
        .current_dir(folder);
    // SAFETY: the closure makes only async-signal-safe calls (close_range,
    // getrlimit, fcntl) and allocates nothing, as `pre_exec` requires.
    unsafe {
        command.pre_exec(|| {
            close_on_exec_from(3);
            Ok(())
        });
    }
    command
}

/// Marks every file descriptor from `first` up close-on-exec.
fn close_on_exec_from(first: libc::c_int) {
    // close_range(2) with CLOSE_RANGE_CLOEXEC (Linux 5.11), else one by one.
    // SAFETY: plain system calls on this process's descriptor table.
    unsafe {
        let done = libc::syscall(
            libc::SYS_close_range,
            first as libc::c_uint,
            libc::c_uint::MAX,
            libc::CLOSE_RANGE_CLOEXEC,
        ) == 0;
        if done {
            return;
        }
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        let last = if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) == 0 {
            limit.rlim_cur.min(1 << 16) as libc::c_int
        } else {
            1024
        };
        for fd in first..last {
            let flags = libc::fcntl(fd, libc::F_GETFD);
            if flags >= 0 {
                libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC);
            }
        }
    }
}

/// This process's environment without what the old AppImage added: the
/// runtime's `APPIMAGE`, `APPDIR`, `ARGV0` and `OWD` (the new runtime sets
/// them again), and every folder inside the old mount `appdir` in a
/// `:`-separated list (`PATH`, `LD_LIBRARY_PATH`, …, which `AppRun`
/// extended). A variable left with no folder is dropped.
pub(crate) fn relaunch_env(
    env: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    appdir: Option<&Path>,
) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    let inside = |item: &[u8]| {
        appdir.is_some_and(|dir| {
            let dir = dir.as_os_str().as_bytes();
            let dir = dir.strip_suffix(b"/").unwrap_or(dir);
            !dir.is_empty()
                && item
                    .strip_prefix(dir)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(b"/"))
        })
    };
    env.into_iter()
        .filter(|(key, _)| {
            !["APPIMAGE", "APPDIR", "ARGV0", "OWD"].contains(&&*key.to_string_lossy())
        })
        .filter_map(|(key, value)| {
            let items: Vec<&[u8]> = value.as_bytes().split(|b| *b == b':').collect();
            if !items.iter().any(|item| inside(item)) {
                return Some((key, value));
            }
            let kept: Vec<&[u8]> = items
                .into_iter()
                .filter(|item| !item.is_empty() && !inside(item))
                .collect();
            (!kept.is_empty()).then(|| (key, std::ffi::OsString::from_vec(kept.join(&b':'))))
        })
        .collect()
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
