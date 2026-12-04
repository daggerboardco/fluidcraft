//! Help → Check for updates… (docs/adr/0021): reads the release's signed
//! manifest and says what to offer. Nothing in the manifest is used until
//! its ML-DSA-87 signature checks out against the public key built into the
//! app (docs/adr/0019).
//!
//! The interface is [`decide`] (manifest, signature, key, running version and
//! install kind → [`Offer`]) and [`check`], which downloads the two files
//! first. This module never downloads or replaces the app itself.
use aws_lc_rs::signature::{UnparsedPublicKey, ML_DSA_87};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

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
    let mut child = match Command::new("curl")
        .args(crate::example_pack::curl_args(url, limit, out))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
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

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
