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
use std::path::PathBuf;

/// The only manifest format this version reads.
pub const FORMAT: u32 = 1;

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
    if digits.len() % 4 != 0 {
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
    UpToDate { running: String },
    Update(Update),
    /// The manifest couldn't be fetched or read.
    CantCheck(Unreachable),
    /// The manifest's signature didn't check out: nothing was used.
    SignatureFailed { detail: String },
}

/// Why the check couldn't say whether there is a newer version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unreachable {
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

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
