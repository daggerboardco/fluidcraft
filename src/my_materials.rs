//! My Materials (#114, docs/adr/0009): the user's own library, kept in
//! `my-materials.json` beside the preferences, and the Material Editor's
//! form ([`Draft`]) that makes a new material by copying one and editing it.
//!
//! The file is read with limits and never overwritten unseen: an entry that
//! cannot be read is kept as it is and written back, and a file that cannot
//! be read at all leaves My Materials for this session only. A change is
//! saved with [`MyMaterials::update`]: under a lock file beside it, the file
//! is read again just before the write and only that change is made to
//! what it holds, so two windows (or an outside edit) never lose each
//! other's materials. It is written whole to a temporary file beside it,
//! renamed over it, and the folder is synced.
//!
//! A fluid's properties are Constant (one density and viscosity, held over
//! a stated temperature range) or Piecewise linear in temperature (a table
//! of rows); a solid's are constant (variable solid properties come later,
//! docs/adr/0009).
use crate::material_library::{
    Library, Material, MaterialData, MaterialType, Solid, SolidSource, SolidValue,
};
use crate::materials::{Definition, Sample};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The file beside `preferences.json`.
pub const FILE_NAME: &str = "my-materials.json";
/// Largest file read.
const MAX_BYTES: u64 = 8 * 1024 * 1024;
/// Most materials held.
pub const MAX_MATERIALS: usize = 500;
/// Most rows of a Piecewise linear table: above the largest Default
/// fluid's (liquid sodium, 601), so a copy of any of them can be saved.
pub const MAX_ROWS: usize = 1000;
/// Longest material name, in characters.
pub const MAX_NAME: usize = 120;
const VERSION: u64 = 1;
/// How long a save waits for another window's save to finish.
pub const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(5);
/// A lock whose owner cannot be checked (its record cannot be read, or it
/// was written on another machine, PID namespace or system without /proc)
/// is taken as left by a stopped save once it is this old (a save takes
/// milliseconds).
pub const STALE_UNREADABLE_LOCK: std::time::Duration = std::time::Duration::from_secs(60);
/// The source and licence of every value entered in the Material Editor.
pub const SOURCE: &str = "Entered in the Material Editor";
pub const LICENCE: &str = "The user's own data";

/// The saved form of one material.
#[derive(Serialize, Deserialize)]
struct Saved {
    reference: String,
    name: String,
    #[serde(flatten)]
    data: MaterialData,
}

/// My Materials: the materials read, and the entries that could not be
/// read, kept to be written back unchanged.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MyMaterials {
    pub materials: Vec<Material>,
    unreadable: Vec<Value>,
}

/// What reading the file found besides the materials.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loaded {
    pub library: MyMaterials,
    /// Entries skipped (kept in the file).
    pub skipped: usize,
}

impl MyMaterials {
    /// The file `path`: missing → empty. A link, an over-long file, a
    /// newer version or a file that is not My Materials is an error, so
    /// the caller keeps it unwritten this session.
    pub fn load(path: &Path) -> Result<Loaded> {
        let metadata = match std::fs::symlink_metadata(path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Loaded::default()),
            Err(e) => return Err(e).context("reading My Materials"),
        };
        ensure!(metadata.is_file(), "My Materials is not a regular file");
        ensure!(metadata.len() <= MAX_BYTES, "My Materials is too large");
        let bytes = std::fs::read(path).context("reading My Materials")?;
        let value: Value = serde_json::from_slice(&bytes).context("reading My Materials")?;
        ensure!(
            value["version"].as_u64() == Some(VERSION),
            "My Materials was written by another version of Fluidcraft"
        );
        let entries = value["materials"]
            .as_array()
            .context("My Materials has no material list")?;
        let mut out = Loaded::default();
        for entry in entries {
            let material = serde_json::from_value::<Saved>(entry.clone())
                .ok()
                .map(|s| Material {
                    reference: s.reference,
                    library: Library::MyMaterials,
                    name: s.name,
                    data: s.data,
                })
                .filter(|m| {
                    m.check()
                        && out.library.materials.len() < MAX_MATERIALS
                        && out.library.get(&m.reference).is_none()
                        && out.library.named(&m.name, m.kind()).is_none()
                });
            match material {
                Some(m) => out.library.materials.push(m),
                None => {
                    out.skipped += 1;
                    out.library.unreadable.push(entry.clone());
                }
            }
        }
        Ok(out)
    }

    /// Save one change to My Materials at `path`: under the lock
    /// ([`Lock`]), read the file again, make the change to what it holds
    /// now (materials are matched by reference) and write it. Returns the
    /// library as saved and what `change` returned. A file that can no
    /// longer be read is refused and left as it is; so is a save while
    /// another window's does not finish within [`LOCK_WAIT`].
    pub fn update<T>(
        path: &Path,
        change: impl FnOnce(&mut MyMaterials) -> Result<T>,
    ) -> Result<(MyMaterials, T)> {
        Self::update_waiting(path, LOCK_WAIT, change)
    }

    /// [`Self::update`], waiting at most `wait` for the lock.
    pub fn update_waiting<T>(
        path: &Path,
        wait: std::time::Duration,
        change: impl FnOnce(&mut MyMaterials) -> Result<T>,
    ) -> Result<(MyMaterials, T)> {
        let _lock = Lock::take(path, wait)?;
        let mut library = Self::load(path)
            .context("My Materials changed and can no longer be read; nothing was saved")?
            .library;
        let out = change(&mut library)?;
        library.save(path)?;
        Ok((library, out))
    }

    /// Write the whole library to `path`, through a temporary file beside
    /// it, renamed over it, then sync the folder; a link at `path` is
    /// refused. Callers that may share the file use [`Self::update`].
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Ok(m) = std::fs::symlink_metadata(path) {
            ensure!(m.is_file(), "My Materials is not a regular file");
        }
        let dir = path.parent().context("My Materials has no folder")?;
        std::fs::create_dir_all(dir).context("creating the configuration folder")?;
        let mut materials: Vec<Value> = self
            .materials
            .iter()
            .map(|m| {
                serde_json::to_value(Saved {
                    reference: m.reference.clone(),
                    name: m.name.clone(),
                    data: m.data.clone(),
                })
            })
            .collect::<Result<_, _>>()?;
        materials.extend(self.unreadable.iter().cloned());
        let text = serde_json::to_vec_pretty(&serde_json::json!({
            "version": VERSION,
            "materials": materials,
        }))?;
        let temporary = temporary_path(path);
        // A temporary file left by a write that stopped: ours by its name.
        if std::fs::symlink_metadata(&temporary).is_ok_and(|m| m.is_file()) {
            let _ = std::fs::remove_file(&temporary);
        }
        {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)
                .context("writing My Materials")?;
            let written = file.write_all(&text).and_then(|_| file.sync_all());
            if let Err(e) = written {
                let _ = std::fs::remove_file(&temporary);
                return Err(e).context("writing My Materials");
            }
        }
        if let Err(e) = std::fs::rename(&temporary, path) {
            let _ = std::fs::remove_file(&temporary);
            return Err(e).context("writing My Materials");
        }
        // The rename is durable once the folder is.
        sync_dir(dir).context("writing My Materials")?;
        Ok(())
    }

    /// A material by reference.
    pub fn get(&self, reference: &str) -> Option<&Material> {
        self.materials.iter().find(|m| m.reference == reference)
    }

    /// A material of `kind` named `name` (case and spacing aside).
    pub fn named(&self, name: &str, kind: MaterialType) -> Option<&Material> {
        self.materials
            .iter()
            .find(|m| m.kind() == kind && name_key(&m.name) == name_key(name))
    }

    /// A reference held by a readable material or kept by an entry that
    /// could not be read: a new material never takes it.
    fn reference_taken(&self, reference: &str) -> bool {
        self.get(reference).is_some()
            || (self.unreadable.iter()).any(|e| e["reference"].as_str() == Some(reference))
    }

    /// A name of `kind` kept by an entry that could not be read (one whose
    /// type cannot be read keeps it for both types).
    fn name_kept(&self, name: &str, kind: MaterialType) -> bool {
        self.unreadable.iter().any(|e| {
            let same_kind = match e["type"].as_str() {
                Some(t) => t == kind.key(),
                None => true,
            };
            same_kind
                && e["name"]
                    .as_str()
                    .is_some_and(|n| name_key(n) == name_key(name))
        })
    }

    /// Add `draft` as a new material; its reference is new.
    pub fn add(&mut self, draft: &Draft) -> Result<Material> {
        ensure!(
            self.materials.len() < MAX_MATERIALS,
            "My Materials holds {MAX_MATERIALS} materials at most"
        );
        let kind = draft.kind();
        if self.named(&draft.name, kind).is_some() || self.name_kept(&draft.name, kind) {
            bail!(
                "My Materials already has a {} named {}",
                kind.name().to_lowercase(),
                draft.name.trim()
            );
        }
        let base = slug(&draft.name);
        let reference = (1..)
            .map(|n| match n {
                1 => base.clone(),
                n => format!("{base}-{n}"),
            })
            .map(|id| crate::material_library::reference(Library::MyMaterials, kind, &id))
            .find(|r| !self.reference_taken(r))
            .expect("an unused reference");
        let material = draft.material(&reference)?;
        self.materials.push(material.clone());
        Ok(material)
    }

    /// Replace the material `reference` with `draft`, of the same type.
    pub fn replace(&mut self, reference: &str, draft: &Draft) -> Result<Material> {
        let index = (self.materials.iter())
            .position(|m| m.reference == reference)
            .context("That material is no longer in My Materials")?;
        let kind = self.materials[index].kind();
        ensure!(
            draft.kind() == kind,
            "A material keeps its type; copy it to make a {}",
            draft.kind().name().to_lowercase()
        );
        ensure!(
            !self.name_kept(&draft.name, kind),
            "My Materials already has a {} named {}",
            kind.name().to_lowercase(),
            draft.name.trim()
        );
        if let Some(other) = self.named(&draft.name, kind) {
            ensure!(
                other.reference == reference,
                "My Materials already has a {} named {}",
                kind.name().to_lowercase(),
                draft.name.trim()
            );
        }
        let material = draft.material(reference)?;
        self.materials[index] = material.clone();
        Ok(material)
    }
}

/// Sync a folder, so a rename in it survives a crash. Where a folder cannot
/// be opened for that (not Unix), nothing is done.
fn sync_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::fs::File::open(dir)?.sync_all()
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Ok(())
    }
}

/// The lock file beside My Materials.
fn lock_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| FILE_NAME.into());
    path.with_file_name(format!(".{name}.lock"))
}

/// The lock of My Materials while one window saves it: a file beside it,
/// created only if absent and holding its owner's record (written aside
/// and linked to its name, so it is never seen empty). Removed when
/// dropped. A lock whose owner has exited, or one whose owner cannot be
/// checked and is older than [`STALE_UNREADABLE_LOCK`], is cleared.
pub struct Lock {
    path: PathBuf,
    record: Vec<u8>,
}

impl Lock {
    /// Take the lock of My Materials at `path`, waiting at most `wait`.
    pub fn take(path: &Path, wait: std::time::Duration) -> Result<Self> {
        let dir = path.parent().context("My Materials has no folder")?;
        std::fs::create_dir_all(dir).context("creating the configuration folder")?;
        let lock = lock_path(path);
        let record = crate::reports::owner_record()?;
        let deadline = std::time::Instant::now() + wait;
        loop {
            match Self::create(&lock, &record) {
                Ok(()) => return Ok(Self { path: lock, record }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e).context("locking My Materials"),
            }
            if Self::clear_stale(&lock) {
                continue;
            }
            if std::time::Instant::now() >= deadline {
                bail!("My Materials is being saved by another Fluidcraft window; try again");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    fn create(lock: &Path, record: &[u8]) -> std::io::Result<()> {
        use std::io::Write;
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let staged = lock.with_extension(format!(
            "lock.{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let written = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staged)
            .and_then(|mut f| f.write_all(record).and_then(|()| f.sync_all()));
        let linked = written.and_then(|()| match std::fs::hard_link(&staged, lock) {
            // A file system without hard links: create, then write.
            Err(e)
                if e.kind() != std::io::ErrorKind::AlreadyExists
                    && e.kind() != std::io::ErrorKind::NotFound =>
            {
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(lock)
                    .and_then(|mut f| f.write_all(record))
            }
            linked => linked,
        });
        let _ = std::fs::remove_file(&staged);
        linked
    }

    /// Remove the lock at `lock` if it is stale; true when it is gone.
    fn clear_stale(lock: &Path) -> bool {
        let Ok(record) = std::fs::read(lock) else {
            // Gone already: try again.
            return !lock.exists();
        };
        // An owner that cannot be checked (another machine or PID
        // namespace, a renamed host, no /proc, an unreadable record) is
        // taken as gone once its lock is older than a save could take.
        let stale = match crate::reports::owner_exited(&record) {
            Some(exited) => exited,
            None => std::fs::symlink_metadata(lock)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age > STALE_UNREADABLE_LOCK),
        };
        if !stale {
            return false;
        }
        // Move it aside, then check it is the lock judged stale: another
        // window may have cleared it and taken a new one meanwhile.
        let aside = lock.with_extension(format!("lock.{}.stale", std::process::id()));
        if std::fs::rename(lock, &aside).is_err() {
            return !lock.exists();
        }
        let moved = std::fs::read(&aside).unwrap_or_default();
        if moved != record {
            // Not the one judged: put it back if nobody took the name.
            let _ = std::fs::hard_link(&aside, lock);
        }
        let _ = std::fs::remove_file(&aside);
        moved == record
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // Only our own lock is removed.
        if std::fs::read(&self.path).is_ok_and(|r| r == self.record) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// A name compared case and spacing aside.
fn name_key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn temporary_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| FILE_NAME.into());
    path.with_file_name(format!(".{name}.{}.tmp", std::process::id()))
}

/// The last part of a reference from a name: lower case letters and digits
/// joined by dashes.
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.trim_end_matches('-').chars().take(48).collect();
    if out.is_empty() {
        "material".into()
    } else {
        out
    }
}

/// How a fluid's properties vary with temperature.
#[derive(Clone, Debug, PartialEq)]
pub enum FluidProperties {
    /// One density and viscosity, held from `from_k` to `to_k`.
    Constant {
        density_kg_m3: f64,
        dynamic_viscosity_pa_s: f64,
        from_k: f64,
        to_k: f64,
    },
    /// Rows in increasing temperature, interpolated linearly between them.
    PiecewiseLinear(Vec<Sample>),
}

/// The Material Editor's form.
#[derive(Clone, Debug, PartialEq)]
pub enum Properties {
    Fluid {
        /// "liquid" or "gas".
        phase: String,
        properties: FluidProperties,
    },
    Solid {
        density_kg_m3: f64,
        conductivity_w_m_k: Option<f64>,
        specific_heat_j_kg_k: Option<f64>,
    },
}

/// A material being made or edited in the Material Editor.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub name: String,
    pub properties: Properties,
}

/// The range a constant fluid is held over when the material it is made
/// from gives none: 0 °C to 100 °C.
const CONSTANT_RANGE_K: (f64, f64) = (273.15, 373.15);

impl Draft {
    /// A copy of `material` to edit: its values, named "<name> copy".
    pub fn copy_of(material: &Material) -> Self {
        Self {
            name: format!("{} copy", material.name),
            ..Self::of(material)
        }
    }

    /// `material` as the form shows it, to edit in place.
    pub fn of(material: &Material) -> Self {
        let properties = match &material.data {
            MaterialData::Fluid(d) => Properties::Fluid {
                phase: d.phase.clone(),
                properties: match d.samples.as_slice() {
                    [a, b]
                        if a.density_kg_m3 == b.density_kg_m3
                            && a.dynamic_viscosity_pa_s == b.dynamic_viscosity_pa_s =>
                    {
                        FluidProperties::Constant {
                            density_kg_m3: a.density_kg_m3,
                            dynamic_viscosity_pa_s: a.dynamic_viscosity_pa_s,
                            from_k: a.temperature_k,
                            to_k: b.temperature_k,
                        }
                    }
                    samples => FluidProperties::PiecewiseLinear(samples.to_vec()),
                },
            },
            MaterialData::Solid(s) => Properties::Solid {
                density_kg_m3: s.density_kg_m3.value,
                conductivity_w_m_k: s.conductivity_w_m_k.as_ref().map(|v| v.value),
                specific_heat_j_kg_k: s.specific_heat_j_kg_k.as_ref().map(|v| v.value),
            },
        };
        Self {
            name: material.name.clone(),
            properties,
        }
    }

    /// A new form of `kind` (the Type changed in the editor): typical
    /// values to start from.
    pub fn template(name: &str, kind: MaterialType) -> Self {
        let properties = match kind {
            MaterialType::Fluid => Properties::Fluid {
                phase: "liquid".into(),
                properties: FluidProperties::Constant {
                    density_kg_m3: 1000.0,
                    dynamic_viscosity_pa_s: 1e-3,
                    from_k: CONSTANT_RANGE_K.0,
                    to_k: CONSTANT_RANGE_K.1,
                },
            },
            MaterialType::Solid => Properties::Solid {
                density_kg_m3: 1000.0,
                conductivity_w_m_k: None,
                specific_heat_j_kg_k: None,
            },
        };
        Self {
            name: name.into(),
            properties,
        }
    }

    pub fn kind(&self) -> MaterialType {
        match self.properties {
            Properties::Fluid { .. } => MaterialType::Fluid,
            Properties::Solid { .. } => MaterialType::Solid,
        }
    }

    /// What is wrong with the form, in words, or `None` when it can be
    /// saved.
    pub fn problem(&self) -> Option<String> {
        let reference =
            crate::material_library::reference(Library::MyMaterials, self.kind(), "check");
        self.material(&reference).err().map(|e| format!("{e:#}"))
    }

    /// The material the form describes, under `reference`; each problem
    /// is said in the words of the form.
    pub fn material(&self, reference: &str) -> Result<Material> {
        let name = self.name.split_whitespace().collect::<Vec<_>>().join(" ");
        ensure!(!name.is_empty(), "Give the material a name");
        ensure!(
            name.chars().count() <= MAX_NAME,
            "The name is longer than {MAX_NAME} characters"
        );
        let id = reference
            .rsplit('/')
            .next()
            .unwrap_or("material")
            .to_owned();
        let positive = |v: f64| v.is_finite() && v > 0.0;
        let data = match &self.properties {
            Properties::Fluid { phase, properties } => {
                ensure!(
                    matches!(phase.as_str(), "liquid" | "gas"),
                    "A fluid is a liquid or a gas"
                );
                let samples = match properties {
                    FluidProperties::Constant {
                        density_kg_m3,
                        dynamic_viscosity_pa_s,
                        from_k,
                        to_k,
                    } => {
                        ensure!(positive(*density_kg_m3), "The density must be above 0");
                        ensure!(
                            positive(*dynamic_viscosity_pa_s),
                            "The dynamic viscosity must be above 0"
                        );
                        ensure!(
                            positive(*from_k) && positive(*to_k) && from_k < to_k,
                            "The temperature range must go from a lower to a higher temperature, above absolute zero"
                        );
                        [*from_k, *to_k]
                            .map(|temperature_k| Sample {
                                temperature_k,
                                density_kg_m3: *density_kg_m3,
                                dynamic_viscosity_pa_s: *dynamic_viscosity_pa_s,
                            })
                            .to_vec()
                    }
                    FluidProperties::PiecewiseLinear(rows) => {
                        ensure!(rows.len() >= 2, "A table needs at least two rows");
                        ensure!(
                            rows.len() <= MAX_ROWS,
                            "A table holds {MAX_ROWS} rows at most"
                        );
                        for (i, row) in rows.iter().enumerate() {
                            let n = i + 1;
                            ensure!(
                                positive(row.temperature_k),
                                "Row {n}: the temperature must be above absolute zero"
                            );
                            ensure!(
                                positive(row.density_kg_m3),
                                "Row {n}: the density must be above 0"
                            );
                            ensure!(
                                positive(row.dynamic_viscosity_pa_s),
                                "Row {n}: the dynamic viscosity must be above 0"
                            );
                            if i > 0 {
                                ensure!(
                                    row.temperature_k > rows[i - 1].temperature_k,
                                    "Row {n}: temperatures must increase from row to row"
                                );
                            }
                        }
                        rows.clone()
                    }
                };
                let (low, high) = (
                    samples[0].temperature_k,
                    samples[samples.len() - 1].temperature_k,
                );
                ensure!(
                    high < crate::material_library::MAX_TEMPERATURE_K,
                    "Temperatures must be below {} K",
                    crate::material_library::MAX_TEMPERATURE_K
                );
                MaterialData::Fluid(Definition {
                    schema_version: 1,
                    id,
                    composition: name.clone(),
                    source: SOURCE.into(),
                    redistribution: LICENCE.into(),
                    sources: Vec::new(),
                    phase: phase.clone(),
                    pressure_pa: crate::material_library::DEFAULT_PRESSURE_PA,
                    // The data is the user's: it holds where they give it.
                    single_phase_min_k: low * (1.0 - 1e-9),
                    single_phase_max_k: high * (1.0 + 1e-9),
                    samples,
                })
            }
            Properties::Solid {
                density_kg_m3,
                conductivity_w_m_k,
                specific_heat_j_kg_k,
            } => {
                ensure!(positive(*density_kg_m3), "The density must be above 0");
                ensure!(
                    conductivity_w_m_k.is_none_or(positive),
                    "The thermal conductivity must be above 0"
                );
                ensure!(
                    specific_heat_j_kg_k.is_none_or(positive),
                    "The specific heat must be above 0"
                );
                let value = |v: f64| SolidValue {
                    value: v,
                    source: "user".into(),
                    qualifier: String::new(),
                    source_note: String::new(),
                    check: false,
                    text: v.to_string(),
                    item: String::new(),
                    url: String::new(),
                };
                MaterialData::Solid(Box::new(Solid {
                    number: 0,
                    id,
                    name: name.clone(),
                    group: Library::MyMaterials.name().into(),
                    grade: String::new(),
                    density_kg_m3: value(*density_kg_m3),
                    conductivity_w_m_k: conductivity_w_m_k.map(value),
                    specific_heat_j_kg_k: specific_heat_j_kg_k.map(value),
                    notes: String::new(),
                    check: false,
                    sources: BTreeMap::from([(
                        "user".into(),
                        SolidSource {
                            source: SOURCE.into(),
                            link: String::new(),
                            licence: LICENCE.into(),
                        },
                    )]),
                }))
            }
        };
        let material = Material {
            reference: reference.to_owned(),
            library: Library::MyMaterials,
            name,
            data,
        };
        if !material.check() {
            bail!("The material could not be made from these values");
        }
        Ok(material)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn water() -> Material {
        crate::material_library::lookup("default/fluid/water").unwrap()
    }

    #[test]
    fn a_copy_keeps_the_values_and_is_saved_and_read_back() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let path = dir.path().join("cfg").join(FILE_NAME);
        let mut my = MyMaterials::default();
        let draft = Draft::copy_of(&water());
        assert_eq!(draft.name, "Water copy");
        let Properties::Fluid {
            properties: FluidProperties::PiecewiseLinear(rows),
            ..
        } = &draft.properties
        else {
            panic!("water is a table");
        };
        assert_eq!(rows, &water().fluid().unwrap().samples);
        let made = my.add(&draft).unwrap();
        assert_eq!(made.reference, "my/fluid/water-copy");
        assert_eq!(made.library, Library::MyMaterials);
        let fluid = made.fluid().unwrap();
        assert_eq!(fluid.source, SOURCE);
        // Its properties at 20 °C are water's.
        let at = |m: &Material| m.fluid_at(293.15).unwrap().unwrap().density_kg_m3;
        assert_eq!(at(&made), at(&water()));
        // A temporary file left by a write that stopped does not block it.
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(temporary_path(&path), "partial").unwrap();
        my.save(&path).unwrap();
        let loaded = MyMaterials::load(&path).unwrap();
        assert_eq!(loaded.skipped, 0);
        assert_eq!(loaded.library, my);
        // No temporary file is left beside it.
        let names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, [std::ffi::OsString::from(FILE_NAME)]);
    }

    #[test]
    fn a_constant_fluid_holds_one_value_over_its_range() {
        let draft = Draft {
            name: "Test oil".into(),
            properties: Properties::Fluid {
                phase: "liquid".into(),
                properties: FluidProperties::Constant {
                    density_kg_m3: 870.0,
                    dynamic_viscosity_pa_s: 0.05,
                    from_k: 283.15,
                    to_k: 353.15,
                },
            },
        };
        let mut my = MyMaterials::default();
        let made = my.add(&draft).unwrap();
        for t in [250.0, 300.0, 400.0] {
            let s = made.fluid_at(t).unwrap().unwrap();
            assert_eq!((s.density_kg_m3, s.dynamic_viscosity_pa_s), (870.0, 0.05));
        }
        // Outside its range it warns, as any fluid does.
        assert!(made.outside_data(400.0).is_some());
        assert!(made.outside_data(300.0).is_none());
        // Read back as Constant.
        assert_eq!(Draft::of(&made), draft);
    }

    #[test]
    fn each_problem_is_said_in_the_words_of_the_form() {
        let fluid = |rows: Vec<(f64, f64, f64)>| Draft {
            name: "Mine".into(),
            properties: Properties::Fluid {
                phase: "liquid".into(),
                properties: FluidProperties::PiecewiseLinear(
                    rows.into_iter()
                        .map(|(t, d, v)| Sample {
                            temperature_k: t,
                            density_kg_m3: d,
                            dynamic_viscosity_pa_s: v,
                        })
                        .collect(),
                ),
            },
        };
        let cases = [
            (fluid(vec![(300.0, 1.0, 1.0)]), "at least two rows"),
            (
                fluid(vec![(300.0, 1.0, 1.0), (290.0, 1.0, 1.0)]),
                "Row 2: temperatures must increase",
            ),
            (
                fluid(vec![(300.0, 1.0, 1.0), (310.0, -1.0, 1.0)]),
                "Row 2: the density must be above 0",
            ),
            (
                fluid(vec![(300.0, 1.0, f64::NAN), (310.0, 1.0, 1.0)]),
                "Row 1: the dynamic viscosity",
            ),
            (
                Draft {
                    name: "  ".into(),
                    ..Draft::template("x", MaterialType::Solid)
                },
                "Give the material a name",
            ),
            (
                Draft {
                    properties: Properties::Solid {
                        density_kg_m3: 1.0,
                        conductivity_w_m_k: Some(0.0),
                        specific_heat_j_kg_k: None,
                    },
                    ..Draft::template("x", MaterialType::Solid)
                },
                "thermal conductivity must be above 0",
            ),
        ];
        for (draft, words) in cases {
            let problem = draft.problem().unwrap_or_default();
            assert!(problem.contains(words), "{words}: {problem}");
        }
        assert_eq!(Draft::template("ok", MaterialType::Fluid).problem(), None);
        assert_eq!(Draft::template("ok", MaterialType::Solid).problem(), None);
    }

    #[test]
    fn names_are_unique_per_type_and_references_never_reused() {
        let mut my = MyMaterials::default();
        let a = my
            .add(&Draft::template("Resin", MaterialType::Solid))
            .unwrap();
        let error = my
            .add(&Draft::template(" resin ", MaterialType::Solid))
            .unwrap_err()
            .to_string();
        assert!(error.contains("already has a solid named resin"), "{error}");
        // A fluid may share the name.
        my.add(&Draft::template("Resin", MaterialType::Fluid))
            .unwrap();
        // A renamed material frees the reference's name, but a new one
        // with the old name gets a new reference.
        let renamed = Draft {
            name: "Resin B".into(),
            ..Draft::of(&a)
        };
        my.replace(&a.reference, &renamed).unwrap();
        let again = my
            .add(&Draft::template("Resin", MaterialType::Solid))
            .unwrap();
        assert_eq!(again.reference, "my/solid/resin-2");
        // The type stays.
        let error = my
            .replace(
                &a.reference,
                &Draft::template("Resin B", MaterialType::Fluid),
            )
            .unwrap_err()
            .to_string();
        assert!(error.contains("keeps its type"), "{error}");
        assert_eq!(slug("Öl / Glykol 50 %"), "l-glykol-50");
        assert_eq!(slug("***"), "material");
    }

    #[test]
    fn a_damaged_entry_is_kept_and_written_back_and_a_bad_file_is_refused() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        let mut my = MyMaterials::default();
        my.add(&Draft::template("Good", MaterialType::Solid))
            .unwrap();
        my.save(&path).unwrap();
        let mut value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        value["materials"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"reference": "my/solid/bad", "name": "Bad", "type": "solid", "data": {"density": "heavy"}}));
        std::fs::write(&path, value.to_string()).unwrap();
        let loaded = MyMaterials::load(&path).unwrap();
        assert_eq!(loaded.skipped, 1);
        assert_eq!(loaded.library.materials.len(), 1);
        loaded.library.save(&path).unwrap();
        let again: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(again["materials"].as_array().unwrap().len(), 2, "kept");
        // A newer version, a file that is not My Materials, a link.
        for bad in [r#"{"version":2,"materials":[]}"#, "[1,2]", "not json"] {
            std::fs::write(&path, bad).unwrap();
            assert!(MyMaterials::load(&path).is_err(), "{bad}");
        }
        std::fs::remove_file(&path).unwrap();
        let target = dir.path().join("elsewhere.json");
        std::fs::write(&target, r#"{"version":1,"materials":[]}"#).unwrap();
        std::os::unix::fs::symlink(&target, &path).unwrap();
        assert!(MyMaterials::load(&path).is_err());
        assert!(my.save(&path).is_err());
        // Missing: empty.
        let none = MyMaterials::load(&dir.path().join("none.json")).unwrap();
        assert!(none.library.materials.is_empty());
    }

    /// Two windows (or another program) saving My Materials: each save
    /// takes the lock, reads the file again and changes only its own
    /// material, so neither loses the other's (#114 review).
    #[test]
    fn two_windows_saving_keep_each_others_materials() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        let mut seed = MyMaterials::default();
        let resin = seed
            .add(&Draft::template("Resin", MaterialType::Solid))
            .unwrap();
        seed.save(&path).unwrap();
        // Both windows start with Resin; neither reads the file again
        // between their saves.
        let (a, glass) = MyMaterials::update(&path, |my| {
            my.add(&Draft::template("Glass", MaterialType::Solid))
        })
        .unwrap();
        assert_eq!(a.materials.len(), 2);
        // B never saw Glass: its save keeps it.
        let (b, gel) = MyMaterials::update(&path, |my| {
            my.add(&Draft::template("Gel", MaterialType::Fluid))
        })
        .unwrap();
        let names = |my: &MyMaterials| {
            let mut n: Vec<String> = my.materials.iter().map(|m| m.name.clone()).collect();
            n.sort();
            n
        };
        assert_eq!(names(&b), ["Gel", "Glass", "Resin"]);
        assert_eq!(names(&MyMaterials::load(&path).unwrap().library), names(&b));
        // A edits Resin in place from its old copy: Gel stays, and only
        // Resin changes.
        let mut denser = Draft::of(a.get(&resin.reference).unwrap());
        if let Properties::Solid { density_kg_m3, .. } = &mut denser.properties {
            *density_kg_m3 = 2000.0;
        }
        let (_, edited) =
            MyMaterials::update(&path, |my| my.replace(&resin.reference, &denser)).unwrap();
        let now = MyMaterials::load(&path).unwrap().library;
        assert_eq!(now.get(&gel.reference), Some(&gel));
        assert_eq!(now.get(&glass.reference), Some(&glass));
        assert_eq!(now.get(&resin.reference), Some(&edited));
        // Both windows adding the same name: the second is refused, as the
        // file now has it.
        let error = MyMaterials::update(&path, |my| {
            my.add(&Draft::template("Glass", MaterialType::Solid))
        })
        .unwrap_err()
        .to_string();
        assert!(error.contains("already has a solid named Glass"), "{error}");
        // A file that can no longer be read is refused and left as it is.
        std::fs::write(&path, "{not json").unwrap();
        let error = MyMaterials::update(&path, |my| {
            my.add(&Draft::template("Wax", MaterialType::Solid))
        })
        .unwrap_err();
        assert!(
            format!("{error:#}").contains("nothing was saved"),
            "{error:#}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{not json");
        // No lock is left behind.
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, [FILE_NAME], "{left:?}");
    }

    /// While another window holds the lock a save waits, then is refused;
    /// a lock left by a process that has exited, or an unreadable one
    /// older than a save could take, is cleared.
    #[test]
    fn a_held_lock_refuses_and_a_stale_lock_is_cleared() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        let add = |name: &str| {
            let draft = Draft::template(name, MaterialType::Solid);
            move |my: &mut MyMaterials| my.add(&draft)
        };
        let held = Lock::take(&path, std::time::Duration::ZERO).unwrap();
        let error =
            MyMaterials::update_waiting(&path, std::time::Duration::from_millis(50), add("A"))
                .unwrap_err()
                .to_string();
        assert!(error.contains("another Fluidcraft window"), "{error}");
        assert!(!path.exists(), "nothing written");
        drop(held);
        MyMaterials::update(&path, add("A")).unwrap();
        // A lock whose owner has exited: this process's record with another
        // start time is a reused PID.
        let lock = lock_path(&path);
        let mut owner: Value =
            serde_json::from_slice(&crate::reports::owner_record().unwrap()).unwrap();
        if owner["start"].is_u64() {
            owner["start"] = serde_json::json!(owner["start"].as_u64().unwrap() + 1);
            std::fs::write(&lock, owner.to_string()).unwrap();
            MyMaterials::update_waiting(&path, std::time::Duration::ZERO, add("B")).unwrap();
            assert!(!lock.exists());
        }
        // An unreadable lock: refused while fresh, cleared once old.
        std::fs::write(&lock, "").unwrap();
        assert!(MyMaterials::update_waiting(&path, std::time::Duration::ZERO, add("C")).is_err());
        let old = std::time::SystemTime::now() - 2 * STALE_UNREADABLE_LOCK;
        std::fs::File::options()
            .write(true)
            .open(&lock)
            .unwrap()
            .set_modified(old)
            .unwrap();
        MyMaterials::update_waiting(&path, std::time::Duration::ZERO, add("C")).unwrap();
        assert!(!lock.exists());
        assert!(MyMaterials::load(&path)
            .unwrap()
            .library
            .named("C", MaterialType::Solid)
            .is_some());
    }

    /// A lock whose owner cannot be checked (another machine or PID
    /// namespace, a renamed host, a system without /proc, a record of
    /// another shape) is waited for while fresh and cleared once older than
    /// a save could take, so one left by a crash never blocks My Materials
    /// for good.
    #[test]
    fn a_lock_whose_owner_cannot_be_checked_is_cleared_once_old() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        let lock = lock_path(&path);
        let mut elsewhere: Value =
            serde_json::from_slice(&crate::reports::owner_record().unwrap()).unwrap();
        elsewhere["machine"] = serde_json::json!("another-machine");
        for (n, record) in [elsewhere.to_string(), "{}".to_owned()]
            .into_iter()
            .enumerate()
        {
            assert_eq!(crate::reports::owner_exited(record.as_bytes()), None);
            std::fs::write(&lock, &record).unwrap();
            let name = format!("M{n}");
            let add = || {
                let draft = Draft::template(&name, MaterialType::Solid);
                move |my: &mut MyMaterials| my.add(&draft)
            };
            assert!(
                MyMaterials::update_waiting(&path, std::time::Duration::ZERO, add()).is_err(),
                "a fresh lock is waited for: {record}"
            );
            assert!(lock.exists());
            std::fs::File::options()
                .write(true)
                .open(&lock)
                .unwrap()
                .set_modified(std::time::SystemTime::now() - 2 * STALE_UNREADABLE_LOCK)
                .unwrap();
            MyMaterials::update_waiting(&path, std::time::Duration::ZERO, add())
                .unwrap_or_else(|e| panic!("an old lock is cleared ({record}): {e:#}"));
            assert!(!lock.exists());
        }
    }

    /// Every Default fluid can be copied and saved: its table fits.
    #[test]
    fn a_copy_of_every_default_fluid_can_be_saved() {
        let fluids = crate::material_library::materials(Library::Default, MaterialType::Fluid);
        assert!(!fluids.is_empty());
        let mut my = MyMaterials::default();
        for m in &fluids {
            let draft = Draft::copy_of(m);
            assert_eq!(draft.problem(), None, "{}", m.name);
            my.add(&draft).unwrap();
        }
        let dir = crate::test_dirs::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        my.save(&path).unwrap();
        let loaded = MyMaterials::load(&path).unwrap();
        assert_eq!(loaded.skipped, 0);
        assert_eq!(loaded.library.materials.len(), fluids.len());
    }

    /// An entry that cannot be read keeps its reference and its name: a
    /// new material gets neither, so writing it back never makes two.
    #[test]
    fn an_unreadable_entry_keeps_its_reference_and_name() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        std::fs::write(
            &path,
            serde_json::json!({"version": 1, "materials": [
                {"reference": "my/solid/bad", "name": "Other", "type": "solid", "data": {"density": "heavy"}},
                {"reference": "my/fluid/odd", "name": "Odd", "data": 1}
            ]})
            .to_string(),
        )
        .unwrap();
        let mut my = MyMaterials::load(&path).unwrap().library;
        let error = my
            .add(&Draft::template(" other ", MaterialType::Solid))
            .unwrap_err()
            .to_string();
        assert!(error.contains("already has a solid named other"), "{error}");
        assert!(
            my.named("Other", MaterialType::Solid).is_none(),
            "not a readable one"
        );
        let bad = my
            .add(&Draft::template("Bad", MaterialType::Solid))
            .unwrap();
        assert_eq!(bad.reference, "my/solid/bad-2");
        // An entry of unknown type keeps its name for both types.
        assert!(my
            .add(&Draft::template("Odd", MaterialType::Solid))
            .is_err());
        let odd = my
            .add(&Draft::template("Odd!", MaterialType::Fluid))
            .unwrap();
        assert_eq!(odd.reference, "my/fluid/odd-2");
        // Renaming a readable one to a kept name is refused too.
        let renamed = Draft {
            name: "Other".into(),
            ..Draft::of(&bad)
        };
        assert!(my.replace(&bad.reference, &renamed).is_err());
    }

    #[test]
    fn my_materials_are_listed_and_found_once_set() {
        let mut my = MyMaterials::default();
        let made = my
            .add(&Draft::template("Gel", MaterialType::Fluid))
            .unwrap();
        crate::material_library::set_my_materials(my.materials.clone());
        let listed = crate::material_library::materials(Library::MyMaterials, MaterialType::Fluid);
        assert_eq!(listed, vec![made.clone()]);
        assert_eq!(crate::material_library::lookup(&made.reference), Some(made));
        crate::material_library::set_my_materials(Vec::new());
    }
}
