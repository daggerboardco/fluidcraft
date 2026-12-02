//! The **Material library** (docs/adr/0009) and the materials of one
//! Scenario: its **Environment**, the material assigned to each body, and
//! the study's **Local** copy of every material it uses.
//!
//! **Default** is built in and read-only: the Default fluids
//! (`data/fluids/*.json`, listed with their groups in
//! `data/fluids/library.json`, [`crate::default_fluids`]) and the Default
//! solids (`data/solids/default-solids.json`, generated from
//! docs/materials/default-solids.md).
//! **My Materials** is the user's own library; it is made and edited in the
//! Material Editor, which comes later, so it is empty here.
//!
//! A body is assigned by its geometry piece key's saved text
//! ([`crate::geometry_tree::Key::text`]). A study's material values come
//! only from its Local copies, never again from a library, so a study opens
//! the same even if a library changes. In the first version every fluid
//! body of a Scenario uses the same fluid; solids are listed and drawn but
//! not part of the calculation.
//!
//! No GUI code here: the window builds its dialogs on this module.
use crate::materials::{Definition, Snapshot};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Saved-form version of the `materials` setup entry.
const VERSION: u64 = 1;
/// Most body assignments read from a document; more are ignored.
pub const MAX_ASSIGNMENTS: usize = 256;
/// Most Local copies read from a document; more are ignored.
pub const MAX_LOCAL: usize = 64;
/// Longest body key or material reference kept, in characters.
pub const MAX_KEY: usize = crate::geometry_tree::MAX_KEY;
/// Longest text of a Local copy (a name, source or note), in characters.
const MAX_TEXT: usize = 4096;
/// Most samples a Local fluid table may hold.
const MAX_SAMPLES: usize = 10_000;
/// The most sources a saved fluid may cite.
const MAX_SOURCES: usize = 64;
/// The Environment's defaults: 101 325 Pa and 20 °C (CONTEXT.md).
pub const DEFAULT_PRESSURE_PA: f64 = 101_325.0;
pub const DEFAULT_TEMPERATURE_K: f64 = 293.15;
/// The highest Environment pressure and temperature accepted.
pub const MAX_PRESSURE_PA: f64 = 1e9;
pub const MAX_TEMPERATURE_K: f64 = 1e5;

/// Which library a material comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Library {
    Default,
    MyMaterials,
}

impl Library {
    pub const ALL: [Library; 2] = [Library::Default, Library::MyMaterials];
    /// The name the dialog's Material DB Name shows.
    pub fn name(self) -> &'static str {
        match self {
            Library::Default => "Default",
            Library::MyMaterials => "My Materials",
        }
    }
    /// The first part of a material reference.
    pub fn key(self) -> &'static str {
        match self {
            Library::Default => "default",
            Library::MyMaterials => "my",
        }
    }
}

/// Fluid or Solid: what a material makes the body it is assigned to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialType {
    Fluid,
    Solid,
}

impl MaterialType {
    pub const ALL: [MaterialType; 2] = [MaterialType::Fluid, MaterialType::Solid];
    pub fn name(self) -> &'static str {
        match self {
            MaterialType::Fluid => "Fluid",
            MaterialType::Solid => "Solid",
        }
    }
    /// The second part of a material reference, and the saved `type`.
    pub fn key(self) -> &'static str {
        match self {
            MaterialType::Fluid => "fluid",
            MaterialType::Solid => "solid",
        }
    }
}

/// One value of a Default solid, as its source table gives it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolidValue {
    pub value: f64,
    /// The source's key in docs/materials/default-solids.md ("M", "H698").
    pub source: String,
    /// Words beside the value in the table ("at 25 °C").
    pub qualifier: String,
    /// More words in the source's brackets ("G-10 data").
    pub source_note: String,
    /// The value is to be cross-checked before release.
    pub check: bool,
    /// The table's cell, as written.
    pub text: String,
    /// The source's item the cell names, where its link needs one (a
    /// Wikidata item, "Q758"); empty otherwise. Library data only: a Local
    /// copy has none ([`Material::local_copy`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub item: String,
    /// The link to the value's source. Library data only, like `item`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
}

/// A solid's constant properties at about 20 °C, in SI units. Only the
/// density is required; a value the source table lacks stays `None`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Solid {
    pub number: u32,
    pub id: String,
    pub name: String,
    pub group: String,
    pub grade: String,
    pub density_kg_m3: SolidValue,
    pub conductivity_w_m_k: Option<SolidValue>,
    pub specific_heat_j_kg_k: Option<SolidValue>,
    pub notes: String,
    pub check: bool,
    /// The sources its values cite, by key: the citation and licence.
    #[serde(default)]
    pub sources: BTreeMap<String, SolidSource>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolidSource {
    /// The full citation.
    pub source: String,
    /// Its link; "{item}" stands for the item a value names. Library data
    /// only: a Local copy has none ([`Material::local_copy`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link: String,
    pub licence: String,
}

/// The generated Default solid table.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SolidTable {
    schema_version: u32,
    #[allow(dead_code)]
    generated_from: String,
    #[allow(dead_code)]
    generator: String,
    #[allow(dead_code)]
    temperature_note: String,
    sources: BTreeMap<String, SolidSource>,
    solids: Vec<Solid>,
}

/// What a material holds: a fluid's tabulated data or a solid's values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum MaterialData {
    Fluid(Definition),
    Solid(Box<Solid>),
}

/// One material record: a library's, or a study's Local copy of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    /// "default/fluid/water", "default/solid/<id>".
    pub reference: String,
    pub library: Library,
    pub name: String,
    pub data: MaterialData,
}

/// How a Local copy is saved, under its reference.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LocalCopy {
    library: Library,
    name: String,
    #[serde(flatten)]
    data: MaterialData,
}

impl Material {
    /// The study's Local copy of this material: its values and its own
    /// `source` text, without the library's citations and links (a fluid's
    /// `sources`, a solid value's `item` and `url`, a source's `link`).
    /// Those are looked up in the library by reference ([`lookup`]) when
    /// shown, so a study saved now keeps the Local copy format earlier
    /// builds read: they refuse unknown fields and would drop the copy,
    /// leaving its bodies Unassigned.
    pub fn local_copy(&self) -> Material {
        let mut copy = self.clone();
        match &mut copy.data {
            MaterialData::Fluid(d) => d.sources.clear(),
            MaterialData::Solid(s) => {
                for v in std::iter::once(&mut s.density_kg_m3)
                    .chain(s.conductivity_w_m_k.as_mut())
                    .chain(s.specific_heat_j_kg_k.as_mut())
                {
                    v.item.clear();
                    v.url.clear();
                }
                for source in s.sources.values_mut() {
                    source.link.clear();
                }
            }
        }
        copy
    }

    pub fn kind(&self) -> MaterialType {
        match self.data {
            MaterialData::Fluid(_) => MaterialType::Fluid,
            MaterialData::Solid(_) => MaterialType::Solid,
        }
    }
    pub fn fluid(&self) -> Option<&Definition> {
        match &self.data {
            MaterialData::Fluid(d) => Some(d),
            MaterialData::Solid(_) => None,
        }
    }
    pub fn solid(&self) -> Option<&Solid> {
        match &self.data {
            MaterialData::Solid(s) => Some(s.as_ref()),
            MaterialData::Fluid(_) => None,
        }
    }
    /// A fluid's properties at the Environment temperature, taken at the
    /// nearest end of its data outside it.
    pub fn fluid_at(&self, environment_k: f64) -> Option<anyhow::Result<Snapshot>> {
        self.fluid().map(|d| d.evaluate_clamped(environment_k))
    }
    /// Where the Environment temperature lies outside a fluid's data: the
    /// data's ends and the temperature its properties are taken at.
    pub fn outside_data(&self, environment_k: f64) -> Option<OutsideData> {
        let (low_k, high_k) = self.fluid()?.data_range_k()?;
        if (low_k..=high_k).contains(&environment_k) || !environment_k.is_finite() {
            return None;
        }
        Some(OutsideData {
            name: self.name.clone(),
            environment_k,
            low_k,
            high_k,
            used_k: environment_k.clamp(low_k, high_k),
        })
    }
    /// The same record as `other` once both are saved: the same library,
    /// name and values (numbers compared as a document reads them back,
    /// so a Local copy read from a document equals the library's).
    pub fn same_record(&self, other: &Material) -> bool {
        // As saved: without the library's citations, which a Local copy
        // does not hold ([`Material::local_copy`]).
        let saved = |m: &Material| {
            let copy = LocalCopy {
                library: m.library,
                name: m.name.clone(),
                data: m.local_copy().data,
            };
            serde_json::to_string(&copy)
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                .and_then(|value| serde_json::to_string(&value).ok())
        };
        self.reference == other.reference && saved(self) == saved(other)
    }
    /// The saved Local copy is consistent and in bounds.
    /// The record is well formed: its reference matches its library and
    /// type, its texts are of a readable length and its data is valid.
    pub fn check(&self) -> bool {
        let short = |s: &str| s.chars().count() <= MAX_TEXT;
        let parts: Vec<&str> = self.reference.split('/').collect();
        let reference_ok = self.reference.chars().count() <= MAX_KEY
            && parts.len() == 3
            && parts[0] == self.library.key()
            && parts[1] == self.kind().key()
            && !parts[2].is_empty();
        if !reference_ok || self.name.trim().is_empty() || !short(&self.name) {
            return false;
        }
        match &self.data {
            MaterialData::Fluid(d) => {
                d.samples.len() <= MAX_SAMPLES
                    && [
                        &d.id,
                        &d.composition,
                        &d.source,
                        &d.redistribution,
                        &d.phase,
                    ]
                    .iter()
                    .all(|s| short(s))
                    && d.sources.len() <= MAX_SOURCES
                    && d.sources.iter().all(|s| s.texts().all(short))
                    && d.validate().is_ok()
            }
            MaterialData::Solid(s) => {
                let value_ok = |v: &SolidValue| {
                    v.value.is_finite()
                        && v.value > 0.0
                        && [
                            &v.source,
                            &v.qualifier,
                            &v.source_note,
                            &v.text,
                            &v.item,
                            &v.url,
                        ]
                        .iter()
                        .all(|t| short(t))
                };
                value_ok(&s.density_kg_m3)
                    && s.conductivity_w_m_k.as_ref().is_none_or(value_ok)
                    && s.specific_heat_j_kg_k.as_ref().is_none_or(value_ok)
                    && [&s.id, &s.name, &s.group, &s.grade, &s.notes]
                        .iter()
                        .all(|t| short(t))
                    && s.sources.len() <= 16
                    && s.sources.iter().all(|(k, v)| {
                        short(k) && short(&v.source) && short(&v.link) && short(&v.licence)
                    })
            }
        }
    }
}

/// A fluid whose data does not reach the Environment temperature.
#[derive(Clone, Debug, PartialEq)]
pub struct OutsideData {
    pub name: String,
    pub environment_k: f64,
    pub low_k: f64,
    pub high_k: f64,
    /// The nearest end of the data, where the properties are taken.
    pub used_k: f64,
}

/// The fluid the Edit material dialog offers first: Water, the default
/// fluid, though the Default library lists Gas first.
pub const FIRST_FLUID: &str = "water";

/// The name shown for built-in fluid `id`, or the id itself.
pub fn fluid_name(id: &str) -> &str {
    crate::default_fluids::find(id).map_or(id, |fluid| fluid.name.as_str())
}

/// The group a material is listed under: a Default fluid's group ("Gas",
/// "Water and solutions", …, [`crate::default_fluids::GROUPS`]); None for
/// solids and My Materials.
pub fn group(material: &Material) -> Option<&'static str> {
    if material.library != Library::Default || material.kind() != MaterialType::Fluid {
        return None;
    }
    let id = material.reference.rsplit('/').next()?;
    crate::default_fluids::find(id).map(|fluid| fluid.group.as_str())
}

/// `materials` in runs under their [`group`], in list order: (group,
/// materials). The Default library lists its fluids group by group, so
/// each group is one run.
pub fn grouped(materials: &[Material]) -> Vec<(Option<&'static str>, Vec<&Material>)> {
    let mut out: Vec<(Option<&'static str>, Vec<&Material>)> = Vec::new();
    for material in materials {
        let group = group(material);
        match out.last_mut() {
            Some((last, run)) if *last == group => run.push(material),
            _ => out.push((group, vec![material])),
        }
    }
    out
}

/// The material Edit material offers when the bodies have none: Water for
/// the Default fluids, else the first in the list.
pub fn first_choice(library: Library, kind: MaterialType) -> Option<String> {
    let list = materials(library, kind);
    let water = reference(library, kind, FIRST_FLUID);
    list.iter()
        .find(|m| m.reference == water)
        .or(list.first())
        .map(|m| m.reference.clone())
}

/// The reference of a library material.
pub fn reference(library: Library, kind: MaterialType, id: &str) -> String {
    format!("{}/{}/{id}", library.key(), kind.key())
}

/// The Default library, in the order the dialog lists it: the Default
/// fluids group by group, then the Default solids in table order.
pub fn default_library() -> &'static [Material] {
    static DEFAULT: std::sync::OnceLock<Vec<Material>> = std::sync::OnceLock::new();
    DEFAULT.get_or_init(|| {
        let mut out = Vec::new();
        // The Default fluids group by group (docs/materials/default-fluids.md).
        let fluids = crate::default_fluids::GROUPS.iter().flat_map(|group| {
            crate::default_fluids::fluids()
                .iter()
                .filter(move |fluid| fluid.group == *group)
        });
        for fluid in fluids {
            let definition = crate::materials::builtin(&fluid.id).expect("built-in fluid");
            out.push(Material {
                reference: reference(Library::Default, MaterialType::Fluid, &fluid.id),
                library: Library::Default,
                name: fluid.name.clone(),
                data: MaterialData::Fluid(definition),
            });
        }
        let table: SolidTable =
            serde_json::from_str(include_str!("../data/solids/default-solids.json"))
                .expect("generated solid table");
        assert_eq!(table.schema_version, 1, "solid table schema");
        for mut solid in table.solids {
            let cited = [
                Some(&solid.density_kg_m3),
                solid.conductivity_w_m_k.as_ref(),
                solid.specific_heat_j_kg_k.as_ref(),
            ]
            .into_iter()
            .flatten()
            .map(|v| v.source.clone())
            .collect::<Vec<_>>();
            for key in cited {
                if let Some(source) = table.sources.get(&key) {
                    solid.sources.insert(key, source.clone());
                }
            }
            out.push(Material {
                reference: reference(Library::Default, MaterialType::Solid, &solid.id),
                library: Library::Default,
                name: solid.name.clone(),
                data: MaterialData::Solid(Box::new(solid)),
            });
        }
        out
    })
}

thread_local! {
    /// My Materials as the window loaded it ([`crate::my_materials`]),
    /// for the thread that draws the window: the dialogs list it and
    /// [`lookup`] finds it. Empty until it is set.
    static MY_MATERIALS: std::cell::RefCell<Vec<Material>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Set what My Materials holds on this thread (the window's), in list
/// order.
pub fn set_my_materials(materials: Vec<Material>) {
    MY_MATERIALS.with_borrow_mut(|m| *m = materials);
}

/// The materials of `library` of `kind`, in list order.
pub fn materials(library: Library, kind: MaterialType) -> Vec<Material> {
    match library {
        Library::Default => default_library()
            .iter()
            .filter(|m| m.kind() == kind)
            .map(edited)
            .collect(),
        Library::MyMaterials => {
            MY_MATERIALS.with_borrow(|my| my.iter().filter(|m| m.kind() == kind).cloned().collect())
        }
    }
}

/// A library material by reference: Default's, or My Materials'.
pub fn lookup(reference: &str) -> Option<Material> {
    default_library()
        .iter()
        .find(|m| m.reference == reference)
        .map(edited)
        .or_else(|| {
            MY_MATERIALS.with_borrow(|my| my.iter().find(|m| m.reference == reference).cloned())
        })
}

/// Tests: a change to every library material, as a library update would.
#[cfg(any(test, feature = "gui-tests"))]
pub type LibraryEdit = Box<dyn Fn(&mut Material)>;

#[cfg(any(test, feature = "gui-tests"))]
thread_local! {
    static LIBRARY_EDIT: std::cell::RefCell<Option<LibraryEdit>> =
        const { std::cell::RefCell::new(None) };
}

/// Tests: change what the library holds on this thread (as an update of
/// the library would), or put it back with `None`.
#[cfg(any(test, feature = "gui-tests"))]
pub fn edit_library_for_tests(edit: Option<LibraryEdit>) {
    LIBRARY_EDIT.with_borrow_mut(|e| *e = edit);
}

fn edited(material: &Material) -> Material {
    #[allow(unused_mut)]
    let mut material = material.clone();
    #[cfg(any(test, feature = "gui-tests"))]
    LIBRARY_EDIT.with_borrow(|edit| {
        if let Some(edit) = edit {
            edit(&mut material);
        }
    });
    material
}

/// The reference pressure and temperature of a Scenario, at which material
/// properties are worked out and held fixed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Environment {
    /// Absolute pressure, Pa.
    pub pressure_pa: f64,
    pub temperature_k: f64,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            pressure_pa: DEFAULT_PRESSURE_PA,
            temperature_k: DEFAULT_TEMPERATURE_K,
        }
    }
}

impl Environment {
    /// Both values are physical and in range.
    pub fn valid(&self) -> bool {
        self.pressure_pa.is_finite()
            && self.pressure_pa > 0.0
            && self.pressure_pa <= MAX_PRESSURE_PA
            && self.temperature_k.is_finite()
            && self.temperature_k > 0.0
            && self.temperature_k <= MAX_TEMPERATURE_K
    }
}

/// The materials of a Scenario: the Environment, each body's material and
/// the Local copies they use.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StudyMaterials {
    pub environment: Environment,
    /// Body key text → material reference.
    assignments: BTreeMap<String, String>,
    /// Material reference → Local copy.
    local: BTreeMap<String, Material>,
}

/// What [`StudyMaterials::assign`] changed beyond the bodies asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Assigned {
    /// Other bodies that had another fluid and now have this one: one
    /// fluid per Scenario.
    pub also: Vec<String>,
}

impl StudyMaterials {
    /// The Default Environment at `temperature_k`, nothing assigned.
    pub fn at(temperature_k: f64) -> Self {
        Self {
            environment: Environment {
                temperature_k,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// The material assigned to body `key`, from the study's Local copy.
    pub fn material_of(&self, key: &str) -> Option<&Material> {
        self.local.get(self.assignments.get(key)?)
    }

    /// The reference assigned to body `key`.
    pub fn reference_of(&self, key: &str) -> Option<&str> {
        self.assignments.get(key).map(String::as_str)
    }

    /// The study's Local copy of `reference`.
    pub fn local(&self, reference: &str) -> Option<&Material> {
        self.local.get(reference)
    }

    /// Every Local copy, by reference.
    pub fn locals(&self) -> impl Iterator<Item = &Material> {
        self.local.values()
    }

    /// Every assignment: body key text and reference.
    pub fn assignments(&self) -> impl Iterator<Item = (&str, &str)> {
        self.assignments
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// The Scenario's fluid: the one fluid assigned to its fluid bodies.
    pub fn scenario_fluid(&self) -> Option<&Material> {
        self.assignments
            .values()
            .filter_map(|r| self.local.get(r))
            .find(|m| m.kind() == MaterialType::Fluid)
    }

    /// The fluid bodies among `keys`.
    pub fn fluid_bodies<'a>(&self, keys: &'a [String]) -> Vec<&'a String> {
        keys.iter()
            .filter(|k| {
                self.material_of(k)
                    .is_some_and(|m| m.kind() == MaterialType::Fluid)
            })
            .collect()
    }

    /// The bodies among `keys` with no material.
    pub fn unassigned<'a>(&self, keys: &'a [String]) -> Vec<&'a String> {
        keys.iter()
            .filter(|k| self.material_of(k).is_none())
            .collect()
    }

    /// The bodies of `all`, other than `keys`, that assigning `chosen` to
    /// `keys` would move to it too: those with another fluid.
    pub fn would_reassign(
        &self,
        chosen: &Material,
        keys: &[String],
        all: &[String],
    ) -> Vec<String> {
        if chosen.kind() != MaterialType::Fluid {
            return Vec::new();
        }
        let chosen = chosen.reference.as_str();
        all.iter()
            .filter(|k| !keys.contains(k))
            .filter(|k| {
                self.material_of(k)
                    .is_some_and(|m| m.kind() == MaterialType::Fluid && m.reference != chosen)
            })
            .cloned()
            .collect()
    }

    /// Assign `material` to the bodies `keys`, keeping (or making) the
    /// study's Local copy of it. A fluid also goes to every other body that
    /// had another fluid, as a Scenario has one fluid. Local copies no body
    /// uses any more are dropped. An existing Local copy is kept as it is:
    /// the study's values never change because a library did.
    pub fn assign(&mut self, keys: &[String], material: &Material) -> Assigned {
        let mut also = Vec::new();
        if material.kind() == MaterialType::Fluid {
            for (key, reference) in self.assignments.iter_mut() {
                let other_fluid = self
                    .local
                    .get(reference.as_str())
                    .is_some_and(|m| m.kind() == MaterialType::Fluid);
                if other_fluid && *reference != material.reference && !keys.contains(key) {
                    *reference = material.reference.clone();
                    also.push(key.clone());
                }
            }
        }
        for key in keys {
            if key.is_empty() || key.chars().count() > MAX_KEY {
                continue;
            }
            if !self.assignments.contains_key(key) && self.assignments.len() >= MAX_ASSIGNMENTS {
                continue;
            }
            self.assignments
                .insert(key.clone(), material.reference.clone());
        }
        self.local
            .entry(material.reference.clone())
            .or_insert_with(|| material.local_copy());
        self.drop_unused();
        Assigned { also }
    }

    /// Replace the study's Local copy of `material` (same reference) with
    /// it: the library's newer version, taken on the user's Apply. Returns
    /// whether the study had a Local copy that differed.
    pub fn take_version(&mut self, material: &Material) -> bool {
        match self.local.get_mut(&material.reference) {
            Some(copy) if !copy.same_record(material) => {
                *copy = material.local_copy();
                true
            }
            _ => false,
        }
    }

    /// Move the material of body `from` to the bodies `to` that have none
    /// (a body's own assignment is kept), and forget `from`: a study saved
    /// before bodies were pieces (#147) assigned the whole model's
    /// material to `body`, which has no row once the model reads as
    /// several bodies. All or nothing: false, changing nothing, when
    /// `from` has no material, `to` is empty or not every body fits under
    /// [`MAX_ASSIGNMENTS`].
    pub fn migrate_key(&mut self, from: &str, to: &[String]) -> bool {
        let Some(reference) = self.assignments.get(from).cloned() else {
            return false;
        };
        let added = to
            .iter()
            .filter(|k| !self.assignments.contains_key(k.as_str()))
            .count();
        let fits = to
            .iter()
            .all(|k| !k.is_empty() && k.chars().count() <= MAX_KEY);
        if to.is_empty() || !fits || self.assignments.len() - 1 + added > MAX_ASSIGNMENTS {
            return false;
        }
        self.assignments.remove(from);
        for key in to {
            self.assignments
                .entry(key.clone())
                .or_insert_with(|| reference.clone());
        }
        self.drop_unused();
        true
    }

    /// Unassign every body whose key `of` picks, keeping the others and the
    /// Local copies they use: #176's renumbered bodies, whose saved
    /// `body:N` may name another body now. Returns whether any was.
    pub fn unassign_where(&mut self, of: impl Fn(&str) -> bool) -> bool {
        let before = self.assignments.len();
        self.assignments.retain(|key, _| !of(key));
        let changed = self.assignments.len() != before;
        if changed {
            self.drop_unused();
        }
        changed
    }

    /// Forget Local copies no assignment uses.
    fn drop_unused(&mut self) {
        let used: std::collections::BTreeSet<&String> = self.assignments.values().collect();
        self.local.retain(|r, _| used.contains(r));
    }

    /// The saved form, the setup's `materials` entry.
    pub fn value(&self) -> Value {
        let local: serde_json::Map<String, Value> = self
            .local
            .iter()
            .map(|(r, m)| {
                let copy = LocalCopy {
                    library: m.library,
                    name: m.name.clone(),
                    data: m.local_copy().data,
                };
                (r.clone(), serde_json::to_value(copy).unwrap_or(Value::Null))
            })
            .collect();
        json!({
            "version": VERSION,
            "environment": {
                "pressure_pa": self.environment.pressure_pa,
                "temperature_k": self.environment.temperature_k,
            },
            "assignments": self.assignments,
            "local": local,
        })
    }

    /// Reads the saved form. A newer version is ignored (nothing
    /// assigned); an Environment out of range takes the default; a damaged
    /// or over-long Local copy is skipped, and so is an assignment whose
    /// Local copy is missing (that body is Unassigned). Of several fluids,
    /// the first body's (in key order) is kept and the other bodies are
    /// Unassigned. Never reads a library.
    pub fn from_value(value: &Value) -> Self {
        let mut out = Self::default();
        if value["version"].as_u64().is_some_and(|v| v > VERSION) {
            return out;
        }
        let environment = Environment {
            pressure_pa: value["environment"]["pressure_pa"]
                .as_f64()
                .unwrap_or(DEFAULT_PRESSURE_PA),
            temperature_k: value["environment"]["temperature_k"]
                .as_f64()
                .unwrap_or(DEFAULT_TEMPERATURE_K),
        };
        if environment.valid() {
            out.environment = environment;
        }
        if let Some(local) = value["local"].as_object() {
            for (reference, copy) in local.iter().take(MAX_LOCAL) {
                let Ok(copy) = serde_json::from_value::<LocalCopy>(copy.clone()) else {
                    continue;
                };
                let material = Material {
                    reference: reference.clone(),
                    library: copy.library,
                    name: copy.name,
                    data: copy.data,
                }
                .local_copy();
                if material.check() {
                    out.local.insert(reference.clone(), material);
                }
            }
        }
        let mut fluid: Option<String> = None;
        if let Some(assignments) = value["assignments"].as_object() {
            for (key, reference) in assignments {
                if out.assignments.len() >= MAX_ASSIGNMENTS {
                    break;
                }
                let Some(reference) = reference.as_str() else {
                    continue;
                };
                if key.is_empty() || key.chars().count() > MAX_KEY {
                    continue;
                }
                let Some(material) = out.local.get(reference) else {
                    continue;
                };
                if material.kind() == MaterialType::Fluid {
                    match &fluid {
                        Some(first) if first != reference => continue,
                        _ => fluid = Some(reference.to_owned()),
                    }
                }
                out.assignments.insert(key.clone(), reference.to_owned());
            }
        }
        out.drop_unused();
        out
    }

    /// A setup saved before materials were assigned: its `fluid` goes to
    /// the bodies `fluid_keys`, from the Default library, and its
    /// `temperature` is the Environment temperature.
    pub fn from_legacy(
        fluid: Option<&str>,
        temperature_k: Option<f64>,
        fluid_keys: &[String],
    ) -> Self {
        let mut out = Self::default();
        if let Some(t) = temperature_k {
            let environment = Environment {
                temperature_k: t,
                ..Default::default()
            };
            if environment.valid() {
                out.environment = environment;
            }
        }
        let reference = reference(
            Library::Default,
            MaterialType::Fluid,
            fluid.unwrap_or("water"),
        );
        if let Some(material) = lookup(&reference) {
            out.assign(fluid_keys, &material);
        }
        out
    }

    /// The Scenario fluid's library id ("water"), as the setup's older
    /// `fluid` entry saves it.
    pub fn legacy_fluid_id(&self) -> Option<&str> {
        self.scenario_fluid()
            .and_then(Material::fluid)
            .map(|d| d.id.as_str())
    }
}

#[cfg(test)]
#[path = "material_library_tests.rs"]
mod tests;
