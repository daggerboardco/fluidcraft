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
    Install::AppImage(PathBuf::from("/opt/apps/Fluidcraft.AppImage"))
}

#[test]
fn a_newer_signed_version_is_offered_with_its_notes_and_download_size() {
    let signer = Signer::new();
    let text = manifest("0.3.0");
    let offer = decide(
        &text,
        &signer.sign(&text),
        Some(&signer.public()),
        "0.2.0",
        &appimage(),
    );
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
        let offer = decide(
            &text,
            &signer.sign(&text),
            Some(&signer.public()),
            running,
            &appimage(),
        );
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
    let offer = decide(
        &text,
        &signer.sign(&text),
        Some(&signer.public()),
        "0.9.0",
        &appimage(),
    );
    assert!(
        matches!(offer, Offer::Update(ref u) if u.version == "0.10.0"),
        "{offer:?}"
    );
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
        (
            "another key's signature",
            &text,
            &stranger.sign(&text),
            Some(signer.public()),
        ),
        ("no built-in key", &text, &good, None),
        (
            "unreadable key",
            &text,
            &good,
            Some(PublicKey::from_der(b"not a key")),
        ),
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
        let offer = decide(
            &text,
            &signer.sign(&text),
            Some(&signer.public()),
            "0.2.0",
            &appimage(),
        );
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
    let offer = decide(
        OPENSSL_MANIFEST,
        OPENSSL_SIGNATURE,
        Some(&key),
        "0.2.0",
        &appimage(),
    );
    let Offer::Update(update) = offer else {
        panic!("expected an update, got {offer:?}");
    };
    assert_eq!(update.version, "0.3.0");
    assert_eq!(update.download.map(|d| d.size), Some(14));
    let mut changed = OPENSSL_MANIFEST.to_vec();
    changed[0] = b' ';
    assert!(matches!(
        decide(
            &changed,
            OPENSSL_SIGNATURE,
            Some(&key),
            "0.2.0",
            &appimage()
        ),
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

// ------------------------------------------------- over a loopback server

use crate::example_pack::test_server::{serve, Gate, Reply};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn reply(status: u16, body: Vec<u8>) -> Reply {
    Reply {
        status,
        body: Arc::new(body),
        ..Default::default()
    }
}

/// A server publishing `manifest` and `signature` as the latest release.
fn published(manifest: Vec<u8>, signature: Vec<u8>) -> String {
    serve(vec![
        ("/latest.json".into(), reply(200, manifest)),
        ("/latest.json.sig".into(), reply(200, signature)),
    ])
}

fn check_at(base: &str, key: PublicKey, running: &str) -> Option<Offer> {
    check(
        &Source::at(base, Some(key)),
        running,
        &appimage(),
        &AtomicBool::new(false),
    )
}

#[test]
fn the_check_reads_the_latest_signed_manifest_from_the_server() {
    let signer = Signer::new();
    for (signed, running, offered) in [
        ("0.3.0", "0.2.0", true),
        ("0.2.0", "0.2.0", false),
        ("0.1.0", "0.2.0", false),
        ("0.3.0-rc.1", "0.2.0", false),
    ] {
        let text = manifest(signed);
        let base = published(text.clone(), signer.sign(&text));
        let offer = check_at(&base, signer.public(), running).unwrap();
        match offer {
            Offer::Update(u) if offered => assert_eq!(u.version, signed),
            Offer::UpToDate { running: r } if !offered => assert_eq!(r, running),
            other => panic!("{signed} signed, {running} running: {other:?}"),
        }
    }
}

#[test]
fn a_served_manifest_with_a_bad_or_missing_signature_fails_its_signature_check() {
    let signer = Signer::new();
    let text = manifest("0.3.0");
    let forged = published(text.clone(), Signer::new().sign(&text));
    assert!(matches!(
        check_at(&forged, signer.public(), "0.2.0"),
        Some(Offer::SignatureFailed { .. })
    ));
    let unsigned = serve(vec![("/latest.json".into(), reply(200, text))]);
    let offer = check_at(&unsigned, signer.public(), "0.2.0");
    assert!(
        matches!(offer, Some(Offer::SignatureFailed { ref detail }) if detail.contains("no signature")),
        "{offer:?}"
    );
}

#[test]
fn no_published_release_says_so() {
    let base = serve(vec![]);
    assert_eq!(
        check_at(&base, Signer::new().public(), "0.2.0"),
        Some(Offer::CantCheck(Unreachable::NotPublished))
    );
}

#[test]
fn a_server_error_names_its_http_status() {
    let base = serve(vec![("/latest.json".into(), reply(503, b"busy".to_vec()))]);
    let log = crate::run_log::Log::default();
    let offer =
        crate::run_log::scope_sync(&log, || check_at(&base, Signer::new().public(), "0.2.0"));
    assert_eq!(offer, Some(Offer::CantCheck(Unreachable::Http(503))));
    // The answer is in the log (#251).
    log.read(|lines, _| {
        assert!(lines.iter().any(|l| l.contains("[curl] 503")), "{lines:?}");
        assert!(lines.back().unwrap().contains("[curl] Ended: exit status "));
    });
}

#[test]
fn offline_says_the_server_could_not_be_reached() {
    // A port nothing listens on: the connection is refused.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let offer = check_at(
        &format!("http://127.0.0.1:{port}"),
        Signer::new().public(),
        "0.2.0",
    );
    assert!(
        matches!(offer, Some(Offer::CantCheck(Unreachable::Network(_)))),
        "{offer:?}"
    );
}

#[test]
fn cancel_stops_the_check_at_once() {
    let gate = Gate::default();
    let base = serve(vec![(
        "/latest.json".into(),
        Reply {
            gate: Some(gate.clone()),
            ..reply(200, manifest("0.3.0"))
        },
    )]);
    let cancel = Arc::new(AtomicBool::new(false));
    let worker = {
        let cancel = cancel.clone();
        let key = Signer::new().public();
        std::thread::spawn(move || {
            check(&Source::at(&base, Some(key)), "0.2.0", &appimage(), &cancel)
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(200));
    let started = std::time::Instant::now();
    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(worker.join().unwrap(), None);
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
    gate.open();
}

#[test]
fn the_release_check_uses_only_the_latest_download_address() {
    let source = Source::release();
    assert_eq!(
        source.manifest_url,
        "https://github.com/daggerboardco/fluidcraft/releases/latest/download/latest.json"
    );
    assert_eq!(
        source.signature_url,
        "https://github.com/daggerboardco/fluidcraft/releases/latest/download/latest.json.sig"
    );
}

// ------------------------------------------------------------ install kind

#[test]
fn the_install_kind_follows_the_appimage_path_and_the_executable() {
    let root = crate::test_dirs::tempdir().unwrap();
    let folder = root.path().join("apps");
    std::fs::create_dir(&folder).unwrap();
    let image = folder.join("Fluidcraft.AppImage");
    std::fs::write(&image, b"image").unwrap();
    let mount = Path::new("/tmp/.mount_Fluid/usr/bin/fluidcraft-gui");
    assert_eq!(
        Install::from_paths(Some(&image), mount),
        Install::AppImage(image.clone())
    );
    assert_eq!(
        Install::from_paths(None, Path::new("/usr/bin/fluidcraft-gui")),
        Install::PackageManaged
    );
    assert_eq!(
        Install::from_paths(None, Path::new("/opt/fluidcraft/fluidcraft-gui")),
        Install::CantReplace
    );
    // A relative or missing APPIMAGE path is not trusted.
    assert_eq!(
        Install::from_paths(Some(Path::new("Fluidcraft.AppImage")), mount),
        Install::CantReplace
    );
    assert_eq!(
        Install::from_paths(Some(&folder.join("gone.AppImage")), mount),
        Install::CantReplace
    );
    // A link where the AppImage should be is refused (CODING_STANDARDS.md).
    let link = folder.join("Link.AppImage");
    std::os::unix::fs::symlink(&image, &link).unwrap();
    assert_eq!(
        Install::from_paths(Some(&link), mount),
        Install::CantReplace
    );
}

#[test]
fn an_appimage_in_a_folder_that_is_not_writable_cannot_replace_itself() {
    use std::os::unix::fs::PermissionsExt;
    let root = crate::test_dirs::tempdir().unwrap();
    let folder = root.path().join("locked");
    std::fs::create_dir(&folder).unwrap();
    let image = folder.join("Fluidcraft.AppImage");
    std::fs::write(&image, b"image").unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    let kind = Install::from_paths(
        Some(&image),
        Path::new("/tmp/.mount_x/usr/bin/fluidcraft-gui"),
    );
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    // As root every folder is writable; the check is then meaningless.
    if unsafe { libc::geteuid() } != 0 {
        assert_eq!(kind, Install::CantReplace);
    }
}

// ------------------------------------------------- download and install

/// A new AppImage's bytes, published at `/v<version>/<name>` with the
/// manifest entry that names them.
struct Release {
    body: Vec<u8>,
    download: Download,
}

fn release(base_of: impl FnOnce(Reply) -> String, body: Vec<u8>, signed: &[u8]) -> Release {
    let name = "Fluidcraft-0.3.0-x86_64.AppImage";
    let (_, sha256) = crate::example_pack::digest(&mut &signed[..]).unwrap();
    let base = base_of(reply(200, body.clone()));
    Release {
        body,
        download: Download {
            name: name.into(),
            url: format!("{base}/v0.3.0/{name}"),
            sha256,
            size: signed.len() as u64,
        },
    }
}

/// A server publishing `body` as the 0.3.0 AppImage.
fn served(body: Vec<u8>) -> Release {
    let signed = body.clone();
    release(
        |r| serve(vec![("/v0.3.0/Fluidcraft-0.3.0-x86_64.AppImage".into(), r)]),
        body,
        &signed,
    )
}

/// An installed AppImage (old bytes, mode 0755) in its own folder.
fn installed_image() -> (tempfile::TempDir, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let root = crate::test_dirs::tempdir().unwrap();
    let image = root.path().join("Fluidcraft.AppImage");
    std::fs::write(&image, b"the running 0.2.0").unwrap();
    std::fs::set_permissions(&image, std::fs::Permissions::from_mode(0o755)).unwrap();
    (root, image)
}

fn folder_entries(image: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(image.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_good_update_replaces_the_appimage_in_place_and_marks_it_executable() {
    use std::os::unix::fs::PermissionsExt;
    let new = served(b"the new 0.3.0 AppImage".repeat(1000));
    let (_root, image) = installed_image();
    // The running copy keeps its file open; a rename leaves that file intact.
    let running = std::fs::File::open(&image).unwrap();
    let transfer = Transfer::default();
    assert_eq!(install(&new.download, &image, &transfer), Ok(()));
    assert_eq!(std::fs::read(&image).unwrap(), new.body);
    let mode = std::fs::metadata(&image).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o755, "{mode:o}");
    assert_eq!(folder_entries(&image), ["Fluidcraft.AppImage"]);
    assert_eq!(
        transfer.received.load(Ordering::Relaxed),
        new.body.len() as u64
    );
    let mut old = String::new();
    std::io::Read::read_to_string(&mut &running, &mut old).unwrap();
    assert_eq!(old, "the running 0.2.0");
}

/// The AppImage is untouched and no partial file is left.
fn unchanged(image: &Path) {
    assert_eq!(std::fs::read(image).unwrap(), b"the running 0.2.0");
    assert_eq!(folder_entries(image), ["Fluidcraft.AppImage"]);
}

#[test]
fn a_download_that_does_not_match_the_signed_checksum_is_deleted_and_nothing_changes() {
    // The server sends other bytes than the manifest's SHA-256 names, of the
    // same size and of another size.
    for sent in [
        b"tampered 0.3.0".to_vec(),
        b"tampered, longer 0.3.0".to_vec(),
    ] {
        let new = release(
            |r| serve(vec![("/v0.3.0/Fluidcraft-0.3.0-x86_64.AppImage".into(), r)]),
            sent,
            b"the signed 0.3.0",
        );
        let (_root, image) = installed_image();
        assert_eq!(
            install(&new.download, &image, &Transfer::default()),
            Err(InstallError::Checksum)
        );
        unchanged(&image);
    }
}

#[test]
fn cancel_mid_download_stops_at_once_and_deletes_the_partial_file() {
    let gate = Gate::default();
    let body = vec![7u8; 64 * 4096];
    let signed = body.clone();
    let new = release(
        |r| {
            serve(vec![(
                "/v0.3.0/Fluidcraft-0.3.0-x86_64.AppImage".into(),
                Reply {
                    gate: Some(gate.clone()),
                    pace: std::time::Duration::from_millis(20),
                    ..r
                },
            )])
        },
        body,
        &signed,
    );
    let (_root, image) = installed_image();
    let transfer = Arc::new(Transfer::default());
    let worker = {
        let (download, image, transfer) = (new.download.clone(), image.clone(), transfer.clone());
        std::thread::spawn(move || install(&download, &image, &transfer))
    };
    gate.open();
    // Some bytes arrive, and progress shows them, before Cancel.
    let started = std::time::Instant::now();
    while transfer.received.load(Ordering::Relaxed) == 0 {
        assert!(started.elapsed().as_secs() < 20, "no progress");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // One hidden partial file, in the AppImage's folder, made by this run.
    let partials = partial_files(&image);
    assert_eq!(partials.len(), 1, "{partials:?}");
    assert!(
        partials[0].starts_with(".Fluidcraft.AppImage.") && partials[0].ends_with(".part"),
        "{partials:?}"
    );
    let cancelled = std::time::Instant::now();
    transfer.cancel.store(true, Ordering::Relaxed);
    assert_eq!(worker.join().unwrap(), Err(InstallError::Cancelled));
    assert!(cancelled.elapsed() < std::time::Duration::from_secs(2));
    unchanged(&image);
}

#[test]
fn a_failed_download_deletes_the_partial_file_and_says_why() {
    // The file isn't on the server (HTTP 404), and the server is gone.
    let missing = served(b"x".to_vec());
    let mut download = missing.download.clone();
    download.url = download.url.replace("/v0.3.0/", "/v9.9.9/");
    let (_root, image) = installed_image();
    let log = crate::run_log::Log::default();
    let error =
        crate::run_log::scope_sync(&log, || install(&download, &image, &Transfer::default()));
    log.read(|lines, _| {
        for text in ["[curl] 404", "[curl] Ended: exit status "] {
            assert!(lines.iter().any(|l| l.contains(text)), "{text}: {lines:?}");
        }
    });
    assert_eq!(
        error,
        Err(InstallError::Failed("the server answered HTTP 404".into()))
    );
    unchanged(&image);
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    download.url = format!("http://127.0.0.1:{port}/v0.3.0/{}", download.name);
    let error = install(&download, &image, &Transfer::default());
    assert!(
        matches!(&error, Err(InstallError::Failed(why)) if why.contains("offline")),
        "{error:?}"
    );
    unchanged(&image);
}

#[test]
fn only_an_https_address_of_the_signed_file_name_is_downloaded() {
    let good = served(b"x".to_vec()).download;
    let (_root, image) = installed_image();
    let refused = |download: Download| {
        let error = install(&download, &image, &Transfer::default());
        // Plain words that say what to do instead; the address and the
        // numbers go to the log only.
        assert!(
            matches!(&error, Err(InstallError::Failed(why))
                if why.ends_with("so nothing was downloaded. Report it with Help → Report an issue.")
                    && !why.contains("bytes") && !why.contains("://")),
            "{download:?}: {error:?}"
        );
        unchanged(&image);
    };
    for url in [
        // Plain http to anything but the loopback test server.
        "http://example.com/v0.3.0/Fluidcraft-0.3.0-x86_64.AppImage",
        // Another file than the one the manifest names.
        "https://github.com/daggerboardco/fluidcraft/releases/download/v0.3.0/other.AppImage",
        "file:///tmp/Fluidcraft-0.3.0-x86_64.AppImage",
    ] {
        refused(Download {
            url: url.into(),
            ..good.clone()
        });
    }
    for name in [
        "../Fluidcraft.AppImage",
        ".Fluidcraft.AppImage",
        "fluidcraft.tar.gz",
    ] {
        refused(Download {
            url: format!(
                "https://github.com/daggerboardco/fluidcraft/releases/download/v0.3.0/{name}"
            ),
            name: name.into(),
            ..good.clone()
        });
    }
    refused(Download {
        sha256: "not a checksum".into(),
        ..good.clone()
    });
    refused(Download { size: 0, ..good });
}

#[test]
fn an_appimage_folder_that_is_not_writable_is_left_as_it_was() {
    use std::os::unix::fs::PermissionsExt;
    let new = served(b"the new 0.3.0".to_vec());
    let (root, image) = installed_image();
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
    let result = install(&new.download, &image, &Transfer::default());
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    // As root every folder is writable; the check is then meaningless.
    if unsafe { libc::geteuid() } != 0 {
        assert!(
            matches!(&result, Err(InstallError::Failed(why)) if why.contains("couldn't write in the AppImage's folder")),
            "{result:?}"
        );
        unchanged(&image);
    }
}

/// The hidden partial files next to `image`, by name.
fn partial_files(image: &Path) -> Vec<String> {
    folder_entries(image)
        .into_iter()
        .filter(|n| n.starts_with(".Fluidcraft.AppImage.") && n.ends_with(".part"))
        .collect()
}

#[test]
fn files_already_next_to_the_appimage_are_left_alone() {
    // A file this run didn't make is never removed or written, whatever its
    // name: an earlier version's partial file, or someone else's file.
    let new = served(b"the new 0.3.0".to_vec());
    let (root, image) = installed_image();
    let folder = image.parent().unwrap();
    std::fs::write(folder.join(".Fluidcraft.AppImage.part"), b"half").unwrap();
    let target = root.path().join("elsewhere");
    std::fs::write(&target, b"keep").unwrap();
    std::os::unix::fs::symlink(&target, folder.join(".Fluidcraft.AppImage.1-1.part")).unwrap();
    assert_eq!(install(&new.download, &image, &Transfer::default()), Ok(()));
    assert_eq!(std::fs::read(&image).unwrap(), b"the new 0.3.0");
    assert_eq!(
        std::fs::read(folder.join(".Fluidcraft.AppImage.part")).unwrap(),
        b"half"
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"keep");
    assert_eq!(
        folder_entries(&image),
        [
            ".Fluidcraft.AppImage.1-1.part",
            ".Fluidcraft.AppImage.part",
            "Fluidcraft.AppImage",
            "elsewhere"
        ]
    );
    // A failed run removes only its own partial file.
    let (_root, image) = installed_image();
    let folder = image.parent().unwrap();
    std::fs::write(folder.join(".Fluidcraft.AppImage.part"), b"half").unwrap();
    let mut wrong = new.download.clone();
    wrong.sha256 = "0".repeat(64);
    assert_eq!(
        install(&wrong, &image, &Transfer::default()),
        Err(InstallError::Checksum)
    );
    assert_eq!(
        folder_entries(&image),
        [".Fluidcraft.AppImage.part", "Fluidcraft.AppImage"]
    );
}

#[test]
fn a_link_in_place_of_the_appimage_is_refused() {
    let new = served(b"the new 0.3.0".to_vec());
    // A link in place of the AppImage isn't replaced either.
    let (_root, image) = installed_image();
    let real = image.with_file_name("Real.AppImage");
    std::fs::rename(&image, &real).unwrap();
    std::os::unix::fs::symlink(&real, &image).unwrap();
    let error = install(&new.download, &image, &Transfer::default());
    assert!(
        matches!(&error, Err(InstallError::Failed(why))
            if why.contains("run the install command again")),
        "{error:?}"
    );
    assert_eq!(std::fs::read(&real).unwrap(), b"the running 0.2.0");
    assert!(partial_files(&image).is_empty());
}

// ----------------------------------------------------------------- restart

fn vars(pairs: &[(&str, &str)]) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    pairs.iter().map(|(k, v)| (k.into(), v.into())).collect()
}

#[test]
fn the_new_copy_starts_without_the_old_mounts_folders_in_its_environment() {
    let mount = Path::new("/tmp/.mount_FluidcABC");
    let env = vars(&[
        ("APPIMAGE", "/opt/apps/Fluidcraft.AppImage"),
        ("APPDIR", "/tmp/.mount_FluidcABC"),
        ("ARGV0", "Fluidcraft.AppImage"),
        ("OWD", "/srv/work"),
        ("PATH", "/tmp/.mount_FluidcABC/usr/bin/:/tmp/.mount_FluidcABC/usr/sbin/:/usr/local/bin:/usr/bin"),
        // AppRun appends the old value, here unset.
        ("LD_LIBRARY_PATH", "/tmp/.mount_FluidcABC/usr/lib/:/tmp/.mount_FluidcABC/lib/:"),
        ("PYTHONHOME", "/tmp/.mount_FluidcABC/usr/"),
        ("XDG_DATA_DIRS", "/tmp/.mount_FluidcABC/usr/share/:/usr/local/share:/usr/share"),
        // A sibling whose name only starts like the mount is kept.
        ("OTHER", "/tmp/.mount_FluidcABCD/x"),
        ("HOME", "/srv/user"),
        ("APPIMAGE_EXTRACT_AND_RUN", "1"),
    ]);
    let cleaned = relaunch_env(env, Some(mount));
    assert_eq!(
        cleaned,
        vars(&[
            ("PATH", "/usr/local/bin:/usr/bin"),
            ("XDG_DATA_DIRS", "/usr/local/share:/usr/share"),
            ("OTHER", "/tmp/.mount_FluidcABCD/x"),
            ("HOME", "/srv/user"),
            ("APPIMAGE_EXTRACT_AND_RUN", "1"),
        ])
    );
    // Outside an AppImage only the runtime's variables go.
    let plain = vars(&[("PATH", "/usr/bin"), ("APPIMAGE", "/x")]);
    assert_eq!(relaunch_env(plain, None), vars(&[("PATH", "/usr/bin")]));
}

#[test]
fn the_new_copy_starts_in_the_original_folder_and_inherits_no_open_files() {
    use std::os::unix::fs::PermissionsExt;
    let root = crate::test_dirs::tempdir().unwrap();
    let report = root.path().join("report");
    let image = root.path().join("Fluidcraft.AppImage");
    // Stands in for the new AppImage: says where it started, what it was
    // given and whether descriptor 900 (the old keep-alive pipe) is open.
    std::fs::write(
        &image,
        format!(
            "#!/bin/sh\n{{ pwd; echo \"PATH=$PATH\"; echo \"APPDIR=${{APPDIR-unset}}\"; \
             if [ -e /proc/$$/fd/900 ]; then echo inherited; else echo closed; fi; }} > \"{}\"\n",
            report.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&image, std::fs::Permissions::from_mode(0o755)).unwrap();
    // A descriptor without close-on-exec, as the runtime's pipe is.
    let mut pipe = [0; 2];
    unsafe {
        assert_eq!(libc::pipe(pipe.as_mut_ptr()), 0);
        assert_eq!(libc::dup2(pipe[0], 900), 900);
    }
    let owd = root.path().join("started here");
    std::fs::create_dir(&owd).unwrap();
    let env = vars(&[
        ("APPDIR", "/tmp/.mount_old"),
        ("OWD", owd.to_str().unwrap()),
        ("PATH", "/tmp/.mount_old/usr/bin/:/usr/bin:/bin"),
    ]);
    let status = relaunch_command(&image, env).status().unwrap();
    unsafe {
        libc::close(900);
        libc::close(pipe[0]);
        libc::close(pipe[1]);
    }
    assert!(status.success());
    assert_eq!(
        std::fs::read_to_string(&report).unwrap(),
        format!(
            "{}\nPATH=/usr/bin:/bin\nAPPDIR=unset\nclosed\n",
            owd.display()
        )
    );
}
