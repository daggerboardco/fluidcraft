use super::*;
use std::collections::BTreeSet;

/// GnuPG with a fresh keyring holding one new signing key (no passphrase).
/// Stops the keyring's agent when dropped. Without GnuPG the test fails,
/// so CI can't pass by skipping the signing tests; only
/// `FLUIDCRAFT_SKIP_GPG_TESTS=1` set on purpose skips them (`None`).
struct Keyring {
    gpg: Gpg,
    home: tempfile::TempDir,
    fingerprint: String,
}

impl Keyring {
    fn new(name: &str) -> Option<Self> {
        let Some(gpg) = Gpg::find() else {
            assert!(
                std::env::var_os("FLUIDCRAFT_SKIP_GPG_TESTS").is_some(),
                "GnuPG is needed for the signing tests: install it, or set FLUIDCRAFT_SKIP_GPG_TESTS=1 to skip them on purpose"
            );
            return None;
        };
        let home = crate::test_dirs::tempdir().unwrap();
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
    let case = crate::test_dirs::tempdir().unwrap();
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
    let CaseSignature::Trusted { fingerprint, stamp } = a.gpg.verify_case(case.path(), &trusted)
    else {
        panic!("not trusted");
    };
    assert_eq!(fingerprint, a.fingerprint);
    assert!(
        stamp.signed > 1_700_000_000 && stamp.case.len() == 32,
        "{stamp:?}"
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
    assert!(
        matches!(
            a.gpg.verify_case(case.path(), &[]),
            CaseSignature::Untrusted { fingerprint, .. } if fingerprint == a.fingerprint
        ),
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
    // Every file counts, whether a run reads it or not: OpenFOAM can be
    // told to read any of them.
    for (name, text) in [
        ("Allrun", "#!/bin/sh\n"),
        ("constant/polyMesh/points", "4\n"),
        ("dynamicCode/x/libx.so", "\u{7f}ELF"),
        ("log.foamRun", "x\n"),
        ("7/U", "x;\n"),
        (".hidden", "x\n"),
    ] {
        a.gpg.sign_case(case.path(), &a.fingerprint).unwrap();
        let path = case.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        assert_eq!(
            a.gpg.verify_case(case.path(), &trusted),
            CaseSignature::Changed,
            "{name}"
        );
    }
    // So does a new empty folder (a new time, for one).
    a.gpg.sign_case(case.path(), &a.fingerprint).unwrap();
    std::fs::create_dir(case.path().join("9")).unwrap();
    assert_eq!(
        a.gpg.verify_case(case.path(), &trusted),
        CaseSignature::Changed
    );
    a.gpg.sign_case(case.path(), &a.fingerprint).unwrap();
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
    let forged = crate::test_dirs::tempdir().unwrap();
    for name in ["system/controlDict", "0/U", "constant/polyMesh/points"] {
        let to = forged.path().join(name);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(case.path().join(name), to).unwrap();
    }
    b.gpg.sign_case(forged.path(), &b.fingerprint).unwrap();
    for name in [MANIFEST, SIGNATURE, PUBLIC_KEY] {
        std::fs::copy(forged.path().join(name), case.path().join(name)).unwrap();
    }
    assert!(matches!(
        a.gpg.verify_case(case.path(), &trusted),
        CaseSignature::Untrusted { fingerprint, .. } if fingerprint == b.fingerprint
    ));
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
    let elsewhere = crate::test_dirs::tempdir().unwrap();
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
fn the_manifest_lists_every_entry_with_its_stamp() {
    let case = case();
    std::fs::create_dir_all(case.path().join("dynamicCode/ramp")).unwrap();
    std::fs::write(case.path().join("dynamicCode/ramp/libramp.so"), "x").unwrap();
    std::fs::write(case.path().join("log.foamRun"), "x").unwrap();
    std::fs::write(case.path().join(MANIFEST), "old").unwrap();
    let stamp = Stamp {
        case: "abc".into(),
        signed: 1_796_169_600,
    };
    assert_eq!(stamp.date(), "2026-12-02");
    let text = String::from_utf8(manifest(case.path(), &stamp).unwrap()).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[..3],
        [
            "fluidcraft case manifest 2",
            "case abc",
            "signed 1796169600"
        ]
    );
    let names: Vec<&str> = lines[3..]
        .iter()
        .map(|l| l.rsplit(' ').next().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "0",
            "0/U",
            "constant",
            "constant/polyMesh",
            "constant/polyMesh/points",
            "dynamicCode",
            "dynamicCode/ramp",
            "dynamicCode/ramp/libramp.so",
            "log.foamRun",
            "system",
            "system/controlDict",
        ],
        "every entry but the signature's own files: {text}"
    );
    let (back, rest) = parse_manifest(text.as_bytes()).unwrap();
    assert_eq!(back, stamp);
    assert_eq!(rest, entries(case.path()).unwrap().as_slice());
    // The same files give the same entries.
    assert_eq!(entries(case.path()).unwrap(), entries(case.path()).unwrap());
}

#[cfg(unix)]
#[test]
fn link_lines_read_back_one_way_only() {
    // With "link <name> -> <target>", a link named "a -> b" to "c" and a
    // link named "a" to "b -> c" gave the same line.
    let one = crate::test_dirs::tempdir().unwrap();
    std::os::unix::fs::symlink("c", one.path().join("a -> b")).unwrap();
    let two = crate::test_dirs::tempdir().unwrap();
    std::os::unix::fs::symlink("b -> c", two.path().join("a")).unwrap();
    let (one, two) = (entries(one.path()).unwrap(), entries(two.path()).unwrap());
    assert_ne!(one, two);
    assert_eq!(String::from_utf8(one).unwrap(), "link a%20-%3E%20b c\n");
    assert_eq!(encode(b"x\ny%z"), "x%0Ay%25z");
    // A name that isn't UTF-8 keeps its bytes.
    use std::os::unix::ffi::OsStrExt;
    let three = crate::test_dirs::tempdir().unwrap();
    std::fs::write(three.path().join(std::ffi::OsStr::from_bytes(b"\xff")), "").unwrap();
    assert!(String::from_utf8(entries(three.path()).unwrap())
        .unwrap()
        .ends_with(" %FF\n"));
}

#[test]
fn signing_again_keeps_the_identity_and_takes_the_new_time() {
    let Some(a) = Keyring::new("again") else {
        return;
    };
    let case = case();
    a.gpg.sign_case(case.path(), &a.fingerprint).unwrap();
    let first = parse_manifest(&std::fs::read(case.path().join(MANIFEST)).unwrap())
        .unwrap()
        .0;
    std::fs::write(case.path().join("system/fvModels"), "x;\n").unwrap();
    a.gpg.sign_case(case.path(), &a.fingerprint).unwrap();
    let second = parse_manifest(&std::fs::read(case.path().join(MANIFEST)).unwrap())
        .unwrap()
        .0;
    assert_eq!(first.case, second.case);
    assert!(second.signed >= first.signed);
    let other = self::case();
    a.gpg.sign_case(other.path(), &a.fingerprint).unwrap();
    let third = parse_manifest(&std::fs::read(other.path().join(MANIFEST)).unwrap())
        .unwrap()
        .0;
    assert_ne!(first.case, third.case, "each case its own identity");
}

#[test]
fn a_key_revoked_in_the_user_s_keyring_is_not_trusted() {
    let Some(a) = Keyring::new("revoked") else {
        return;
    };
    let case = case();
    a.gpg.sign_case(case.path(), &a.fingerprint).unwrap();
    let trusted = [a.fingerprint.clone()];
    assert!(matches!(
        a.gpg.verify_case(case.path(), &trusted),
        CaseSignature::Trusted { .. }
    ));
    // GnuPG keeps a revocation certificate for each new key; importing it
    // revokes the key in this keyring (the case still holds the key as it
    // was before).
    let certificate = a
        .home
        .path()
        .join("openpgp-revocs.d")
        .join(format!("{}.rev", a.fingerprint));
    let text = std::fs::read_to_string(&certificate).unwrap().replace(
        ":-----BEGIN PGP PUBLIC KEY BLOCK-----",
        "-----BEGIN PGP PUBLIC KEY BLOCK-----",
    );
    let armored = a.home.path().join("revoke.asc");
    std::fs::write(&armored, text).unwrap();
    let imported = Command::new(&a.gpg.program)
        .arg("--homedir")
        .arg(a.home.path())
        .args(["--batch", "--import"])
        .arg(&armored)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(imported.success());
    assert_eq!(
        a.gpg.verify_case(case.path(), &trusted),
        CaseSignature::Invalid("the signing key is revoked in your GnuPG keyring".into())
    );
    let listing = "pub:r:255:22:X:1:::-:::sc::::::23::0:\nfpr:::::::::AAAA:\nsub:u:255:18:Y:1::::::e::::::23:\nfpr:::::::::BBBB:\n";
    assert!(revoked_in_listing(listing, "aaaa"));
    assert!(!revoked_in_listing(listing, "BBBB"));
}

#[test]
fn only_reviewed_code_is_signed() {
    let none = BTreeSet::new();
    let clean = crate::test_dirs::tempdir().unwrap();
    std::fs::create_dir(clean.path().join("system")).unwrap();
    std::fs::write(
        clean.path().join("system/controlDict"),
        "application foamRun;\n",
    )
    .unwrap();
    assert_eq!(signable(clean.path(), &none, &none), Ok(()));
    // Code nobody allowed: refused, naming where it is.
    let case = case();
    let error = signable(case.path(), &none, &none).unwrap_err();
    assert!(error.contains("0/U, line 1"), "{error}");
    // Allowed in the case question: what was allowed is what is signed.
    use crate::case_scan::{self, CodePolicy, Origin, OutsidePolicy};
    let decision = |path: &Path| {
        case_scan::decide(
            &case_scan::scan(path).unwrap(),
            CodePolicy::Ask,
            OutsidePolicy::Ask,
            &[],
            Origin::default(),
            &none,
        )
    };
    let approved = review_keys(case.path(), &decision(case.path()));
    assert_eq!(signable(case.path(), &none, &approved), Ok(()));
    // Changed since: asked again.
    std::fs::write(case.path().join("0/U"), "inlet { type codedMixed; }\n").unwrap();
    assert!(signable(case.path(), &none, &approved).is_err());
    // Compiled code is never signed.
    std::fs::write(case.path().join("0/U"), "inlet { type codedFixedValue; }\n").unwrap();
    std::fs::create_dir_all(case.path().join("dynamicCode/x")).unwrap();
    std::fs::write(case.path().join("dynamicCode/x/libx.so"), "x").unwrap();
    let all = review_keys(case.path(), &decision(case.path()));
    let error = signable(case.path(), &none, &all).unwrap_err();
    assert!(
        error.starts_with("dynamicCode holds compiled code"),
        "{error}"
    );
}
