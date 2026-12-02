//! Signed cases (#120): GnuPG signs a manifest of the files a run reads, and
//! a case opened later is checked against it.
//!
//! Fluidcraft never touches secret keys. It asks GnuPG for a detached
//! signature over the manifest and for the signer's public key, and keeps
//! both in the case folder. To verify, it imports that public key into a
//! throwaway keyring and lets GnuPG check the signature there; the result
//! counts only when the signing key's fingerprint is one the user trusts
//! (the user id is not proof).
//!
//! The GnuPG calls (finding the program, the secret-key list and its colon
//! format, signing with `--status-fd`) follow SolidCraft's
//! `crates/engine/src/gpg.rs` (revision a7468ec, MIT OR Apache-2.0, The
//! SolidCraft Authors), adapted to case folders.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The manifest, the detached signature and the signer's public key, in
/// the case folder (top-level files: a run never reads them).
pub const MANIFEST: &str = "fluidcraft-signature.manifest";
pub const SIGNATURE: &str = "fluidcraft-signature.sig";
pub const PUBLIC_KEY: &str = "fluidcraft-signature.key";

/// Largest signature or public key read back.
const MAX_SIGNATURE_BYTES: u64 = 1024 * 1024;
/// Largest manifest read back.
const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;

/// A GnuPG installation Fluidcraft can run.
pub struct Gpg {
    program: PathBuf,
    /// The keyring to sign with; `None`: GnuPG's own (the user's).
    home: Option<PathBuf>,
}

/// A secret key GnuPG can sign with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretKey {
    /// The primary key's fingerprint (uppercase hex).
    pub fingerprint: String,
    /// The primary user id, for display only.
    pub user_id: String,
}

/// What a case's signature says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaseSignature {
    /// No signature in the case.
    Unsigned,
    /// Signed by a key the user trusts, and the files are as signed.
    Trusted { fingerprint: String },
    /// A good signature by a key the user has not said to trust.
    Untrusted { fingerprint: String },
    /// The files changed since the case was signed.
    Changed,
    /// The signature is damaged, made by another key, or can't be checked.
    Invalid(String),
}

impl CaseSignature {
    /// One sentence for the user.
    pub fn describe(&self) -> String {
        match self {
            Self::Unsigned => "This case is not signed.".into(),
            Self::Trusted { fingerprint } => {
                format!("This case is signed by a key you trust ({fingerprint}).")
            }
            Self::Untrusted { fingerprint } => format!(
                "This case is signed by a key you have not said to trust ({fingerprint}). Add it in Preferences → Security only if you know whose it is."
            ),
            Self::Changed => "This case's files changed since it was signed.".into(),
            Self::Invalid(why) => format!("This case's signature can't be used: {why}."),
        }
    }
}

/// A fingerprint as Fluidcraft keeps it: 40 (v4) or 64 (v5) hex digits,
/// uppercase, spaces removed. `None` for anything else.
pub fn fingerprint(text: &str) -> Option<String> {
    let hex: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    ((hex.len() == 40 || hex.len() == 64) && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_uppercase())
}

/// The manifest of `case`: the SHA-256 of every file a run reads and every
/// link there, sorted, one per line. Two cases with the same files have the
/// same manifest.
pub fn manifest(case: &Path) -> Result<Vec<u8>, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let (files, walked) = crate::case_scan::run_files(case).map_err(|e| e.to_string())?;
    if let Some((folder, why)) = walked.unchecked.first() {
        return Err(format!("{} could not be read ({why})", folder.display()));
    }
    let mut out = String::from("fluidcraft case manifest 1\n");
    for file in files {
        let relative = file.strip_prefix(case).unwrap_or(&file);
        let mut hasher = Sha256::new();
        let mut reader = std::fs::File::open(&file)
            .map_err(|e| format!("{} could not be read: {e}", relative.display()))?;
        let mut buffer = vec![0u8; 1 << 16];
        loop {
            let n = reader
                .read(&mut buffer)
                .map_err(|e| format!("{} could not be read: {e}", relative.display()))?;
            if n == 0 {
                break;
            }
            hasher.update(&buffer[..n]);
        }
        let hash: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        out.push_str(&format!("file {hash} {}\n", escape(relative)));
    }
    for (link, target) in walked.links {
        out.push_str(&format!(
            "link {} -> {}\n",
            escape(&link),
            escape(Path::new(&target))
        ));
    }
    Ok(out.into_bytes())
}

/// A path on one manifest line: newlines and backslashes escaped.
fn escape(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
}

impl Gpg {
    /// GnuPG on this computer, if one can be run. The usual install folders
    /// are tried before `PATH` (a window started from the desktop may not
    /// have the shell's `PATH`); only absolute `PATH` entries are used.
    pub fn find() -> Option<Self> {
        candidates().into_iter().find_map(|program| {
            Command::new(&program)
                .arg("--version")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .ok()?
                .success()
                .then_some(Self {
                    program,
                    home: None,
                })
        })
    }

    /// Sign with the keyring in `home` instead of the user's (tests).
    pub fn with_home(self, home: &Path) -> Self {
        Self {
            home: Some(home.to_path_buf()),
            ..self
        }
    }

    /// The secret keys GnuPG can sign with.
    pub fn secret_keys(&self) -> Result<Vec<SecretKey>, String> {
        let output = self.ok(self.run(
            None,
            &["--with-colons", "--with-secret", "--list-secret-keys"],
        )?)?;
        Ok(parse_secret_keys(&String::from_utf8_lossy(&output.stdout)))
    }

    /// Sign `case` with `key` (a fingerprint): write its manifest, the
    /// detached signature and the public key into the case folder. GnuPG may
    /// ask for a passphrase or PIN through its pinentry, so this blocks; call
    /// it off the window thread. Returns the signing key's fingerprint.
    pub fn sign_case(&self, case: &Path, key: &str) -> Result<String, String> {
        let manifest = manifest(case)?;
        let dir = PrivateDir::new()?;
        let manifest_path = dir.0.join("manifest");
        let signature_path = dir.0.join("manifest.sig");
        write_private(&manifest_path, &manifest)?;
        let output = self.run(
            None,
            &[
                "--batch",
                "--no-tty",
                "--yes",
                "--status-fd",
                "1",
                "--digest-algo",
                "SHA256",
                "--local-user",
                key,
                "--detach-sign",
                "--output",
                &signature_path.to_string_lossy(),
                &manifest_path.to_string_lossy(),
            ],
        )?;
        let output = self.ok(output)?;
        let signed = status_field(&output.stdout, "SIG_CREATED", usize::MAX)
            .ok_or_else(|| "GnuPG reported no signature".to_owned())?;
        let signature = std::fs::read(&signature_path)
            .map_err(|e| format!("the signature could not be read: {e}"))?;
        let public = self.ok(self.run(None, &["--export", key])?)?.stdout;
        if signature.is_empty() || public.is_empty() {
            return Err("GnuPG wrote no signature or no public key".into());
        }
        // The manifest last: a case with a manifest but no matching
        // signature reads as changed, never as signed.
        for (name, bytes) in [
            (SIGNATURE, &signature),
            (PUBLIC_KEY, &public),
            (MANIFEST, &manifest),
        ] {
            replace(case, name, bytes)?;
        }
        Ok(signed)
    }

    /// What `case`'s signature says, given the fingerprints the user trusts.
    pub fn verify_case(&self, case: &Path, trusted: &[String]) -> CaseSignature {
        let read = |name| read_limited(&case.join(name), MAX_MANIFEST_BYTES);
        let (manifest_file, signature, public) = match (
            read(MANIFEST),
            read_limited(&case.join(SIGNATURE), MAX_SIGNATURE_BYTES),
            read_limited(&case.join(PUBLIC_KEY), MAX_SIGNATURE_BYTES),
        ) {
            (Ok(None), Ok(None), Ok(None)) => return CaseSignature::Unsigned,
            (Ok(Some(m)), Ok(Some(s)), Ok(Some(k))) => (m, s, k),
            (Err(why), _, _) | (_, Err(why), _) | (_, _, Err(why)) => {
                return CaseSignature::Invalid(why)
            }
            _ => return CaseSignature::Invalid("its signature files are incomplete".into()),
        };
        match manifest(case) {
            Ok(now) if now == manifest_file => {}
            Ok(_) => return CaseSignature::Changed,
            Err(why) => return CaseSignature::Invalid(why),
        }
        match self.check_signature(&manifest_file, &signature, &public) {
            Err(why) => CaseSignature::Invalid(why),
            Ok((signing, primary)) => {
                let trusted_key = trusted
                    .iter()
                    .filter_map(|t| fingerprint(t))
                    .any(|t| t == signing || t == primary);
                if trusted_key {
                    CaseSignature::Trusted {
                        fingerprint: primary,
                    }
                } else {
                    CaseSignature::Untrusted {
                        fingerprint: primary,
                    }
                }
            }
        }
    }

    /// Check `signature` over `manifest` with only `public` in a throwaway
    /// keyring. Returns the signing (sub)key's and the primary key's
    /// fingerprints.
    fn check_signature(
        &self,
        manifest: &[u8],
        signature: &[u8],
        public: &[u8],
    ) -> Result<(String, String), String> {
        let dir = PrivateDir::new()?;
        let home = dir.0.join("gnupg");
        std::fs::create_dir(&home).map_err(|e| e.to_string())?;
        set_private(&home)?;
        let (manifest_path, signature_path, key_path) = (
            dir.0.join("manifest"),
            dir.0.join("manifest.sig"),
            dir.0.join("key"),
        );
        write_private(&manifest_path, manifest)?;
        write_private(&signature_path, signature)?;
        write_private(&key_path, public)?;
        let import = self.run(
            Some(&home),
            &[
                "--batch",
                "--no-autostart",
                "--import",
                &key_path.to_string_lossy(),
            ],
        )?;
        if !import.status.success() {
            return Err("the public key in the case could not be read".into());
        }
        let output = self.run(
            Some(&home),
            &[
                "--batch",
                "--no-autostart",
                "--status-fd",
                "1",
                "--verify",
                &signature_path.to_string_lossy(),
                &manifest_path.to_string_lossy(),
            ],
        )?;
        let status = String::from_utf8_lossy(&output.stdout);
        let refused = ["BADSIG", "ERRSIG", "EXPKEYSIG", "REVKEYSIG", "EXPSIG"]
            .iter()
            .find(|word| status.contains(&format!("[GNUPG:] {word} ")));
        if let Some(word) = refused {
            return Err(match *word {
                "BADSIG" => "the signature does not match its manifest".into(),
                "EXPKEYSIG" | "EXPSIG" => "the signing key or signature has expired".into(),
                "REVKEYSIG" => "the signing key was revoked".into(),
                _ => "the signature could not be checked with the key in the case".into(),
            });
        }
        let good = status.contains("[GNUPG:] GOODSIG ");
        // VALIDSIG <fpr> <date> <ts> <expire> <ver> <reserved> <algo> <hash> <class> <primary>
        let signing = status_field(&output.stdout, "VALIDSIG", 0);
        let primary = status_field(&output.stdout, "VALIDSIG", 9).or_else(|| signing.clone());
        match (output.status.success() && good, signing, primary) {
            (true, Some(signing), Some(primary)) => Ok((signing, primary)),
            _ => Err("the signature could not be checked".into()),
        }
    }

    /// Run GnuPG; `throwaway`: in that keyring, stopping its agent after.
    fn run(
        &self,
        throwaway: Option<&Path>,
        arguments: &[&str],
    ) -> Result<std::process::Output, String> {
        let mut command = Command::new(&self.program);
        if let Some(home) = throwaway.or(self.home.as_deref()) {
            command.arg("--homedir").arg(home);
        }
        let output = command
            .args(arguments)
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("GnuPG could not be started: {e}"));
        if let Some(home) = throwaway {
            // The throwaway keyring's agent, if GnuPG started one.
            let _ = Command::new(self.program.with_file_name("gpgconf"))
                .arg("--homedir")
                .arg(home)
                .args(["--kill", "all"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        output
    }

    fn ok(&self, output: std::process::Output) -> Result<std::process::Output, String> {
        if output.status.success() {
            return Ok(output);
        }
        Err(gpg_error(&output))
    }
}

/// The `index`th field after `[GNUPG:] <keyword>` (`usize::MAX`: the last).
fn status_field(status: &[u8], keyword: &str, index: usize) -> Option<String> {
    let text = String::from_utf8_lossy(status);
    let prefix = format!("[GNUPG:] {keyword} ");
    let line = text.lines().find_map(|l| l.strip_prefix(&prefix))?;
    let fields: Vec<&str> = line.split_whitespace().collect();
    let field = if index == usize::MAX {
        fields.last()
    } else {
        fields.get(index)
    };
    field.and_then(|f| fingerprint(f))
}

/// GnuPG's status and log as a sentence a user can act on.
fn gpg_error(output: &std::process::Output) -> String {
    let status = String::from_utf8_lossy(&output.stdout);
    let log = String::from_utf8_lossy(&output.stderr);
    if status.contains("INV_SGNR") || log.contains("No secret key") {
        return "GnuPG has no secret key for the chosen signing key".into();
    }
    if log.contains("Bad passphrase") || log.contains("Bad PIN") {
        return "GnuPG rejected the passphrase or PIN".into();
    }
    if log.contains("Operation cancelled") {
        return "signing was cancelled".into();
    }
    if log.contains("pinentry") {
        return "GnuPG could not ask for the passphrase: no pinentry is available".into();
    }
    match log.lines().rev().find(|l| !l.trim().is_empty()) {
        Some(last) => format!("GnuPG failed: {}", last.trim()),
        None => "GnuPG failed".into(),
    }
}

/// Parse `gpg --with-colons --list-secret-keys`: keys with a signing-capable
/// key or subkey (field 12 has `s` or `S`).
pub fn parse_secret_keys(text: &str) -> Vec<SecretKey> {
    let mut keys = Vec::new();
    let mut current: Option<(SecretKey, bool)> = None;
    let flush = |current: &mut Option<(SecretKey, bool)>, keys: &mut Vec<SecretKey>| {
        if let Some((key, true)) = current.take() {
            if !key.fingerprint.is_empty() {
                keys.push(key);
            }
        }
    };
    for line in text.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        let field = |i: usize| fields.get(i).copied().unwrap_or("");
        let signs = field(11).contains(['s', 'S']);
        match field(0) {
            "sec" => {
                flush(&mut current, &mut keys);
                current = Some((
                    SecretKey {
                        fingerprint: String::new(),
                        user_id: String::new(),
                    },
                    signs,
                ));
            }
            "ssb" => {
                if let Some((_, can)) = &mut current {
                    *can |= signs;
                }
            }
            "fpr" => {
                if let Some((key, _)) = &mut current {
                    if key.fingerprint.is_empty() {
                        key.fingerprint = field(9).to_owned();
                    }
                }
            }
            "uid" => {
                if let Some((key, _)) = &mut current {
                    if key.user_id.is_empty() {
                        key.user_id = unescape(field(9));
                    }
                }
            }
            _ => {}
        }
    }
    flush(&mut current, &mut keys);
    keys
}

/// GnuPG's colon format escapes bytes in user ids as `\xHH`.
fn unescape(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 3 < bytes.len() && bytes[i + 1] == b'x' {
            if let Ok(byte) = u8::from_str_radix(&value[i + 2..i + 4], 16) {
                out.push(byte);
                i += 4;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The usual GnuPG programs, then `gpg`/`gpg2` in each absolute `PATH` entry.
fn candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = [
        "/usr/bin/gpg",
        "/usr/bin/gpg2",
        "/usr/local/bin/gpg",
        "/usr/local/bin/gpg2",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path).filter(|d| d.is_absolute()) {
            out.push(dir.join("gpg"));
            out.push(dir.join("gpg2"));
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(p.clone()));
    out
}

/// A file's bytes, `None` when it doesn't exist; refused when it is a link,
/// not a regular file or larger than `limit`.
fn read_limited(path: &Path, limit: u64) -> Result<Option<Vec<u8>>, String> {
    use std::io::Read;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{name} could not be read: {e}")),
    };
    if !meta.is_file() {
        return Err(format!("{name} is not a regular file"));
    }
    if meta.len() > limit {
        return Err(format!("{name} is too large"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(limit).read_to_end(&mut bytes))
        .map_err(|e| format!("{name} could not be read: {e}"))?;
    Ok(Some(bytes))
}

/// Write `name` in `case` through a temporary file renamed over it. A link
/// in its place is refused, never followed.
fn replace(case: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let target = case.join(name);
    if let Ok(meta) = std::fs::symlink_metadata(&target) {
        if !meta.is_file() {
            return Err(format!(
                "{name} in the case folder is not a regular file (a link or a folder); remove it and save again"
            ));
        }
    }
    let temp = case.join(format!(".{name}.tmp"));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e| format!("{name} could not be written: {e}"))?;
    let result = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| std::fs::rename(&temp, &target));
    if let Err(e) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("{name} could not be written: {e}"));
    }
    Ok(())
}

/// A temporary folder only this user can read, removed when dropped.
struct PrivateDir(PathBuf);

impl PrivateDir {
    fn new() -> Result<Self, String> {
        let dir = tempfile::Builder::new()
            .prefix("fluidcraft-gpg-")
            .tempdir()
            .map_err(|e| format!("no temporary folder for GnuPG: {e}"))?;
        let path = dir.keep();
        set_private(&path)?;
        Ok(Self(path))
    }
}

impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes)
        .map_err(|e| format!("{} could not be written: {e}", path.display()))?;
    set_private(path)
}

#[cfg(unix)]
fn set_private(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mode = if path.is_dir() { 0o700 } else { 0o600 };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).map_err(|e| e.to_string())
}

#[cfg(not(unix))]
fn set_private(_path: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
#[path = "signing_tests.rs"]
mod tests;
