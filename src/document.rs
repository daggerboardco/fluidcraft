//! Self-contained, inert native documents. No subprocesses or automatic extraction.
use anyhow::{ensure, Context, Result};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};
const APP_ID: i64 = 0x464c4344;
const SCHEMA: i64 = 1;
const CHUNK: usize = 1024 * 1024;
#[derive(Clone, Copy)]
pub struct Limits {
    pub file_bytes: u64,
    pub expanded_bytes: u64,
    pub entries: usize,
    pub metadata_bytes: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            file_bytes: 64 << 30,
            expanded_bytes: 128 << 30,
            entries: 100_000,
            metadata_bytes: 16 << 20,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum AssetKind {
    SourceGeometry,
    Setup,
    Mesh,
    Output,
    Log,
    Diagnostic,
    Analysis,
    View,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Asset {
    pub kind: AssetKind,
    pub bytes: u64,
    pub chunks: Vec<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub title: String,
    pub setup: serde_json::Value,
    pub view: serde_json::Value,
    #[serde(default)]
    pub history: serde_json::Value,
    /// True means a computation was active at snapshot time, not restartable.
    pub interrupted: bool,
    pub assets: BTreeMap<String, Asset>,
    #[serde(default)]
    pub retained: BTreeMap<String, Asset>,
    /// Same-schema extensions remain inert and count toward the metadata quota.
    #[serde(flatten)]
    pub extensions: BTreeMap<String, serde_json::Value>,
}
fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 1024
        && !name.contains(['\\', ':', '\0'])
        && name
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
}
fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn configure(db: &Connection) -> Result<()> {
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=1000; PRAGMA cache_size=-8192;")?;
    Ok(())
}
/// Private staging database. Pre-publication failures preserve the destination.
#[derive(Debug, thiserror::Error)]
#[error("document published, but directory durability could not be confirmed: {0}")]
pub struct PublishedDurabilityUncertain(pub std::io::Error);
fn quota(db: &Connection, limits: Limits) -> Result<()> {
    let page: u32 = db.pragma_query_value(None, "page_size", |r| r.get(0))?;
    ensure!(
        limits.file_bytes / u64::from(page) >= 4,
        "document quota too small"
    );
    db.pragma_update(
        None,
        "max_page_count",
        i64::try_from(limits.file_bytes / u64::from(page))?,
    )?;
    Ok(())
}
pub struct Document {
    db: Connection,
    staging: tempfile::TempDir,
    manifest: Manifest,
    limits: Limits,
    dirty: bool,
    // Session-only: the stamp of each file an asset was read from, so a
    // recovery capture can keep an asset whose file is unchanged.
    // Also when the stamp was taken: a file changed within RACY_WINDOW of
    // that is read again, since a write in the same timestamp tick may not
    // have changed its stamp.
    stamps: std::collections::HashMap<String, (FileStamp, Asset, std::time::SystemTime)>,
    // Session-only: the last snapshot written, so an identical one is skipped.
    last_snapshot: Option<(std::path::PathBuf, Vec<u8>, FileStamp)>,
}

/// Identity and change stamp of a file: device, inode, size, modification
/// and status-change times. Any write changes the status-change time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp([u64; 5], i64, i64);

impl FileStamp {
    #[cfg(unix)]
    fn of(metadata: &fs::Metadata) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        Some(Self(
            [
                metadata.dev(),
                metadata.ino(),
                metadata.len(),
                metadata.mtime_nsec() as u64,
                metadata.ctime_nsec() as u64,
            ],
            metadata.mtime(),
            metadata.ctime(),
        ))
    }
    #[cfg(not(unix))]
    fn of(_: &fs::Metadata) -> Option<Self> {
        None
    }
    /// Whether the file's modification and status-change times are both at
    /// least [`RACY_WINDOW`] before `at`.
    fn settled_before(&self, at: std::time::SystemTime) -> bool {
        let time = |secs: i64, nanos: u64| {
            u64::try_from(secs)
                .ok()
                .map(|secs| std::time::UNIX_EPOCH + std::time::Duration::new(secs, nanos as u32))
        };
        [time(self.1, self.0[3]), time(self.2, self.0[4])]
            .into_iter()
            .all(|t| t.is_some_and(|t| t + RACY_WINDOW <= at))
    }
}

/// A file whose stamp is this close to the moment it was taken is "racy
/// clean": a write in the same timestamp tick (coarse on some file systems)
/// may leave the stamp unchanged, so its asset is never reused.
const RACY_WINDOW: std::time::Duration = std::time::Duration::from_secs(2);

#[cfg(test)]
thread_local! {
    /// Tests move the clock forward, so files they just wrote count as settled.
    pub(crate) static CLOCK_OFFSET: std::cell::Cell<std::time::Duration> =
        const { std::cell::Cell::new(std::time::Duration::ZERO) };
    /// Tests run this right after a file was read (a concurrent write).
    pub(crate) static AFTER_READ: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(None) };
}

fn now() -> std::time::SystemTime {
    let now = std::time::SystemTime::now();
    #[cfg(test)]
    let now = now + CLOCK_OFFSET.with(|c| c.get());
    now
}
impl Document {
    pub fn new(title: &str, limits: Limits) -> Result<Self> {
        let staging = tempfile::tempdir()?;
        let db = Connection::open(staging.path().join("document"))?;
        configure(&db)?;
        db.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL; CREATE TABLE chunks(hash TEXT PRIMARY KEY, bytes INTEGER NOT NULL, data BLOB NOT NULL); CREATE TABLE manifest(id INTEGER PRIMARY KEY CHECK(id=1), data BLOB NOT NULL);")?;
        db.pragma_update(None, "application_id", APP_ID)?;
        db.pragma_update(None, "user_version", SCHEMA)?;
        quota(&db, limits)?;
        Ok(Self {
            db,
            staging,
            manifest: Manifest {
                title: title.into(),
                ..Default::default()
            },
            limits,
            dirty: true,
            stamps: Default::default(),
            last_snapshot: None,
        })
    }
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
    pub(crate) fn set_retained(&mut self, retained: BTreeMap<String, Asset>) -> Result<()> {
        ensure!(
            retained.len().saturating_add(self.manifest.assets.len()) <= self.limits.entries,
            "asset count limit"
        );
        let mut total: u64 = self.manifest.assets.values().map(|a| a.bytes).sum();
        for asset in retained.values() {
            total = total
                .checked_add(asset.bytes)
                .context("retained size overflow")?;
            ensure!(total <= self.limits.expanded_bytes, "expanded size limit");
            self.verify_asset(asset)?;
        }
        self.manifest.retained = retained;
        self.dirty = true;
        Ok(())
    }
    pub fn history(&self) -> &serde_json::Value {
        &self.manifest.history
    }
    pub(crate) fn set_history(&mut self, history: serde_json::Value) {
        self.manifest.history = history;
        self.dirty = true;
    }
    pub fn verify_asset(&self, asset: &Asset) -> Result<()> {
        self.read_retained_asset(asset, std::io::sink())
    }
    pub fn read_retained_asset(&self, asset: &Asset, mut output: impl Write) -> Result<()> {
        ensure!(
            asset.bytes <= self.limits.expanded_bytes
                && asset.chunks.len() as u64 <= asset.bytes.div_ceil(CHUNK as u64),
            "asset size limit"
        );
        let mut total = 0u64;
        for digest in &asset.chunks {
            let bytes = self.read_chunk(digest)?;
            total = total
                .checked_add(bytes.len() as u64)
                .context("asset size overflow")?;
            ensure!(total <= asset.bytes, "asset length mismatch");
            output.write_all(&bytes)?;
        }
        ensure!(total == asset.bytes, "asset length mismatch");
        Ok(())
    }
    pub fn dirty(&self) -> bool {
        self.dirty
    }
    pub fn set_setup(&mut self, setup: serde_json::Value) {
        self.manifest.setup = setup;
        self.dirty = true;
    }
    pub fn set_view(&mut self, view: serde_json::Value) {
        self.manifest.view = view;
        self.dirty = true;
    }
    pub fn set_interrupted(&mut self, interrupted: bool) {
        self.manifest.interrupted = interrupted;
        self.dirty = true;
    }
    /// Import only an already-frozen regular file. Live solver directories must be
    /// snapshotted at a completed-output boundary by the caller, never raced here.
    pub fn add_file(&mut self, name: &str, kind: AssetKind, path: &Path) -> Result<()> {
        let metadata = fs::symlink_metadata(path)?;
        ensure!(
            metadata.file_type().is_file(),
            "asset must be a regular file, not a link"
        );
        // Stamped before reading: a write during the read changes the file's
        // stamp, so the next reuse check reads it again.
        let stamp = FileStamp::of(&metadata);
        let taken = now();
        self.add_reader(name, kind, File::open(path)?)?;
        #[cfg(test)]
        if let Some(during) = AFTER_READ.with(|hook| hook.borrow_mut().take()) {
            during();
        }
        match (stamp, self.manifest.assets.get(name)) {
            (Some(stamp), Some(asset)) => {
                self.stamps
                    .insert(name.into(), (stamp, asset.clone(), taken));
            }
            _ => {
                self.stamps.remove(name);
            }
        }
        Ok(())
    }

    /// [`add_file`](Self::add_file), except that an asset read from the same
    /// unchanged file in this session is kept without reading the file again.
    /// The file counts as unchanged when its device, inode, size, modification
    /// and status-change times all match, and both times were at least
    /// [`RACY_WINDOW`] old when they were stamped. Returns whether the file
    /// was read.
    /// For recovery snapshots; a saved document reads every file.
    pub fn add_file_if_changed(
        &mut self,
        name: &str,
        kind: AssetKind,
        path: &Path,
    ) -> Result<bool> {
        let metadata = fs::symlink_metadata(path)?;
        ensure!(
            metadata.file_type().is_file(),
            "asset must be a regular file, not a link"
        );
        if let (Some(stamp), Some((known, asset, taken))) =
            (FileStamp::of(&metadata), self.stamps.get(name))
        {
            if stamp == *known
                && known.settled_before(*taken)
                && asset.kind == kind
                && self.manifest.assets.get(name) == Some(asset)
            {
                return Ok(false);
            }
        }
        self.add_file(name, kind, path)?;
        Ok(true)
    }
    pub fn add_reader(&mut self, name: &str, kind: AssetKind, mut input: impl Read) -> Result<()> {
        ensure!(safe_name(name), "invalid logical asset name");
        ensure!(
            self.manifest.assets.contains_key(name)
                || self
                    .manifest
                    .assets
                    .len()
                    .saturating_add(self.manifest.retained.len())
                    < self.limits.entries,
            "asset count limit"
        );
        let retained: u64 = self
            .manifest
            .assets
            .iter()
            .filter(|(n, _)| n.as_str() != name)
            .map(|(_, a)| a.bytes)
            .chain(self.manifest.retained.values().map(|a| a.bytes))
            .sum();
        let tx = self.db.transaction()?;
        let mut chunks = Vec::new();
        let mut bytes = 0u64;
        let mut buffer = vec![0u8; CHUNK];
        loop {
            let mut used = 0;
            while used < CHUNK {
                let n = input.read(&mut buffer[used..])?;
                if n == 0 {
                    break;
                }
                used += n;
            }
            if used == 0 {
                break;
            }
            bytes = bytes
                .checked_add(used as u64)
                .context("asset size overflow")?;
            ensure!(
                bytes <= self.limits.expanded_bytes.saturating_sub(retained),
                "expanded size limit"
            );
            let data = &buffer[..used];
            let digest = hash(data);
            // A chunk already stored is not compressed again.
            let stored: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM chunks WHERE hash=?1)",
                [&digest],
                |r| r.get(0),
            )?;
            if !stored {
                let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
                z.write_all(data)?;
                tx.execute(
                    "INSERT OR IGNORE INTO chunks VALUES(?1,?2,?3)",
                    params![digest, used as i64, z.finish()?],
                )?;
            }
            chunks.push(digest);
        }
        tx.commit()?;
        self.manifest.assets.insert(
            name.into(),
            Asset {
                kind,
                bytes,
                chunks,
            },
        );
        self.dirty = true;
        Ok(())
    }
    /// Roll back manifest visibility if a multi-file import fails. Orphan chunks
    /// are unreachable and removed by the next successful publication.
    pub fn update_assets<T>(&mut self, update: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let manifest = self.manifest.clone();
        let dirty = self.dirty;
        match update(self) {
            Ok(value) => Ok(value),
            Err(error) => {
                self.manifest = manifest;
                self.dirty = dirty;
                Err(error)
            }
        }
    }
    /// Preserve the previous attachment before an explicit case switch. Descriptors
    /// share existing chunks; this does not copy or recompress payloads.
    pub fn archive_case_attachment(&mut self) {
        let names: Vec<_> = self
            .manifest
            .assets
            .keys()
            .filter(|n| n.starts_with("case/"))
            .cloned()
            .collect();
        self.archive_assets(names);
    }
    /// Move descriptors out of the live case namespace without dropping evidence.
    /// Payload chunks remain shared, and archived files are never materialized.
    pub(crate) fn archive_assets(&mut self, names: Vec<String>) {
        if names.is_empty() {
            return;
        }
        let generation = (0u64..)
            .find(|generation| {
                let prefix = format!("attachments/{generation}/");
                !self.manifest.assets.keys().any(|n| n.starts_with(&prefix))
            })
            .expect("available attachment generation");
        for name in names {
            if let Some(asset) = self.manifest.assets.remove(&name) {
                self.manifest
                    .assets
                    .insert(format!("attachments/{generation}/{name}"), asset);
            }
        }
        self.dirty = true;
    }
    /// Deletion requires an explicit caller action; no automatic time-step pruning.
    pub fn delete_asset(&mut self, name: &str) -> bool {
        let removed = self.manifest.assets.remove(name).is_some();
        self.dirty |= removed;
        removed
    }
    /// Logical expanded bytes across current and retained mappings. Shared mappings
    /// count separately; stored_bytes reports the physical deduplicated database.
    pub fn retained_bytes(&self) -> u64 {
        self.manifest
            .assets
            .values()
            .chain(self.manifest.retained.values())
            .map(|a| a.bytes)
            .sum()
    }
    pub fn stored_bytes(&self) -> Result<u64> {
        Ok(fs::metadata(self.staging.path().join("document"))?.len())
    }
    pub fn read_asset(&self, name: &str, mut output: impl Write) -> Result<()> {
        let asset = self.manifest.assets.get(name).context("unknown asset")?;
        let mut total = 0u64;
        for digest in &asset.chunks {
            let data = self.read_chunk(digest)?;
            total += data.len() as u64;
            ensure!(total <= asset.bytes, "asset length mismatch");
            output.write_all(&data)?;
        }
        ensure!(total == asset.bytes, "asset length mismatch");
        Ok(())
    }
    fn read_chunk(&self, digest: &str) -> Result<Vec<u8>> {
        let (size, length): (i64, i64) = self.db.query_row(
            "SELECT bytes,length(data) FROM chunks WHERE hash=?1",
            [digest],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ensure!(
            (0..=CHUNK as i64).contains(&size) && (0..=(CHUNK + 65536) as i64).contains(&length),
            "chunk size limit"
        );
        let (size, compressed): (i64, Vec<u8>) = self.db.query_row(
            "SELECT bytes,data FROM chunks WHERE hash=?1",
            [digest],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ensure!(
            (0..=CHUNK as i64).contains(&size) && compressed.len() <= CHUNK + 65536,
            "chunk size limit"
        );
        let mut bytes = Vec::new();
        ZlibDecoder::new(&compressed[..])
            .take(CHUNK as u64 + 1)
            .read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() == size as usize && hash(&bytes) == digest,
            "chunk integrity failure"
        );
        Ok(bytes)
    }
    fn flush(&mut self) -> Result<()> {
        let bytes = serde_json::to_vec(&self.manifest)?;
        ensure!(
            bytes.len() <= self.limits.metadata_bytes,
            "metadata size limit"
        );
        self.db
            .execute("INSERT OR REPLACE INTO manifest VALUES(1,?1)", [bytes])?;
        self.db.execute_batch("CREATE TEMP TABLE IF NOT EXISTS retained_hashes(hash TEXT PRIMARY KEY); DELETE FROM retained_hashes;")?;
        for asset in self
            .manifest
            .assets
            .values()
            .chain(self.manifest.retained.values())
        {
            for digest in &asset.chunks {
                self.db
                    .execute("INSERT OR IGNORE INTO retained_hashes VALUES(?1)", [digest])?;
            }
        }
        self.db.execute_batch("PRAGMA secure_delete=ON; DELETE FROM chunks WHERE hash NOT IN (SELECT hash FROM retained_hashes); VACUUM;")?;
        Ok(())
    }
    /// Atomic Save/Save As on the destination filesystem; sync before and after rename.
    /// A complete copy is intentional: SQLite incremental writes remain in staging,
    /// while the portable artifact never depends on WAL or external sidecars.
    pub fn save(&mut self, path: &Path) -> Result<()> {
        self.write_to(path, false)?;
        self.dirty = false;
        Ok(())
    }
    /// Autosave must target a distinct recovery path and must not clear unsaved changes.
    /// Write a snapshot without marking the document saved. A snapshot
    /// identical to the last one this session wrote to `path`, with that file
    /// unchanged since, is not written again.
    pub fn save_snapshot(&mut self, path: &Path) -> Result<()> {
        self.write_to(path, true)
    }
    fn write_to(&mut self, path: &Path, skip_unchanged: bool) -> Result<()> {
        let manifest = serde_json::to_vec(&self.manifest)?;
        let on_disk = || {
            fs::symlink_metadata(path)
                .ok()
                .and_then(|m| FileStamp::of(&m))
        };
        if skip_unchanged {
            if let (Some((last, bytes, stamp)), Some(now)) = (&self.last_snapshot, on_disk()) {
                if last == path && *bytes == manifest && *stamp == now {
                    return Ok(());
                }
            }
        }
        self.last_snapshot = None;
        self.write_file(path)?;
        self.last_snapshot = on_disk().map(|stamp| (path.to_path_buf(), manifest, stamp));
        Ok(())
    }
    fn write_file(&mut self, path: &Path) -> Result<()> {
        self.flush()?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let directory = File::open(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        let size = fs::metadata(self.staging.path().join("document"))?.len();
        ensure!(size <= self.limits.file_bytes, "document size limit");
        std::io::copy(
            &mut File::open(self.staging.path().join("document"))?,
            &mut temp,
        )?;
        temp.as_file().sync_all()?;
        temp.persist(path).map_err(|e| e.error)?;
        directory.sync_all().map_err(PublishedDurabilityUncertain)?;
        Ok(())
    }
    /// Read-only admission before copying into private staging. Unknown versions fail
    /// closed; the first released schema has no legacy native schema to migrate.
    pub fn open(path: &Path, limits: Limits) -> Result<Self> {
        ensure!(
            fs::symlink_metadata(path)?.file_type().is_file(),
            "document must be a regular file"
        );
        ensure!(
            fs::metadata(path)?.len() <= limits.file_bytes,
            "document size limit"
        );
        let mut signature = [0u8; 16];
        File::open(path)?.read_exact(&mut signature)?;
        ensure!(
            &signature == b"SQLite format 3\0",
            "not a native Fluidcraft document (legacy FLIC is unsupported)"
        );
        let staging = tempfile::tempdir()?;
        let frozen = staging.path().join("document");
        let input = File::open(path)?;
        let mut output = File::create(&frozen)?;
        let copied = std::io::copy(
            &mut input.take(limits.file_bytes.saturating_add(1)),
            &mut output,
        )?;
        ensure!(copied <= limits.file_bytes, "document size limit");
        drop(output);
        let source = Connection::open_with_flags(
            &frozen,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        configure(&source)?;
        let journal: String = source.pragma_query_value(None, "journal_mode", |r| r.get(0))?;
        ensure!(
            journal == "delete",
            "native documents must not require journal sidecars"
        );
        let id: i64 = source.pragma_query_value(None, "application_id", |r| r.get(0))?;
        let version: i64 = source.pragma_query_value(None, "user_version", |r| r.get(0))?;
        ensure!(id == APP_ID, "not a Fluidcraft document");
        ensure!(
            version == SCHEMA,
            "unsupported native document schema; migration required"
        );
        let unexpected:i64=source.query_row("SELECT count(*) FROM sqlite_schema WHERE type NOT IN ('table','index') OR (type='table' AND name NOT IN ('manifest','chunks'))",[],|r|r.get(0))?;
        ensure!(unexpected == 0, "unexpected database objects");
        // Do not retain attacker-controlled CHECK expressions, generated columns,
        // virtual tables or indexes that could execute during later staging writes.
        let mut schema = source
            .prepare("SELECT name,sql FROM sqlite_schema WHERE type='table' ORDER BY name")?;
        let definitions: Vec<(String, String)> = schema
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        ensure!(definitions == vec![
            ("chunks".into(), "CREATE TABLE chunks(hash TEXT PRIMARY KEY, bytes INTEGER NOT NULL, data BLOB NOT NULL)".into()),
            ("manifest".into(), "CREATE TABLE manifest(id INTEGER PRIMARY KEY CHECK(id=1), data BLOB NOT NULL)".into())
        ], "unsupported native database layout");
        let indexes: i64 = source.query_row("SELECT count(*) FROM sqlite_schema WHERE type='index' AND (name!='sqlite_autoindex_chunks_1' OR sql IS NOT NULL)", [], |r| r.get(0))?;
        ensure!(indexes == 0, "unexpected database index");
        drop(schema);
        let length: i64 =
            source.query_row("SELECT length(data) FROM manifest WHERE id=1", [], |r| {
                r.get(0)
            })?;
        ensure!(
            length >= 0 && length as usize <= limits.metadata_bytes,
            "metadata size limit"
        );
        let bytes: Vec<u8> =
            source.query_row("SELECT data FROM manifest WHERE id=1", [], |r| r.get(0))?;
        let manifest: Manifest = serde_json::from_slice(&bytes)?;
        ensure!(manifest.assets.len() <= limits.entries, "asset count limit");
        let mut total = 0u64;
        ensure!(
            manifest
                .assets
                .len()
                .saturating_add(manifest.retained.len())
                <= limits.entries,
            "asset count limit"
        );
        for (name, asset) in manifest.assets.iter().chain(manifest.retained.iter()) {
            ensure!(safe_name(name), "invalid logical asset name");
            total = total.checked_add(asset.bytes).context("size overflow")?;
            ensure!(total <= limits.expanded_bytes, "expanded size limit");
            ensure!(
                asset.chunks.len() as u64 <= asset.bytes.div_ceil(CHUNK as u64),
                "chunk count limit"
            );
            for digest in &asset.chunks {
                ensure!(
                    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
                    "invalid chunk hash"
                );
            }
        }
        let oversize: i64 = source.query_row(
            "SELECT count(*) FROM chunks WHERE bytes<0 OR bytes>1048576 OR length(data)>1114112",
            [],
            |r| r.get(0),
        )?;
        ensure!(oversize == 0, "chunk size limit");
        drop(source);
        let db = Connection::open(&frozen)?;
        configure(&db)?;
        quota(&db, limits)?;
        let mut doc = Self {
            db,
            staging,
            manifest: Manifest::default(),
            limits,
            dirty: false,
            stamps: Default::default(),
            last_snapshot: None,
        };
        doc.manifest = manifest;
        for name in doc.manifest.assets.keys() {
            doc.read_asset(name, std::io::sink())?;
        }
        for asset in doc.manifest.retained.values() {
            let mut total = 0u64;
            for digest in &asset.chunks {
                total += doc.read_chunk(digest)?.len() as u64;
            }
            ensure!(total == asset.bytes, "retained asset length mismatch");
        }
        doc.dirty = false;
        Ok(doc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Run `f` with the clock `ahead` of the real one.
    fn with_clock_ahead<T>(ahead: std::time::Duration, f: impl FnOnce() -> T) -> T {
        CLOCK_OFFSET.with(|c| c.set(ahead));
        let out = f();
        CLOCK_OFFSET.with(|c| c.set(std::time::Duration::ZERO));
        out
    }
    fn content(doc: &Document, name: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        doc.read_asset(name, &mut bytes).unwrap();
        bytes
    }
    /// A file changed within two seconds of its stamp may change again in the
    /// same timestamp tick without changing its stamp: it is read again.
    #[test]
    fn a_racy_clean_file_is_read_again() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("U");
        fs::write(&path, "first")?;
        let mut doc = Document::new("Test", Limits::default())?;
        doc.add_file("case/U", AssetKind::Output, &path)?;
        // Just written: read again, however often.
        assert!(doc.add_file_if_changed("case/U", AssetKind::Output, &path)?);
        assert!(doc.add_file_if_changed("case/U", AssetKind::Output, &path)?);
        // Stamped when it was already old: kept.
        let ahead = std::time::Duration::from_secs(10);
        with_clock_ahead(ahead, || -> Result<()> {
            doc.add_file("case/U", AssetKind::Output, &path)?;
            assert!(!doc.add_file_if_changed("case/U", AssetKind::Output, &path)?);
            Ok(())
        })?;
        // A stamp taken within the window is not trusted even later.
        with_clock_ahead(std::time::Duration::from_secs(1), || {
            doc.add_file("case/U", AssetKind::Output, &path)
        })?;
        assert!(with_clock_ahead(ahead, || doc.add_file_if_changed(
            "case/U",
            AssetKind::Output,
            &path
        ))?);
        Ok(())
    }
    /// The asset is kept only while the document still holds the asset read
    /// from the file: one replaced under that name meanwhile is read again.
    #[test]
    fn a_replaced_asset_is_read_again_from_its_unchanged_file() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("U");
        fs::write(&path, "on disk")?;
        let mut doc = Document::new("Test", Limits::default())?;
        with_clock_ahead(std::time::Duration::from_secs(10), || -> Result<()> {
            doc.add_file("case/U", AssetKind::Output, &path)?;
            doc.add_reader("case/U", AssetKind::Output, &b"replaced"[..])?;
            assert!(doc.add_file_if_changed("case/U", AssetKind::Output, &path)?);
            Ok(())
        })?;
        assert_eq!(content(&doc, "case/U"), b"on disk");
        Ok(())
    }
    /// A write that lands while the file is read must not be hidden: the
    /// stamp is taken before the read, so the next check sees the change.
    #[test]
    fn a_write_during_the_read_is_read_next_time() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("U");
        fs::write(&path, "before")?;
        let mut doc = Document::new("Test", Limits::default())?;
        with_clock_ahead(std::time::Duration::from_secs(10), || -> Result<()> {
            let during = path.clone();
            AFTER_READ.with(|hook| {
                *hook.borrow_mut() = Some(Box::new(move || {
                    fs::write(&during, "after!").unwrap();
                }))
            });
            doc.add_file("case/U", AssetKind::Output, &path)?;
            assert_eq!(content(&doc, "case/U"), b"before");
            assert!(doc.add_file_if_changed("case/U", AssetKind::Output, &path)?);
            Ok(())
        })?;
        assert_eq!(content(&doc, "case/U"), b"after!");
        Ok(())
    }
    #[test]
    fn lossless_relocation_dedup_and_recovery() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("saved.flc");
        let mut doc = Document::new("Test", Limits::default())?;
        let bytes: Vec<u8> = (0..CHUNK + 17).map(|i| (i % 251) as u8).collect();
        for (name, kind) in [
            ("source/geometry", AssetKind::SourceGeometry),
            ("mesh/points", AssetKind::Mesh),
            ("result/1/U", AssetKind::Output),
            ("logs/solver", AssetKind::Log),
            ("diagnostics/check", AssetKind::Diagnostic),
            ("analysis/probe", AssetKind::Analysis),
        ] {
            doc.add_reader(name, kind, &bytes[..])?;
        }
        assert_eq!(
            doc.db
                .query_row("SELECT count(*) FROM chunks", [], |r| r.get::<_, i64>(0))?,
            2
        );
        doc.set_setup(serde_json::json!({"units":"m","viscosity":0.000001}));
        doc.save(&path)?;
        assert!(!doc.dirty());
        doc.set_interrupted(true);
        doc.save_snapshot(&root.path().join("recovery.flc"))?;
        assert!(doc.dirty());
        assert!(
            Document::open(&root.path().join("recovery.flc"), Limits::default())?
                .manifest()
                .interrupted
        );
        let moved = tempfile::tempdir()?;
        fs::rename(&path, moved.path().join("renamed.flc"))?;
        drop(doc);
        drop(root);
        let doc = Document::open(&moved.path().join("renamed.flc"), Limits::default())?;
        assert!(!doc.manifest().interrupted);
        let mut actual = Vec::new();
        doc.read_asset("result/1/U", &mut actual)?;
        assert_eq!(actual, bytes);
        Ok(())
    }
    #[test]
    fn malformed_paths_limits_and_failed_save_preserve_previous() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("saved.flc");
        let mut doc = Document::new("Test", Limits::default())?;
        doc.save(&path)?;
        let before = fs::read(&path)?;
        for name in ["../escape", "/absolute", "a/../../b", "C:drive", r"a\b"] {
            assert!(doc.add_reader(name, AssetKind::Output, &b"a"[..]).is_err());
        }
        doc.limits.expanded_bytes = 2;
        assert!(doc
            .add_reader("large", AssetKind::Output, &b"abcd"[..])
            .is_err());
        assert!(doc.manifest.assets.is_empty());
        doc.set_view(serde_json::json!({"camera":1}));
        doc.limits.file_bytes = 1;
        assert!(doc.save(&path).is_err());
        assert_eq!(fs::read(&path)?, before);
        assert!(doc.dirty());
        let db = Connection::open(&path)?;
        db.pragma_update(None, "user_version", 99)?;
        assert!(Document::open(&path, Limits::default()).is_err());
        db.pragma_update(None, "user_version", 1)?;
        db.execute("UPDATE manifest SET data=?1", [b"not json"])?;
        assert!(Document::open(&path, Limits::default()).is_err());
        fs::write(root.path().join("legacy.flc"), b"legacy FLIC data!")?;
        assert!(Document::open(&root.path().join("legacy.flc"), Limits::default()).is_err());
        Ok(())
    }
    #[test]
    fn rejects_wal_and_reclaims_deleted_chunks() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("study.flc");
        let mut doc = Document::new("Test", Limits::default())?;
        doc.add_reader("one", AssetKind::Output, &b"shared"[..])?;
        doc.add_reader("two", AssetKind::Output, &b"shared"[..])?;
        doc.delete_asset("one");
        doc.save(&path)?;
        assert_eq!(
            doc.db
                .query_row("SELECT count(*) FROM chunks", [], |r| r.get::<_, i64>(0))?,
            1
        );
        doc.delete_asset("two");
        doc.save(&path)?;
        assert_eq!(
            doc.db
                .query_row("SELECT count(*) FROM chunks", [], |r| r.get::<_, i64>(0))?,
            0
        );
        let db = Connection::open(&path)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        drop(db);
        assert!(Document::open(&path, Limits::default()).is_err());
        Ok(())
    }
    #[test]
    fn staging_quota_rolls_back_import() -> Result<()> {
        let limits = Limits {
            file_bytes: 32768,
            ..Limits::default()
        };
        let mut doc = Document::new("Test", limits)?;
        let mut state = 17u64;
        let data: Vec<u8> = (0..100_000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state as u8
            })
            .collect();
        assert!(doc
            .add_reader("large", AssetKind::Output, &data[..])
            .is_err());
        assert!(doc.manifest.assets.is_empty());
        assert!(doc.stored_bytes()? <= limits.file_bytes);
        Ok(())
    }
    #[test]
    fn rejects_attacker_defined_schema() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("schema.flc");
        let mut doc = Document::new("Test", Limits::default())?;
        doc.save(&path)?;
        let db = Connection::open(&path)?;
        db.execute_batch("CREATE INDEX unexpected_index ON chunks(bytes);")?;
        assert!(Document::open(&path, Limits::default()).is_err());
        Ok(())
    }
    #[test]
    fn corrupt_and_expansion_bomb_chunks_are_rejected() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("saved.flc");
        let mut doc = Document::new("Test", Limits::default())?;
        doc.add_reader("output", AssetKind::Output, &b"data"[..])?;
        doc.save(&path)?;
        let db = Connection::open(&path)?;
        db.execute("UPDATE chunks SET data=?1", [b"broken"])?;
        assert!(Document::open(&path, Limits::default()).is_err());
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(&vec![0; CHUNK + 1])?;
        db.execute("UPDATE chunks SET data=?1", [z.finish()?])?;
        assert!(Document::open(&path, Limits::default()).is_err());
        Ok(())
    }
}
