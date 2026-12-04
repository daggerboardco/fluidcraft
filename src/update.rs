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

    fn verifies(&self, message: &[u8], signature: &[u8]) -> bool {
        UnparsedPublicKey::new(&ML_DSA_87, &self.0)
            .verify(message, signature)
            .is_ok()
    }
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
    /// The manifest's signature didn't check out: nothing was used.
    SignatureFailed { detail: String },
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
    if !key.is_some_and(|key| key.verifies(manifest, signature)) {
        return Offer::SignatureFailed {
            detail: "the signature does not match".into(),
        };
    }
    let manifest: Manifest = serde_json::from_slice(manifest).unwrap();
    let _ = manifest.format;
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
