//! What the update check offers for a signed manifest (ADR 0021), tested
//! through [`decide`] and, over a loopback server, through [`check`].
use super::*;
use aws_lc_rs::encoding::AsDer;
use aws_lc_rs::signature::{KeyPair, PqdsaKeyPair, ML_DSA_87_SIGNING};

/// A throwaway signing key; the app's side is its [`PublicKey`].
struct Signer(PqdsaKeyPair);

impl Signer {
    fn new() -> Self {
        Self(PqdsaKeyPair::generate(&ML_DSA_87_SIGNING).unwrap())
    }
    fn public(&self) -> PublicKey {
        PublicKey::from_der(self.0.public_key().as_der().unwrap().as_ref())
    }
    fn sign(&self, message: &[u8]) -> Vec<u8> {
        let mut signature = vec![0; ML_DSA_87_SIGNING.signature_len()];
        let len = self.0.sign(message, &mut signature).unwrap();
        signature.truncate(len);
        signature
    }
}

fn manifest(version: &str) -> Vec<u8> {
    serde_json::to_vec_pretty(&serde_json::json!({
        "format": 1,
        "version": version,
        "date": "2027-01-15",
        "notes": "### Added\n\n- Something new.",
        "downloads": [
            {
                "name": format!("Fluidcraft-{version}-x86_64.AppImage"),
                "url": format!("https://github.com/daggerboardco/fluidcraft/releases/download/v{version}/Fluidcraft-{version}-x86_64.AppImage"),
                "sha256": "ab".repeat(32),
                "size": 123_456_789
            },
            {
                "name": format!("fluidcraft-{version}-x86_64.tar.gz"),
                "url": format!("https://github.com/daggerboardco/fluidcraft/releases/download/v{version}/fluidcraft-{version}-x86_64.tar.gz"),
                "sha256": "cd".repeat(32),
                "size": 99
            }
        ]
    }))
    .unwrap()
}

fn appimage() -> Install {
    Install::AppImage(PathBuf::from("/home/user/Applications/Fluidcraft.AppImage"))
}

#[test]
fn a_newer_signed_version_is_offered_with_its_notes_and_download_size() {
    let signer = Signer::new();
    let text = manifest("0.3.0");
    let offer = decide(&text, &signer.sign(&text), Some(&signer.public()), "0.2.0", &appimage());
    let Offer::Update(update) = offer else {
        panic!("expected an update, got {offer:?}");
    };
    assert_eq!(update.version, "0.3.0");
    assert_eq!(update.running, "0.2.0");
    assert_eq!(update.notes, "### Added\n\n- Something new.");
    assert_eq!(update.download.as_ref().map(|d| d.size), Some(123_456_789));
    assert_eq!(update.install, appimage());
}
