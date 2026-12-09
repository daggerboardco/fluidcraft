use super::*;
use std::sync::Arc;

/// A small built example: the layout of docs/examples.md#built-example.
fn synthetic(root: &Path) -> PathBuf {
    let built = root.join("built");
    std::fs::create_dir_all(built.join("geometry")).unwrap();
    std::fs::write(
        built.join("example.json"),
        r#"{"id":"tiny","title":"Tiny","description":"A synthetic example."}"#,
    )
    .unwrap();
    std::fs::write(built.join("tiny.flc"), vec![7u8; 1500]).unwrap();
    std::fs::write(built.join("NOTICE"), "Synthetic test data.\n").unwrap();
    std::fs::write(
        built.join("geometry/fluid.stl"),
        "solid inlet\nendsolid inlet\n",
    )
    .unwrap();
    built
}

fn pack(root: &Path, built: &Path) -> Written {
    write_pack(built, &root.join("out"), "0.1.0", RELEASE_URL).unwrap()
}

/// The synthetic pack's bytes are pinned: any change to the archive format
/// (ordering, headers, compression) changes this hash and must be deliberate.
const SYNTHETIC_SHA256: &str = "8b2123eff9f778fba9a4853173d49b0245390c516ff6265c4d2d39cb30c7f30a";

#[test]
fn pack_is_reproducible_and_pinned() {
    let a = crate::test_dirs::tempdir().unwrap();
    let b = crate::test_dirs::tempdir().unwrap();
    let first = pack(a.path(), &synthetic(a.path()));
    // Same contents written later, in another order, with other mtimes.
    let other = b.path().join("built");
    std::fs::create_dir_all(other.join("geometry")).unwrap();
    for name in ["geometry/fluid.stl", "NOTICE", "tiny.flc", "example.json"] {
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::copy(a.path().join("built").join(name), other.join(name)).unwrap();
    }
    let second = pack(b.path(), &other);
    let bytes = std::fs::read(&first.archive).unwrap();
    assert_eq!(bytes, std::fs::read(&second.archive).unwrap());
    assert_eq!(first.entry, second.entry);
    let (size, sha) = digest_file(&first.archive).unwrap();
    assert_eq!(
        (size, sha.as_str()),
        (first.entry.size, first.entry.sha256.as_str())
    );
    assert_eq!(first.entry.sha256, SYNTHETIC_SHA256);
    assert_eq!(
        first.entry.url,
        format!("{RELEASE_URL}/v0.1.0/tiny-0.1.0.tar.gz")
    );
    let manifest = Catalogue::parse(&std::fs::read_to_string(&first.manifest).unwrap()).unwrap();
    assert_eq!(manifest.examples, vec![first.entry.clone()]);
    // The system tar reads it: sorted entries, fixed owner and mtime.
    let listing = std::process::Command::new("tar")
        .args(["-tvzf"])
        .arg(&first.archive)
        .output()
        .unwrap();
    assert!(listing.status.success());
    let names: Vec<String> = String::from_utf8(listing.stdout)
        .unwrap()
        .lines()
        .map(|l| l.split_whitespace().last().unwrap().to_owned())
        .collect();
    assert_eq!(
        names,
        [
            "NOTICE",
            "example.json",
            "geometry/",
            "geometry/fluid.stl",
            "tiny.flc"
        ]
    );
}

#[test]
fn pack_round_trips_and_refuses_links_and_leftovers() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let built = synthetic(dir.path());
    let written = pack(dir.path(), &built);
    let target = dir.path().join("unpacked");
    std::fs::create_dir(&target).unwrap();
    unpack_into(&written.archive, &target, &Limits::default()).unwrap();
    for name in ["example.json", "tiny.flc", "NOTICE", "geometry/fluid.stl"] {
        assert_eq!(
            std::fs::read(built.join(name)).unwrap(),
            std::fs::read(target.join(name)).unwrap(),
            "{name}"
        );
    }
    std::os::unix::fs::symlink("NOTICE", built.join("link")).unwrap();
    let error = write_pack(&built, &dir.path().join("o2"), "0.1.0", RELEASE_URL).unwrap_err();
    assert!(format!("{error:#}").contains("link"), "{error:#}");
    std::fs::remove_file(built.join("link")).unwrap();
    std::fs::create_dir(built.join("work")).unwrap();
    assert!(write_pack(&built, &dir.path().join("o3"), "0.1.0", RELEASE_URL).is_err());
    assert!(write_pack(&built, &dir.path().join("o4"), "../x", RELEASE_URL).is_err());
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(bytes).unwrap();
    gz.finish().unwrap()
}

/// A gzip-compressed archive from (name, typeflag, content) entries.
fn raw(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
    gzip(&raw_tar(entries))
}

/// An uncompressed archive from (name, typeflag, content) entries.
fn raw_tar(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
    let mut tar = Vec::new();
    for (name, kind, body) in entries {
        let mut h = header(name, body.len() as u64, *kind == b'5').unwrap();
        h[156] = *kind;
        h[148..156].fill(b' ');
        let sum: u64 = h.iter().map(|&b| u64::from(b)).sum();
        octal(&mut h[148..155], sum).unwrap();
        tar.extend_from_slice(&h);
        tar.extend_from_slice(body);
        tar.resize(tar.len().div_ceil(BLOCK) * BLOCK, 0);
    }
    tar.extend_from_slice(&[0; BLOCK * 2]);
    tar
}

fn unpack_raw(bytes: &[u8], limits: &Limits) -> Result<tempfile::TempDir> {
    let dir = crate::test_dirs::tempdir().unwrap();
    let archive = dir.path().join("a.tar.gz");
    std::fs::write(&archive, bytes).unwrap();
    let root = dir.path().join("root");
    std::fs::create_dir(&root).unwrap();
    unpack_into(&archive, &root, limits).map(|()| dir)
}

#[test]
fn unpack_refuses_unsafe_entries() {
    let limits = Limits::default();
    let mut after_end = raw_tar(&[("a", b'0', b"x")]);
    after_end.extend_from_slice(&[7; BLOCK]);
    let refused = [
        (raw(&[("../escape", b'0', b"x")]), "unsafe path `../escape`"),
        (
            raw(&[("/etc/escape", b'0', b"x")]),
            "unsafe path `/etc/escape`",
        ),
        (raw(&[("a/../../escape", b'0', b"x")]), "unsafe path"),
        (raw(&[("./a", b'0', b"x")]), "unsafe path `./a`"),
        (raw(&[("c:x", b'0', b"x")]), "unsafe path `c:x`"),
        (raw(&[("link", b'2', b"")]), "a symbolic link"),
        (raw(&[("hard", b'1', b"")]), "a hard link"),
        (raw(&[("dev", b'3', b"")]), "a device"),
        (raw(&[("pax", b'x', b"path=../x\n")]), "an extended header"),
        (raw(&[("long", b'L', b"../x")]), "a long-name header"),
        (
            raw(&[("a", b'0', b"1"), ("a", b'0', b"2")]),
            "duplicate or blocked",
        ),
        (raw(&[("a/b/c/d/e/f/g/h/i", b'0', b"x")]), "too deep"),
        (gzip(&after_end), "data after the end of the archive"),
    ];
    for (bytes, expected) in &refused {
        let error = format!("{:#}", unpack_raw(bytes, &limits).map(|_| ()).unwrap_err());
        assert!(
            error.contains(expected),
            "expected `{expected}`, got `{error}`"
        );
    }
    let many: Vec<(String, u8, &[u8])> =
        (0..5).map(|i| (format!("f{i}"), b'0', &b"x"[..])).collect();
    let many: Vec<(&str, u8, &[u8])> = many.iter().map(|(n, k, b)| (n.as_str(), *k, *b)).collect();
    let few = Limits {
        entries: 4,
        ..limits
    };
    assert!(unpack_raw(&raw(&many), &few).is_err());
    let small = Limits {
        unpacked: 10,
        ..limits
    };
    assert!(unpack_raw(&raw(&[("big", b'0', &[1; 11])]), &small).is_err());
    // A corrupted header checksum, and a truncated archive.
    let mut bad = raw(&[("a", b'0', b"x")]);
    let mut tar = Vec::new();
    flate2::read::GzDecoder::new(&bad[..])
        .read_to_end(&mut tar)
        .unwrap();
    tar[0] = b'b';
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&tar).unwrap();
    assert!(unpack_raw(&gz.finish().unwrap(), &limits).is_err());
    bad.truncate(bad.len() / 2);
    assert!(unpack_raw(&bad, &limits).is_err());
    // What is accepted: nested files and directories.
    let ok = unpack_raw(&raw(&[("d/", b'5', b""), ("d/f", b'0', b"hello")]), &limits).unwrap();
    assert_eq!(std::fs::read(ok.path().join("root/d/f")).unwrap(), b"hello");
}

#[test]
fn catalogue_is_valid_and_pinned() {
    let pinned = Catalogue::pinned();
    let pipe = pinned.examples.iter().find(|e| e.id == "pipe").unwrap();
    assert_eq!(pipe.file_name(), format!("pipe-{}.tar.gz", pipe.version));
    assert!(pipe.url.starts_with(RELEASE_URL));
    assert_eq!(Catalogue::parse(&pinned.to_json()).unwrap(), pinned);
    let mut bad = pinned.clone();
    bad.examples[0].sha256 = "ABC".into();
    assert!(Catalogue::parse(&bad.to_json()).is_err());
    let mut bad = pinned.clone();
    bad.examples[0].url = "http://example.com/pipe.tar.gz".into();
    assert!(Catalogue::parse(&bad.to_json()).is_err());
    let mut bad = pinned.clone();
    bad.examples.push(bad.examples[0].clone());
    assert!(Catalogue::parse(&bad.to_json()).is_err());
    assert!(Catalogue::parse(r#"{"format":1,"examples":[],"extra":1}"#).is_err());
}

#[test]
fn urls_dirs_and_labels() {
    let e = Catalogue::pinned().examples[0].clone();
    assert_eq!(
        e.download_url_with(Some("http://127.0.0.1:9/")),
        format!("http://127.0.0.1:9/{}", e.file_name())
    );
    assert_eq!(e.download_url_with(None), e.url);
    assert!(loopback_http("http://127.0.0.1:80/x") && loopback_http("http://localhost/x"));
    assert!(!loopback_http("http://127.0.0.1.evil/x") && !allowed_url("http://example.com/x"));
    assert_eq!(
        examples_dir_from(Some("/x".into()), Some("/h".into())),
        Some(PathBuf::from("/x/fluidcraft/examples"))
    );
    assert_eq!(
        examples_dir_from(Some("rel".into()), Some("/h".into())),
        Some(PathBuf::from("/h/.local/share/fluidcraft/examples"))
    );
    assert_eq!(size_label(16_299_088), "16.3 MB");
}

use super::test_server::{serve, Reply};

fn served(root: &Path) -> (Entry, Arc<Vec<u8>>) {
    let written = pack(root, &synthetic(root));
    let bytes = Arc::new(std::fs::read(&written.archive).unwrap());
    (written.entry, bytes)
}

fn reply(body: &Arc<Vec<u8>>) -> Reply {
    Reply {
        status: 200,
        body: body.clone(),
        pace: Default::default(),
        location: None,
        gate: None,
    }
}

fn leftovers(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|d| {
            d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn install_verifies_unpacks_and_removes() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let (entry, bytes) = served(dir.path());
    let base = serve(vec![(format!("/{}", entry.file_name()), reply(&bytes))]);
    let url = entry.download_url_with(Some(&base));
    let examples = dir.path().join("data/examples");
    assert_eq!(installed(&entry, &examples), None);
    let transfer = Transfer::default();
    let log = crate::run_log::Log::default();
    let root = crate::run_log::scope_sync(&log, || install(&entry, &examples, &url, &transfer));
    let root = root.unwrap();
    // The download is in the log: the address, the answer, the end (#251).
    log.read(|lines, _| {
        for text in [url.as_str(), "[curl] 200", "[curl] Ended: exit status 0"] {
            assert!(lines.iter().any(|l| l.contains(text)), "{text}: {lines:?}");
        }
    });
    assert_eq!(transfer.received.load(Ordering::Relaxed), entry.size);
    assert_eq!(installed(&entry, &examples), Some(root.clone()));
    assert_eq!(document(&entry, &examples), Some(root.join("tiny.flc")));
    assert_eq!(leftovers(&examples), [entry.dir_name()]);
    // Another version or checksum is not this example.
    let other = Entry {
        sha256: "0".repeat(64),
        ..entry.clone()
    };
    assert_eq!(installed(&other, &examples), None);
    remove(&entry, &examples).unwrap();
    assert_eq!(installed(&entry, &examples), None);
    assert!(leftovers(&examples).is_empty());
}

#[test]
fn mismatches_and_refusals_install_nothing() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let (entry, bytes) = served(dir.path());
    let mut flipped = (*bytes).clone();
    let last = flipped.len() - 1;
    flipped[last] ^= 1;
    let mut longer = (*bytes).clone();
    longer.push(0);
    let shorter = Arc::new(bytes[..bytes.len() - 1].to_vec());
    let base = serve(vec![
        ("/flipped/x".into(), reply(&Arc::new(flipped))),
        ("/longer/x".into(), reply(&Arc::new(longer))),
        ("/shorter/x".into(), reply(&shorter)),
        (
            "/forbidden/x".into(),
            Reply {
                status: 403,
                ..reply(&bytes)
            },
        ),
        (
            "/broken/x".into(),
            Reply {
                status: 500,
                ..reply(&bytes)
            },
        ),
    ]);
    let examples = dir.path().join("examples");
    let attempt = |path: &str| {
        install(
            &entry,
            &examples,
            &format!("{base}/{path}"),
            &Transfer::default(),
        )
        .unwrap_err()
    };
    assert!(matches!(
        attempt("flipped/x"),
        DownloadError::Checksum { .. }
    ));
    assert!(matches!(attempt("longer/x"), DownloadError::Size { .. }));
    assert!(matches!(attempt("shorter/x"), DownloadError::Size { .. }));
    let missing = attempt("missing/x").to_string();
    assert!(
        missing.contains("HTTP 404") && missing.contains("not published for this version"),
        "{missing}"
    );
    assert!(matches!(
        attempt("forbidden/x"),
        DownloadError::Unavailable(_)
    ));
    assert!(attempt("broken/x").to_string().contains("HTTP 500"));
    let refused = install(
        &entry,
        &examples,
        "http://example.com/x",
        &Transfer::default(),
    );
    assert!(matches!(refused, Err(DownloadError::Failed(_))));
    assert!(
        leftovers(&examples).is_empty(),
        "{:?}",
        leftovers(&examples)
    );
    assert_eq!(installed(&entry, &examples), None);
}

#[test]
fn cancel_stops_the_download_and_installs_nothing() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let (entry, bytes) = served(dir.path());
    // Big enough to observe progress: the pinned size is the served length.
    let body = Arc::new(vec![1u8; 400_000]);
    let slow = Entry {
        size: body.len() as u64,
        ..entry
    };
    let base = serve(vec![(
        "/slow".into(),
        Reply {
            status: 200,
            body,
            pace: std::time::Duration::from_millis(20),
            location: None,
            gate: None,
        },
    )]);
    drop(bytes);
    let examples = dir.path().join("examples");
    let transfer = Arc::new(Transfer::default());
    let worker = {
        let (transfer, examples, slow) = (transfer.clone(), examples.clone(), slow.clone());
        let url = format!("{base}/slow");
        std::thread::spawn(move || install(&slow, &examples, &url, &transfer))
    };
    let start = std::time::Instant::now();
    while transfer.received.load(Ordering::Relaxed) == 0 {
        assert!(start.elapsed().as_secs() < 20, "no progress reported");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    transfer.cancel.store(true, Ordering::Relaxed);
    assert!(matches!(
        worker.join().unwrap(),
        Err(DownloadError::Cancelled)
    ));
    assert!(leftovers(&examples).is_empty());
}

/// Opt-in: regenerates the pinned pipe pack from its built example
/// (`FLUIDCRAFT_PIPE_BUILT`, the `--out` of `example build examples/pipe`) and
/// checks its bytes against the catalogue's size and SHA-256.
#[test]
#[ignore = "needs the built pipe example; set FLUIDCRAFT_PIPE_BUILT"]
fn pinned_pipe_pack_regenerates() {
    let built = std::env::var_os("FLUIDCRAFT_PIPE_BUILT")
        .expect("set FLUIDCRAFT_PIPE_BUILT to the built pipe example");
    let pinned = Catalogue::pinned();
    let pipe = pinned.examples.iter().find(|e| e.id == "pipe").unwrap();
    let out = crate::test_dirs::tempdir().unwrap();
    let written = write_pack(Path::new(&built), out.path(), &pipe.version, RELEASE_URL).unwrap();
    assert_eq!(&written.entry, pipe);
    assert_eq!(
        digest_file(&written.archive).unwrap(),
        (pipe.size, pipe.sha256.clone())
    );
    let again = write_pack(
        Path::new(&built),
        &out.path().join("again"),
        &pipe.version,
        RELEASE_URL,
    )
    .unwrap();
    assert_eq!(
        std::fs::read(&written.archive).unwrap(),
        std::fs::read(&again.archive).unwrap()
    );
}

#[test]
fn loopback_http_rejects_userinfo_and_other_hosts() {
    for url in [
        "http://127.0.0.1/x",
        "http://127.0.0.1:8000/x",
        "http://localhost/x",
        "http://localhost:1",
        "http://[::1]:8080/x",
    ] {
        assert!(loopback_http(url), "{url}");
    }
    // User-information forms are assembled at runtime: the privacy check
    // flags credential-shaped URLs in sources.
    let at = |authority: &str, rest: &str| format!("http://{authority}@{rest}");
    let userinfo = [
        at("localhost:", "evil/"),
        at("127.0.0.1:x", "evil/"),
        at("127.0.0.1:80", "evil.example/x"),
        at("localhost", "evil/"),
        at("user", "127.0.0.1/x"),
    ];
    for url in userinfo.iter().map(String::as_str).chain([
        "http://127.0.0.1:/x",
        "http://127.0.0.1:8o/x",
        "http://127.0.0.1.evil/x",
        "http://localhost.evil/x",
        "http://[::1]evil/x",
        "http://127.0.0.2/x",
        "https://127.0.0.1/x",
    ]) {
        assert!(!loopback_http(url), "{url}");
        if url.starts_with("http:") {
            assert!(!allowed_url(url), "{url}");
        }
    }
}

#[test]
fn curl_ignores_curlrc_and_confines_protocols_and_redirects() {
    let args: Vec<String> = curl_args("https://example.org/p.tar.gz", 10, Path::new("out"))
        .into_iter()
        .map(|a| a.into_string().unwrap())
        .collect();
    assert_eq!(args[0], "-q", "-q must come first or ~/.curlrc is read");
    let pair = |flag: &str, value: &str| args.windows(2).any(|w| w[0] == flag && w[1] == value);
    assert!(
        pair("--proto", "=https") && pair("--proto-redir", "=https"),
        "{args:?}"
    );
    assert!(pair("--max-filesize", "10"), "{args:?}");
    assert_eq!(args.last().unwrap(), "https://example.org/p.tar.gz");
    let local: Vec<String> = curl_args("http://127.0.0.1:1/p", 10, Path::new("out"))
        .into_iter()
        .map(|a| a.into_string().unwrap())
        .collect();
    assert!(local
        .windows(2)
        .any(|w| w[0] == "--proto-redir" && w[1] == "=http"));
}

#[test]
fn redirects_to_other_protocols_are_refused_and_install_nothing() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let (entry, bytes) = served(dir.path());
    let redirect = |to: &str| Reply {
        status: 302,
        location: Some(to.into()),
        gate: None,
        ..Default::default()
    };
    let base = serve(vec![
        ("/to-file".into(), redirect("file:///etc/hostname")),
        ("/to-https".into(), redirect("https://127.0.0.1:1/x")),
        ("/to-ftp".into(), redirect("ftp://127.0.0.1:1/x")),
        ("/ok".into(), reply(&bytes)),
        ("/to-ok".into(), redirect("/ok")),
    ]);
    let examples = dir.path().join("examples");
    for path in ["to-file", "to-https", "to-ftp"] {
        let error = install(
            &entry,
            &examples,
            &format!("{base}/{path}"),
            &Transfer::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("redirected to a protocol that is not allowed"),
            "{path}: {error}"
        );
        assert!(leftovers(&examples).is_empty(), "{path}");
    }
    // A same-protocol redirect is followed.
    install(
        &entry,
        &examples,
        &format!("{base}/to-ok"),
        &Transfer::default(),
    )
    .unwrap();
}

#[test]
fn cancel_while_unpacking_installs_nothing() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let (entry, bytes) = served(dir.path());
    let base = serve(vec![(format!("/{}", entry.file_name()), reply(&bytes))]);
    let examples = dir.path().join("examples");
    let transfer = Transfer::default();
    let hooks = Hooks {
        unpacked: Some(&|| transfer.cancel.store(true, Ordering::Relaxed)),
        ..Hooks::default()
    };
    let result = install_with(
        &entry,
        &examples,
        &entry.download_url_with(Some(&base)),
        &transfer,
        &hooks,
    );
    assert!(
        matches!(result, Err(DownloadError::Cancelled)),
        "{result:?}"
    );
    assert!(
        leftovers(&examples).is_empty(),
        "{:?}",
        leftovers(&examples)
    );
}

#[test]
fn the_verified_bytes_are_the_unpacked_bytes() {
    // Swapping the downloaded file after it was hashed must not change what is
    // unpacked: hashing and unpacking read one open file.
    let dir = crate::test_dirs::tempdir().unwrap();
    let (entry, bytes) = served(dir.path());
    let base = serve(vec![(format!("/{}", entry.file_name()), reply(&bytes))]);
    let examples = dir.path().join("examples");
    let evil = raw(&[("example.json", b'0', b"{}"), ("tiny.flc", b'0', b"evil")]);
    let swap = |archive: &Path| {
        let other = archive.with_extension("swap");
        std::fs::write(&other, &evil).unwrap();
        std::fs::rename(&other, archive).unwrap();
    };
    let hooks = Hooks {
        verified: Some(&swap),
        ..Hooks::default()
    };
    let root = install_with(
        &entry,
        &examples,
        &entry.download_url_with(Some(&base)),
        &Transfer::default(),
        &hooks,
    )
    .unwrap();
    assert_eq!(
        std::fs::read(root.join("tiny.flc")).unwrap(),
        vec![7u8; 1500]
    );
    assert_eq!(leftovers(&examples), [entry.dir_name()]);
}

#[test]
fn a_failed_replacement_keeps_the_old_install() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let root = dir.path().join("tiny-0.1.0");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("old"), "old").unwrap();
    // The new copy is missing, so the final rename fails.
    let missing = dir.path().join(".tiny-0.1.0.partial.1-1");
    assert!(replace_install(&missing, &root, dir.path()).is_err());
    assert_eq!(std::fs::read_to_string(root.join("old")).unwrap(), "old");
    assert_eq!(leftovers(dir.path()), ["tiny-0.1.0"]);
    // A successful replacement discards the old copy.
    let partial = dir.path().join(".tiny-0.1.0.partial.1-2");
    std::fs::create_dir(&partial).unwrap();
    std::fs::write(partial.join("new"), "new").unwrap();
    replace_install(&partial, &root, dir.path()).unwrap();
    assert!(root.join("new").is_file() && !root.join("old").exists());
    assert_eq!(leftovers(dir.path()), ["tiny-0.1.0"]);
}

#[test]
fn sweep_removes_stale_work_of_dead_processes_only() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let dead = 999_999_999u32; // above any pid_max
    let me = std::process::id();
    for name in [
        format!(".pipe-0.1.0.download.{dead}-1"),
        format!(".pipe-0.1.0.stale.{dead}-2"),
    ] {
        std::fs::write(dir.path().join(name), "x").unwrap();
    }
    for name in [
        format!(".pipe-0.1.0.partial.{dead}-3"),
        format!(".pipe-0.1.0.removing.{dead}-4"),
        format!(".pipe-0.1.0.partial.{me}-5"),
        "pipe-0.1.0".into(),
        ".other".into(),
    ] {
        std::fs::create_dir_all(dir.path().join(name).join("sub")).unwrap();
    }
    sweep(dir.path());
    let mut left = leftovers(dir.path());
    left.sort();
    assert_eq!(
        left,
        [
            ".other".to_owned(),
            format!(".pipe-0.1.0.partial.{me}-5"),
            "pipe-0.1.0".into()
        ]
    );
    sweep(&dir.path().join("missing"));
}

#[test]
fn write_pack_applies_the_unpack_rules_and_leaves_no_partial() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let built = synthetic(dir.path());
    let deep = built.join("a/b/c/d/e/f/g/h");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::write(deep.join("i"), "x").unwrap();
    let out = dir.path().join("out");
    let error = format!(
        "{:#}",
        write_pack(&built, &out, "0.1.0", RELEASE_URL).unwrap_err()
    );
    assert!(error.contains("too deep"), "{error}");
    std::fs::remove_dir_all(built.join("a")).unwrap();
    std::fs::write(built.join("c:x"), "x").unwrap();
    let error = format!(
        "{:#}",
        write_pack(&built, &out, "0.1.0", RELEASE_URL).unwrap_err()
    );
    assert!(error.contains("unsafe path"), "{error}");
    std::fs::remove_file(built.join("c:x")).unwrap();
    std::fs::write(built.join("n".repeat(101)), "x").unwrap();
    assert!(write_pack(&built, &out, "0.1.0", RELEASE_URL).is_err());
    assert!(leftovers(&out).is_empty(), "{:?}", leftovers(&out));
}

#[test]
fn the_unpublished_notice_is_named() {
    let message = unavailable("https://github.com/x", 404);
    assert!(message.contains(UNPUBLISHED_NOTICE) && message.contains("HTTP 404"));
}
