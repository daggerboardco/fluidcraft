//! Supported single-phase box / external-solid setup, shared by native and CLI.
use crate::meshing::BoundingBox;
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    pub envelope_min: [f64; 3],
    pub envelope_max: [f64; 3],
    /// Retained exterior fluid point in metres, not a solid-interior selector.
    pub fluid_point: [f64; 3],
    pub cell_size: f64,
    pub inlet_velocity: [f64; 3],
    /// The outlet's static gage pressure in Pa, relative to the Scenario's
    /// Environment pressure. `0/p` gets it as p/ρ ([`crate::pressure`]);
    /// older saved forms held that kinematic value as `outlet_pressure`.
    #[serde(default)]
    pub outlet_pressure_pa: f64,
    /// Internal flow (docs/adr/0002): mesh the inside of a named-region Fluid
    /// region STL instead of a box. The box fields above are then unused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub internal: Option<crate::internal_flow::InternalFlow>,
    /// Shapes in the Flow box meshed with smaller cells (#129). Saved only
    /// when there are any, so a setup without them is written as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refinement_regions: Vec<RefinementRegion>,
    /// The External volume's side groups (#159), each Slip/Symmetry
    /// unless a wall is chosen (docs/adr/0026). Saved only when one is a
    /// wall, so a setup without them is Slip on every side.
    #[serde(default, skip_serializing_if = "OuterFaces::is_default")]
    pub outer_faces: OuterFaces,
}
/// The condition on each side group of the External volume (#159): the
/// generated box's faces other than the inlet and the outlet, which keep
/// theirs. A group left out is Slip/Symmetry (docs/adr/0026); one given,
/// even as `slip`, is remembered as given, so Internal flow can refuse it
/// (#157 story 25). Interim: once the External volume is a part (#17),
/// these are conditions on its faces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct OuterFaces {
    /// [`SideGroup::Lower`].
    #[serde(skip_serializing_if = "is_slip")]
    pub lower: Option<Side>,
    /// [`SideGroup::Upper`].
    #[serde(skip_serializing_if = "is_slip")]
    pub upper: Option<Side>,
    /// [`SideGroup::Sides`].
    #[serde(skip_serializing_if = "is_slip")]
    pub sides: Option<Side>,
}
/// A side group of the generated box: its key in the setup JSON, the box
/// faces it holds and their patch. The box's inlet is at x minimum and its
/// outlet at x maximum; z is up (gravity is −Z), so the ground under a body
/// is the z-minimum face, one of [`SideGroup::Sides`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideGroup {
    /// The y-minimum face, patch `lowerWall`.
    Lower,
    /// The y-maximum face, patch `upperWall`.
    Upper,
    /// The z-minimum and z-maximum faces, patch `sideWalls`.
    Sides,
}
impl SideGroup {
    pub const ALL: [Self; 3] = [Self::Lower, Self::Upper, Self::Sides];
    /// The group's key in `outer_faces`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Lower => "lower",
            Self::Upper => "upper",
            Self::Sides => "sides",
        }
    }
    /// The group's patch in the generated box.
    pub fn patch(self) -> &'static str {
        match self {
            Self::Lower => "lowerWall",
            Self::Upper => "upperWall",
            Self::Sides => "sideWalls",
        }
    }
}
/// The generated box's patches: the inlet, the outlet and each side group's.
pub const BOX_PATCHES: [&str; 5] = ["inlet", "outlet", "lowerWall", "upperWall", "sideWalls"];
/// Why Internal flow refuses outer faces (#157 story 25).
pub const INTERNAL_FLOW_OUTER_FACES: &str = "Outer faces belong to External flow's External volume; Internal flow has none, so remove `outer_faces` from the setup and set its surfaces' Boundary conditions instead";
/// A side group's condition: Slip/Symmetry (docs/adr/0010) or a no-slip
/// wall.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// Slip/Symmetry: no friction and no flow through the face.
    #[default]
    Slip,
    /// A no-slip wall.
    Wall,
}
/// A field file of an External flow case, for the condition a side group
/// gets in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseField {
    U,
    P,
    Nut,
    NuTilda,
}
/// A group left out or given as Slip/Symmetry: saved as nothing.
fn is_slip(side: &Option<Side>) -> bool {
    side.unwrap_or_default() == Side::Slip
}
impl Side {
    /// What this side's patch gets in `field`, inside its braces: Slip is
    /// OpenFOAM's `slip` for velocity and zero gradient for the others, as
    /// Internal flow's Slip/Symmetry (docs/adr/0010); a wall is no-slip
    /// with the conditions the box's walls had before #159.
    pub fn condition(self, field: CaseField) -> &'static str {
        match (self, field) {
            (Self::Slip, CaseField::U) => "type slip;",
            (Self::Wall, CaseField::U) => "type noSlip;",
            (Self::Wall, CaseField::NuTilda) => "type fixedValue; value uniform 1e-05;",
            (_, CaseField::P | CaseField::Nut | CaseField::NuTilda) => "type zeroGradient;",
        }
    }
}
impl OuterFaces {
    /// Slip/Symmetry on every side group, as with none given: nothing is
    /// saved.
    pub fn is_default(&self) -> bool {
        SideGroup::ALL.iter().all(|&g| self.side(g) == Side::Slip)
    }
    /// Whether any side group is given, even as Slip/Symmetry.
    pub fn any_given(&self) -> bool {
        SideGroup::ALL.iter().any(|&g| self.given(g).is_some())
    }
    /// `group`'s condition as given, `None` when left out.
    pub fn given(&self, group: SideGroup) -> Option<Side> {
        match group {
            SideGroup::Lower => self.lower,
            SideGroup::Upper => self.upper,
            SideGroup::Sides => self.sides,
        }
    }
    /// `group`'s condition: Slip/Symmetry unless a wall is given.
    pub fn side(&self, group: SideGroup) -> Side {
        self.given(group).unwrap_or_default()
    }
    fn slot(&mut self, group: SideGroup) -> &mut Option<Side> {
        match group {
            SideGroup::Lower => &mut self.lower,
            SideGroup::Upper => &mut self.upper,
            SideGroup::Sides => &mut self.sides,
        }
    }
    /// Each side group's patch in the generated box, with its condition.
    pub fn patches(&self) -> [(&'static str, Side); 3] {
        SideGroup::ALL.map(|g| (g.patch(), self.side(g)))
    }
}
impl<'de> Deserialize<'de> for OuterFaces {
    /// A group named twice, or one that is not a side group, is refused
    /// with its name; the inlet and outlet are named as not choosable.
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::{Error, MapAccess, Visitor};
        struct Faces;
        impl<'de> Visitor<'de> for Faces {
            type Value = OuterFaces;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("Outer faces: the External volume's side groups (lower, upper, sides)")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<OuterFaces, A::Error> {
                let mut faces = OuterFaces::default();
                while let Some(key) = map.next_key::<String>()? {
                    let group = match SideGroup::ALL.into_iter().find(|g| g.key() == key) {
                        Some(group) => group,
                        None if key == "inlet" || key == "outlet" => {
                            return Err(A::Error::custom(format!(
                                "Outer faces: the {key} keeps its condition and can't be chosen; only lower, upper and sides can"
                            )))
                        }
                        None => {
                            return Err(A::Error::custom(format!(
                                "Outer faces: unknown side group `{key}`, expected `lower`, `upper` or `sides`"
                            )))
                        }
                    };
                    let name = group.key();
                    if faces.given(group).is_some() {
                        return Err(A::Error::custom(format!(
                            "Outer faces: `{name}` is given twice"
                        )));
                    }
                    *faces.slot(group) = Some(map.next_value().map_err(|e: A::Error| {
                        A::Error::custom(format!("Outer faces `{name}`: {e}"))
                    })?);
                }
                Ok(faces)
            }
        }
        d.deserialize_map(Faces)
    }
}
/// A refinement region (#129): a shape in the Flow box whose cells are
/// made finer, never coarser, than the base cell size. Lengths in metres.
/// In JSON the shape is a `"shape"` key beside the shape's dimensions:
/// `{"name": "wake", "shape": "box", "min": [..], "max": [..], "cell_size": ..}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "lowercase", deny_unknown_fields)]
pub enum RefinementRegion {
    /// A box by two opposite corners, `min` below `max` on every axis.
    Box {
        name: String,
        min: [f64; 3],
        max: [f64; 3],
        cell_size: f64,
    },
}
/// The most halving steps a refinement region may ask for. A technical
/// bound, not a product limit: OpenFOAM 14's snappyHexMesh reads a level as
/// a 32-bit label and its layer addition works out a refined cell's edge
/// as `edge0Len/(1<<level)` with a 32-bit int
/// (`snappyLayerDriver.C`), which holds levels up to 30. Beyond it the
/// written level would be wrong or, from a saturated conversion, not a
/// number the mesher reads at all.
const MAX_LEVEL: u32 = 30;
impl RefinementRegion {
    pub fn name(&self) -> &str {
        match self {
            Self::Box { name, .. } => name,
        }
    }
    /// The cell size asked for, in metres; the mesh gets the nearest
    /// halving step of the base cell size ([`Self::level`]).
    pub fn cell_size(&self) -> f64 {
        match self {
            Self::Box { cell_size, .. } => *cell_size,
        }
    }
    /// The number of times the base cell size `base` is halved to give this
    /// region's cells: the nearest whole number of halvings, at least one,
    /// as the mesher refines in halving steps (docs/adr/0012). A size
    /// between one step and the base size is one step.
    pub fn level(&self, base: f64) -> u32 {
        ((base / self.cell_size()).log2().round() as u32).max(1)
    }
    fn bounds(&self) -> BoundingBox {
        match self {
            Self::Box { min, max, .. } => BoundingBox {
                min: *min,
                max: *max,
            },
        }
    }
    /// Every length of this region, by name: its corners and cell size.
    pub fn lengths_mut(&mut self) -> Vec<(&'static str, &mut f64)> {
        const NAMES: [[&str; 3]; 2] = [["min.x", "min.y", "min.z"], ["max.x", "max.y", "max.z"]];
        match self {
            Self::Box {
                min,
                max,
                cell_size,
                ..
            } => {
                let mut lengths: Vec<_> = (NAMES.iter().zip([min, max]))
                    .flat_map(|(names, point)| names.iter().copied().zip(point.iter_mut()))
                    .collect();
                lengths.push(("cell_size", cell_size));
                lengths
            }
        }
    }
    /// This region with every length multiplied by `factor`.
    fn scaled(&self, factor: f64) -> Self {
        match self {
            Self::Box {
                name,
                min,
                max,
                cell_size,
            } => Self::Box {
                name: name.clone(),
                min: min.map(|v| v * factor),
                max: max.map(|v| v * factor),
                cell_size: cell_size * factor,
            },
        }
    }
    /// Refuse what can't be meshed as asked, in the Flow box `envelope`
    /// with the base cell size `base`.
    fn validate(&self, envelope: &BoundingBox, base: f64) -> Result<()> {
        let name = self.name();
        ensure!(!name.is_empty(), "Every refinement region needs a name");
        ensure!(
            name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            "Refinement region {name:?}: a name may hold only letters (A to Z), digits and underscores"
        );
        let Self::Box { min, max, .. } = self;
        ensure!(
            min.iter().chain(max).all(|v| v.is_finite()) && self.cell_size().is_finite(),
            "Refinement region {name:?}: every value must be a finite number"
        );
        ensure!(
            (0..3).all(|i| min[i] < max[i]),
            "Refinement region {name:?}: the box's minimum corner must be below its maximum corner on every axis"
        );
        let bounds = self.bounds();
        ensure!(
            (0..3).all(|i| bounds.min[i] < envelope.max[i] && bounds.max[i] > envelope.min[i]),
            "Refinement region {name:?} lies outside the External volume; move it so that it overlaps the External volume"
        );
        // TODO(#132): name the study's Unit system here once the app edits
        // regions; the command line takes metres.
        ensure!(
            self.cell_size() > 0. && self.cell_size() < base,
            "Refinement region {name:?}: its cell size must be smaller than the base cell size ({base} m); a region can only make the mesh finer"
        );
        let finest = base / 2f64.powi(MAX_LEVEL as i32);
        ensure!(
            self.level(base) <= MAX_LEVEL,
            "Refinement region {name:?}: its cell size is too small; the mesher can halve the base cell size at most {MAX_LEVEL} times, to {finest:.3e} m"
        );
        Ok(())
    }
    /// The name of the region's shape in the mesher's settings: prefixed,
    /// so it can't be the model's surface or the case's own box.
    pub(crate) fn entry(&self) -> String {
        format!("region_{}", self.name())
    }
}
impl Default for Setup {
    fn default() -> Self {
        Self {
            envelope_min: [0.; 3],
            envelope_max: [1.; 3],
            fluid_point: [0.05; 3],
            cell_size: 0.1,
            inlet_velocity: [0.1, 0., 0.],
            outlet_pressure_pa: 0.,
            internal: None,
            refinement_regions: Vec::new(),
            outer_faces: OuterFaces::default(),
        }
    }
}
impl Setup {
    /// This setup with every length multiplied by `factor`: Model unit…
    /// with the setup resized makes the model and every length set for it
    /// grow or shrink together. Velocities and
    /// pressures are not lengths and are kept.
    pub fn scaled(&self, factor: f64) -> Self {
        let mut setup = self.clone();
        for (_, value) in setup.box_lengths_mut() {
            *value *= factor;
        }
        setup.internal = self.internal.as_ref().map(|flow| flow.scaled(factor));
        setup.refinement_regions = (self.refinement_regions.iter())
            .map(|region| region.scaled(factor))
            .collect();
        setup
    }
    /// Every length of the box setup, by name; the internal flow's are
    /// [`crate::internal_flow::InternalFlow::lengths_mut`].
    pub fn box_lengths_mut(&mut self) -> Vec<(&'static str, &mut f64)> {
        const NAMES: [[&str; 3]; 3] = [
            ["envelope_min.x", "envelope_min.y", "envelope_min.z"],
            ["envelope_max.x", "envelope_max.y", "envelope_max.z"],
            ["fluid_point.x", "fluid_point.y", "fluid_point.z"],
        ];
        let points = [
            &mut self.envelope_min,
            &mut self.envelope_max,
            &mut self.fluid_point,
        ];
        let mut lengths: Vec<_> = (NAMES.iter().zip(points))
            .flat_map(|(names, point)| names.iter().copied().zip(point.iter_mut()))
            .collect();
        lengths.push(("cell_size", &mut self.cell_size));
        lengths
    }
    pub fn envelope(&self) -> BoundingBox {
        BoundingBox {
            min: self.envelope_min,
            max: self.envelope_max,
        }
    }
    pub fn validate(&self, solid: Option<BoundingBox>) -> Result<()> {
        if let Some(internal) = &self.internal {
            ensure!(
                self.refinement_regions.is_empty(),
                "Refinement regions are not available for Internal flow yet; remove them from the setup"
            );
            ensure!(!self.outer_faces.any_given(), INTERNAL_FLOW_OUTER_FACES);
            // The fluid region's own regions are checked when its STL is read.
            return internal.validate();
        }
        ensure!(
            self.envelope_min
                .iter()
                .chain(&self.envelope_max)
                .chain(&self.fluid_point)
                .chain(&self.inlet_velocity)
                .all(|v| v.is_finite())
                && self.cell_size.is_finite()
                && self.outlet_pressure_pa.is_finite(),
            "All domain and boundary values must be finite"
        );
        ensure!(self.cell_size > 0., "Background cell size must be positive");
        ensure!(
            self.inlet_velocity[0] > 0.,
            "Inlet x velocity must be positive for the supported inlet/outlet roles"
        );
        let mut cells = 1.0;
        for i in 0..3 {
            let extent = self.envelope_max[i] - self.envelope_min[i];
            ensure!(
                extent.is_finite() && extent > 0.,
                "Envelope minimum must be below maximum on every axis"
            );
            ensure!(
                self.fluid_point[i] > self.envelope_min[i]
                    && self.fluid_point[i] < self.envelope_max[i],
                "Fluid point must be strictly inside the envelope"
            );
            cells *= (extent / self.cell_size).round().max(3.);
        }
        ensure!(
            cells.is_finite() && cells <= 500_000.,
            "Background mesh exceeds the supported 500000-cell cap"
        );
        let mut names = std::collections::BTreeSet::new();
        for region in &self.refinement_regions {
            region.validate(&self.envelope(), self.cell_size)?;
            ensure!(
                names.insert(region.name()),
                "Refinement region names must be unique: {:?} is given twice",
                region.name()
            );
        }
        if let Some(s) = solid {
            ensure!(
                (0..3).all(|i| s.min[i].is_finite()
                    && s.max[i].is_finite()
                    && s.min[i] < s.max[i]
                    && s.min[i] > self.envelope_min[i]
                    && s.max[i] < self.envelope_max[i]),
                "Imported solid bounds must fit strictly inside the envelope"
            );
            ensure!((0..3).any(|i| self.fluid_point[i] < s.min[i] || self.fluid_point[i] > s.max[i]), "External fluid point must be outside the solid bounding box; internal-volume extraction is unsupported");
        }
        Ok(())
    }
    pub fn box_snappy(&self, template: &str) -> String {
        let vector = |v: [f64; 3]| format!("({} {} {})", v[0], v[1], v[2]);
        template
            .replace(
                "min (0 0 0);",
                &format!("min {};", vector(self.envelope_min)),
            )
            .replace(
                "max (1 1 1);",
                &format!("max {};", vector(self.envelope_max)),
            )
            .replace(
                "insidePoint (0.5 0.5 0.5);",
                &format!("insidePoint {};", vector(self.fluid_point)),
            )
    }
    /// The snappyHexMeshDict `dict` with this setup's refinement regions
    /// added: each one's shape in `geometry` and its level in
    /// `refinementRegions` (OpenFOAM 14: `type box; min (..); max (..);`
    /// and `mode inside; level N;`). Where regions overlap, the mesher
    /// takes the finer level.
    pub fn with_refinement_regions(&self, dict: &str) -> String {
        const GEOMETRY: &str = "geometry\n{\n";
        const REGIONS: &str = "    refinementRegions\n    {\n";
        // The templates are the app's own: a missing place is a bug, and
        // writing the case without the regions would hide it.
        assert!(
            self.refinement_regions.is_empty()
                || (dict.matches(GEOMETRY).count() == 1 && dict.matches(REGIONS).count() == 1),
            "the snappyHexMeshDict template has no single place for refinement regions"
        );
        let vector = |v: [f64; 3]| format!("({} {} {})", v[0], v[1], v[2]);
        let (mut shapes, mut levels) = (String::new(), String::new());
        for region in &self.refinement_regions {
            let entry = region.entry();
            match region {
                RefinementRegion::Box { min, max, .. } => shapes.push_str(&format!(
                    "    {entry}\n    {{\n        type box;\n        min {};\n        max {};\n    }}\n",
                    vector(*min),
                    vector(*max)
                )),
            }
            levels.push_str(&format!(
                "        {entry}\n        {{\n            mode inside;\n            level {};\n        }}\n",
                region.level(self.cell_size)
            ));
        }
        dict.replacen(GEOMETRY, &format!("{GEOMETRY}{shapes}"), 1)
            .replacen(REGIONS, &format!("{REGIONS}{levels}"), 1)
    }
    pub fn block_mesh(&self) -> String {
        crate::meshing::generate_block_mesh_dict(&self.envelope(), 0., self.cell_size)
    }
    /// `0/U` and `0/p`; the outlet pressure is written as p/ρ with the
    /// fluid's density `density_kg_m3` ([`crate::pressure::written`]).
    pub fn fields(
        &self,
        surface: Option<&str>,
        density_kg_m3: Option<f64>,
    ) -> Result<(String, String)> {
        let outlet = crate::pressure::written(self.outlet_pressure_pa, density_kg_m3)?;
        let v = self.inlet_velocity;
        let vector = format!("({} {} {})", v[0], v[1], v[2]);
        let mut u = format!(
            "FoamFile {{ version 2.0; format ascii; class volVectorField; object U; }}
dimensions [0 1 -1 0 0 0 0];
internalField uniform {vector};
boundaryField
{{
inlet {{ type fixedValue; value uniform {vector}; }}
outlet {{ type zeroGradient; }}
"
        );
        let mut p = format!(
            "FoamFile {{ version 2.0; format ascii; class volScalarField; object p; }}
dimensions [0 2 -2 0 0 0 0];
internalField uniform {};
boundaryField
{{
inlet {{ type zeroGradient; }}
outlet {{ type fixedValue; value uniform {}; }}
",
            outlet, outlet
        );
        // The model's surface is a wall.
        let surface = surface.map(|patch| (patch, Side::Wall));
        for (patch, side) in self.outer_faces.patches().into_iter().chain(surface) {
            u.push_str(&format!("{patch} {{ {} }}\n", side.condition(CaseField::U)));
            p.push_str(&format!("{patch} {{ {} }}\n", side.condition(CaseField::P)));
        }
        u.push_str(
            "}
",
        );
        p.push_str(
            "}
",
        );
        Ok((u, p))
    }
}
/// Private temporary conversion workspace, removed after owned converter cleanup.
pub(crate) struct Staging {
    pub path: std::path::PathBuf,
    retain: std::sync::atomic::AtomicBool,
}
impl Staging {
    pub fn preserve(&self) {
        self.retain
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn new() -> Result<Self> {
        use std::os::unix::fs::DirBuilderExt;
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        for _ in 0..100 {
            let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            // The app's own working folder, not a test folder (see clippy.toml).
            #[allow(clippy::disallowed_methods)]
            let path =
                std::env::temp_dir().join(format!("fluidcraft-domain-{}-{id}", std::process::id()));
            match std::fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => {
                    return Ok(Self {
                        path,
                        retain: std::sync::atomic::AtomicBool::new(false),
                    })
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        anyhow::bail!("Unable to allocate private conversion staging")
    }
}
impl Drop for Staging {
    fn drop(&mut self) {
        if !self.retain.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resizing_scales_every_length_and_nothing_else() {
        let mut setup = Setup {
            internal: Some(crate::internal_flow::InternalFlow {
                momentum: crate::internal_flow::Momentum::KOmegaSst {
                    turbulence_intensity: 0.05,
                    mixing_length: Some(0.002),
                },
                ..Default::default()
            }),
            ..Default::default()
        };
        setup.internal.as_mut().unwrap().cell_size = 0.004;
        let resized = setup.scaled(25.4);
        assert_eq!(resized.envelope_max, [25.4; 3]);
        assert_eq!(resized.fluid_point, [0.05 * 25.4; 3]);
        assert_eq!(resized.cell_size, 0.1 * 25.4);
        assert_eq!(resized.inlet_velocity, setup.inlet_velocity, "not a length");
        assert_eq!(resized.outlet_pressure_pa, setup.outlet_pressure_pa);
        let flow = resized.internal.unwrap();
        assert_eq!(flow.cell_size, 0.004 * 25.4);
        let RefinementRegion::Box {
            name,
            min,
            max,
            cell_size,
        } = &wake_setup().scaled(1000.).refinement_regions[0];
        // Its named lengths are the ones `scaled` multiplies.
        let mut by_name = wake_setup().refinement_regions[0].clone();
        for (_, value) in by_name.lengths_mut() {
            *value *= 1000.;
        }
        assert_eq!(by_name, wake_setup().scaled(1000.).refinement_regions[0]);
        let names: Vec<_> = (wake_setup().refinement_regions[0].clone().lengths_mut())
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(
            names,
            [
                "min.x",
                "min.y",
                "min.z",
                "max.x",
                "max.y",
                "max.z",
                "cell_size"
            ]
        );
        let near = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9);
        assert_eq!(name, "wake");
        assert!(near(min, &[20., 10., 0.]), "{min:?}");
        assert!(near(max, &[70., 30., 20.]), "{max:?}");
        assert!(near(&[*cell_size], &[0.8]), "{cell_size}");
        assert_eq!(
            flow.momentum,
            crate::internal_flow::Momentum::KOmegaSst {
                turbulence_intensity: 0.05,
                mixing_length: Some(0.002 * 25.4)
            }
        );
        assert_eq!(setup.scaled(1.0), setup);
    }
    #[test]
    fn staging_cleanup_respects_uncertain_owner() {
        let temp = Staging::new().unwrap();
        let path = temp.path.clone();
        drop(temp);
        assert!(!path.exists());
        let temp = Staging::new().unwrap();
        let path = temp.path.clone();
        temp.preserve();
        drop(temp);
        assert!(path.exists());
        std::fs::remove_dir_all(path).unwrap();
    }
    #[tokio::test]
    async fn translated_box_uses_selected_region() {
        let temp = Staging::new().unwrap();
        let case = temp.path.join("case");
        let setup = Setup {
            envelope_min: [2.; 3],
            envelope_max: [3.; 3],
            fluid_point: [2.05; 3],
            ..Default::default()
        };
        crate::of::create_case_with_setup(&case, false, None, Some(&setup), &Default::default())
            .await
            .unwrap();
        let text = std::fs::read_to_string(case.join("system/snappyHexMeshDict")).unwrap();
        assert!(text.contains("min (2 2 2);"));
        assert!(text.contains("max (3 3 3);"));
        assert!(text.contains("insidePoint (2.05 2.05 2.05);"));
        assert!(!text.contains("insidePoint (0.5 0.5 0.5)"));
    }
    /// A box refinement region (#130), 80 × 40 × 30 mm Flow box with 1.6 mm
    /// cells and a 0.8 mm wake box: one halving step.
    fn wake_setup() -> Setup {
        Setup {
            envelope_min: [0.; 3],
            envelope_max: [0.08, 0.04, 0.03],
            fluid_point: [0.002; 3],
            cell_size: 0.0016,
            refinement_regions: vec![RefinementRegion::Box {
                name: "wake".into(),
                min: [0.02, 0.01, 0.],
                max: [0.07, 0.03, 0.02],
                cell_size: 0.0008,
            }],
            ..Default::default()
        }
    }
    #[tokio::test]
    async fn a_box_region_is_meshed_finer_and_saved_with_the_case() {
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let case = test_dir.path().join("case");
        let setup = wake_setup();
        crate::of::create_case_with_setup(&case, false, None, Some(&setup), &Default::default())
            .await
            .unwrap();
        let read = |p: &str| std::fs::read_to_string(case.join(p)).unwrap();
        let dict: String = read("system/snappyHexMeshDict")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            dict.contains("region_wake { type box; min (0.02 0.01 0); max (0.07 0.03 0.02); }"),
            "{dict}"
        );
        assert!(
            dict.contains("region_wake { mode inside; level 1; }"),
            "{dict}"
        );
        let saved: Setup = serde_json::from_str(&read("fluidcraft-domain.json")).unwrap();
        assert_eq!(saved, setup);
    }
    /// Around an imported model the regions go into the same dictionary,
    /// beside the model's surface, and the case's own entries stay.
    #[test]
    fn regions_are_written_around_an_imported_model_too() {
        let solid = BoundingBox {
            min: [0.01, 0.01, 0.005],
            max: [0.024, 0.02, 0.01],
        };
        let mut setup = wake_setup();
        setup.refinement_regions.push(RefinementRegion::Box {
            name: "nose".into(),
            min: [0.008, 0.008, 0.003],
            max: [0.014, 0.022, 0.012],
            cell_size: 0.0004,
        });
        let (_, dict) = crate::of::external_dicts(&solid, "part", false, Some(&setup)).unwrap();
        let dict = dict.split_whitespace().collect::<Vec<_>>().join(" ");
        for expected in [
            "region_wake { type box; min (0.02 0.01 0); max (0.07 0.03 0.02); }",
            "region_nose { type box; min (0.008 0.008 0.003); max (0.014 0.022 0.012); }",
            "region_wake { mode inside; level 1; }",
            "region_nose { mode inside; level 2; }",
            "part { type triSurface; file \"part.stl\"; }",
        ] {
            assert!(dict.contains(expected), "{expected}: {dict}");
        }
        // Without regions, both dictionaries are as before.
        let plain = Setup {
            refinement_regions: Vec::new(),
            ..wake_setup()
        };
        let config = crate::meshing::MeshingConfig {
            geometry: solid,
            box_margin: 0.5 * solid.max_extent(),
            base_cell_size: solid.max_extent() / 10.0,
            ..Default::default()
        };
        assert_eq!(
            crate::of::external_dicts(&solid, "part", false, Some(&plain))
                .unwrap()
                .1,
            crate::meshing::generate_snappy_hex_mesh_dict_at(
                &config,
                "part",
                "part.stl",
                plain.fluid_point
            )
        );
        assert_eq!(
            crate::of::box_dicts(Some(&plain)).1,
            plain.box_snappy(crate::of::box_dicts(None).1.as_str())
        );
        let json = serde_json::to_value(&plain).unwrap();
        assert!(json.get("refinement_regions").is_none(), "{json}");
    }
    /// A model file named like a region's entry (`region_wake.stl` beside a
    /// region named `wake`) must not give the mesher two shapes with one
    /// name: the model's surface takes the neutral name instead.
    #[tokio::test]
    async fn a_model_named_like_a_region_does_not_clash_with_it() {
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let mut setup = wake_setup();
        setup.refinement_regions.push(RefinementRegion::Box {
            name: "inside".into(),
            min: [0.03, 0.01, 0.],
            max: [0.04, 0.03, 0.02],
            cell_size: 0.0008,
        });
        for stem in ["region_wake", "region", "region_inside"] {
            let model = test_dir.path().join(format!("{stem}.stl"));
            std::fs::write(
                &model,
                "solid part\nfacet normal 0 0 1\nouter loop\nvertex 0.01 0.01 0.005\nvertex 0.024 0.01 0.005\nvertex 0.01 0.02 0.01\nendloop\nendfacet\nendsolid part\n",
            )
            .unwrap();
            let case = test_dir.path().join(format!("case {stem}"));
            crate::of::create_case_with_setup(
                &case,
                false,
                Some(crate::of::GeometryProfile {
                    input: model,
                    scale: 1.,
                    solidcraft: None,
                    add_layers: false,
                }),
                Some(&setup),
                &Default::default(),
            )
            .await
            .unwrap();
            let dict = std::fs::read_to_string(case.join("system/snappyHexMeshDict")).unwrap();
            let dict = dict.split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(
                dict.contains("importedSurface { type triSurface; file \"importedSurface.stl\"; }"),
                "{stem}: {dict}"
            );
            assert!(!dict.contains(&format!("\"{stem}.stl\"")), "{stem}: {dict}");
            assert_eq!(dict.matches("region_wake {").count(), 2, "{stem}: {dict}");
            assert_eq!(dict.matches("region_inside {").count(), 2, "{stem}: {dict}");
        }
        // Called with such a name directly, the dictionaries are refused
        // rather than written with two shapes of one name.
        let solid = BoundingBox {
            min: [0.01, 0.01, 0.005],
            max: [0.024, 0.02, 0.01],
        };
        for stem in ["region_wake", "region"] {
            let error = crate::of::external_dicts(&solid, stem, false, Some(&setup))
                .unwrap_err()
                .to_string();
            assert!(error.contains("same name"), "{stem}: {error}");
        }
    }
    /// A mesher template without the places the regions go in can't have
    /// them dropped quietly: writing it fails, in release builds too.
    #[test]
    fn regions_without_their_place_in_the_template_are_not_dropped() {
        let template = crate::of::box_dicts(None).1;
        for broken in [
            template.replacen("geometry\n{\n", "geometry {\n", 1),
            template.replacen("    refinementRegions\n    {\n", "", 1),
            format!("{template}\ngeometry\n{{\n}}\n"),
        ] {
            let setup = wake_setup();
            let written = std::panic::catch_unwind(|| setup.with_refinement_regions(&broken));
            assert!(written.is_err(), "{broken}");
            // Without regions there is nothing to place: left as it is.
            let plain = Setup::default();
            assert_eq!(plain.with_refinement_regions(&broken), broken);
        }
    }
    #[test]
    fn a_region_size_rounds_to_the_nearest_halving_step_and_at_least_one() {
        let level = |cell_size: f64| {
            RefinementRegion::Box {
                name: "r".into(),
                min: [0.; 3],
                max: [1.; 3],
                cell_size,
            }
            .level(0.0016)
        };
        assert_eq!(level(0.0015), 1, "just below the base size: one step");
        assert_eq!(level(0.0008), 1);
        assert_eq!(level(0.0006), 1, "2.67 times finer: nearest is one step");
        assert_eq!(level(0.0005), 2, "3.2 times finer: nearest is two steps");
        assert_eq!(level(0.0004), 2);
        assert_eq!(level(0.0001), 4);
    }
    #[test]
    fn regions_that_cant_be_meshed_as_asked_are_refused() {
        wake_setup().validate(None).unwrap();
        let with = |change: &dyn Fn(&mut RefinementRegion)| {
            let mut setup = wake_setup();
            change(&mut setup.refinement_regions[0]);
            setup.validate(None).unwrap_err().to_string()
        };
        let set = |region: &mut RefinementRegion, from: [f64; 3], to: [f64; 3]| match region {
            RefinementRegion::Box { min, max, .. } => {
                *min = from;
                *max = to;
            }
        };
        let cell = |region: &mut RefinementRegion, size: f64| match region {
            RefinementRegion::Box { cell_size, .. } => *cell_size = size,
        };
        let rename = |region: &mut RefinementRegion, to: &str| match region {
            RefinementRegion::Box { name, .. } => *name = to.into(),
        };
        for size in [0.0016, 0.002, 0., -0.0008] {
            let error = with(&|r| cell(r, size));
            assert!(
                error.contains("smaller than the base cell size"),
                "{size}: {error}"
            );
        }
        for size in [f64::NAN, f64::INFINITY] {
            let error = with(&|r| cell(r, size));
            assert!(error.contains("finite"), "{size}: {error}");
        }
        // Too many halvings for the mesher's refinement levels: 30 at most.
        // 0.0016 m / 2^30.6 rounds to 31 steps; / 2^30 is the last allowed.
        for size in [5e-324, 1e-300, 1e-20, 0.0016 / 2f64.powf(30.6)] {
            let error = with(&|r| cell(r, size));
            assert!(
                error.contains("too small")
                    && error.contains("30 times")
                    && error.contains("to 1.490e-12 m"),
                "{size}: {error}"
            );
        }
        let mut finest = wake_setup();
        cell(&mut finest.refinement_regions[0], 0.0016 / 2f64.powi(30));
        finest.validate(None).unwrap();
        assert_eq!(finest.refinement_regions[0].level(0.0016), 30);
        let error = with(&|r| set(r, [0.02, f64::NAN, 0.], [0.07, 0.03, 0.02]));
        assert!(error.contains("finite"), "{error}");
        // Corners swapped on one axis, or flat.
        for (min, max) in [
            ([0.07, 0.01, 0.], [0.02, 0.03, 0.02]),
            ([0.02, 0.01, 0.01], [0.07, 0.03, 0.01]),
        ] {
            let error = with(&|r| set(r, min, max));
            assert!(error.contains("minimum corner must be below"), "{error}");
        }
        // Outside the Flow box, or only touching it.
        for (min, max) in [
            ([0.09, 0.01, 0.], [0.1, 0.03, 0.02]),
            ([0.08, 0.01, 0.], [0.1, 0.03, 0.02]),
            ([0.02, 0.01, -0.02], [0.07, 0.03, 0.]),
        ] {
            let error = with(&|r| set(r, min, max));
            assert!(error.contains("outside the External volume"), "{error}");
        }
        // Partly outside is fine: the mesher refines the part inside.
        let mut setup = wake_setup();
        set(
            &mut setup.refinement_regions[0],
            [0.05, 0.01, 0.],
            [0.2, 0.03, 0.02],
        );
        setup.validate(None).unwrap();
        // Names become words in the mesher's settings: nothing but letters,
        // digits and underscores reaches that file.
        assert!(with(&|r| rename(r, "")).contains("needs a name"));
        for name in [
            "wake zone",
            "wake;",
            "wake}",
            "a{ type box; }",
            "$wake",
            "wake\n",
            "\"wake\"",
            "wäke",
            "../wake",
            "#include",
            "wake//",
        ] {
            let error = with(&|r| rename(r, name));
            assert!(error.contains("only letters"), "{name:?}: {error}");
        }
        let mut twice = wake_setup();
        twice
            .refinement_regions
            .push(twice.refinement_regions[0].clone());
        let error = twice.validate(None).unwrap_err().to_string();
        assert!(
            error.contains("unique") && error.contains("\"wake\""),
            "{error}"
        );
        // Internal flow has no Flow box: refused, not silently dropped.
        let internal = Setup {
            internal: Some(crate::internal_flow::InternalFlow::default()),
            ..wake_setup()
        };
        let error = internal.validate(None).unwrap_err().to_string();
        assert!(error.contains("not available for Internal flow"), "{error}");
    }
    #[test]
    fn region_json_is_flat_and_unknown_keys_are_refused() {
        let region: RefinementRegion = serde_json::from_str(
            r#"{"name":"wake","shape":"box","min":[0,0,0],"max":[1,1,1],"cell_size":0.1}"#,
        )
        .unwrap();
        assert_eq!(region.name(), "wake");
        assert_eq!(region.cell_size(), 0.1);
        for bad in [
            r#"{"name":"wake","shape":"box","min":[0,0,0],"max":[1,1,1],"cell_size":0.1,"level":3}"#,
            r#"{"name":"wake","shape":"cone","min":[0,0,0],"max":[1,1,1],"cell_size":0.1}"#,
            r#"{"name":"wake","min":[0,0,0],"max":[1,1,1],"cell_size":0.1}"#,
            r#"{"name":"wake","shape":"box","min":[0,0,0],"cell_size":0.1}"#,
        ] {
            assert!(
                serde_json::from_str::<RefinementRegion>(bad).is_err(),
                "{bad}"
            );
        }
    }
    #[tokio::test]
    async fn rejected_import_leaves_destination_retryable() {
        use std::os::unix::fs::PermissionsExt;
        let temp = Staging::new().unwrap();
        let converter = temp.path.join("converter");
        std::fs::write(
            &converter,
            "#!/bin/sh
while [ $# -gt 0 ]; do if [ \"$1\" = --out ]; then shift; out=$1; fi; shift; done
cat > \"$out\" <<'STL'
solid part
facet normal 0 0 1
outer loop
vertex 0.2 0.2 0.2
vertex 0.8 0.2 0.2
vertex 0.2 0.8 0.8
endloop
endfacet
endsolid part
STL
",
        )
        .unwrap();
        std::fs::set_permissions(&converter, std::fs::Permissions::from_mode(0o700)).unwrap();
        let input = temp.path.join("part.step");
        std::fs::write(&input, "fixture").unwrap();
        let profile = crate::of::GeometryProfile {
            input,
            scale: 1.,
            solidcraft: Some(converter),
            add_layers: false,
        };
        let case = temp.path.join("case");
        let mut setup = Setup {
            fluid_point: [0.5; 3],
            ..Default::default()
        };
        assert!(crate::of::create_case_with_setup(
            &case,
            false,
            Some(profile.clone()),
            Some(&setup),
            &Default::default()
        )
        .await
        .is_err());
        assert!(!case.exists());
        setup.fluid_point = [0.05; 3];
        crate::of::create_case_with_setup(
            &case,
            false,
            Some(profile),
            Some(&setup),
            &Default::default(),
        )
        .await
        .unwrap();
        assert!(case.join("constant/geometry/part.stl").exists());
        assert!(case.join("fluidcraft-domain.json").exists());
    }
    #[tokio::test]
    async fn explicit_case_files_and_rejection() {
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let root = test_dir.path().join("domain-generation");
        let setup = Setup {
            envelope_max: [2., 1., 1.],
            inlet_velocity: [0.25, 0.01, 0.],
            // 2000 Pa gage in a fluid of 1000 kg/m³: 2 m²/s² in 0/p.
            outlet_pressure_pa: 2000.,
            ..Default::default()
        };
        crate::of::create_case_with_setup(
            &root,
            false,
            None,
            Some(&setup),
            &crate::of::CaseOptions {
                inputs: crate::initial::FieldInputs::with_density(1000.),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        assert!(read("system/blockMeshDict").contains("(20 10 10)"));
        // The inlet gets the velocity; the fluid starts at rest (the
        // default initial condition), so the internal field is zero.
        let line = |file: &str, start: &str| {
            read(file)
                .lines()
                .find(|l| l.starts_with(start))
                .unwrap_or_else(|| panic!("{file}: no {start} line"))
                .to_owned()
        };
        assert_eq!(
            line("0/U", "internalField"),
            "internalField uniform (0 0 0);"
        );
        assert_eq!(
            line("0/U", "inlet"),
            "inlet { type fixedValue; value uniform (0.25 0.01 0); }"
        );
        assert_eq!(line("0/p", "internalField"), "internalField uniform 0;");
        assert!(read("0/p").contains("value uniform 2;"));
        assert_eq!(
            serde_json::from_str::<Setup>(&read("fluidcraft-domain.json")).unwrap(),
            setup
        );
        for patch in ["inlet", "outlet", "lowerWall", "upperWall", "sideWalls"] {
            assert!(read("0/U").contains(patch));
            assert!(read("0/p").contains(patch));
        }
        let before = read("0/U");
        assert!(crate::of::create_case(&root, true).await.is_err());
        assert!(crate::of::create_case_with_setup(
            &root,
            true,
            None,
            Some(&setup),
            &Default::default()
        )
        .await
        .is_err());
        assert_eq!(before, read("0/U"));
        let mut invalid = setup.clone();
        invalid.cell_size = f64::NAN;
        assert!(crate::of::create_case_with_setup(
            &root,
            true,
            None,
            Some(&invalid),
            &Default::default()
        )
        .await
        .is_err());
        assert_eq!(before, read("0/U"));
        let config = crate::meshing::MeshingConfig::default();
        let dict = crate::meshing::generate_snappy_hex_mesh_dict_at(
            &config,
            "part",
            "part.stl",
            setup.fluid_point,
        );
        assert!(dict.contains("insidePoint (5.000000000e-2 5.000000000e-2 5.000000000e-2)"));
        let (u, p) = setup.fields(Some("part"), Some(1000.)).unwrap();
        // Without a fluid, a pressure other than 0 Pa is not written.
        let error = setup.fields(None, None).unwrap_err().to_string();
        assert!(error.contains("Assign a fluid"), "{error}");
        assert!(u.contains("part { type noSlip; }"));
        assert!(p.contains("part { type zeroGradient; }"));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn rejects_invalid_numbers_and_regions() {
        let valid = Setup::default();
        valid.validate(None).unwrap();
        for bad in [f64::NAN, f64::INFINITY, 0., -1.] {
            let mut s = valid.clone();
            s.cell_size = bad;
            assert!(s.validate(None).is_err());
        }
        let mut s = valid.clone();
        s.envelope_max[0] = 0.;
        assert!(s.validate(None).is_err());
        s = valid.clone();
        s.fluid_point[0] = 0.;
        assert!(s.validate(None).is_err());
        s = valid.clone();
        s.inlet_velocity[0] = -0.1;
        assert!(s.validate(None).is_err());
        s = valid.clone();
        s.cell_size = 1e-20;
        assert!(s.validate(None).is_err());
        let solid = BoundingBox {
            min: [0.2; 3],
            max: [0.8; 3],
        };
        valid.validate(Some(solid)).unwrap();
        s = valid.clone();
        s.fluid_point = [0.5; 3];
        assert!(s.validate(Some(solid)).is_err());
        assert!(valid
            .validate(Some(BoundingBox {
                min: [0.; 3],
                max: [0.8; 3]
            }))
            .is_err());
    }

    /// Outer faces read from any JSON (a document's too, whose keys are not
    /// checked twice as the command line's are): each group once, by name.
    #[test]
    fn outer_faces_are_read_by_group_once_each() {
        let read = |text: &str| serde_json::from_str::<OuterFaces>(text);
        assert_eq!(
            read(r#"{"upper":"wall","sides":"slip"}"#).unwrap(),
            OuterFaces {
                upper: Some(Side::Wall),
                sides: Some(Side::Slip),
                ..Default::default()
            }
        );
        for (text, says) in [
            (
                r#"{"lower":"wall","lower":"slip"}"#,
                "Outer faces: `lower` is given twice",
            ),
            (
                r#"{"outlet":"wall"}"#,
                "Outer faces: the outlet keeps its condition",
            ),
            (
                r#"{"front":"wall"}"#,
                "Outer faces: unknown side group `front`",
            ),
            (
                r#"{"sides":"open"}"#,
                "Outer faces `sides`: unknown variant `open`",
            ),
            (
                r#""wall""#,
                "Outer faces: the External volume's side groups",
            ),
        ] {
            let error = read(text).unwrap_err().to_string();
            assert!(error.contains(says), "{text}: {error}");
        }
    }
    /// Internal flow has no External volume: a setup with a side group set
    /// is refused with a message, not written without it (#159).
    #[test]
    fn internal_flow_refuses_outer_faces() {
        let mut setup = Setup {
            internal: Some(crate::internal_flow::InternalFlow::default()),
            ..Default::default()
        };
        setup.validate(None).unwrap();
        setup.outer_faces.sides = Some(Side::Wall);
        let error = setup.validate(None).unwrap_err().to_string();
        assert!(
            error.contains("Outer faces") && error.contains("Internal flow"),
            "{error}"
        );
    }
    /// A side group given on Internal flow is refused even when it is the
    /// default, Slip/Symmetry: it is never dropped without a word (#157
    /// story 25). An empty `outer_faces` gives no group and is taken.
    #[test]
    fn internal_flow_refuses_any_side_group_given() {
        let read = |faces: &str| -> Setup {
            let mut value = serde_json::to_value(Setup {
                internal: Some(crate::internal_flow::InternalFlow::default()),
                ..Default::default()
            })
            .unwrap();
            value["outer_faces"] = serde_json::from_str(faces).unwrap();
            serde_json::from_value(value).unwrap()
        };
        read("{}").validate(None).unwrap();
        for faces in [
            r#"{"lower":"slip"}"#,
            r#"{"sides":"slip"}"#,
            r#"{"upper":"wall"}"#,
        ] {
            let error = read(faces).validate(None).unwrap_err().to_string();
            assert!(error.contains("Internal flow has none"), "{faces}: {error}");
        }
    }
}
