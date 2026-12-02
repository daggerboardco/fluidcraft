use super::*;

/// GnuPG with a fresh keyring holding one new signing key (no passphrase),
/// or `None` where GnuPG is not installed. Stops the keyring's agent when
/// dropped.
struct Keyring {
    gpg: Gpg,
    home: tempfile::TempDir,
    fingerprint: String,
}

impl Keyring {
    fn new(name: &str) -> Option<Self> {
        let Some(gpg) = Gpg::find() else {
            eprintln!("GnuPG not installed: signing test skipped");
            return None;
        };
        let home = tempfile::tempdir().unwrap();
        set_private(home.path()).unwrap();
        let program = gpg.program.clone();
        let status = Command::new(&program)
            .arg("--homedir")
            .arg(home.path())
            .args(["--batch", "--passphrase", "", "--quick-gen-key"])
            .arg(format!("{name} <{name}@example.invalid>"))
            .args(["ed25519", "sign", "never"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        let gpg = gpg.with_home(home.path());
        let keys = gpg.secret_keys().unwrap();
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].user_id, format!("{name} <{name}@example.invalid>"));
        let fingerprint = keys[0].fingerprint.clone();
        Some(Self {
            gpg,
            home,
            fingerprint,
        })
    }
}

impl Drop for Keyring {
    fn drop(&mut self) {
        let _ = Command::new(self.gpg.program.with_file_name("gpgconf"))
            .arg("--homedir")
            .arg(self.home.path())
            .args(["--kill", "all"])
            .status();
    }
}

fn case() -> tempfile::TempDir {
    let case = tempfile::tempdir().unwrap();
    for (name, text) in [
        ("system/controlDict", "application foamRun;\n"),
        ("0/U", "inlet { type codedFixedValue; }\n"),
        ("constant/polyMesh/points", "3\n((0 0 0))\n"),
    ] {
        let path = case.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    case
}

#[test]
fn a_signed_case_verifies_only_for_a_trusted_key_and_only_as_signed() {
    let Some(a) = Keyring::new("signer-a") else {
        return;
    };
    let case = case();
    assert_eq!(a.gpg.verify_case(case.path(), &[]), CaseSignature::Unsigned);
    assert_eq!(
        a.gpg.sign_case(case.path(), &a.fingerprint).unwrap(),
        a.fingerprint
    );
    for name in [MANIFEST, SIGNATURE, PUBLIC_KEY] {
        assert!(case.path().join(name).is_file(), "{name}");
    }
    let trusted = [a.fingerprint.clone()];
    assert_eq!(
        a.gpg.verify_case(case.path(), &trusted),
        CaseSignature::Trusted {
            fingerprint: a.fingerprint.clone()
        }
    );
    // Lower case with spaces is the same fingerprint.
    let spaced: String = a
        .fingerprint
        .to_lowercase()
        .chars()
        .collect::<Vec<_>>()
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(matches!(
        a.gpg.verify_case(case.path(), &[spaced]),
        CaseSignature::Trusted { .. }
    ));
    assert_eq!(
        a.gpg.verify_case(case.path(), &[]),
        CaseSignature::Untrusted {
            fingerprint: a.fingerprint.clone()
        },
        "a good signature is not enough"
    );
    // The user's own keyring is not needed to verify: another one can.
    let Some(b) = Keyring::new("signer-b") else {
        return;
    };
    assert!(matches!(
        b.gpg.verify_case(case.path(), &trusted),
        CaseSignature::Trusted { .. }
    ));
    // Any change to a file a run reads.
    std::fs::write(case.path().join("0/U"), "inlet { type codedMixed; }\n").unwrap();
    assert_eq!(
        a.gpg.verify_case(case.path(), &trusted),
        CaseSignature::Changed
    );
    a.gpg.sign_case(case.path(), &a.fingerprint).unwrap();
    std::fs::write(case.path().join("system/fvModels"), "x;\n").unwrap();
    assert_eq!(
        a.gpg.verify_case(case.path(), &trusted),
        CaseSignature::Changed,
        "a new file"
    );
    std::fs::remove_file(case.path().join("system/fvModels")).unwrap();
    // A file a run doesn't read is not part of it.
    std::fs::write(case.path().join("Allrun"), "#!/bin/sh\n").unwrap();
    std::fs::write(case.path().join("constant/polyMesh/points"), "4\n").unwrap();
    assert!(matches!(
        a.gpg.verify_case(case.path(), &trusted),
        CaseSignature::Trusted { .. }
    ));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/etc", case.path().join("system/elsewhere")).unwrap();
        assert_eq!(
            a.gpg.verify_case(case.path(), &trusted),
            CaseSignature::Changed,
            "a new link"
        );
        std::fs::remove_file(case.path().join("system/elsewhere")).unwrap();
    }
}

#[test]
fn a_swapped_key_or_a_damaged_signature_is_not_trusted() {
    let (Some(a), Some(b)) = (Keyring::new("owner"), Keyring::new("forger")) else {
        return;
    };
    let case = case();
    a.gpg.sign_case(case.path(), &a.fingerprint).unwrap();
    let trusted = [a.fingerprint.clone()];
    // The forger signs the same files and puts their own key in the case:
    // a good signature, but not by a trusted key.
    let forged = tempfile::tempdir().unwrap();
    for name in ["system/controlDict", "0/U", "constant/polyMesh/points"] {
        let to = forged.path().join(name);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(case.path().join(name), to).unwrap();
    }
    b.gpg.sign_case(forged.path(), &b.fingerprint).unwrap();
    for name in [SIGNATURE, PUBLIC_KEY] {
        std::fs::copy(forged.path().join(name), case.path().join(name)).unwrap();
    }
    assert_eq!(
        a.gpg.verify_case(case.path(), &trusted),
        CaseSignature::Untrusted {
            fingerprint: b.fingerprint.clone()
        }
    );
    // The forger's signature with the owner's key in the case: bad.
    a.gpg.sign_case(case.path(), &a.fingerprint).unwrap();
    std::fs::copy(forged.path().join(SIGNATURE), case.path().join(SIGNATURE)).unwrap();
    assert!(matches!(
        a.gpg.verify_case(case.path(), &trusted),
        CaseSignature::Invalid(_)
    ));
    // A damaged signature.
    a.gpg.sign_case(case.path(), &a.fingerprint).unwrap();
    let mut signature = std::fs::read(case.path().join(SIGNATURE)).unwrap();
    let last = signature.len() - 1;
    signature[last] ^= 0xff;
    std::fs::write(case.path().join(SIGNATURE), signature).unwrap();
    assert!(matches!(
        a.gpg.verify_case(case.path(), &trusted),
        CaseSignature::Invalid(_)
    ));
    // Missing parts.
    std::fs::remove_file(case.path().join(SIGNATURE)).unwrap();
    assert_eq!(
        a.gpg.verify_case(case.path(), &trusted),
        CaseSignature::Invalid("its signature files are incomplete".into())
    );
}

#[cfg(unix)]
#[test]
fn signature_files_that_are_links_are_refused() {
    let Some(a) = Keyring::new("links") else {
        return;
    };
    let case = case();
    let elsewhere = tempfile::tempdir().unwrap();
    let target = elsewhere.path().join("victim");
    std::fs::write(&target, "keep me").unwrap();
    std::os::unix::fs::symlink(&target, case.path().join(MANIFEST)).unwrap();
    let error = a.gpg.sign_case(case.path(), &a.fingerprint).unwrap_err();
    assert!(error.contains("not a regular file"), "{error}");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep me");
    assert!(matches!(
        a.gpg
            .verify_case(case.path(), std::slice::from_ref(&a.fingerprint)),
        CaseSignature::Invalid(_)
    ));
}

#[test]
fn an_unknown_signing_key_says_so() {
    let Some(a) = Keyring::new("nokey") else {
        return;
    };
    let case = case();
    let error = a
        .gpg
        .sign_case(case.path(), "0000000000000000000000000000000000000000")
        .unwrap_err();
    assert!(error.contains("no secret key"), "{error}");
    assert!(!case.path().join(MANIFEST).exists());
}

#[test]
fn fingerprints_and_secret_key_lists_are_read() {
    assert_eq!(
        fingerprint("45b8 5402 dc2e d2fe 6589 4aa6 a959 1f8a 065c 19a8").as_deref(),
        Some("45B85402DC2ED2FE65894AA6A9591F8A065C19A8")
    );
    assert_eq!(
        fingerprint("A9591F8A065C19A8"),
        None,
        "a key id is not a fingerprint"
    );
    assert_eq!(fingerprint("Z".repeat(40).as_str()), None);
    let listing = "sec:u:255:22:00187B908ED1DAB4:1794449107:::u:::scSC:::+::ed25519:::0:\nfpr:::::::::900D0FC44F3044C168362CB200187B908ED1DAB4:\nuid:u::::1794449107::19106547::Ada \\x3a Lovelace <ada@example.com>::::::::::0:\nsec:e:2048:1:AAAA:1:0::::e:::eE::::::23:::::\nfpr:::::::::AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA:\n";
    let keys = parse_secret_keys(listing);
    assert_eq!(
        keys,
        [SecretKey {
            fingerprint: "900D0FC44F3044C168362CB200187B908ED1DAB4".into(),
            user_id: "Ada : Lovelace <ada@example.com>".into(),
        }],
        "an encryption-only key can't sign"
    );
    let status = b"[GNUPG:] VALIDSIG 1111111111111111111111111111111111111111 2026-12-02 1 0 4 0 22 10 00 2222222222222222222222222222222222222222\n";
    assert_eq!(
        status_field(status, "VALIDSIG", 9).as_deref(),
        Some("2222222222222222222222222222222222222222")
    );
}

#[test]
fn the_manifest_lists_what_a_run_reads() {
    let case = case();
    let text = String::from_utf8(manifest(case.path()).unwrap()).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "fluidcraft case manifest 1");
    assert_eq!(lines.len(), 3, "{text}");
    assert!(lines[1].starts_with("file ") && lines[1].ends_with(" 0/U"));
    assert!(lines[2].ends_with(" system/controlDict"));
    // The same files give the same manifest.
    assert_eq!(manifest(case.path()).unwrap(), text.into_bytes());
}
