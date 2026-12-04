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

#[test]
fn the_same_an_older_or_a_pre_release_version_offers_nothing() {
    let signer = Signer::new();
    for (signed, running) in [
        ("0.2.0", "0.2.0"),
        // A replayed older manifest can't move the app backwards.
        ("0.1.0", "0.2.0"),
        ("0.1.9", "0.2.0"),
        // Pre-releases are never offered, even when newer.
        ("0.3.0-rc.1", "0.2.0"),
        ("1.0.0-beta", "0.2.0"),
    ] {
        let text = manifest(signed);
        let offer = decide(&text, &signer.sign(&text), Some(&signer.public()), running, &appimage());
        assert_eq!(
            offer,
            Offer::UpToDate {
                running: running.into()
            },
            "{signed} signed, {running} running"
        );
    }
}

#[test]
fn a_version_newer_by_its_numbers_is_offered_not_by_its_text() {
    let signer = Signer::new();
    let text = manifest("0.10.0");
    let offer = decide(&text, &signer.sign(&text), Some(&signer.public()), "0.9.0", &appimage());
    assert!(matches!(offer, Offer::Update(ref u) if u.version == "0.10.0"), "{offer:?}");
}

#[test]
fn a_manifest_that_fails_its_signature_check_offers_nothing_from_it() {
    let signer = Signer::new();
    let text = manifest("0.3.0");
    let good = signer.sign(&text);
    let mut tampered = text.clone();
    let at = tampered.windows(5).position(|w| w == b"0.3.0").unwrap();
    tampered[at..at + 5].copy_from_slice(b"9.9.9");
    let mut garbled = good.clone();
    garbled[100] ^= 1;
    let stranger = Signer::new();
    for (case, manifest, signature, key) in [
        ("tampered manifest", &tampered, &good, Some(signer.public())),
        ("garbled signature", &text, &garbled, Some(signer.public())),
        ("empty signature", &text, &Vec::new(), Some(signer.public())),
        ("another key's signature", &text, &stranger.sign(&text), Some(signer.public())),
        ("no built-in key", &text, &good, None),
        ("unreadable key", &text, &good, Some(PublicKey::from_der(b"not a key"))),
    ] {
        let offer = decide(manifest, signature, key.as_ref(), "0.2.0", &appimage());
        assert!(
            matches!(offer, Offer::SignatureFailed { .. }),
            "{case}: {offer:?}"
        );
    }
}

#[test]
fn a_signed_manifest_this_version_cannot_read_says_so() {
    let signer = Signer::new();
    let future = String::from_utf8(manifest("0.3.0"))
        .unwrap()
        .replace("\"format\": 1", "\"format\": 2");
    for (case, text) in [
        ("not JSON", b"<html>".to_vec()),
        ("a newer format", future.into_bytes()),
        (
            "no version number",
            String::from_utf8(manifest("0.3.0"))
                .unwrap()
                .replace("\"0.3.0\"", "\"next\"")
                .into_bytes(),
        ),
    ] {
        let offer = decide(&text, &signer.sign(&text), Some(&signer.public()), "0.2.0", &appimage());
        assert!(
            matches!(offer, Offer::CantCheck(Unreachable::Unreadable(_))),
            "{case}: {offer:?}"
        );
    }
}

/// A manifest written and signed by scripts/update_manifest.py with OpenSSL
/// and a throwaway key (its private half was discarded).
const OPENSSL_MANIFEST: &[u8] = include_bytes!("../tests/fixtures/update/latest.json");
const OPENSSL_SIGNATURE: &[u8] = include_bytes!("../tests/fixtures/update/latest.json.sig");
const OPENSSL_PUBLIC_KEY: &str = include_str!("../tests/fixtures/update/public.pem");

#[test]
fn a_manifest_signed_by_openssl_verifies_with_its_pem_public_key() {
    let key = PublicKey::from_pem(OPENSSL_PUBLIC_KEY).expect("the PEM public key");
    let offer = decide(OPENSSL_MANIFEST, OPENSSL_SIGNATURE, Some(&key), "0.2.0", &appimage());
    let Offer::Update(update) = offer else {
        panic!("expected an update, got {offer:?}");
    };
    assert_eq!(update.version, "0.3.0");
    assert_eq!(update.download.map(|d| d.size), Some(14));
    let mut changed = OPENSSL_MANIFEST.to_vec();
    changed[0] = b' ';
    assert!(matches!(
        decide(&changed, OPENSSL_SIGNATURE, Some(&key), "0.2.0", &appimage()),
        Offer::SignatureFailed { .. }
    ));
}

#[test]
fn text_that_is_not_one_pem_public_key_is_refused() {
    for text in [
        "",
        "No release key yet.",
        "-----BEGIN PUBLIC KEY-----\nnot base64!\n-----END PUBLIC KEY-----\n",
        "-----BEGIN PUBLIC KEY-----\nAAAA\n",
        &OPENSSL_PUBLIC_KEY.replace("PUBLIC KEY", "PRIVATE KEY"),
    ] {
        assert!(PublicKey::from_pem(text).is_none(), "{text:?}");
    }
    // Explanatory text around the block is allowed (RFC 7468).
    let explained = format!("The release key.\n{OPENSSL_PUBLIC_KEY}");
    assert_eq!(
        PublicKey::from_pem(&explained),
        PublicKey::from_pem(OPENSSL_PUBLIC_KEY)
    );
}
