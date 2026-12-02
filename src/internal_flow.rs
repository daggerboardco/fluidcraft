//! Internal flow: mesh the inside of a **Fluid region** whose named surface
//! regions become patches (docs/adr/0002).
//!
//! The input is an ASCII STL with one `solid <name>` block per **Boundary
//! region** (for a pipe: `inlet`, `outlet`, `wall`). A background blockMesh box
//! encloses the region; snappyHexMesh keeps the cells on the side of a point
//! that is verified to lie inside the fluid, and each region becomes one patch
//! whose boundary type the user assigns.
//!
//! Everything here is a pure function of the surface and the settings, so it is
//! unit-testable without OpenFOAM.

use crate::meshing::BoundingBox;
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// Name of the generated triSurface geometry entry and of its file.
pub const SURFACE_NAME: &str = "fluidRegion";
pub const SURFACE_FILE: &str = "fluidRegion.stl";
/// The background box's single patch. snappyHexMesh removes all of its faces
/// (they lie outside the fluid region), but the empty patch remains in the
/// mesh, so the fields still define it.
pub const BACKGROUND_PATCH: &str = "background";
/// Cell cap for the background mesh, also written as snappyHexMesh's
/// `maxGlobalCells`. Castellation runs at level 0 (no refinement), so the
/// background mesh is the largest mesh snappyHexMesh holds before it removes
/// the cells outside the fluid region; one limit bounds both.
pub const MAX_CELLS: u64 = 10_000_000;
/// Largest fluid-region STL read, in bytes (about 400,000 ASCII facets).
pub const MAX_STL_BYTES: u64 = 128 * 1024 * 1024;
/// Fallback insidePoint clearance below this many cells is refused.
const MIN_CLEARANCE_CELLS: f64 = 0.25;
/// The cell size must not exceed this fraction of an inlet's hydraulic diameter.
const MAX_CELL_PER_DIAMETER: f64 = 0.25;
/// Flow-through times the generated run covers (endTime).
pub const FLOW_THROUGHS: f64 = 3.;
/// Background cells of padding around the region on every side.
pub(crate) const MARGIN_CELLS: f64 = 3.;
/// The largest model the cell guard takes at face value: beyond 100 m
/// across, a model was most likely read at the wrong unit scale.
const PLAUSIBLE_EXTENT: f64 = 100.;

/// How a velocity or volume flow rate is spread over its surface
/// (CONTEXT.md **Boundary condition**, docs/adr/0010).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    /// The same normal velocity on every face.
    #[default]
    Constant,
    /// The value is the mean over the surface, spread as a developed
    /// boundary-layer profile (laminar or turbulent with the momentum
    /// model). Flat surfaces only.
    FullyDeveloped,
}

/// Boundary condition of one region (docs/adr/0010). Velocity and flow-rate
/// values are positive into the fluid; `reverse` makes the flow leave.
/// Pressures are in Pa (`crate::pressure`). Saved forms from before #150
/// (`velocity_inlet` with only a speed, `pressure_outlet` with only a
/// pressure) read as Constant, into the fluid, and Gage Static.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Boundary {
    /// Velocity: `speed` m/s normal to the region; zeroGradient p.
    VelocityInlet {
        speed: f64,
        #[serde(default, skip_serializing_if = "is_default")]
        profile: Profile,
        #[serde(default, skip_serializing_if = "is_default")]
        reverse: bool,
    },
    /// Volume flow rate in m³/s through the region; zeroGradient p.
    VolumeFlowRate {
        volume_flow_m3_s: f64,
        #[serde(default, skip_serializing_if = "is_default")]
        profile: Profile,
        #[serde(default, skip_serializing_if = "is_default")]
        reverse: bool,
    },
    /// Mass flow rate in kg/s, written as the volume flow m/ρ with the
    /// fluid's density; zeroGradient p.
    MassFlowRate {
        mass_flow_kg_s: f64,
        #[serde(default, skip_serializing_if = "is_default")]
        reverse: bool,
    },
    /// Pressure in Pa: gage (relative to the Environment pressure) or
    /// `absolute`; Static (fixed p, `pressureInletOutletVelocity`) or
    /// `total` (`totalPressure`: still fluid outside, for openings). With
    /// gravity (docs/adr/0017), `other_fluid` says a different fluid is
    /// outside (a liquid's opening into air: the pressure is uniform over
    /// the surface); otherwise the same fluid is (it changes with height).
    PressureOutlet {
        pressure_pa: f64,
        #[serde(default, skip_serializing_if = "is_default")]
        absolute: bool,
        #[serde(default, skip_serializing_if = "is_default")]
        total: bool,
        #[serde(default, skip_serializing_if = "is_default")]
        other_fluid: bool,
    },
    /// Slip/Symmetry: slip U, zeroGradient p; no value.
    Slip {},
    /// No-slip wall: noSlip U, zeroGradient p. A struct variant, so unknown
    /// fields are rejected like the others'.
    Wall {},
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

impl Boundary {
    /// A constant velocity of `speed` m/s into the fluid.
    pub fn velocity(speed: f64) -> Self {
        Self::VelocityInlet {
            speed,
            profile: Profile::Constant,
            reverse: false,
        }
    }
    /// A static gage pressure of `pressure_pa`.
    pub fn pressure(pressure_pa: f64) -> Self {
        Self::PressureOutlet {
            pressure_pa,
            absolute: false,
            total: false,
            other_fluid: false,
        }
    }
    /// User-facing name of the boundary type.
    pub fn label(&self) -> &'static str {
        match self {
            Self::VelocityInlet { .. } => "Velocity",
            Self::VolumeFlowRate { .. } => "Volume flow rate",
            Self::MassFlowRate { .. } => "Mass flow rate",
            Self::PressureOutlet { .. } => "Pressure",
            Self::Slip {} => "Slip/Symmetry",
            Self::Wall {} => "No-slip wall",
        }
    }
    /// A velocity or flow rate (either way).
    pub fn is_flow(&self) -> bool {
        matches!(
            self,
            Self::VelocityInlet { .. } | Self::VolumeFlowRate { .. } | Self::MassFlowRate { .. }
        )
    }
    /// A velocity or flow rate into the fluid.
    pub fn is_inflow(&self) -> bool {
        match self {
            Self::VelocityInlet { reverse, .. }
            | Self::VolumeFlowRate { reverse, .. }
            | Self::MassFlowRate { reverse, .. } => !reverse,
            _ => false,
        }
    }
    pub fn is_pressure(&self) -> bool {
        matches!(self, Self::PressureOutlet { .. })
    }
    fn patch_type(&self) -> &'static str {
        match self {
            Self::Wall {} => "wall",
            _ => "patch",
        }
    }
}

/// Why Solve is blocked: a fluid body with flow coming in has no pressure
/// condition (docs/adr/0010).
pub const NO_PRESSURE: &str = "Boundary conditions: the fluid region has flow coming in but no pressure condition. Add one where the flow leaves.";
/// The warning for openings into another fluid at different heights.
pub const OPENINGS_AT_HEIGHTS: &str = "Gravity: openings into another fluid (a liquid's openings into air) are at different heights; the free surface between them is not modelled, so the flow through them may be wrong.";

/// What gravity makes Solve warn about (docs/adr/0017): Pressure
/// conditions with another fluid outside at different heights along the
/// gravity direction (more than a hundredth of the model's size apart).
/// `surface` in metres. Only a liquid (`liquid`) is warned: its openings
/// into air have a free surface between them; a gas's do not.
pub fn gravity_warnings(
    surface: &FluidRegion,
    flow: &InternalFlow,
    liquid: bool,
) -> Vec<&'static str> {
    let Some(g) = flow.gravity.filter(|g| liquid && norm(*g) > 0.) else {
        return Vec::new();
    };
    let d = normalize(g);
    let heights: Vec<f64> = (surface.regions.iter())
        .filter(|r| {
            matches!(
                flow.boundaries.get(&r.name),
                Some(Boundary::PressureOutlet {
                    other_fluid: true,
                    ..
                })
            )
        })
        .map(|r| dot(d, r.centroid()))
        .collect();
    let b = surface.bounds();
    let size = (0..3).map(|i| b.max[i] - b.min[i]).fold(0., f64::max);
    let low = heights.iter().copied().fold(f64::INFINITY, f64::min);
    let high = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if heights.len() > 1 && high - low > 0.01 * size {
        vec![OPENINGS_AT_HEIGHTS]
    } else {
        Vec::new()
    }
}

/// The warning for a fluid body with no flow condition at all.
pub const CLOSED_BOX: &str = "Boundary conditions: the fluid region has no velocity, flow rate or pressure condition, so the fluid can only move inside it (a closed box).";

/// Momentum transport model of an internal-flow case.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "model", rename_all = "snake_case", deny_unknown_fields)]
pub enum Momentum {
    /// Laminar flow: no turbulence model. A struct variant, so unknown
    /// fields are rejected like the others'.
    Laminar {},
    /// k-omega SST (RAS) with y+-insensitive wall functions on every wall:
    /// `nutUSpaldingWallFunction`, blended `omegaWallFunction` and
    /// `kqRWallFunction` (docs/internal-flow.md#turbulence).
    KOmegaSst {
        /// Inlet turbulence intensity as a fraction of the inlet speed, (0, 1].
        turbulence_intensity: f64,
        /// Inlet turbulent mixing length in metres. Absent means
        /// [`MIXING_LENGTH_FRACTION`] of the fastest inlet's hydraulic diameter.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mixing_length: Option<f64>,
    },
}

impl Default for Momentum {
    fn default() -> Self {
        Self::Laminar {}
    }
}

impl Momentum {
    /// k-omega SST as first chosen in the app: 5 % inlet intensity and the
    /// mixing length from the inlet's hydraulic diameter.
    pub const SST_DEFAULT: Self = Self::KOmegaSst {
        turbulence_intensity: 0.05,
        mixing_length: None,
    };
    pub fn is_laminar(&self) -> bool {
        matches!(self, Self::Laminar {})
    }
    /// User-facing name of the model.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Laminar {} => "Laminar",
            Self::KOmegaSst { .. } => "k-omega SST (RAS)",
        }
    }
}

/// Inlet mixing length over the inlet's hydraulic diameter 4A/P when none
/// is given: the usual estimate for developed pipe flow.
pub const MIXING_LENGTH_FRACTION: f64 = 0.07;

/// k-omega SST model coefficient Cμ, used for the initial specific dissipation.
const C_MU: f64 = 0.09;

/// Internal-flow settings: the mesh size and a boundary type per region.
/// Read through [`StoredInternalFlow`], which reads settings saved before
/// mesh sizing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredInternalFlow")]
pub struct InternalFlow {
    /// Background cell edge length in metres (after the unit scale).
    pub cell_size: f64,
    /// Prism layers on every wall region; 0 skips layer addition.
    pub wall_layers: u32,
    /// The mesh size of each surface (region) in metres, from **Autosize**
    /// and Size adjustments (`crate::mesh_sizing`); `cell_size` is then the
    /// largest. Empty: not sized (new, or Remove all), so Generate mesh and
    /// Solve run Autosize first. Always written, even empty: settings
    /// without it were saved before mesh sizing (see [`StoredInternalFlow`]).
    pub sizes: BTreeMap<String, f64>,
    /// **Mesh sizing**'s type: Manual (sizes typed per surface) rather than
    /// Automatic (Autosize and Size adjustments). How the sizes were set;
    /// the mesh depends on the sizes alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub manual_sizes: bool,
    /// Wall layers' Layer factor: the height of the whole stack of layers
    /// as a fraction of the local cell size (ADR 0012: 0.45).
    #[serde(
        default = "default_layer_factor",
        skip_serializing_if = "is_default_layer_factor"
    )]
    pub layer_factor: f64,
    /// Layer gradation, the growth from one layer to the next; `None` is
    /// Auto ([`AUTO_LAYER_GRADATION`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_gradation: Option<f64>,
    /// Gravity in m/s² (docs/adr/0017), applied through the pressure: the
    /// solver runs without it, each Pressure condition is written for its
    /// height and results add ρ g·r back. Absent: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gravity: Option<[f64; 3]>,
    /// Momentum transport model. Absent means laminar, so laminar settings
    /// keep the shape they were saved with before turbulence existed.
    #[serde(default, skip_serializing_if = "Momentum::is_laminar")]
    pub momentum: Momentum,
    /// Boundary type of each named region of the Fluid region STL. A region
    /// named twice is rejected rather than silently keeping the last one.
    #[serde(deserialize_with = "unique_regions")]
    pub boundaries: BTreeMap<String, Boundary>,
}

/// [`InternalFlow`] as stored. Settings saved before mesh sizing have no
/// `sizes`: their user chose one `cell_size` for the whole model, so they
/// read as Manual sizes, that size on every surface, and Generate mesh and
/// Solve don't Autosize over it. Settings with `sizes` (even empty, after
/// Remove all) read as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredInternalFlow {
    cell_size: f64,
    wall_layers: u32,
    #[serde(default)]
    sizes: Option<BTreeMap<String, f64>>,
    #[serde(default)]
    manual_sizes: bool,
    #[serde(default = "default_layer_factor")]
    layer_factor: f64,
    #[serde(default)]
    layer_gradation: Option<f64>,
    #[serde(default)]
    gravity: Option<[f64; 3]>,
    #[serde(default)]
    momentum: Momentum,
    #[serde(deserialize_with = "unique_regions")]
    boundaries: BTreeMap<String, Boundary>,
}

impl From<StoredInternalFlow> for InternalFlow {
    fn from(stored: StoredInternalFlow) -> Self {
        let (sizes, manual_sizes) = match stored.sizes {
            Some(sizes) => (sizes, stored.manual_sizes),
            None => (
                (stored.boundaries.keys())
                    .map(|name| (name.clone(), stored.cell_size))
                    .collect(),
                true,
            ),
        };
        Self {
            cell_size: stored.cell_size,
            wall_layers: stored.wall_layers,
            sizes,
            manual_sizes,
            layer_factor: stored.layer_factor,
            layer_gradation: stored.layer_gradation,
            gravity: stored.gravity,
            momentum: stored.momentum,
            boundaries: stored.boundaries,
        }
    }
}

/// Wall layers' default Layer factor (ADR 0012).
pub const DEFAULT_LAYER_FACTOR: f64 = 0.45;
/// The Layer gradation Auto uses (ADR 0012).
pub const AUTO_LAYER_GRADATION: f64 = 1.2;
/// The most wall layers (CONTEXT.md **Wall layers**: 1 to 20).
pub const MAX_WALL_LAYERS: u32 = 20;
/// Layer factor's range (CONTEXT.md).
pub const LAYER_FACTOR_RANGE: (f64, f64) = (0.01, 1.2);
/// Layer gradation's range (CONTEXT.md).
pub const LAYER_GRADATION_RANGE: (f64, f64) = (1.0, 2.0);

fn default_layer_factor() -> f64 {
    DEFAULT_LAYER_FACTOR
}

fn is_default_layer_factor(f: &f64) -> bool {
    *f == DEFAULT_LAYER_FACTOR
}

fn unique_regions<'de, D>(
    deserializer: D,
) -> std::result::Result<BTreeMap<String, Boundary>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct Unique;
    impl<'de> serde::de::Visitor<'de> for Unique {
        type Value = BTreeMap<String, Boundary>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a map from region name to boundary type")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut out = BTreeMap::new();
            while let Some((name, boundary)) = map.next_entry::<String, Boundary>()? {
                if out.contains_key(&name) {
                    return Err(serde::de::Error::custom(format!(
                        "region `{name}` is assigned twice"
                    )));
                }
                out.insert(name, boundary);
            }
            Ok(out)
        }
    }
    deserializer.deserialize_map(Unique)
}

impl Default for InternalFlow {
    /// The pipe example's base run: 0.5 mm cells, 3 wall layers, 0.1 m/s inlet.
    fn default() -> Self {
        Self {
            cell_size: 0.0005,
            wall_layers: 3,
            sizes: BTreeMap::new(),
            manual_sizes: false,
            gravity: None,
            layer_factor: DEFAULT_LAYER_FACTOR,
            layer_gradation: None,
            momentum: Momentum::Laminar {},
            boundaries: BTreeMap::from([
                ("inlet".into(), Boundary::velocity(0.1)),
                ("outlet".into(), Boundary::pressure(0.)),
                ("wall".into(), Boundary::Wall {}),
            ]),
        }
    }
}

impl InternalFlow {
    /// These settings with every length multiplied by `factor` (Change
    /// length units → resize): the cell size and an explicit inlet mixing
    /// length. Speeds and pressures are not lengths and are kept.
    pub fn scaled(&self, factor: f64) -> Self {
        let mut flow = self.clone();
        for (_, length) in flow.lengths_mut() {
            *length *= factor;
        }
        flow
    }
    /// Every length of these settings, by name: what [`Self::scaled`]
    /// multiplies.
    pub fn lengths_mut(&mut self) -> Vec<(&'static str, &mut f64)> {
        let mut lengths = vec![("cell_size", &mut self.cell_size)];
        for size in self.sizes.values_mut() {
            lengths.push(("surface_size", size));
        }
        if let Momentum::KOmegaSst {
            mixing_length: Some(length),
            ..
        } = &mut self.momentum
        {
            lengths.push(("mixing_length", length));
        }
        lengths
    }
    /// Check the settings on their own, before any surface is read.
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.cell_size.is_finite() && self.cell_size > 0.,
            "Internal-flow cell size must be positive"
        );
        ensure!(
            self.wall_layers <= MAX_WALL_LAYERS,
            "Internal flow supports at most {MAX_WALL_LAYERS} wall layers"
        );
        crate::mesh_sizing::validate(&self.sizes)?;
        ensure!(
            self.gravity.is_none_or(|g| g.iter().all(|c| c.is_finite())),
            "Gravity must be a finite vector"
        );
        let (low, high) = LAYER_FACTOR_RANGE;
        ensure!(
            self.layer_factor.is_finite() && (low..=high).contains(&self.layer_factor),
            "The Layer factor must be from {low} to {high}"
        );
        let (low, high) = LAYER_GRADATION_RANGE;
        ensure!(
            self.layer_gradation
                .is_none_or(|g| g.is_finite() && (low..=high).contains(&g)),
            "The Layer gradation must be from {low} to {high}"
        );
        if let Momentum::KOmegaSst {
            turbulence_intensity,
            mixing_length,
        } = self.momentum
        {
            ensure!(
                turbulence_intensity.is_finite()
                    && turbulence_intensity > 0.
                    && turbulence_intensity <= 1.,
                "Inlet turbulence intensity must be a fraction above 0 and at most 1"
            );
            ensure!(
                mixing_length.is_none_or(|l| l.is_finite() && l > 0.),
                "Inlet mixing length must be positive, in metres"
            );
        }
        ensure!(
            !self.boundaries.is_empty(),
            "Assign a boundary type to every region of the fluid region"
        );
        for (name, boundary) in &self.boundaries {
            validate_region_name(name)?;
            match boundary {
                Boundary::VelocityInlet { speed, .. } => ensure!(
                    speed.is_finite() && *speed > 0.,
                    "Velocity `{name}` needs a speed above 0 m/s (Reverse makes the flow leave)"
                ),
                Boundary::VolumeFlowRate {
                    volume_flow_m3_s, ..
                } => ensure!(
                    volume_flow_m3_s.is_finite() && *volume_flow_m3_s > 0.,
                    "Volume flow rate `{name}` needs a flow above 0 m³/s (Reverse makes the flow leave)"
                ),
                Boundary::MassFlowRate { mass_flow_kg_s, .. } => ensure!(
                    mass_flow_kg_s.is_finite() && *mass_flow_kg_s > 0.,
                    "Mass flow rate `{name}` needs a flow above 0 kg/s (Reverse makes the flow leave)"
                ),
                Boundary::PressureOutlet {
                    pressure_pa,
                    absolute,
                    ..
                } => {
                    ensure!(
                        pressure_pa.is_finite(),
                        "Pressure `{name}` needs a finite pressure in Pa"
                    );
                    ensure!(
                        !absolute || *pressure_pa > 0.,
                        "Pressure `{name}`: an absolute pressure must be above 0 Pa"
                    );
                }
                Boundary::Slip {} | Boundary::Wall {} => {}
            }
        }
        // docs/adr/0010: an inflow needs somewhere for the fluid to go.
        let inflow = self.boundaries.values().any(Boundary::is_inflow);
        let pressure = self.boundaries.values().any(Boundary::is_pressure);
        ensure!(!inflow || pressure, "{NO_PRESSURE}");
        Ok(())
    }

    /// What Solve warns about without blocking: a fluid region with no
    /// flow condition at all (docs/adr/0010).
    pub fn warnings(&self) -> Vec<&'static str> {
        let flows = (self.boundaries.values()).any(|b| b.is_flow() || b.is_pressure());
        if flows {
            Vec::new()
        } else {
            vec![CLOSED_BOX]
        }
    }

    /// No condition fixes the pressure level (a closed box, or flow
    /// conditions only): the solver needs a reference point.
    pub fn needs_pressure_reference(&self) -> bool {
        !self.boundaries.values().any(Boundary::is_pressure)
    }

    /// The size surface `name` is meshed at, in metres: its size rounded to
    /// a halving step of `cell_size`, or `cell_size` when it has none.
    pub fn surface_size(&self, name: &str) -> f64 {
        self.sizes.get(name).map_or(self.cell_size, |s| {
            crate::mesh_sizing::effective_size(self.cell_size, *s)
        })
    }

    /// The refinement level of surface `name`: the halvings of `cell_size`
    /// its size asks for (0 when it has none).
    pub fn surface_level(&self, name: &str) -> u32 {
        self.sizes
            .get(name)
            .map_or(0, |s| crate::mesh_sizing::level(self.cell_size, *s))
    }

    /// The Layer gradation in use: the one set, else Auto's.
    pub fn layer_gradation(&self) -> f64 {
        self.layer_gradation.unwrap_or(AUTO_LAYER_GRADATION)
    }

    /// The nominal height of the first wall layer where the local cell size
    /// is `cell`: the stack (Layer factor × `cell`) split over the layers,
    /// each the Layer gradation times the one below. 0 without layers.
    pub fn first_layer_height(&self, cell: f64) -> f64 {
        if self.wall_layers == 0 {
            return 0.;
        }
        let stack = self.layer_factor * cell;
        let growth = self.layer_gradation();
        let n = self.wall_layers as i32;
        if (growth - 1.).abs() < 1e-12 {
            stack / f64::from(self.wall_layers)
        } else {
            stack * (growth - 1.) / (growth.powi(n) - 1.)
        }
    }

    /// **Autosize**: these settings with a size for every surface of
    /// `surface` (in its own units, read at `unit_scale` metres per unit)
    /// and `cell_size` the largest of them.
    pub fn autosized(&self, surface: &FluidRegion, unit_scale: f64) -> Result<Self> {
        let surface = surface.scaled(unit_scale)?;
        let sizes = crate::mesh_sizing::autosize(&surface, &self.boundaries);
        let background = crate::mesh_sizing::background(&sizes)
            .ok_or_else(|| anyhow::anyhow!("Autosize found no surface to size"))?;
        Ok(Self {
            sizes,
            cell_size: background,
            ..self.clone()
        })
    }

    /// Check that the assignments and the surface's regions match one to one.
    pub fn validate_regions(&self, surface: &FluidRegion) -> Result<()> {
        let names: Vec<&str> = surface.regions.iter().map(|r| r.name.as_str()).collect();
        self.validate_region_names(&names)
    }

    /// [`validate_regions`](Self::validate_regions) against region names alone,
    /// so the app can say what is wrong before it creates the case.
    pub fn validate_region_names(&self, names: &[&str]) -> Result<()> {
        for name in names {
            ensure!(
                self.boundaries.contains_key(*name),
                "Region `{name}` of the fluid region has no boundary condition; give it one on Boundary conditions"
            );
        }
        for name in self.boundaries.keys() {
            ensure!(
                names.contains(&name.as_str()),
                "Unknown region `{name}`: the fluid region has {}",
                names.join(", ")
            );
        }
        for name in self.sizes.keys() {
            ensure!(
                names.contains(&name.as_str()),
                "A mesh size is set for `{name}`, which the fluid region does not have; run Autosize again"
            );
        }
        Ok(())
    }

    /// Fill the region → boundary-type table from the fluid region's region
    /// names. A region already in the table keeps its
    /// type and value; a new one gets the type its name suggests
    /// ([`guess_boundary`]); a name the STL does not have is dropped, with
    /// its mesh size.
    pub fn assign_regions<S: AsRef<str>>(&mut self, regions: &[S]) {
        let mut previous = std::mem::take(&mut self.boundaries);
        for name in regions {
            let name = name.as_ref();
            let boundary = previous
                .remove(name)
                .unwrap_or_else(|| guess_boundary(name));
            self.boundaries.insert(name.to_string(), boundary);
        }
        // A surface the model no longer has keeps no mesh size (#152).
        let names: Vec<&str> = regions.iter().map(AsRef::as_ref).collect();
        self.sizes.retain(|name, _| names.contains(&name.as_str()));
    }
}

/// The boundary type a region's name suggests: a name with "outlet" or
/// "outflow" (or exactly "out") is a pressure outlet at 0, one with "inlet" or
/// "inflow" (or exactly "in") a velocity inlet at the pipe example's 0.1 m/s,
/// and anything else a no-slip wall. Matching ignores case. The user edits the
/// result; it is only a starting point.
pub fn guess_boundary(name: &str) -> Boundary {
    let lower = name.to_ascii_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |stem: &str, word: &str| lower.contains(stem) || words.contains(&word);
    if has("outlet", "out") || lower.contains("outflow") {
        Boundary::pressure(0.)
    } else if has("inlet", "in") || lower.contains("inflow") {
        Boundary::velocity(0.1)
    } else {
        Boundary::Wall {}
    }
}

impl FluidRegion {
    /// Region names in the order of the STL's solids.
    pub fn region_names(&self) -> Vec<String> {
        self.regions.iter().map(|r| r.name.clone()).collect()
    }
}

/// Check a boundary region name: a letter first, then letters, digits and
/// underscores, and not a name the generated case reserves.
pub fn validate_region_name(name: &str) -> Result<()> {
    ensure!(
        name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
        "Region name `{name}` must start with a letter and use only letters, digits and underscores"
    );
    ensure!(
        name != BACKGROUND_PATCH && name != SURFACE_NAME,
        "Region name `{name}` is reserved"
    );
    Ok(())
}

type Vec3 = [f64; 3];
type Triangle = [Vec3; 3];

/// One named region: an ASCII STL `solid` block.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub name: String,
    pub triangles: Vec<Triangle>,
}

impl Region {
    /// Its area-weighted centre.
    pub fn centroid(&self) -> [f64; 3] {
        let mut sum = [0.; 3];
        let mut total = 0.;
        for t in &self.triangles {
            let a = 0.5 * norm(cross(sub(t[1], t[0]), sub(t[2], t[0])));
            for (i, s) in sum.iter_mut().enumerate() {
                *s += a * (t[0][i] + t[1][i] + t[2][i]) / 3.;
            }
            total += a;
        }
        if total > 0. {
            sum.map(|s| s / total)
        } else {
            sum
        }
    }
    /// Its area, in the square of its length unit.
    pub fn area(&self) -> f64 {
        self.triangles
            .iter()
            .map(|t| 0.5 * norm(cross(sub(t[1], t[0]), sub(t[2], t[0]))))
            .sum()
    }
}

/// A Fluid region surface: closed, made of named regions.
#[derive(Clone, Debug, PartialEq)]
pub struct FluidRegion {
    pub regions: Vec<Region>,
}

impl FluidRegion {
    /// Read a named-region ASCII STL. Binary STL carries no region names and is refused.
    pub fn read(path: &Path) -> Result<Self> {
        Self::read_limited(path, MAX_STL_BYTES)
    }

    /// [`read`](Self::read) refusing files larger than `limit` bytes.
    pub fn read_limited(path: &Path, limit: u64) -> Result<Self> {
        use std::io::Read;
        let file = std::fs::File::open(path)
            .with_context(|| format!("reading fluid region {}", path.display()))?;
        let mut bytes = Vec::new();
        file.take(limit + 1)
            .read_to_end(&mut bytes)
            .with_context(|| format!("reading fluid region {}", path.display()))?;
        ensure!(
            bytes.len() as u64 <= limit,
            "Fluid region STL is larger than the {} MiB limit",
            limit / (1024 * 1024)
        );
        let binary = bytes
            .get(80..84)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()) as usize)
            .and_then(|n| n.checked_mul(50)?.checked_add(84))
            == Some(bytes.len());
        ensure!(
            !binary,
            "Binary STL has no region names; export the fluid region as ASCII STL with one solid per region"
        );
        let text = std::str::from_utf8(&bytes).context("Fluid region STL is not ASCII text")?;
        Self::parse(text)
    }

    /// Parse ASCII STL text with one or more named `solid` blocks.
    pub fn parse(text: &str) -> Result<Self> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut regions: Vec<Region> = Vec::new();
        let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
        while let Some(line) = lines.next() {
            let mut words = line.split_whitespace();
            ensure!(
                words.next() == Some("solid"),
                "malformed fluid region STL: expected `solid <region>`"
            );
            let name = words
                .next()
                .context("Every solid in the fluid region STL needs a region name")?
                .to_string();
            ensure!(
                words.next().is_none(),
                "Region name `{line}` must be one word"
            );
            validate_region_name(&name)?;
            ensure!(
                regions.iter().all(|r| r.name != name),
                "Region `{name}` appears twice; put all its facets in one solid"
            );
            let mut tokens = Vec::new();
            let mut closed = false;
            for line in lines.by_ref() {
                let mut words = line.split_whitespace();
                if words.next() == Some("endsolid") {
                    let closing: Vec<_> = words.collect();
                    ensure!(
                        closing.is_empty() || closing == [name.as_str()],
                        "`endsolid` does not match `solid {name}`"
                    );
                    closed = true;
                    break;
                }
                tokens.extend(line.split_whitespace());
            }
            ensure!(closed, "Region `{name}` has no `endsolid`");
            let triangles = parse_facets(&tokens).with_context(|| format!("region `{name}`"))?;
            ensure!(!triangles.is_empty(), "Region `{name}` has no facets");
            regions.push(Region { name, triangles });
        }
        ensure!(!regions.is_empty(), "Fluid region STL has no solids");
        Ok(Self { regions })
    }

    /// The surface with every coordinate multiplied by `scale` (e.g. 0.001 for mm).
    pub fn scaled(&self, scale: f64) -> Result<Self> {
        ensure!(
            scale.is_finite() && scale > 0.,
            "Unit scale must be finite and positive"
        );
        Ok(Self {
            regions: self
                .regions
                .iter()
                .map(|r| Region {
                    name: r.name.clone(),
                    triangles: r
                        .triangles
                        .iter()
                        .map(|t| t.map(|v| v.map(|c| c * scale)))
                        .collect(),
                })
                .collect(),
        })
    }

    fn triangles(&self) -> impl Iterator<Item = &Triangle> {
        self.regions.iter().flat_map(|r| r.triangles.iter())
    }

    pub fn bounds(&self) -> BoundingBox {
        let mut b = BoundingBox {
            min: [f64::INFINITY; 3],
            max: [f64::NEG_INFINITY; 3],
        };
        for v in self.triangles().flatten() {
            b.min = [0, 1, 2].map(|i| b.min[i].min(v[i]));
            b.max = [0, 1, 2].map(|i| b.max[i].max(v[i]));
        }
        b
    }

    /// Enclosed volume, positive when the facets wind outward.
    pub fn signed_volume(&self) -> f64 {
        self.triangles()
            .map(|t| dot(t[0], cross(t[1], t[2])) / 6.)
            .sum()
    }

    /// Edges not shared by exactly two facets, across all regions.
    pub fn open_edges(&self) -> usize {
        let mut edges: HashMap<([u64; 3], [u64; 3]), usize> = HashMap::new();
        let key = |v: Vec3| v.map(|c| (c + 0.).to_bits());
        for t in self.triangles() {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (a, b) = (key(a), key(b));
                *edges
                    .entry(if a < b { (a, b) } else { (b, a) })
                    .or_default() += 1;
            }
        }
        edges.values().filter(|&&n| n != 2).count()
    }

    /// Directed edges used by more than one facet: neighbours wound the same way.
    pub fn misoriented_edges(&self) -> usize {
        let mut edges: HashMap<([u64; 3], [u64; 3]), usize> = HashMap::new();
        let key = |v: Vec3| v.map(|c| (c + 0.).to_bits());
        for t in self.triangles() {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *edges.entry((key(a), key(b))).or_default() += 1;
            }
        }
        edges.values().filter(|&&n| n > 1).count()
    }

    /// Connected pieces of the surface (facets joined through shared vertices).
    pub fn shells(&self) -> usize {
        let mut ids: HashMap<[u64; 3], usize> = HashMap::new();
        let mut parent: Vec<usize> = Vec::new();
        fn root(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        for t in self.triangles() {
            let v: Vec<usize> = t
                .iter()
                .map(|v| {
                    let next = ids.len();
                    *ids.entry(v.map(|c| (c + 0.).to_bits())).or_insert_with(|| {
                        parent.push(next);
                        next
                    })
                })
                .collect();
            for &other in &v[1..] {
                let (a, b) = (root(&mut parent, v[0]), root(&mut parent, other));
                parent[a] = b;
            }
        }
        (0..parent.len())
            .filter(|&i| root(&mut parent, i) == i)
            .count()
    }

    /// Check closedness and size, returning the outward orientation sign.
    fn orientation(&self) -> Result<f64> {
        let shells = self.shells();
        ensure!(
            shells == 1,
            "Fluid region has {shells} disjoint shells; mesh one connected fluid region"
        );
        let open = self.open_edges();
        ensure!(
            open == 0,
            "Fluid region is not closed: {open} edges are not shared by exactly two facets (regions must share their boundary vertices)"
        );
        let flipped = self.misoriented_edges();
        ensure!(
            flipped == 0,
            "Fluid region facets are not consistently oriented: {flipped} edges have neighbours wound the same way"
        );
        let volume = self.signed_volume();
        let b = self.bounds();
        let box_volume: f64 = (0..3).map(|i| b.max[i] - b.min[i]).product();
        ensure!(
            volume.is_finite() && volume.abs() > 1e-9 * box_volume && box_volume > 0.,
            "Fluid region encloses no volume"
        );
        Ok(volume.signum())
    }

    /// Whether `p` is inside the closed surface: ray parity, majority of three rays.
    pub fn contains(&self, p: Vec3) -> bool {
        const RAYS: [Vec3; 3] = [
            [0.571_428_571_4, 0.618_033_988_7, 0.533_012_798_1],
            [-0.414_213_562_3, 0.732_050_807_5, -0.541_381_265_1],
            [0.302_775_637_7, -0.381_966_011_3, 0.873_183_905_6],
        ];
        self.contains_along(p, &RAYS)
    }

    /// Ray parity along each of `rays`; inside when more than half say so. A ray
    /// through a shared edge counts both facets, so one ray can be wrong.
    fn contains_along(&self, p: Vec3, rays: &[Vec3]) -> bool {
        let inside = rays
            .iter()
            .filter(|dir| {
                let dir = normalize(**dir);
                self.triangles().filter(|t| ray_hits(p, dir, t)).count() % 2 == 1
            })
            .count();
        2 * inside > rays.len()
    }

    /// Shortest distance from `p` to the surface.
    pub fn distance(&self, p: Vec3) -> f64 {
        self.triangles()
            .map(|t| norm(sub(p, closest_point(p, t))))
            .fold(f64::INFINITY, f64::min)
    }

    /// Area-weighted outward normal sum of one region (length = area if planar).
    fn region_normal(&self, region: &Region, outward: f64) -> Vec3 {
        region.triangles.iter().fold([0.; 3], |acc, t| {
            add(
                acc,
                scale(cross(sub(t[1], t[0]), sub(t[2], t[0])), 0.5 * outward),
            )
        })
    }

    /// ASCII STL with one solid per region, for snappyHexMesh.
    pub fn to_ascii(&self) -> String {
        let mut s = String::new();
        for r in &self.regions {
            s.push_str(&format!("solid {}\n", r.name));
            for t in &r.triangles {
                let n = normalize(cross(sub(t[1], t[0]), sub(t[2], t[0])));
                s.push_str(&format!(
                    "  facet normal {:e} {:e} {:e}\n    outer loop\n",
                    n[0], n[1], n[2]
                ));
                for v in t {
                    s.push_str(&format!(
                        "      vertex {:.17e} {:.17e} {:.17e}\n",
                        v[0], v[1], v[2]
                    ));
                }
                s.push_str("    endloop\n  endfacet\n");
            }
            s.push_str(&format!("endsolid {}\n", r.name));
        }
        s
    }
}

fn parse_facets(tokens: &[&str]) -> Result<Vec<Triangle>> {
    let mut it = tokens.iter().copied();
    let mut out = Vec::new();
    let expect = |it: &mut dyn Iterator<Item = &str>, word: &str| -> Result<()> {
        ensure!(
            it.next() == Some(word),
            "malformed fluid region STL: expected `{word}`"
        );
        Ok(())
    };
    let vector = |it: &mut dyn Iterator<Item = &str>| -> Result<Vec3> {
        let mut v = [0.; 3];
        for c in &mut v {
            let word = it.next().context("incomplete STL vector")?;
            *c = word
                .parse::<f64>()
                .with_context(|| format!("invalid number `{word}` in STL"))?;
            ensure!(c.is_finite(), "STL coordinates must be finite");
        }
        Ok(v)
    };
    while let Some(word) = it.next() {
        ensure!(
            word == "facet",
            "malformed fluid region STL: expected `facet`"
        );
        expect(&mut it, "normal")?;
        // Normals are recomputed from the winding; their values are not used.
        for _ in 0..3 {
            it.next().context("incomplete STL normal")?;
        }
        expect(&mut it, "outer")?;
        expect(&mut it, "loop")?;
        let mut t = [[0.; 3]; 3];
        for v in &mut t {
            expect(&mut it, "vertex")?;
            *v = vector(&mut it)?;
        }
        expect(&mut it, "endloop")?;
        expect(&mut it, "endfacet")?;
        out.push(t);
    }
    Ok(out)
}

/// The background blockMesh grid: cubic cells of the chosen size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub origin: Vec3,
    pub cell: f64,
    pub cells: [u64; 3],
}

impl Grid {
    /// Cubic cells of `cell` around `bounds` with a margin of a few cells.
    pub fn around(bounds: &BoundingBox, cell: f64) -> Result<Self> {
        let margin = MARGIN_CELLS * cell;
        let origin = bounds.min.map(|v| v - margin);
        let mut cells = [0u64; 3];
        let mut total = 1.;
        let extent = (0..3)
            .map(|i| bounds.max[i] - bounds.min[i])
            .fold(0., f64::max);
        for (i, count) in cells.iter_mut().enumerate() {
            // Tolerate rounding so an exact multiple of the cell size stays exact.
            let n = ((bounds.max[i] - bounds.min[i] + 2. * margin) / cell - 1e-9).ceil();
            total *= n;
            if !(n.is_finite() && total <= MAX_CELLS as f64) {
                // Only a model far larger than a CFD part suggests a wrong
                // unit scale; otherwise the cells are simply too small.
                let scale = if extent > PLAUSIBLE_EXTENT {
                    format!("; the model is {extent} m across: check the unit scale")
                } else {
                    String::new()
                };
                bail!(
                    "Cell size {cell} m gives more than {MAX_CELLS} background cells in a model {extent} m across: use larger cells or a coarser Size adjustment{scale}"
                );
            }
            *count = n as u64;
        }
        Ok(Self {
            origin,
            cell,
            cells,
        })
    }
    pub fn max(&self) -> Vec3 {
        [0, 1, 2].map(|i| self.origin[i] + self.cells[i] as f64 * self.cell)
    }
    /// Centre of the background cell that contains `p`.
    pub fn cell_centre(&self, p: Vec3) -> Vec3 {
        [0, 1, 2].map(|i| {
            let k = ((p[i] - self.origin[i]) / self.cell).floor();
            self.origin[i] + (k + 0.5) * self.cell
        })
    }
}

/// A point inside the fluid for snappyHexMesh's `insidePoint`.
///
/// Starts from the largest facets of the inlet (then outlet, then any) region and
/// steps inward along each facet's inward normal by a few cell sizes. A candidate
/// is accepted only if ray parity says it is inside the closed surface. The point
/// is moved to the centre of its background cell, so it never lies on a cell
/// face; the first centre whose whole cell is inside the fluid wins. Unlike the
/// bounding-box centre, this holds for bent or otherwise non-convex regions.
pub fn inside_point(surface: &FluidRegion, flow: &InternalFlow, grid: &Grid) -> Result<Vec3> {
    let outward = surface.orientation()?;
    let rank = |name: &str| match flow.boundaries.get(name) {
        Some(Boundary::VelocityInlet { .. }) => 0,
        Some(Boundary::PressureOutlet { .. }) => 1,
        _ => 2,
    };
    let mut regions: Vec<&Region> = surface.regions.iter().collect();
    regions.sort_by_key(|r| rank(&r.name));
    let half_diagonal = 0.5 * 3f64.sqrt() * grid.cell;
    let mut candidates = Vec::new();
    for region in regions {
        let mut facets: Vec<(f64, &Triangle)> = region
            .triangles
            .iter()
            .map(|t| (norm(cross(sub(t[1], t[0]), sub(t[2], t[0]))), t))
            .filter(|(area, _)| *area > 0.)
            .collect();
        facets.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, t) in facets.into_iter().take(32) {
            let inward = scale(normalize(cross(sub(t[1], t[0]), sub(t[2], t[0]))), -outward);
            let centroid = scale(add(add(t[0], t[1]), t[2]), 1. / 3.);
            for steps in [2., 1.5, 1., 0.5, 0.25] {
                let p = add(centroid, scale(inward, steps * grid.cell));
                let centre = grid.cell_centre(p);
                if surface.contains(centre) {
                    let clearance = surface.distance(centre);
                    if clearance >= half_diagonal {
                        return Ok(centre);
                    }
                    candidates.push((centre, clearance));
                }
            }
        }
    }
    best_candidate(&candidates, grid.cell)
}

/// Fallback when no whole cell is clear: the inside candidate furthest from the
/// surface, refused below a quarter cell of clearance.
fn best_candidate(candidates: &[(Vec3, f64)], cell: f64) -> Result<Vec3> {
    let (point, clearance) = candidates
        .iter()
        .copied()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .context("No point inside the fluid region was found; check that the surface is closed and the cell size fits the passages")?;
    ensure!(
        clearance >= MIN_CLEARANCE_CELLS * cell,
        "The best point inside the fluid region is only {clearance:.3e} m from its surface (less than a quarter of the {cell} m cell); use a smaller cell size"
    );
    Ok(point)
}

/// Hydraulic diameter 4A/P of a planar region, P from the region's boundary edges.
pub(crate) fn hydraulic_diameter(region: &Region) -> f64 {
    let mut edges: HashMap<([u64; 3], [u64; 3]), (usize, f64)> = HashMap::new();
    let key = |v: Vec3| v.map(|c| (c + 0.).to_bits());
    let mut area = 0.;
    for t in &region.triangles {
        area += 0.5 * norm(cross(sub(t[1], t[0]), sub(t[2], t[0])));
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let (ka, kb) = (key(a), key(b));
            let entry = edges
                .entry(if ka < kb { (ka, kb) } else { (kb, ka) })
                .or_insert((0, norm(sub(a, b))));
            entry.0 += 1;
        }
    }
    let perimeter: f64 = edges.values().filter(|e| e.0 == 1).map(|e| e.1).sum();
    4. * area / perimeter
}

/// Refuse a cell size larger than a quarter of any inlet's hydraulic diameter:
/// such a mesh cannot resolve the passage.
fn check_resolution(surface: &FluidRegion, flow: &InternalFlow) -> Result<()> {
    for region in &surface.regions {
        if let Some(Boundary::VelocityInlet { .. }) = flow.boundaries.get(&region.name) {
            let diameter = hydraulic_diameter(region);
            let size = flow.surface_size(&region.name);
            ensure!(
                size <= MAX_CELL_PER_DIAMETER * diameter * (1. + 1e-9),
                "Cell size {} m is too coarse for inlet `{}` (hydraulic diameter {diameter:.4e} m); use at most {:.4e} m",
                size,
                region.name,
                MAX_CELL_PER_DIAMETER * diameter
            );
        }
    }
    Ok(())
}

/// One flow-through time V / Q, with Q the total velocity-inlet flow rate.
pub fn flow_through_time(surface: &FluidRegion, flow: &InternalFlow) -> f64 {
    flow_through_time_with(surface, flow, None)
}

/// [`flow_through_time`] with the fluid's density, for a mass flow rate.
/// With no flow coming in (pressure openings or a closed box) it is the
/// time to cross the region at 1 m/s: its volume's cube root.
pub fn flow_through_time_with(
    surface: &FluidRegion,
    flow: &InternalFlow,
    density_kg_m3: Option<f64>,
) -> f64 {
    let rate: f64 = surface
        .regions
        .iter()
        .filter_map(|r| {
            let boundary = flow.boundaries.get(&r.name)?;
            let area: f64 = r
                .triangles
                .iter()
                .map(|t| 0.5 * norm(cross(sub(t[1], t[0]), sub(t[2], t[0]))))
                .sum();
            volume_flow(boundary, area, density_kg_m3, &r.name)
                .ok()
                .flatten()
        })
        .filter(|q| *q > 0.)
        .sum();
    let volume = surface.signed_volume().abs();
    if rate > 0. {
        volume / rate
    } else {
        volume.cbrt()
    }
}

/// The 0-files of a RAS model.
#[derive(Clone, Debug)]
pub struct TurbulenceFields {
    pub k: String,
    pub omega: String,
    pub nut: String,
}

/// Everything an internal-flow case writes, generated before any file is touched.
#[derive(Clone, Debug)]
pub struct Prepared {
    /// Scaled named-region STL for `constant/geometry/`.
    pub surface: String,
    pub block_mesh_dict: String,
    pub snappy_hex_mesh_dict: String,
    pub u: String,
    pub p: String,
    /// `constant/momentumTransport` for the chosen [`Momentum`] model.
    pub momentum_transport: String,
    /// `0/k`, `0/omega` and `0/nut`; `None` for laminar flow.
    pub turbulence: Option<TurbulenceFields>,
    pub fv_schemes: String,
    pub fv_solution: String,
    pub control_dict: String,
    /// One flow-through time V / Q in seconds; the run covers [`FLOW_THROUGHS`].
    pub flow_through: f64,
    pub inside_point: Vec3,
    pub grid: Grid,
    /// Enclosed volume in m³ after scaling.
    pub volume: f64,
}

/// Validate and generate an internal-flow case from a surface in its own
/// units. Outlet and initial pressures (Pa) are written to `0/p` as p/ρ with
/// the fluid's density in `inputs`; without one only 0 Pa can be written.
/// The initial conditions are the `internalField`s of `0/U` and `0/p`.
pub fn prepare(
    surface: &FluidRegion,
    unit_scale: f64,
    flow: &InternalFlow,
    inputs: &crate::initial::FieldInputs,
) -> Result<Prepared> {
    flow.validate()?;
    flow.validate_regions(surface)?;
    let surface = surface.scaled(unit_scale)?;
    let outward = surface.orientation()?;
    let grid = Grid::around(&surface.bounds(), flow.cell_size)?;
    check_resolution(&surface, flow)?;
    let inside = inside_point(&surface, flow, &grid)?;
    let (u, p) = fields(&surface, flow, outward, inputs)?;
    let (u, p) = inputs.apply(&u, &p)?;
    let turbulence = turbulence_fields(&surface, flow, inputs.density_kg_m3)?;
    let through = flow_through_time_with(&surface, flow, inputs.density_kg_m3);
    Ok(Prepared {
        surface: surface.to_ascii(),
        block_mesh_dict: block_mesh_dict(&grid),
        snappy_hex_mesh_dict: snappy_hex_mesh_dict(flow, inside),
        u,
        p,
        momentum_transport: momentum_transport(&flow.momentum),
        turbulence,
        fv_schemes: fv_schemes(&flow.momentum),
        fv_solution: fv_solution(
            &flow.momentum,
            flow.needs_pressure_reference().then_some(inside),
        ),
        control_dict: control_dict(through, &flow.momentum),
        flow_through: through,
        inside_point: inside,
        grid,
        volume: surface.signed_volume().abs(),
    })
}

/// Background box of cubic cells with a single patch.
pub fn block_mesh_dict(grid: &Grid) -> String {
    let (lo, hi) = (grid.origin, grid.max());
    let corners = [
        [lo[0], lo[1], lo[2]],
        [hi[0], lo[1], lo[2]],
        [hi[0], hi[1], lo[2]],
        [lo[0], hi[1], lo[2]],
        [lo[0], lo[1], hi[2]],
        [hi[0], lo[1], hi[2]],
        [hi[0], hi[1], hi[2]],
        [lo[0], hi[1], hi[2]],
    ];
    let mut s = header("blockMeshDict");
    s.push_str("\nvertices\n(\n");
    for c in corners {
        s.push_str(&format!("    ({:.9e} {:.9e} {:.9e})\n", c[0], c[1], c[2]));
    }
    let [nx, ny, nz] = grid.cells;
    s.push_str(&format!(
        ");\n\nblocks\n(\n    hex (0 1 2 3 4 5 6 7) ({nx} {ny} {nz}) simpleGrading (1 1 1)\n);\n\nedges\n(\n);\n\n"
    ));
    s.push_str(&format!(
        "boundary\n(\n    {BACKGROUND_PATCH}\n    {{\n        type patch;\n        faces\n        (\n            (0 4 7 3)\n            (1 2 6 5)\n            (0 1 5 4)\n            (3 7 6 2)\n            (0 3 2 1)\n            (4 5 6 7)\n        );\n    }}\n);\n\nmergePatchPairs\n(\n);\n"
    ));
    s
}

/// snappyHexMeshDict: castellate, snap and add wall layers inside the region.
pub fn snappy_hex_mesh_dict(flow: &InternalFlow, inside: Vec3) -> String {
    let layers = flow.wall_layers > 0;
    let mut s = header("snappyHexMeshDict");
    s.push_str(&format!(
        "\ncastellatedMesh on;\nsnap            on;\naddLayers       {};\n\n",
        if layers { "on" } else { "off" }
    ));
    // snappyHexMesh names region patches `<geometry>_<region>` unless each
    // region is renamed; keep the region names as the patch names.
    s.push_str(&format!(
        "geometry\n{{\n    {SURFACE_NAME}\n    {{\n        type triSurface;\n        file \"{SURFACE_FILE}\";\n        regions\n        {{\n"
    ));
    for name in flow.boundaries.keys() {
        s.push_str(&format!(
            "            {name}\n            {{\n                name {name};\n            }}\n"
        ));
    }
    s.push_str("        }\n    }\n};\n\n");
    s.push_str("castellatedMeshControls\n{\n");
    s.push_str(&format!(
        "    maxLocalCells {MAX_CELLS};\n    maxGlobalCells {MAX_CELLS};\n"
    ));
    s.push_str(
        "    minRefinementCells 0;\n    maxLoadUnbalance 0.10;\n    nCellsBetweenLevels 3;\n",
    );
    s.push_str("    features\n    (\n    );\n\n");
    s.push_str(&format!(
        "    refinementSurfaces\n    {{\n        {SURFACE_NAME}\n        {{\n            level (0 0);\n            regions\n            {{\n"
    ));
    for (name, boundary) in &flow.boundaries {
        let level = flow.surface_level(name);
        s.push_str(&format!(
            "                {name}\n                {{\n                    level ({level} {level});\n                    patchInfo\n                    {{\n                        type {};\n                    }}\n                }}\n",
            boundary.patch_type()
        ));
    }
    s.push_str("            }\n        }\n    }\n\n");
    s.push_str("    resolveFeatureAngle 30;\n\n    refinementRegions\n    {\n    }\n\n");
    s.push_str(&format!(
        "    // Verified inside the fluid region; see internal_flow::inside_point.\n    insidePoint ({:.9e} {:.9e} {:.9e});\n\n",
        inside[0], inside[1], inside[2]
    ));
    s.push_str("    allowFreeStandingZoneFaces false;\n}\n\n");
    // Implicit feature snapping with multi-region snapping keeps the sharp rims
    // where inlet and outlet caps meet the wall, without an edge-feature file.
    s.push_str("snapControls\n{\n    nSmoothPatch 3;\n    tolerance 2.0;\n    nSolveIter 50;\n    nRelaxIter 5;\n    nFeatureSnapIter 10;\n    implicitFeatureSnap true;\n    explicitFeatureSnap false;\n    multiRegionFeatureSnap true;\n}\n\n");
    s.push_str("addLayersControls\n{\n    relativeSizes true;\n\n    layers\n    {\n");
    for (name, boundary) in &flow.boundaries {
        if matches!(boundary, Boundary::Wall {}) && layers {
            s.push_str(&format!(
                "        {name}\n        {{\n            nSurfaceLayers {};\n        }}\n",
                flow.wall_layers
            ));
        }
    }
    s.push_str("    }\n\n");
    // Layer factor = the whole stack relative to the local cell size
    // (ADR 0012), grown by the Layer gradation.
    let thickness = flow.layer_factor;
    s.push_str(&format!(
        "    thickness {thickness};\n    expansionRatio {};\n    minThickness {};\n",
        flow.layer_gradation(),
        (0.25 * thickness).min(0.1)
    ));
    s.push_str("    nGrow 0;\n    featureAngle 120;\n    slipFeatureAngle 30;\n    nRelaxIter 5;\n    nSmoothSurfaceNormals 1;\n    nSmoothNormals 3;\n    nSmoothThickness 10;\n    maxFaceThicknessRatio 0.5;\n    maxThicknessToMedialRatio 0.3;\n    minMedianAxisAngle 90;\n    nBufferCellsNoExtrude 0;\n    nLayerIter 50;\n}\n\n");
    s.push_str("meshQualityControls\n{\n    #includeEtc \"caseDicts/mesh/generation/meshQualityDict\"\n}\n\n");
    s.push_str("mergeTolerance 1e-6;\n");
    s
}

/// The area of `region`, and its summed normal (length = area when flat).
fn area_and_normal(surface: &FluidRegion, region: &Region, outward: f64) -> (f64, Vec3) {
    let area: f64 = region
        .triangles
        .iter()
        .map(|t| 0.5 * norm(cross(sub(t[1], t[0]), sub(t[2], t[0]))))
        .sum();
    (area, surface.region_normal(region, outward))
}

/// The volume flow (m³/s, into the fluid) a flow condition gives, or `None`
/// for any other condition. A mass flow needs the fluid's density.
fn volume_flow(
    boundary: &Boundary,
    area: f64,
    density_kg_m3: Option<f64>,
    name: &str,
) -> Result<Option<f64>> {
    let (q, reverse) = match boundary {
        Boundary::VelocityInlet { speed, reverse, .. } => (speed * area, *reverse),
        Boundary::VolumeFlowRate {
            volume_flow_m3_s,
            reverse,
            ..
        } => (*volume_flow_m3_s, *reverse),
        Boundary::MassFlowRate {
            mass_flow_kg_s,
            reverse,
        } => {
            let rho = density_kg_m3.with_context(|| {
                format!("Mass flow rate `{name}`: assign a fluid in Materials first; the mass flow is written with the fluid's density.")
            })?;
            (mass_flow_kg_s / rho, *reverse)
        }
        _ => return Ok(None),
    };
    Ok(Some(if reverse { -q } else { q }))
}

/// 0/U and 0/p: one entry per region from its boundary condition, plus the
/// empty background patch (docs/adr/0010). A constant velocity is fixed
/// along the region's normal (into the fluid, or out with Reverse); flow
/// rates and fully developed velocities use `flowRateInletVelocity`
/// (positive into the fluid, with a laminar or turbulent boundary-layer
/// profile when fully developed); a Static pressure is a fixed p with
/// `pressureInletOutletVelocity`, a Total one `totalPressure`.
fn fields(
    surface: &FluidRegion,
    flow: &InternalFlow,
    outward: f64,
    inputs: &crate::initial::FieldInputs,
) -> Result<(String, String)> {
    let density_kg_m3 = inputs.density_kg_m3;
    let mut u = String::from(
        "FoamFile { version 2.0; format ascii; class volVectorField; object U; }\ndimensions [0 1 -1 0 0 0 0];\ninternalField uniform (0 0 0);\nboundaryField\n{\n",
    );
    let mut p = String::from(
        "FoamFile { version 2.0; format ascii; class volScalarField; object p; }\ndimensions [0 2 -2 0 0 0 0];\ninternalField uniform 0;\nboundaryField\n{\n",
    );
    let developed = if flow.momentum.is_laminar() {
        "laminarBL"
    } else {
        "turbulentBL"
    };
    for region in &surface.regions {
        let name = &region.name;
        let boundary = &flow.boundaries[name];
        let (area, normal) = area_and_normal(surface, region, outward);
        let flat = area > 0. && norm(normal) >= 0.99 * area;
        let developed_profile = matches!(
            boundary,
            Boundary::VelocityInlet {
                profile: Profile::FullyDeveloped,
                ..
            } | Boundary::VolumeFlowRate {
                profile: Profile::FullyDeveloped,
                ..
            }
        );
        ensure!(
            !developed_profile || flat,
            "`{name}` must be flat for a Fully developed profile"
        );
        match boundary {
            Boundary::VelocityInlet {
                speed,
                profile: Profile::Constant,
                reverse,
            } => {
                ensure!(
                    flat,
                    "Velocity `{name}` must be flat: a constant velocity is applied along one normal; use a Volume flow rate on a curved surface"
                );
                let into = if *reverse { *speed } else { -speed };
                let v = scale(normalize(normal), into);
                let v = format!("({} {} {})", tidy(v[0]), tidy(v[1]), tidy(v[2]));
                u.push_str(&format!(
                    "{name} {{ type fixedValue; value uniform {v}; }}\n"
                ));
                p.push_str(&format!("{name} {{ type zeroGradient; }}\n"));
            }
            Boundary::VelocityInlet { speed, reverse, .. } => {
                let mean = if *reverse { -speed } else { *speed };
                u.push_str(&format!("{name} {{ type flowRateInletVelocity; meanVelocity {mean}; profile {developed}; value uniform (0 0 0); }}\n"));
                p.push_str(&format!("{name} {{ type zeroGradient; }}\n"));
            }
            Boundary::VolumeFlowRate { .. } | Boundary::MassFlowRate { .. } => {
                let q = volume_flow(boundary, area, density_kg_m3, name)?.expect("a flow rate");
                let profile = if developed_profile {
                    format!(" profile {developed};")
                } else {
                    String::new()
                };
                u.push_str(&format!("{name} {{ type flowRateInletVelocity; volumetricFlowRate {q:e};{profile} value uniform (0 0 0); }}\n"));
                p.push_str(&format!("{name} {{ type zeroGradient; }}\n"));
            }
            Boundary::PressureOutlet {
                pressure_pa,
                absolute,
                total,
                other_fluid,
            } => {
                let gage = if *absolute {
                    pressure_pa - inputs.environment_pressure_pa
                } else {
                    *pressure_pa
                };
                let set = crate::pressure::written(gage, density_kg_m3)?;
                // docs/adr/0017: the solver's pressure leaves out the
                // hydrostatic part, p − ρ g·r; at the condition's centre.
                let pressure = match flow.gravity {
                    Some(g) => tidy(set - dot(g, region.centroid())),
                    None => set,
                };
                u.push_str(&format!(
                    "{name} {{ type pressureInletOutletVelocity; value uniform (0 0 0); }}\n"
                ));
                match flow.gravity {
                    // Another fluid outside, a uniform pressure: the
                    // solver's changes with height, p/ρ − |g| (ĝ·Cf).
                    Some(g) if *other_fluid && !*total && norm(g) > 0. => {
                        let d = normalize(g);
                        p.push_str(&format!(
                            "{name} {{ type fixedProfile; profile polynomial (({set} 0) ({} 1)); direction ({} {} {}); origin 0; value uniform {pressure}; }}\n",
                            -norm(g),
                            tidy(d[0]),
                            tidy(d[1]),
                            tidy(d[2])
                        ));
                    }
                    // Total pressure takes one p0: at the centre's height.
                    _ if *total => {
                        p.push_str(&format!("{name} {{ type totalPressure; p0 uniform {pressure}; value uniform {pressure}; }}\n"));
                    }
                    _ => {
                        p.push_str(&format!(
                            "{name} {{ type fixedValue; value uniform {pressure}; }}\n"
                        ));
                    }
                }
            }
            Boundary::Slip {} => {
                u.push_str(&format!("{name} {{ type slip; }}\n"));
                p.push_str(&format!("{name} {{ type zeroGradient; }}\n"));
            }
            Boundary::Wall {} => {
                u.push_str(&format!("{name} {{ type noSlip; }}\n"));
                p.push_str(&format!("{name} {{ type zeroGradient; }}\n"));
            }
        }
    }
    u.push_str(&format!("{BACKGROUND_PATCH} {{ type noSlip; }}\n}}\n"));
    p.push_str(&format!(
        "{BACKGROUND_PATCH} {{ type zeroGradient; }}\n}}\n"
    ));
    Ok((u, p))
}

/// Inlet turbulence (docs/adr/0011): k = ½ (I U)², as established CFD tools
/// define a turbulence intensity I of the speed U, and omega = √k / (Cμ^¼ L)
/// for a length scale L. Returns (k, omega).
pub fn inlet_turbulence(intensity: f64, speed: f64, length: f64) -> (f64, f64) {
    let k = 0.5 * (intensity * speed).powi(2);
    (k, k.sqrt() / (C_MU.powf(0.25) * length))
}

/// The fastest inflow of the fluid region, with its mean speed: a velocity
/// into the fluid, or a flow rate over its area. None without inflow.
fn fastest_inflow<'a>(
    surface: &'a FluidRegion,
    flow: &InternalFlow,
    density_kg_m3: Option<f64>,
) -> Option<(&'a Region, f64)> {
    surface
        .regions
        .iter()
        .filter_map(|r| {
            let boundary = flow.boundaries.get(&r.name)?;
            let area = r.area();
            let q = volume_flow(boundary, area, density_kg_m3, &r.name).ok()??;
            (area > 0.).then_some((r, q / area))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, speed)| *speed > 0.)
}

/// The estimated Reynolds number U D / ν at the fastest inflow, with D its
/// hydraulic diameter (a hint for laminar or turbulent, ADR 0013); None
/// without inflow or a kinematic viscosity. `surface` is in metres.
pub fn estimated_reynolds(
    surface: &FluidRegion,
    flow: &InternalFlow,
    density_kg_m3: Option<f64>,
    kinematic_viscosity_m2_s: f64,
) -> Option<f64> {
    let (inlet, speed) = fastest_inflow(surface, flow, density_kg_m3)?;
    (kinematic_viscosity_m2_s > 0.)
        .then(|| speed * hydraulic_diameter(inlet) / kinematic_viscosity_m2_s)
}

/// `0/k`, `0/omega` and `0/nut` for k-omega SST, or `None` for laminar flow.
/// The initial and inflow values come from the fastest inflow
/// ([`inlet_turbulence`]): fixed at inlets, inletOutlet at pressure
/// openings; walls use y+-insensitive wall functions (continuous Spalding
/// nut with blended omega).
fn turbulence_fields(
    surface: &FluidRegion,
    flow: &InternalFlow,
    density_kg_m3: Option<f64>,
) -> Result<Option<TurbulenceFields>> {
    let Momentum::KOmegaSst {
        turbulence_intensity: intensity,
        mixing_length,
    } = flow.momentum
    else {
        return Ok(None);
    };
    // ADR 0011: each inlet's k and omega from its own mean speed and, with
    // the Automatic length scale, its own hydraulic diameter.
    let at_inlet = |region: &Region, speed: f64| {
        let length =
            mixing_length.unwrap_or_else(|| MIXING_LENGTH_FRACTION * hydraulic_diameter(region));
        inlet_turbulence(intensity, speed, length)
    };
    // The fastest inflow (velocity, or flow rate over its area) starts the
    // field and is what flows back in at the pressure openings.
    let Some((inlet, speed)) = fastest_inflow(surface, flow, density_kg_m3) else {
        bail!(
            "k-omega SST needs flow coming in (a velocity or flow rate) for its inflow turbulence"
        );
    };
    let (k0, omega0) = at_inlet(inlet, speed);
    let start = |object: &str, dimensions: &str, value: f64| {
        format!("FoamFile {{ version 2.0; format ascii; class volScalarField; object {object}; }}\ndimensions {dimensions};\ninternalField uniform {value:e};\nboundaryField\n{{\n")
    };
    let mut k = start("k", "[0 2 -2 0 0 0 0]", k0);
    let mut omega = start("omega", "[0 0 -1 0 0 0 0]", omega0);
    let mut nut = start("nut", "[0 2 -1 0 0 0 0]", 0.);
    for region in &surface.regions {
        let name = &region.name;
        let boundary = &flow.boundaries[name];
        match boundary {
            // Fixed inflow values (ADR 0011).
            b if b.is_inflow() => {
                let area = region.area();
                let speed = volume_flow(b, area, density_kg_m3, name)?
                    .filter(|q| *q > 0. && area > 0.)
                    .map(|q| q / area);
                let (ki, omegai) = speed.map_or((k0, omega0), |speed| at_inlet(region, speed));
                k.push_str(&format!(
                    "{name} {{ type fixedValue; value uniform {ki:e}; }}\n"
                ));
                omega.push_str(&format!(
                    "{name} {{ type fixedValue; value uniform {omegai:e}; }}\n"
                ));
                nut.push_str(&format!("{name} {{ type calculated; value uniform 0; }}\n"));
            }
            Boundary::VelocityInlet { .. }
            | Boundary::VolumeFlowRate { .. }
            | Boundary::MassFlowRate { .. }
            | Boundary::PressureOutlet { .. } => {
                k.push_str(&format!("{name} {{ type inletOutlet; inletValue uniform {k0:e}; value uniform {k0:e}; }}\n"));
                omega.push_str(&format!("{name} {{ type inletOutlet; inletValue uniform {omega0:e}; value uniform {omega0:e}; }}\n"));
                nut.push_str(&format!("{name} {{ type calculated; value uniform 0; }}\n"));
            }
            Boundary::Slip {} => {
                for field in [&mut k, &mut omega] {
                    field.push_str(&format!("{name} {{ type zeroGradient; }}\n"));
                }
                nut.push_str(&format!("{name} {{ type calculated; value uniform 0; }}\n"));
            }
            Boundary::Wall {} => {
                k.push_str(&format!(
                    "{name} {{ type kqRWallFunction; value uniform {k0:e}; }}\n"
                ));
                omega.push_str(&format!("{name} {{ type omegaWallFunction; blended true; value uniform {omega0:e}; }}\n"));
                nut.push_str(&format!(
                    "{name} {{ type nutUSpaldingWallFunction; value uniform 0; }}\n"
                ));
            }
        }
    }
    for field in [&mut k, &mut omega] {
        field.push_str(&format!(
            "{BACKGROUND_PATCH} {{ type zeroGradient; }}\n}}\n"
        ));
    }
    nut.push_str(&format!(
        "{BACKGROUND_PATCH} {{ type calculated; value uniform 0; }}\n}}\n"
    ));
    Ok(Some(TurbulenceFields { k, omega, nut }))
}

/// `constant/momentumTransport` for `momentum`.
fn momentum_transport(momentum: &Momentum) -> String {
    let model = match momentum {
        Momentum::Laminar {} => "simulationType laminar;\n".to_string(),
        Momentum::KOmegaSst { .. } => "simulationType RAS;\n\nRAS\n{\n    model           kOmegaSST;\n    turbulence      on;\n}\n".to_string(),
    };
    format!(
        "/* Fluidcraft internal-flow momentumTransport */\nFoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    location    \"constant\";\n    object      momentumTransport;\n}}\n\n{model}"
    )
}

/// [`FV_SCHEMES`], with limited-linear convection of k and omega and
/// the wall distance the SST blending needs when the model is k-omega SST.
fn fv_schemes(momentum: &Momentum) -> String {
    let mut s = FV_SCHEMES.to_string();
    if !momentum.is_laminar() {
        let div = "    div((nuEff*dev2(T(grad(U))))) Gauss linear;\n";
        assert!(s.contains(div));
        s = s.replace(
            div,
            &format!("    div(phi,k)      Gauss limitedLinear 1;\n    div(phi,omega)  Gauss limitedLinear 1;\n{div}"),
        );
        s.push_str("\nwallDist\n{\n    method          meshWave;\n}\n");
    }
    s
}

/// The shared PIMPLE fvSolution; k and omega share the velocity solver.
/// With no pressure condition the pressure level is fixed at 0 at
/// `reference`, a point inside the fluid.
fn fv_solution(momentum: &Momentum, reference: Option<Vec3>) -> String {
    let mut s = crate::of::FV_SOLUTION.to_string();
    if let Some([x, y, z]) = reference {
        assert!(s.contains("PIMPLE\n{\n"));
        s = s.replace(
            "PIMPLE\n{\n",
            &format!("PIMPLE\n{{\n    pRefPoint ({x:.9e} {y:.9e} {z:.9e});\n    pRefValue 0;\n"),
        );
    }
    if momentum.is_laminar() {
        return s;
    }
    assert!(s.contains("\"(U)\"") && s.contains("\"(U)Final\""));
    s.replace("\"(U)\"", "\"(U|k|omega)\"")
        .replace("\"(U)Final\"", "\"(U|k|omega)Final\"")
}

/// Drop floating-point noise below 1e-12 so axis-aligned inlets read cleanly.
fn tidy(v: f64) -> f64 {
    if v.abs() < 1e-12 {
        0.
    } else {
        v
    }
}

/// Second-order linear-upwind convection with a limited gradient. No
/// `bounded` variants: they are for steady-state (SIMPLE) runs, and these
/// runs are transient PIMPLE.
const FV_SCHEMES: &str = "/* Fluidcraft internal-flow fvSchemes */
FoamFile
{
    version     2.0;
    format      ascii;
    class       dictionary;
    location    \"system\";
    object      fvSchemes;
}

ddtSchemes
{
    default         Euler;
}

gradSchemes
{
    default         Gauss linear;
    grad(U)         cellLimited Gauss linear 1;
}

divSchemes
{
    default         none;
    div(phi,U)      Gauss linearUpwind grad(U);
    div((nuEff*dev2(T(grad(U))))) Gauss linear;
}

laplacianSchemes
{
    default         Gauss linear limited corrected 0.5;
}

interpolationSchemes
{
    default         linear;
}

snGradSchemes
{
    default         limited corrected 0.5;
}
";

/// Transient run of [`FLOW_THROUGHS`] flow-through times, written twice per
/// flow-through in ASCII (the saved-field reader's format).
fn control_dict(flow_through: f64, momentum: &Momentum) -> String {
    let end = FLOW_THROUGHS * flow_through;
    let write = flow_through / 2.;
    // Wall y+ of a RAS run, written with every field write
    // (postProcessing/yPlus/<start>/yPlus.dat), to check the wall treatment.
    let functions = if momentum.is_laminar() {
        ""
    } else {
        "functions\n{\n    #includeFunc yPlus\n}\n"
    };
    let precision = time_precision(
        &format!("{end:.6e}"),
        &format!("{write:.6e}"),
        CONTROL_DELTA_T,
    );
    let dict = format!(
        "/* Fluidcraft internal-flow controlDict: endTime = {FLOW_THROUGHS} flow-through times V/Q */
FoamFile
{{
    version     2.0;
    format      ascii;
    class       dictionary;
    location    \"system\";
    object      controlDict;
}}

solver          incompressibleFluid;
startFrom       latestTime;
startTime       0;
stopAt          endTime;
endTime         {end:.6e};
deltaT          1e-05;
writeControl    adjustableRunTime;
writeInterval   {write:.6e};
purgeWrite      0;
writeFormat     ascii;
writePrecision  6;
writeCompression off;
timeFormat      general;
timePrecision   {precision};
runTimeModifiable yes;
adjustTimeStep  yes;
maxCo           1.0;
"
    );
    dict + functions
}

/// Initial deltaT of generated internal-flow runs, s.
const CONTROL_DELTA_T: f64 = 1e-5;

/// Smallest `timePrecision` (significant digits, `timeFormat general`) that
/// names every write time of a run exactly and keeps one deltaT apart at
/// endTime distinguishable.
///
/// With `adjustableRunTime` the solver lands on multiples of the written
/// writeInterval and on endTime; a precision too small for those names makes
/// OpenFOAM raise it at run time and warn on every later start (including in
/// `foamListTimes` output). `end` and `write` are the values as written.
pub fn time_precision(end: &str, write: &str, delta_t: f64) -> usize {
    const DEFAULT: usize = 6;
    const MAX: usize = 15;
    let (Ok(end), Ok(write)) = (end.parse::<f64>(), write.parse::<f64>()) else {
        return DEFAULT;
    };
    let named = |t: f64, p: usize| {
        let name: f64 = format!("{t:.*e}", p - 1).parse().unwrap_or(f64::NAN);
        (name - t).abs() <= 1e-12 * t.abs().max(f64::MIN_POSITIVE)
    };
    let mut times = vec![end];
    if write > 0. && write.is_finite() && end.is_finite() {
        let writes = ((end / write).floor() as usize).min(10_000);
        times.extend((1..=writes).map(|k| k as f64 * write));
    }
    // Digits between endTime's leading digit and deltaT's.
    let steps = if delta_t > 0. && end > 0. {
        (end.log10().floor() - delta_t.log10().floor() + 1.).max(0.) as usize
    } else {
        0
    };
    (DEFAULT.max(steps)..=MAX)
        .find(|&p| times.iter().all(|&t| named(t, p)))
        .unwrap_or(MAX)
}

fn header(object: &str) -> String {
    format!(
        "/* Fluidcraft internal-flow {object} */\nFoamFile {{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    location    \"system\";\n    object      {object};\n}}\n"
    )
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: Vec3, s: f64) -> Vec3 {
    a.map(|c| c * s)
}
fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}
fn normalize(a: Vec3) -> Vec3 {
    let n = norm(a);
    if n > 0. {
        scale(a, 1. / n)
    } else {
        a
    }
}

/// Möller–Trumbore: does the ray from `origin` along `dir` cross the triangle?
fn ray_hits(origin: Vec3, dir: Vec3, t: &Triangle) -> bool {
    let e1 = sub(t[1], t[0]);
    let e2 = sub(t[2], t[0]);
    let h = cross(dir, e2);
    let a = dot(e1, h);
    if a.abs() < 1e-300 {
        return false;
    }
    let f = 1. / a;
    let s = sub(origin, t[0]);
    let u = f * dot(s, h);
    if !(0. ..=1.).contains(&u) {
        return false;
    }
    let q = cross(s, e1);
    let v = f * dot(dir, q);
    if v < 0. || u + v > 1. {
        return false;
    }
    f * dot(e2, q) > 0.
}

/// Closest point on a triangle (Ericson, Real-Time Collision Detection 5.1.5).
fn closest_point(p: Vec3, t: &Triangle) -> Vec3 {
    let [a, b, c] = *t;
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0. && d2 <= 0. {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0. && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return add(a, scale(ab, d1 / (d1 - d3)));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0. && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return add(a, scale(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && (d4 - d3) >= 0. && (d5 - d6) >= 0. {
        return add(b, scale(sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))));
    }
    let denom = 1. / (va + vb + vc);
    add(a, add(scale(ab, vb * denom), scale(ac, vc * denom)))
}

/// Test fixtures: closed, capped tubes with `inlet`, `outlet` and `wall` regions.
#[doc(hidden)]
pub mod fixtures {
    use super::*;

    /// A capped tube of `radius` following `path` (a polyline of centre points),
    /// `segments` facets around, inlet cap at the first point, outlet at the last.
    /// Facets wind outward. Joints use the bisector plane, so bends stay closed.
    pub fn tube(path: &[Vec3], radius: f64, segments: usize) -> FluidRegion {
        assert!(path.len() >= 2 && segments >= 3);
        let tangent = |i: usize| -> Vec3 {
            let prev = if i > 0 {
                normalize(sub(path[i], path[i - 1]))
            } else {
                [0.; 3]
            };
            let next = if i + 1 < path.len() {
                normalize(sub(path[i + 1], path[i]))
            } else {
                [0.; 3]
            };
            normalize(add(prev, next))
        };
        // A frame carried along the path keeps rings aligned (no twist).
        let first = normalize(sub(path[1], path[0]));
        let helper = if first[0].abs() < 0.9 {
            [1., 0., 0.]
        } else {
            [0., 1., 0.]
        };
        let mut side = normalize(cross(first, helper));
        let mut rings: Vec<Vec<Vec3>> = Vec::new();
        for i in 0..path.len() {
            let t = tangent(i);
            side = normalize(sub(side, scale(t, dot(side, t))));
            let up = cross(t, side);
            // Stretch the ring on the bisector plane so the tube keeps its radius.
            let seg = if i > 0 {
                normalize(sub(path[i], path[i - 1]))
            } else {
                first
            };
            let stretch = 1. / dot(seg, t).abs().max(1e-6);
            let in_plane = normalize(sub(seg, scale(t, dot(seg, t))));
            rings.push(
                (0..segments)
                    .map(|k| {
                        let a = std::f64::consts::TAU * k as f64 / segments as f64;
                        let r = add(scale(side, a.cos() * radius), scale(up, a.sin() * radius));
                        // Lengthen the component along the bend direction.
                        let along = dot(r, in_plane);
                        let r = add(r, scale(in_plane, along * (stretch - 1.)));
                        add(path[i], r)
                    })
                    .collect(),
            );
        }
        let mut wall = Vec::new();
        for w in rings.windows(2) {
            for k in 0..segments {
                let k1 = (k + 1) % segments;
                wall.push([w[0][k], w[1][k], w[1][k1]]);
                wall.push([w[0][k], w[1][k1], w[0][k1]]);
            }
        }
        let cap = |ring: &[Vec3], centre: Vec3, flip: bool| -> Vec<Triangle> {
            (0..segments)
                .map(|k| {
                    let k1 = (k + 1) % segments;
                    if flip {
                        [centre, ring[k1], ring[k]]
                    } else {
                        [centre, ring[k], ring[k1]]
                    }
                })
                .collect()
        };
        let last = path.len() - 1;
        let mut surface = FluidRegion {
            regions: vec![
                Region {
                    name: "inlet".into(),
                    triangles: cap(&rings[0], path[0], false),
                },
                Region {
                    name: "outlet".into(),
                    triangles: cap(&rings[last], path[last], true),
                },
                Region {
                    name: "wall".into(),
                    triangles: wall,
                },
            ],
        };
        if surface.signed_volume() < 0. {
            for r in &mut surface.regions {
                for t in &mut r.triangles {
                    t.swap(1, 2);
                }
            }
        }
        surface
    }

    /// A closed cuboid duct: `inlet` is the x = lo face, `outlet` the x = hi face,
    /// `wall` the rest. The inlet's first facet lies in the lower z third; the
    /// bottom face splits along x = y and the top face along x + y = 1 (unit box).
    pub fn cuboid(lo: Vec3, hi: Vec3) -> FluidRegion {
        let [x0, y0, z0] = lo;
        let [x1, y1, z1] = hi;
        let quad = |q: [Vec3; 4]| vec![[q[0], q[1], q[2]], [q[0], q[2], q[3]]];
        let inlet = quad([[x0, y1, z1], [x0, y1, z0], [x0, y0, z0], [x0, y0, z1]]);
        let outlet = quad([[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]]);
        let mut wall = quad([[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]]);
        wall.extend(quad([
            [x1, y0, z1],
            [x1, y1, z1],
            [x0, y1, z1],
            [x0, y0, z1],
        ]));
        wall.extend(quad([
            [x0, y0, z0],
            [x1, y0, z0],
            [x1, y0, z1],
            [x0, y0, z1],
        ]));
        wall.extend(quad([
            [x0, y1, z0],
            [x0, y1, z1],
            [x1, y1, z1],
            [x1, y1, z0],
        ]));
        FluidRegion {
            regions: vec![
                Region {
                    name: "inlet".into(),
                    triangles: inlet,
                },
                Region {
                    name: "outlet".into(),
                    triangles: outlet,
                },
                Region {
                    name: "wall".into(),
                    triangles: wall,
                },
            ],
        }
    }

    /// A straight capped cylinder along +z from the origin.
    pub fn cylinder(radius: f64, length: f64, segments: usize) -> FluidRegion {
        tube(&[[0.; 3], [0., 0., length]], radius, segments)
    }

    /// A U-bend: up `leg`, a semicircular bend of centreline radius `bend`, back down.
    /// Its bounding-box centre lies outside the tube.
    pub fn u_bend(radius: f64, leg: f64, bend: f64, segments: usize) -> FluidRegion {
        let mut path = vec![[0., 0., 0.], [0., 0., leg]];
        for k in 1..12 {
            let a = std::f64::consts::PI * k as f64 / 12.;
            path.push([bend - bend * a.cos(), 0., leg + bend * a.sin()]);
        }
        path.push([2. * bend, 0., leg]);
        path.push([2. * bend, 0., 0.]);
        tube(&path, radius, segments)
    }
}

#[cfg(test)]
mod tests {

    /// The pipe example's run: 3 flow-throughs = 7.862826 s, writes every
    /// 1.310471 s. timePrecision 6 cannot name 7.862826, so OpenFOAM printed a
    /// precision warning in every later tool's output (foamListTimes).
    #[test]
    fn time_precision_names_every_write_time() {
        assert_eq!(time_precision("7.862826e0", "1.310471e0", 1e-5), 7);
        assert_eq!(time_precision("1.0", "0.001", 1e-4), 6);
        assert_eq!(time_precision("2e-1", "5e-2", 1e-5), 6);
        // deltaT far below endTime's leading digit needs more digits.
        assert_eq!(time_precision("1000", "100", 1e-5), 9);
        let dict = control_dict(7.862826 / FLOW_THROUGHS, &Momentum::default());
        let entry = |key: &str| {
            dict.lines()
                .find_map(|l| l.strip_prefix(key))
                .unwrap()
                .trim()
                .trim_end_matches(';')
                .to_owned()
        };
        assert_eq!(entry("endTime"), "7.862826e0");
        let p: usize = entry("timePrecision").parse().unwrap();
        assert_eq!(p, 7, "{dict}");
        let write: f64 = entry("writeInterval").parse().unwrap();
        for t in (1..=6).map(|k| k as f64 * write) {
            let name: f64 = format!("{t:.*e}", p - 1).parse().unwrap();
            assert!(
                (name - t).abs() < 1e-12 * t,
                "write time {t} at precision {p}"
            );
        }
    }
    use super::fixtures::*;
    use super::*;

    #[test]
    fn region_names_guess_their_boundary_type() {
        for (name, expected) in [
            ("inlet", "Velocity"),
            ("Inlet_1", "Velocity"),
            ("pipe_in", "Velocity"),
            ("inflow", "Velocity"),
            ("outlet", "Pressure"),
            ("OUTLET2", "Pressure"),
            ("main_out", "Pressure"),
            ("outflow", "Pressure"),
            ("wall", "No-slip wall"),
            ("inner_wall", "No-slip wall"),
            ("bore", "No-slip wall"),
        ] {
            assert_eq!(guess_boundary(name).label(), expected, "{name}");
        }
        assert_eq!(guess_boundary("inlet"), Boundary::velocity(0.1));
        assert_eq!(guess_boundary("outlet"), Boundary::pressure(0.));
    }

    #[test]
    fn imported_regions_fill_the_table_and_keep_edits() {
        let mut flow = InternalFlow {
            boundaries: BTreeMap::from([
                ("inlet".into(), Boundary::velocity(0.4)),
                ("stale".into(), Boundary::Wall {}),
            ]),
            sizes: BTreeMap::from([("inlet".into(), 0.5), ("stale".into(), 0.25)]),
            ..Default::default()
        };
        let surface = cylinder(5., 20., 12);
        let names = surface.region_names();
        assert_eq!(names, ["inlet", "outlet", "wall"]);
        flow.assign_regions(&names);
        assert_eq!(
            flow.boundaries,
            BTreeMap::from([
                // An edited region keeps its type and value.
                ("inlet".into(), Boundary::velocity(0.4)),
                ("outlet".into(), Boundary::pressure(0.)),
                ("wall".into(), Boundary::Wall {}),
            ])
        );
        // A region the model no longer has loses its mesh size (#152).
        assert_eq!(flow.sizes, BTreeMap::from([("inlet".into(), 0.5)]));
        flow.validate_regions(&surface).unwrap();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        flow.validate_region_names(&refs).unwrap();
        let error = flow
            .validate_region_names(&["inlet", "outlet"])
            .unwrap_err()
            .to_string();
        assert!(error.contains("Unknown region `wall`"), "{error}");
    }

    #[test]
    fn parses_named_regions_and_round_trips() {
        let surface = cylinder(5., 20., 24);
        let text = surface.to_ascii();
        let parsed = FluidRegion::parse(&text).unwrap();
        let names: Vec<_> = parsed.regions.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["inlet", "outlet", "wall"]);
        assert_eq!(parsed.regions[2].triangles.len(), 48);
        assert_eq!(parsed.open_edges(), 0);
        assert_eq!(parsed.misoriented_edges(), 0);
        // Inscribed 24-gon prism: 0.5 * n * r² * sin(2π/n) * L.
        let expected = 0.5 * 24. * 25. * (std::f64::consts::TAU / 24.).sin() * 20.;
        assert!((parsed.signed_volume() - expected).abs() < 1e-9 * expected);
    }

    #[test]
    fn rejects_malformed_or_unnamed_regions() {
        let one = "facet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\n";
        let cases = [
            (format!("solid\n{one}endsolid\n"), "needs a region name"),
            (
                format!("solid inlet\n{one}endsolid inlet\nsolid inlet\n{one}endsolid inlet\n"),
                "appears twice",
            ),
            (
                format!("solid 1inlet\n{one}endsolid\n"),
                "must start with a letter",
            ),
            (format!("solid background\n{one}endsolid\n"), "reserved"),
            (format!("solid inlet\n{one}"), "no `endsolid`"),
            (
                format!("solid inlet\n{one}endsolid outlet\n"),
                "does not match",
            ),
            ("solid inlet\nendsolid inlet\n".to_string(), "no facets"),
            (String::new(), "no solids"),
        ];
        for (text, message) in cases {
            let error = format!("{:#}", FluidRegion::parse(&text).unwrap_err());
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn binary_stl_is_refused_with_a_reason() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fluid.stl");
        let mut bytes = vec![0u8; 84 + 50];
        bytes[80] = 1;
        std::fs::write(&path, bytes).unwrap();
        let error = format!("{:#}", FluidRegion::read(&path).unwrap_err());
        assert!(error.contains("no region names"), "{error}");
    }

    #[test]
    fn settings_reject_missing_unknown_and_invalid_regions() {
        let surface = cylinder(5., 20., 16);
        let flow = InternalFlow::default();
        flow.validate_regions(&surface).unwrap();

        let mut missing = flow.clone();
        missing.boundaries.remove("wall");
        let error = missing.validate_regions(&surface).unwrap_err().to_string();
        assert!(
            error.contains("Region `wall`") && error.contains("no boundary condition"),
            "{error}"
        );

        let mut unknown = flow.clone();
        unknown.boundaries.insert("side".into(), Boundary::Wall {});
        let error = unknown.validate_regions(&surface).unwrap_err().to_string();
        assert!(
            error.contains("Unknown region `side`") && error.contains("inlet, outlet, wall"),
            "{error}"
        );

        for (edit, message) in [
            (
                (|f: &mut InternalFlow| f.cell_size = 0.) as fn(&mut InternalFlow),
                "cell size",
            ),
            (|f| f.cell_size = f64::NAN, "cell size"),
            (|f| f.wall_layers = 21, "20 wall layers"),
            (
                |f| {
                    f.boundaries.insert("inlet".into(), Boundary::velocity(-1.));
                },
                "speed above 0",
            ),
            (
                |f| {
                    f.boundaries
                        .insert("outlet".into(), Boundary::pressure(f64::INFINITY));
                },
                "finite pressure in Pa",
            ),
            // docs/adr/0010: flow coming in needs a pressure condition (a
            // closed box, with no flow condition at all, is allowed).
            (
                |f| {
                    f.boundaries.insert("outlet".into(), Boundary::Wall {});
                },
                "no pressure condition",
            ),
            (
                |f| {
                    f.boundaries.insert("bad name".into(), Boundary::Wall {});
                },
                "must start with a letter",
            ),
            (|f| f.boundaries.clear(), "Assign a boundary type"),
        ] {
            let mut f = flow.clone();
            edit(&mut f);
            let error = f.validate().unwrap_err().to_string();
            assert!(error.contains(message), "{message}: {error}");
            assert!(prepare(&surface, 1., &f, &crate::initial::FieldInputs::default()).is_err());
        }
    }

    #[test]
    fn settings_json_is_strict_and_round_trips() {
        let flow = InternalFlow::default();
        let json = serde_json::to_string(&flow).unwrap();
        assert!(
            json.contains(r#""inlet":{"type":"velocity_inlet","speed":0.1}"#),
            "{json}"
        );
        assert!(json.contains(r#""wall":{"type":"wall"}"#), "{json}");
        assert_eq!(serde_json::from_str::<InternalFlow>(&json).unwrap(), flow);
        for bad in [
            r#"{"cell_size":0.001,"wall_layers":3,"boundaries":{"inlet":{"type":"jet"}}}"#,
            r#"{"cell_size":0.001,"wall_layers":3,"boundaries":{},"extra":1}"#,
            r#"{"cell_size":0.001,"wall_layers":3,"boundaries":{"inlet":{"type":"velocity_inlet","speed":1,"x":2}}}"#,
        ] {
            assert!(serde_json::from_str::<InternalFlow>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn patches_come_from_regions_with_their_types() {
        let surface = cylinder(5., 20., 16);
        let flow = InternalFlow {
            cell_size: 1.,
            ..Default::default()
        };
        let prepared =
            prepare(&surface, 1., &flow, &crate::initial::FieldInputs::default()).unwrap();
        let snappy = &prepared.snappy_hex_mesh_dict;
        for (name, kind) in [("inlet", "patch"), ("outlet", "patch"), ("wall", "wall")] {
            let block = snappy
                .split(&format!("                {name}\n"))
                .nth(1)
                .unwrap();
            assert!(block.contains(&format!("type {kind};")), "{name}: {block}");
        }
        assert!(snappy.contains("castellatedMesh on;"));
        assert!(snappy.contains("snap            on;"));
        assert!(snappy.contains("addLayers       on;"));
        assert!(snappy.contains(&format!("file \"{SURFACE_FILE}\"")));
        for name in ["inlet", "outlet", "wall"] {
            assert!(snappy.contains(&format!(
                "{name}\n            {{\n                name {name};"
            )));
        }
        let layers = snappy
            .split("    layers\n")
            .nth(1)
            .unwrap()
            .split("expansionRatio")
            .next()
            .unwrap();
        assert!(layers.contains("wall\n        {\n            nSurfaceLayers 3;"));
        assert!(!layers.contains("inlet") && !layers.contains("outlet"));
        assert!(prepared.surface.starts_with("solid inlet\n"));
        assert!(prepared.surface.contains("endsolid wall\n"));
        assert_eq!(
            prepared.block_mesh_dict.matches(BACKGROUND_PATCH).count(),
            1
        );

        let no_layers = InternalFlow {
            wall_layers: 0,
            ..flow
        };
        let snappy = prepare(
            &surface,
            1.,
            &no_layers,
            &crate::initial::FieldInputs::default(),
        )
        .unwrap()
        .snappy_hex_mesh_dict;
        assert!(snappy.contains("addLayers       off;"));
        assert!(!snappy.contains("nSurfaceLayers"));
    }

    /// #150: each condition type and option writes the OpenFOAM entries
    /// docs/adr/0010 names (flowRateInletVelocity and totalPressure as the
    /// local OpenFOAM 14 source defines them).
    /// docs/adr/0017: with gravity on, each Pressure condition is written
    /// for the solver's pressure without the hydrostatic part, p − ρ g·r:
    /// uniform at its centre's height when the same fluid is outside, and
    /// along the height (`fixedProfile`) when another fluid is.
    #[test]
    fn gravity_converts_each_pressure_condition_for_its_height() {
        let surface = cylinder(5., 20., 16);
        let inputs = crate::initial::FieldInputs::with_density(1000.);
        let g = 9.80665;
        let written = |outlet: Boundary, gravity: Option<[f64; 3]>| -> String {
            let mut flow = InternalFlow {
                cell_size: 1.,
                gravity,
                ..Default::default()
            };
            flow.boundaries.insert("outlet".into(), outlet);
            let p = prepare(&surface, 1., &flow, &inputs).unwrap().p;
            p.lines()
                .find(|l| l.starts_with("outlet {"))
                .unwrap()
                .to_string()
        };
        let down = Some([0., 0., -g]);
        // The outlet cap is at z = 20: p/ρ = 0.1 (100 Pa in water) + g·20.
        let same = written(Boundary::pressure(100.), down);
        let want = 0.1 + g * 20.;
        let value: f64 = same
            .split("uniform ")
            .nth(1)
            .and_then(|v| v.split(';').next())
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!((value - want).abs() < 1e-9, "{same}");
        assert!(same.contains("type fixedValue;"), "{same}");
        // Another fluid outside: uniform pressure, so the solver's varies
        // with height: p/ρ − g·Cf along the gravity direction.
        let other = Boundary::PressureOutlet {
            pressure_pa: 100.,
            absolute: false,
            total: false,
            other_fluid: true,
        };
        let line = written(other.clone(), down);
        let start = format!(
            "outlet {{ type fixedProfile; profile polynomial ((0.1 0) ({} 1)); direction (0 0 -1); origin 0; value uniform ",
            -g
        );
        assert!(line.starts_with(&start), "{line}");
        let value: f64 = line[start.len()..]
            .split(';')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!((value - want).abs() < 1e-9, "{line}");
        // Total pressure: p0 at the centre's height.
        let total = Boundary::PressureOutlet {
            pressure_pa: 100.,
            absolute: false,
            total: true,
            other_fluid: false,
        };
        let line = written(total, down);
        let p0: f64 = line
            .split("p0 uniform ")
            .nth(1)
            .and_then(|v| v.split(';').next())
            .unwrap()
            .parse()
            .unwrap();
        assert!((p0 - want).abs() < 1e-9, "{line}");
        // Gravity off: as before, whatever is outside.
        assert_eq!(
            written(other, None),
            "outlet { type fixedValue; value uniform 0.1; }"
        );
        // No fluid: 0 Pa still needs no density.
        let mut flow = InternalFlow {
            cell_size: 1.,
            gravity: down,
            ..Default::default()
        };
        flow.boundaries
            .insert("outlet".into(), Boundary::pressure(0.));
        prepare(&surface, 1., &flow, &crate::initial::FieldInputs::default()).unwrap();
    }

    /// Gravity and "another fluid outside" are saved only when set, so
    /// setups from before read and save the same; gravity must be finite.
    #[test]
    fn gravity_and_the_fluid_outside_are_optional_settings() {
        let flow: InternalFlow = serde_json::from_str(
            r#"{"cell_size":0.001,"wall_layers":3,"boundaries":{"outlet":{"type":"pressure_outlet","pressure_pa":0}}}"#,
        )
        .unwrap();
        assert_eq!(flow.gravity, None);
        assert_eq!(flow.boundaries["outlet"], Boundary::pressure(0.));
        let json = serde_json::to_string(&flow).unwrap();
        assert!(
            !json.contains("gravity") && !json.contains("other_fluid"),
            "{json}"
        );
        let mut on = flow.clone();
        on.gravity = Some([0., 0., -9.80665]);
        on.boundaries.insert(
            "outlet".into(),
            Boundary::PressureOutlet {
                pressure_pa: 0.,
                absolute: false,
                total: false,
                other_fluid: true,
            },
        );
        let json = serde_json::to_string(&on).unwrap();
        assert_eq!(serde_json::from_str::<InternalFlow>(&json).unwrap(), on);
        on.gravity = Some([0., 0., f64::NAN]);
        assert!(on.validate().is_err());
    }

    /// Solve warns when openings into another fluid (a liquid's openings
    /// into air) are at different heights: the free surface between them
    /// is not modelled (docs/adr/0017).
    #[test]
    fn openings_into_another_fluid_at_different_heights_warn() {
        let surface = cylinder(5., 20., 16);
        let open = |other_fluid| Boundary::PressureOutlet {
            pressure_pa: 0.,
            absolute: false,
            total: true,
            other_fluid,
        };
        let mut flow = InternalFlow {
            gravity: Some([0., 0., -9.80665]),
            ..Default::default()
        };
        flow.boundaries.insert("inlet".into(), open(true));
        flow.boundaries.insert("outlet".into(), open(true));
        assert_eq!(
            gravity_warnings(&surface, &flow, true),
            vec![OPENINGS_AT_HEIGHTS]
        );
        // The same fluid outside, or no gravity: no warning.
        flow.boundaries.insert("inlet".into(), open(false));
        assert!(gravity_warnings(&surface, &flow, true).is_empty());
        flow.boundaries.insert("inlet".into(), open(true));
        flow.gravity = None;
        assert!(gravity_warnings(&surface, &flow, true).is_empty());
        // Gravity across the pipe: both ends at one height.
        flow.gravity = Some([-9.80665, 0., 0.]);
        assert!(gravity_warnings(&surface, &flow, true).is_empty());
        // Only a liquid's openings into air (ADR 0017): a gas is not warned.
        flow.gravity = Some([0., 0., -9.80665]);
        assert!(!gravity_warnings(&surface, &flow, true).is_empty());
        assert!(gravity_warnings(&surface, &flow, false).is_empty());
    }

    #[test]
    fn every_condition_type_writes_its_openfoam_entries() {
        let surface = cylinder(5., 20., 16);
        let inputs = crate::initial::FieldInputs::with_density(1000.);
        let written = |inlet: Boundary, outlet: Boundary| {
            let mut flow = InternalFlow {
                cell_size: 1.,
                ..Default::default()
            };
            flow.boundaries.insert("inlet".into(), inlet);
            flow.boundaries.insert("outlet".into(), outlet);
            prepare(&surface, 1., &flow, &inputs).map(|p| (p.u, p.p, p.fv_solution))
        };
        let pressure = Boundary::pressure(0.);
        // Reverse: the constant velocity points out of the fluid.
        let (u, ..) = written(
            Boundary::VelocityInlet {
                speed: 0.25,
                profile: Profile::Constant,
                reverse: true,
            },
            pressure.clone(),
        )
        .unwrap();
        assert!(
            u.contains("inlet { type fixedValue; value uniform (0 0 -0.25); }"),
            "{u}"
        );
        // Fully developed: the mean, with the laminar profile.
        let (u, ..) = written(
            Boundary::VelocityInlet {
                speed: 0.25,
                profile: Profile::FullyDeveloped,
                reverse: false,
            },
            pressure.clone(),
        )
        .unwrap();
        assert!(u.contains("inlet { type flowRateInletVelocity; meanVelocity 0.25; profile laminarBL; value uniform (0 0 0); }"), "{u}");
        // Volume flow, reversed: negative (positive is into the fluid).
        let (u, ..) = written(
            Boundary::VolumeFlowRate {
                volume_flow_m3_s: 2e-3,
                profile: Profile::Constant,
                reverse: true,
            },
            pressure.clone(),
        )
        .unwrap();
        assert!(u.contains("inlet { type flowRateInletVelocity; volumetricFlowRate -2e-3; value uniform (0 0 0); }"), "{u}");
        // Mass flow: m/ρ, and it needs the fluid.
        let mass = Boundary::MassFlowRate {
            mass_flow_kg_s: 3.0,
            reverse: false,
        };
        let (u, ..) = written(mass.clone(), pressure.clone()).unwrap();
        assert!(u.contains("volumetricFlowRate 3e-3;"), "{u}");
        let mut flow = InternalFlow {
            cell_size: 1.,
            ..Default::default()
        };
        flow.boundaries.insert("inlet".into(), mass);
        let error = prepare(&surface, 1., &flow, &crate::initial::FieldInputs::default())
            .unwrap_err()
            .to_string();
        assert!(error.contains("assign a fluid"), "{error}");
        // Total pressure, absolute: less the Environment, over ρ.
        let total = Boundary::PressureOutlet {
            pressure_pa: 101_325.0 + 500.0,
            absolute: true,
            total: true,
            other_fluid: false,
        };
        let (u, p, _) = written(Boundary::Slip {}, total).unwrap();
        assert!(
            p.contains("outlet { type totalPressure; p0 uniform 0.5; value uniform 0.5; }"),
            "{p}"
        );
        assert!(
            u.contains("outlet { type pressureInletOutletVelocity; value uniform (0 0 0); }"),
            "{u}"
        );
        assert!(u.contains("inlet { type slip; }"), "{u}");
        // A fully developed profile needs a flat surface.
        let mut curved = InternalFlow {
            cell_size: 1.,
            ..Default::default()
        };
        curved.boundaries.insert(
            "wall".into(),
            Boundary::VolumeFlowRate {
                volume_flow_m3_s: 1e-3,
                profile: Profile::FullyDeveloped,
                reverse: false,
            },
        );
        let error = prepare(&surface, 1., &curved, &inputs)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("must be flat for a Fully developed"),
            "{error}"
        );
    }

    /// #150, docs/adr/0010: flow coming in without a pressure condition is
    /// refused; a closed box only warns and gets a pressure reference.
    #[test]
    fn an_inflow_needs_a_pressure_and_a_closed_box_only_warns() {
        let surface = cylinder(5., 20., 16);
        let mut flow = InternalFlow {
            cell_size: 1.,
            ..Default::default()
        };
        flow.boundaries.insert("outlet".into(), Boundary::Wall {});
        let error = flow.validate().unwrap_err().to_string();
        assert_eq!(error, NO_PRESSURE);
        // Reversed, the velocity takes flow out: no inflow, no pressure
        // needed (a reference point instead).
        flow.boundaries.insert(
            "inlet".into(),
            Boundary::VelocityInlet {
                speed: 0.1,
                profile: Profile::Constant,
                reverse: true,
            },
        );
        flow.validate().unwrap();
        assert!(flow.warnings().is_empty());
        // Closed: walls and slip only.
        flow.boundaries.insert("inlet".into(), Boundary::Slip {});
        assert_eq!(flow.warnings(), vec![CLOSED_BOX]);
        let prepared =
            prepare(&surface, 1., &flow, &crate::initial::FieldInputs::default()).unwrap();
        assert!(
            prepared.fv_solution.contains("pRefPoint ("),
            "{}",
            prepared.fv_solution
        );
        assert!(prepared.fv_solution.contains("pRefValue 0;"));
        // With no flow coming in the run lasts a crossing at 1 m/s.
        let volume = surface.signed_volume().abs();
        assert!((prepared.flow_through - volume.cbrt()).abs() < 1e-12);
        // A pressure fixes the level: no reference.
        flow.boundaries
            .insert("outlet".into(), Boundary::pressure(0.));
        let prepared =
            prepare(&surface, 1., &flow, &crate::initial::FieldInputs::default()).unwrap();
        assert!(!prepared.fv_solution.contains("pRefPoint"));
    }

    /// Conditions saved before #150 read as Constant, into the fluid, Gage
    /// Static; new options are written only when set.
    #[test]
    fn conditions_saved_before_read_with_the_defaults() {
        let old = r#"{"type":"velocity_inlet","speed":0.2}"#;
        assert_eq!(
            serde_json::from_str::<Boundary>(old).unwrap(),
            Boundary::velocity(0.2)
        );
        let old = r#"{"type":"pressure_outlet","pressure_pa":5}"#;
        assert_eq!(
            serde_json::from_str::<Boundary>(old).unwrap(),
            Boundary::pressure(5.)
        );
        assert_eq!(
            serde_json::to_string(&Boundary::velocity(0.2)).unwrap(),
            r#"{"type":"velocity_inlet","speed":0.2}"#
        );
        let total: Boundary =
            serde_json::from_str(r#"{"type":"pressure_outlet","pressure_pa":0,"total":true}"#)
                .unwrap();
        assert!(matches!(
            total,
            Boundary::PressureOutlet {
                total: true,
                absolute: false,
                ..
            }
        ));
        assert!(serde_json::from_str::<Boundary>(r#"{"type":"slip","speed":1}"#).is_err());
    }

    /// The level of `region` in a snappyHexMeshDict's refinementSurfaces.
    fn written_level(snappy: &str, region: &str) -> String {
        let refinement = snappy.split("refinementSurfaces").nth(1).unwrap();
        let block = refinement
            .split(&format!("                {region}\n"))
            .nth(1)
            .unwrap();
        block.lines().nth(1).unwrap().trim().to_owned()
    }

    #[test]
    fn autosize_sizes_every_surface_and_the_writer_refines_to_its_level() {
        // A cylinder 10 across: openings 10 / 20 = 0.5 (a 32-gon's
        // hydraulic diameter is a little under 10).
        let surface = cylinder(5., 20., 32);
        let flow = InternalFlow::default().autosized(&surface, 1.).unwrap();
        assert_eq!(
            flow.sizes.keys().collect::<Vec<_>>(),
            ["inlet", "outlet", "wall"]
        );
        assert!((flow.cell_size - 0.5).abs() < 0.005, "{}", flow.cell_size);
        assert_eq!(
            flow.cell_size,
            flow.sizes.values().copied().fold(0., f64::max)
        );
        let snappy = prepare(&surface, 1., &flow, &crate::initial::FieldInputs::default())
            .unwrap()
            .snappy_hex_mesh_dict;
        for region in ["inlet", "outlet", "wall"] {
            assert_eq!(written_level(&snappy, region), "level (0 0);", "{region}");
        }
        // A Size adjustment of 0.5 on the wall: one halving there.
        let mut finer = flow.clone();
        crate::mesh_sizing::adjust(&mut finer.sizes, &["wall".into()], 0.5).unwrap();
        assert_eq!(finer.surface_level("wall"), 1);
        assert_eq!(finer.surface_size("wall"), flow.cell_size / 2.);
        let snappy = prepare(
            &surface,
            1.,
            &finer,
            &crate::initial::FieldInputs::default(),
        )
        .unwrap()
        .snappy_hex_mesh_dict;
        assert_eq!(written_level(&snappy, "wall"), "level (1 1);");
        assert_eq!(written_level(&snappy, "inlet"), "level (0 0);");
        // Autosize reads the surface at its unit: millimetres give metres.
        let mm = InternalFlow::default().autosized(&surface, 0.001).unwrap();
        assert!((mm.cell_size - 0.0005).abs() < 0.000005);
        // A size for a surface the model does not have is refused.
        let mut stray = flow.clone();
        stray.sizes.insert("nowhere".into(), 0.5);
        assert!(prepare(
            &surface,
            1.,
            &stray,
            &crate::initial::FieldInputs::default()
        )
        .is_err());
    }

    #[test]
    fn an_inlet_refined_below_a_coarse_background_passes_the_resolution_check() {
        let surface = cylinder(5., 20., 16);
        let mut flow = InternalFlow {
            cell_size: 4.,
            ..Default::default()
        };
        // 4 is too coarse for a 10-wide inlet (at most a quarter: 2.5).
        assert!(prepare(&surface, 1., &flow, &crate::initial::FieldInputs::default()).is_err());
        flow.sizes = BTreeMap::from([
            ("inlet".into(), 1.),
            ("outlet".into(), 4.),
            ("wall".into(), 4.),
        ]);
        prepare(&surface, 1., &flow, &crate::initial::FieldInputs::default()).unwrap();
    }

    #[test]
    fn wall_layers_are_the_layer_factor_of_the_cell_size_grown_by_the_gradation() {
        let surface = cylinder(5., 20., 16);
        let flow = InternalFlow {
            cell_size: 1.,
            ..Default::default()
        };
        let layers_block = |flow: &InternalFlow| {
            let snappy = prepare(&surface, 1., flow, &crate::initial::FieldInputs::default())
                .unwrap()
                .snappy_hex_mesh_dict;
            snappy.split("addLayersControls").nth(1).unwrap().to_owned()
        };
        // ADR 0012: the whole stack is 0.45 of the cell, Auto gradation 1.2.
        let block = layers_block(&flow);
        assert!(block.contains("relativeSizes true;"));
        assert!(block.contains("    thickness 0.45;\n"), "{block}");
        assert!(block.contains("    expansionRatio 1.2;\n"));
        assert!(block.contains("    minThickness 0.1;\n"));
        assert!(!block.contains("finalLayerThickness"));
        let set = InternalFlow {
            layer_factor: 0.2,
            layer_gradation: Some(1.1),
            wall_layers: 5,
            ..flow.clone()
        };
        let block = layers_block(&set);
        assert!(block.contains("    thickness 0.2;\n"));
        assert!(block.contains("    expansionRatio 1.1;\n"));
        assert!(block.contains("    minThickness 0.05;\n"));
        assert!(block.contains("nSurfaceLayers 5;"));
        for bad in [
            InternalFlow {
                layer_factor: 0.0,
                ..flow.clone()
            },
            InternalFlow {
                layer_factor: 1.3,
                ..flow.clone()
            },
            InternalFlow {
                layer_factor: f64::NAN,
                ..flow.clone()
            },
            InternalFlow {
                layer_gradation: Some(0.9),
                ..flow.clone()
            },
            InternalFlow {
                layer_gradation: Some(2.5),
                ..flow.clone()
            },
            InternalFlow {
                wall_layers: 21,
                ..flow.clone()
            },
        ] {
            assert!(bad.validate().is_err(), "{bad:?}");
        }
        assert!(InternalFlow {
            wall_layers: 20,
            ..flow
        }
        .validate()
        .is_ok());
    }

    #[test]
    fn the_first_layer_is_the_bottom_of_the_graded_stack() {
        let flow = InternalFlow::default();
        // 3 layers, 0.45 of a 1 mm cell, growth 1.2: h (1 + 1.2 + 1.44) = 0.45.
        let h = flow.first_layer_height(0.001);
        assert!((h * (1. + 1.2 + 1.44) - 0.00045).abs() < 1e-12, "{h}");
        let even = InternalFlow {
            layer_gradation: Some(1.),
            wall_layers: 5,
            ..flow.clone()
        };
        assert!((even.first_layer_height(0.001) - 0.00009).abs() < 1e-12);
        let none = InternalFlow {
            wall_layers: 0,
            ..flow
        };
        assert_eq!(none.first_layer_height(0.001), 0.);
    }

    /// Settings saved before mesh sizing (no `sizes`, as the shipped pipe
    /// example and its variants are) chose one cell size: they read as
    /// Manual sizes, that size on every surface, so Generate mesh and Solve
    /// don't Autosize over it. Sizes removed with Remove all stay removed.
    #[test]
    fn settings_saved_before_mesh_sizing_read_as_manual_uniform_sizes() {
        let old = r#"{"cell_size":0.001,"wall_layers":3,"boundaries":{"inlet":{"type":"velocity_inlet","speed":1.0},"outlet":{"type":"pressure_outlet","pressure_pa":0.0},"wall":{"type":"wall"}}}"#;
        let flow: InternalFlow = serde_json::from_str(old).unwrap();
        assert_eq!(
            flow.sizes,
            BTreeMap::from([
                ("inlet".into(), 0.001),
                ("outlet".into(), 0.001),
                ("wall".into(), 0.001)
            ])
        );
        assert!(flow.manual_sizes);
        assert_eq!(flow.cell_size, 0.001);
        assert_eq!(flow.layer_factor, DEFAULT_LAYER_FACTOR);
        assert_eq!(flow.layer_gradation, None);
        assert_eq!(flow.surface_size("wall"), 0.001);
        assert_eq!(flow.surface_level("inlet"), 0);
        // Sized settings round-trip.
        let sized = InternalFlow {
            sizes: BTreeMap::from([("wall".into(), 0.0005)]),
            manual_sizes: false,
            layer_factor: 0.3,
            layer_gradation: Some(1.15),
            ..flow.clone()
        };
        let json = serde_json::to_string(&sized).unwrap();
        assert_eq!(serde_json::from_str::<InternalFlow>(&json).unwrap(), sized);
        // Not sized (Remove all) is written as such and read back not_sized,
        // so Autosize still runs first.
        let not_sized = InternalFlow {
            sizes: BTreeMap::new(),
            manual_sizes: false,
            ..flow
        };
        let json = serde_json::to_string(&not_sized).unwrap();
        assert!(json.contains(r#""sizes":{}"#), "{json}");
        assert_eq!(
            serde_json::from_str::<InternalFlow>(&json).unwrap(),
            not_sized
        );
        // Unknown fields are still refused.
        assert!(serde_json::from_str::<InternalFlow>(
            &json.replace("{\"cell_size\"", "{\"x\":1,\"cell_size\"")
        )
        .is_err());
        // Change length units → resize scales the sizes with the cell size.
        let resized = sized.scaled(25.4);
        assert_eq!(resized.sizes["wall"], 0.0005 * 25.4);
    }

    /// The pipe example as shipped (no sizes) reads as Manual 0.5 mm on
    /// every surface, in the base run and each variant.
    #[test]
    fn the_shipped_pipe_example_reads_its_cell_size_as_manual_sizes() {
        let text = include_str!("../examples/pipe/example.json");
        let example: serde_json::Value = serde_json::from_str(text).unwrap();
        let mut runs = vec![example["base"]["internal"].clone()];
        runs.extend(
            (example["variants"].as_array().unwrap().iter()).map(|v| v["internal"].clone()),
        );
        assert_eq!(runs.len(), 3);
        for run in runs {
            let flow: InternalFlow = serde_json::from_value(run).unwrap();
            assert!(flow.manual_sizes);
            assert_eq!(flow.sizes.len(), 3);
            assert!(
                flow.sizes.values().all(|s| *s == 0.0005),
                "{:?}",
                flow.sizes
            );
        }
    }

    /// The background-cell guard says what to change: larger cells; the
    /// unit scale only when the model is implausibly large for one.
    #[test]
    fn the_cell_guard_names_the_unit_scale_only_for_an_implausible_model() {
        let metre = BoundingBox {
            min: [0.; 3],
            max: [1.; 3],
        };
        let error = Grid::around(&metre, 0.0005).unwrap_err().to_string();
        assert!(!error.contains("unit scale"), "{error}");
        assert!(error.contains("use larger cells"), "{error}");
        // A 1 m part read in millimetres as metres: 1 km across.
        let kilometre = BoundingBox {
            min: [0.; 3],
            max: [1000.; 3],
        };
        let error = Grid::around(&kilometre, 0.5).unwrap_err().to_string();
        assert!(error.contains("check the unit scale"), "{error}");
        assert!(Grid::around(&metre, 0.05).is_ok());
    }

    #[test]
    fn boundary_types_set_velocity_and_pressure() {
        let surface = cylinder(5., 20., 16);
        let mut flow = InternalFlow {
            cell_size: 1.,
            ..Default::default()
        };
        flow.boundaries
            .insert("inlet".into(), Boundary::velocity(0.25));
        flow.boundaries
            .insert("outlet".into(), Boundary::pressure(2.5));
        // 2.5 Pa in a fluid of 1000 kg/m³ is 0.0025 m²/s² in 0/p; without a
        // fluid a non-zero pressure is refused.
        let error = prepare(&surface, 1., &flow, &crate::initial::FieldInputs::default())
            .unwrap_err()
            .to_string();
        assert!(error.contains("Assign a fluid"), "{error}");
        let p = prepare(
            &surface,
            1.,
            &flow,
            &crate::initial::FieldInputs::with_density(1000.),
        )
        .unwrap();
        // The inlet cap is at z=0, so its inward normal is +z.
        assert!(
            p.u.contains("inlet { type fixedValue; value uniform (0 0 0.25); }"),
            "{}",
            p.u
        );
        // A Static pressure: pressureInletOutletVelocity (docs/adr/0010).
        assert!(p
            .u
            .contains("outlet { type pressureInletOutletVelocity; value uniform (0 0 0); }"));
        assert!(p.u.contains("wall { type noSlip; }"));
        assert!(p.u.contains("background { type noSlip; }"));
        assert!(p.p.contains("inlet { type zeroGradient; }"));
        assert!(p
            .p
            .contains("outlet { type fixedValue; value uniform 0.0025; }"));
        assert!(p.p.contains("wall { type zeroGradient; }"));
        assert!(p.p.contains("background { type zeroGradient; }"));
        assert_eq!(p.u.matches('{').count(), p.u.matches('}').count());

        // Inward-wound facets still give an inward inlet velocity.
        let mut flipped = surface.clone();
        for r in &mut flipped.regions {
            for t in &mut r.triangles {
                t.swap(1, 2);
            }
        }
        let p = prepare(
            &flipped,
            1.,
            &flow,
            &crate::initial::FieldInputs::with_density(1000.),
        )
        .unwrap();
        assert!(p.u.contains("value uniform (0 0 0.25);"), "{}", p.u);

        // A fixed inlet velocity needs one normal: a curved region is refused.
        let mut curved = flow.clone();
        curved
            .boundaries
            .insert("wall".into(), Boundary::velocity(0.1));
        let error = prepare(
            &surface,
            1.,
            &curved,
            &crate::initial::FieldInputs::with_density(1000.),
        )
        .err()
        .unwrap()
        .to_string();
        assert!(error.contains("`wall` must be flat"), "{error}");
    }

    #[test]
    fn inside_point_is_inside_a_bent_region_where_the_box_centre_is_not() {
        let surface = u_bend(5., 40., 20., 24);
        assert_eq!(surface.open_edges(), 0);
        assert_eq!(surface.misoriented_edges(), 0);
        assert!(surface.signed_volume() > 0.);
        let centre = surface.bounds().center();
        assert!(
            !surface.contains(centre),
            "fixture must defeat the bbox centre"
        );
        let flow = InternalFlow {
            cell_size: 1.,
            ..Default::default()
        };
        let grid = Grid::around(&surface.bounds(), flow.cell_size).unwrap();
        let p = inside_point(&surface, &flow, &grid).unwrap();
        assert!(surface.contains(p));
        // The whole background cell around the point is fluid, near the inlet.
        assert!(surface.distance(p) >= 0.5 * 3f64.sqrt());
        assert!(p[2] > 0. && p[2] < 5. && p[0].hypot(p[1]) < 5.);
        let again = grid.cell_centre(p);
        assert!((0..3).all(|i| (again[i] - p[i]).abs() < 1e-9));
        let snappy = prepare(&surface, 1., &flow, &crate::initial::FieldInputs::default())
            .unwrap()
            .snappy_hex_mesh_dict;
        assert!(snappy.contains(&format!(
            "insidePoint ({:.9e} {:.9e} {:.9e});",
            p[0], p[1], p[2]
        )));
    }

    #[test]
    fn unit_scale_converts_millimetres_to_metres() {
        let surface = cylinder(5., 20., 16);
        let flow = InternalFlow {
            cell_size: 0.001,
            ..Default::default()
        };
        let p = prepare(
            &surface,
            0.001,
            &flow,
            &crate::initial::FieldInputs::default(),
        )
        .unwrap();
        let mm = surface.signed_volume();
        assert!((p.volume - mm * 1e-9).abs() < 1e-12 * mm);
        // 10 mm + 3 cells of margin each side at 1 mm = 16 cells across.
        assert_eq!(p.grid.cells[0], 16);
        assert_eq!(p.grid.cells[2], 26);
        assert!(p.inside_point[2] > 0. && p.inside_point[2] < 0.005);
        assert!(prepare(&surface, 0., &flow, &crate::initial::FieldInputs::default()).is_err());
        let error = prepare(&surface, 1., &flow, &crate::initial::FieldInputs::default())
            .unwrap_err()
            .to_string();
        assert!(error.contains("background cells"), "{error}");
    }

    #[test]
    fn open_or_inside_out_surfaces_are_reported() {
        let mut open = cylinder(5., 20., 16);
        open.regions.retain(|r| r.name != "outlet");
        let flow = InternalFlow {
            cell_size: 1.,
            boundaries: BTreeMap::from([
                ("inlet".into(), Boundary::velocity(0.1)),
                ("wall".into(), Boundary::pressure(0.)),
            ]),
            ..Default::default()
        };
        let error = prepare(&open, 1., &flow, &crate::initial::FieldInputs::default())
            .unwrap_err()
            .to_string();
        assert!(error.contains("not closed"), "{error}");
        let mut mixed = cylinder(5., 20., 16);
        for t in &mut mixed.regions[0].triangles {
            t.swap(1, 2);
        }
        let error = prepare(
            &mixed,
            1.,
            &InternalFlow {
                cell_size: 1.,
                ..Default::default()
            },
            &crate::initial::FieldInputs::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("consistently oriented"), "{error}");
    }
}

#[cfg(test)]
mod review_tests {
    use super::fixtures::*;
    use super::*;

    fn duct_flow(cell: f64) -> InternalFlow {
        InternalFlow {
            cell_size: cell,
            ..Default::default()
        }
    }

    #[test]
    fn fallback_takes_the_candidate_furthest_from_the_surface() {
        // 10 x 1 inlet: hydraulic diameter 20/11, so a 0.45 cell is allowed but no
        // whole cell fits across the 1-unit height: the fallback path is taken.
        let duct = cuboid([0.; 3], [20., 10., 1.]);
        let flow = duct_flow(0.45);
        let grid = Grid::around(&duct.bounds(), flow.cell_size).unwrap();
        let p = inside_point(&duct, &flow, &grid).unwrap();
        assert!(duct.contains(p));
        let clearance = duct.distance(p);
        assert!(
            clearance < 0.5 * 3f64.sqrt() * 0.45,
            "fallback path not taken"
        );
        // Cell centres across the height sit at z = 0.225 and 0.675.
        assert!((clearance - 0.325).abs() < 1e-9, "clearance {clearance}");
    }

    #[test]
    fn cell_too_coarse_for_the_inlet_is_refused() {
        let duct = cuboid([0.; 3], [20., 10., 1.]);
        let error = format!(
            "{:#}",
            prepare(
                &duct,
                1.,
                &duct_flow(0.5),
                &crate::initial::FieldInputs::default()
            )
            .unwrap_err()
        );
        assert!(
            error.contains("too coarse") && error.contains("inlet"),
            "{error}"
        );
        prepare(
            &duct,
            1.,
            &duct_flow(0.45),
            &crate::initial::FieldInputs::default(),
        )
        .unwrap();
    }

    #[test]
    fn wall_rejects_unknown_fields() {
        let bad = r#"{"cell_size":0.001,"wall_layers":3,"boundaries":{"wall":{"type":"wall","speed":1}}}"#;
        assert!(serde_json::from_str::<InternalFlow>(bad).is_err());
        let good = r#"{"cell_size":0.001,"wall_layers":3,"boundaries":{"wall":{"type":"wall"}}}"#;
        assert!(serde_json::from_str::<InternalFlow>(good).is_ok());
    }

    #[test]
    fn duplicate_region_keys_are_rejected() {
        let bad = r#"{"cell_size":0.001,"wall_layers":3,"boundaries":{"wall":{"type":"wall"},"wall":{"type":"wall"}}}"#;
        let error = serde_json::from_str::<InternalFlow>(bad)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("`wall`") && error.contains("twice"),
            "{error}"
        );
    }

    #[test]
    fn parser_strips_bom_and_ignores_normals() {
        let text = cylinder(5., 20., 16)
            .to_ascii()
            .replace("facet normal", "facet normal nan nan nan\n    garbage");
        assert!(
            FluidRegion::parse(&text).is_err(),
            "only the three normal values are skipped"
        );
        let mut text = String::from("\u{feff}");
        for line in cylinder(5., 20., 16).to_ascii().lines() {
            if line.trim_start().starts_with("facet normal") {
                text.push_str("  facet normal nan inf -nan\n");
            } else {
                text.push_str(line);
                text.push('\n');
            }
        }
        let parsed = FluidRegion::parse(&text).unwrap();
        assert_eq!(parsed.regions[0].name, "inlet");
        assert_eq!(parsed.regions.len(), 3);
    }

    #[test]
    fn disjoint_shells_are_reported() {
        let a = cylinder(5., 20., 16);
        let b = cylinder(5., 20., 16).scaled(1.).unwrap();
        let mut two = a.clone();
        for (r, other) in two.regions.iter_mut().zip(&b.regions) {
            r.triangles.extend(
                other
                    .triangles
                    .iter()
                    .map(|t| t.map(|v| [v[0] + 30., v[1], v[2]])),
            );
        }
        let error = format!(
            "{:#}",
            prepare(
                &two,
                1.,
                &duct_flow(1.),
                &crate::initial::FieldInputs::default()
            )
            .unwrap_err()
        );
        assert!(error.contains("2 disjoint shells"), "{error}");
    }

    #[tokio::test]
    async fn internal_case_numerics_and_run_length() {
        let dir = tempfile::tempdir().unwrap();
        let stl = dir.path().join("fluid.stl");
        let surface = cylinder(5., 30., 32);
        std::fs::write(&stl, surface.to_ascii()).unwrap();
        let setup = crate::domain::Setup {
            internal: Some(duct_flow(0.001)),
            ..Default::default()
        };
        let profile = crate::of::GeometryProfile {
            input: stl,
            scale: 0.001,
            solidcraft: None,
            add_layers: false,
        };
        let case = dir.path().join("case");
        crate::of::create_case_with_setup(
            &case,
            false,
            Some(profile),
            Some(&setup),
            &crate::initial::FieldInputs::default(),
        )
        .await
        .unwrap();
        let read = |p: &str| std::fs::read_to_string(case.join(p)).unwrap();
        assert!(read("system/fvSchemes").contains("div(phi,U)      Gauss linearUpwind grad(U);"));
        assert!(!read("system/fvSchemes").contains("bounded"));
        assert!(!read("system/fvSchemes").contains("Gauss upwind"));
        // endTime = 3 flow-through times V / Q, Q = speed x inlet area.
        let area: f64 = surface.regions[0]
            .triangles
            .iter()
            .map(|t| 0.5 * norm(cross(sub(t[1], t[0]), sub(t[2], t[0]))))
            .sum();
        let through = surface.signed_volume() / (0.1 * area * 1e3);
        let control = read("system/controlDict");
        let end: f64 = control
            .lines()
            .find_map(|l| l.strip_prefix("endTime"))
            .unwrap()
            .trim()
            .trim_end_matches(';')
            .parse()
            .unwrap();
        assert!(
            (end / (3. * through) - 1.).abs() < 1e-3,
            "endTime {end} vs {through}"
        );
        assert!(read("0/U")
            .contains("outlet { type pressureInletOutletVelocity; value uniform (0 0 0); }"));
        let snappy = read("system/snappyHexMeshDict");
        assert!(snappy.contains("#includeEtc \"caseDicts/mesh/generation/meshQualityDict\""));
        assert!(!snappy.contains("maxNonOrtho"));
    }

    #[test]
    fn fallback_below_a_quarter_cell_is_refused() {
        assert!(best_candidate(&[], 1.).is_err());
        let error = best_candidate(&[([0.; 3], 0.2), ([1.; 3], 0.24)], 1.)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("quarter") && error.contains("smaller cell"),
            "{error}"
        );
        assert_eq!(
            best_candidate(&[([0.; 3], 0.2), ([1.; 3], 0.3)], 1.).unwrap(),
            [1.; 3]
        );
    }

    #[test]
    fn oversized_stl_is_refused_before_parsing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fluid.stl");
        let text = cylinder(5., 20., 16).to_ascii();
        std::fs::write(&path, &text).unwrap();
        let limit = text.len() as u64;
        FluidRegion::read_limited(&path, limit).unwrap();
        let error = FluidRegion::read_limited(&path, limit - 1)
            .unwrap_err()
            .to_string();
        assert!(error.contains("larger than"), "{error}");
        assert_eq!(MAX_STL_BYTES, 128 * 1024 * 1024);
    }

    #[test]
    fn cell_centre_is_half_a_cell_from_the_grid_lines() {
        let grid = Grid::around(&cylinder(5., 20., 16).bounds(), 0.7).unwrap();
        for p in [[0.1, -2.3, 7.9], [4.9, 4.9, 0.01], [-4.99, 0., 19.99]] {
            let c = grid.cell_centre(p);
            for i in 0..3 {
                let f = (c[i] - grid.origin[i]) / grid.cell;
                assert!((f - f.floor() - 0.5).abs() < 1e-9, "{f}");
                assert!((c[i] - p[i]).abs() <= 0.5 * grid.cell + 1e-12);
            }
        }
    }

    #[test]
    fn a_point_on_a_facet_does_not_count_that_facet() {
        let unit = cuboid([0.; 3], [1.; 3]);
        let top = &unit.regions[2].triangles[2..4];
        let on_top = [0.25, 0.25, 1.];
        let hits = top
            .iter()
            .filter(|t| ray_hits(on_top, [0., 0., 1.], t))
            .count();
        assert_eq!(hits, 0, "a hit at t = 0 is not a crossing");
        assert_eq!(
            top.iter()
                .filter(|t| ray_hits([0.25, 0.25, 0.5], [0., 0., 1.], t))
                .count(),
            1
        );
    }

    #[test]
    fn majority_outvotes_a_ray_through_a_shared_edge() {
        let unit = cuboid([0.; 3], [1.; 3]);
        // The top face splits along x + y = 1, the bottom along x = y. An axis
        // ray through (0.75, 0.25) crosses the top diagonal: both facets count.
        let rays = [
            [0., 0., 1.],
            [-0.414_213_562_3, 0.732_050_807_5, -0.541_381_265_1],
            [0.302_775_637_7, -0.381_966_011_3, 0.873_183_905_6],
        ];
        let count = |p: Vec3, dir: Vec3| {
            unit.triangles()
                .filter(|t| ray_hits(p, normalize(dir), t))
                .count()
        };
        let inside = [0.75, 0.25, 0.5];
        assert_eq!(
            count(inside, rays[0]),
            2,
            "edge ray miscounts an inside point"
        );
        assert!(unit.contains_along(inside, &rays));
        // Below the box: the axis ray enters through the bottom diagonal (2) and
        // leaves through the top (1), an odd count for an outside point.
        let outside = [0.25, 0.25, -0.5];
        assert_eq!(
            count(outside, rays[0]),
            3,
            "edge ray miscounts an outside point"
        );
        assert!(!unit.contains_along(outside, &rays));
    }

    #[test]
    fn laminar_settings_keep_their_saved_shape() {
        let flow = InternalFlow::default();
        assert_eq!(flow.momentum, Momentum::Laminar {});
        let json = serde_json::to_value(&flow).unwrap();
        assert!(json.get("momentum").is_none(), "{json}");
        let old = r#"{"cell_size":0.001,"wall_layers":3,"boundaries":{"inlet":{"type":"velocity_inlet","speed":1},"outlet":{"type":"pressure_outlet","pressure_pa":0},"wall":{"type":"wall"}}}"#;
        assert_eq!(
            serde_json::from_str::<InternalFlow>(old).unwrap().momentum,
            Momentum::Laminar {}
        );
    }

    #[test]
    fn k_omega_sst_settings_parse_and_validate() {
        let text = r#"{"cell_size":0.0005,"wall_layers":5,"momentum":{"model":"k_omega_sst","turbulence_intensity":0.05,"mixing_length":0.0007},"boundaries":{"inlet":{"type":"velocity_inlet","speed":1},"outlet":{"type":"pressure_outlet","pressure_pa":0},"wall":{"type":"wall"}}}"#;
        let flow: InternalFlow = serde_json::from_str(text).unwrap();
        assert_eq!(
            flow.momentum,
            Momentum::KOmegaSst {
                turbulence_intensity: 0.05,
                mixing_length: Some(0.0007)
            }
        );
        flow.validate().unwrap();
        let round = serde_json::to_value(&flow).unwrap();
        assert_eq!(round["momentum"]["model"], "k_omega_sst");
        for bad in [
            r#"{"model":"k_epsilon"}"#,
            r#"{"model":"k_omega_sst","mixing_length":0.001}"#,
            r#"{"model":"laminar","extra":1}"#,
        ] {
            assert!(serde_json::from_str::<Momentum>(bad).is_err(), "{bad}");
        }
        for (intensity, length) in [(0., 0.001), (1.5, 0.001), (0.05, 0.), (f64::NAN, 0.001)] {
            let flow = InternalFlow {
                momentum: Momentum::KOmegaSst {
                    turbulence_intensity: intensity,
                    mixing_length: Some(length),
                },
                ..Default::default()
            };
            assert!(flow.validate().is_err(), "{intensity} {length}");
        }
    }

    #[test]
    fn laminar_case_writes_no_turbulence_fields() {
        let flow = InternalFlow {
            cell_size: 1.,
            ..Default::default()
        };
        let prepared = prepare(
            &cylinder(5., 20., 16),
            1.,
            &flow,
            &crate::initial::FieldInputs::default(),
        )
        .unwrap();
        assert!(prepared
            .momentum_transport
            .contains("simulationType laminar;"));
        assert!(prepared.turbulence.is_none());
        assert!(prepared.fv_solution.contains("\"(U)\""));
        assert!(!prepared.fv_schemes.contains("div(phi,k)"));
    }

    /// ADR 0011, per inlet: each inlet's k and omega come from its own
    /// mean speed (a velocity, or a flow rate over its area) and, with the
    /// Automatic length scale, 0.07 × its own hydraulic diameter. The
    /// fastest inflow sets the starting field and the pressure openings.
    #[test]
    fn each_inlet_gets_turbulence_from_its_own_speed_and_diameter() {
        let intensity = 0.05;
        let small = tube(&[[0., 0., 0.], [0., 0., 20.]], 2., 16);
        let large = tube(&[[20., 0., 0.], [20., 0., 20.]], 5., 16);
        let take = |surface: &FluidRegion, name: &str| -> Region {
            surface
                .regions
                .iter()
                .find(|r| r.name == name)
                .unwrap()
                .clone()
        };
        let mut a = take(&small, "inlet");
        a.name = "jet".into();
        let mut b = take(&large, "inlet");
        b.name = "feed".into();
        let surface = FluidRegion {
            regions: vec![
                a.clone(),
                b.clone(),
                take(&large, "outlet"),
                take(&large, "wall"),
            ],
        };
        // The jet: 3 m/s. The feed: 0.5 m/s as a volume flow rate.
        let feed_speed = 0.5;
        let mut flow = InternalFlow {
            cell_size: 1.,
            momentum: Momentum::KOmegaSst {
                turbulence_intensity: intensity,
                mixing_length: None,
            },
            ..Default::default()
        };
        flow.boundaries = BTreeMap::from([
            ("jet".into(), Boundary::velocity(3.)),
            (
                "feed".into(),
                Boundary::VolumeFlowRate {
                    volume_flow_m3_s: feed_speed * b.area(),
                    profile: Profile::Constant,
                    reverse: false,
                },
            ),
            ("outlet".into(), Boundary::pressure(0.)),
            ("wall".into(), Boundary::Wall {}),
        ]);
        let t = turbulence_fields(&surface, &flow, None).unwrap().unwrap();
        let fixed = |field: &str, patch: &str| -> f64 {
            let line = (field.lines())
                .find(|l| l.starts_with(&format!("{patch} {{")))
                .unwrap_or_else(|| panic!("no {patch} in {field}"));
            let value = line.split("uniform ").nth(1).unwrap();
            value.trim_end_matches("; }").parse().unwrap()
        };
        let close = |a: f64, b: f64| (a / b - 1.).abs() < 1e-9;
        for (name, region, speed) in [("jet", &a, 3.), ("feed", &b, feed_speed)] {
            let (k, omega) = inlet_turbulence(
                intensity,
                speed,
                MIXING_LENGTH_FRACTION * hydraulic_diameter(region),
            );
            assert!(close(fixed(&t.k, name), k), "{name}: {}", t.k);
            assert!(close(fixed(&t.omega, name), omega), "{name}: {}", t.omega);
        }
        // Different inlets, different values.
        assert!(fixed(&t.k, "jet") > 30. * fixed(&t.k, "feed"));
        // The fastest inflow (the jet) starts the field and the openings.
        let (k0, omega0) = inlet_turbulence(
            intensity,
            3.,
            MIXING_LENGTH_FRACTION * hydraulic_diameter(&a),
        );
        let internal = |field: &str| -> f64 {
            let line = (field.lines())
                .find(|l| l.starts_with("internalField uniform "))
                .unwrap();
            line["internalField uniform ".len()..]
                .trim_end_matches(';')
                .parse()
                .unwrap()
        };
        assert!(close(internal(&t.k), k0), "{}", t.k);
        assert!(close(internal(&t.omega), omega0), "{}", t.omega);
        let opening = |field: &str| -> f64 {
            let line = (field.lines()).find(|l| l.starts_with("outlet {")).unwrap();
            assert!(line.contains("type inletOutlet;"), "{line}");
            let value = line.split("inletValue uniform ").nth(1).unwrap();
            value.split(';').next().unwrap().parse().unwrap()
        };
        assert!(close(opening(&t.k), k0), "{}", t.k);
        assert!(close(opening(&t.omega), omega0), "{}", t.omega);
        // A fixed length scale is used at every inlet; the speeds still differ.
        flow.momentum = Momentum::KOmegaSst {
            turbulence_intensity: intensity,
            mixing_length: Some(0.7),
        };
        let t = turbulence_fields(&surface, &flow, None).unwrap().unwrap();
        for (name, speed) in [("jet", 3.), ("feed", feed_speed)] {
            let (k, omega) = inlet_turbulence(intensity, speed, 0.7);
            assert!(close(fixed(&t.k, name), k), "{name}");
            assert!(close(fixed(&t.omega, name), omega), "{name}");
        }
    }

    #[test]
    fn k_omega_sst_case_writes_turbulence_fields_and_wall_functions() {
        let (intensity, length, speed) = (0.05, 0.7, 2.);
        let mut flow = InternalFlow {
            cell_size: 1.,
            momentum: Momentum::KOmegaSst {
                turbulence_intensity: intensity,
                mixing_length: Some(length),
            },
            ..Default::default()
        };
        flow.boundaries
            .insert("inlet".into(), Boundary::velocity(speed));
        let prepared = prepare(
            &cylinder(5., 20., 16),
            1.,
            &flow,
            &crate::initial::FieldInputs::default(),
        )
        .unwrap();
        let transport = &prepared.momentum_transport;
        assert!(transport.contains("simulationType RAS;"), "{transport}");
        assert!(
            transport.contains("model           kOmegaSST;"),
            "{transport}"
        );
        let t = prepared.turbulence.as_ref().expect("turbulence fields");
        let entry = |field: &str, patch: &str| -> String {
            field
                .lines()
                .find(|l| l.starts_with(&format!("{patch} {{")))
                .unwrap_or_else(|| panic!("no {patch} in {field}"))
                .to_string()
        };
        // ADR 0011: k = ½ (I U)², as established CFD tools define it.
        let k0 = 0.5 * (intensity * speed).powi(2);
        let omega0 = k0.sqrt() / (0.09_f64.powf(0.25) * length);
        assert_eq!(inlet_turbulence(intensity, speed, length), (k0, omega0));
        // Re = U D / ν at the inlet: 4A/P of a 16-sided 10 m inlet.
        let surface = cylinder(5., 20., 16);
        let diameter = 10. * (std::f64::consts::PI / 16.).cos();
        let re = estimated_reynolds(&surface, &flow, None, 1e-6).unwrap();
        assert!((re / (speed * diameter / 1e-6) - 1.).abs() < 1e-9, "{re}");
        assert!(estimated_reynolds(&surface, &flow, None, 0.).is_none());
        assert!(
            t.k.contains(&format!("internalField uniform {k0:e};")),
            "{}",
            t.k
        );
        assert!(
            t.omega
                .contains(&format!("internalField uniform {omega0:e};")),
            "{}",
            t.omega
        );
        // Fixed inflow values at a velocity or flow-rate inlet (ADR 0011).
        assert_eq!(
            entry(&t.k, "inlet"),
            format!("inlet {{ type fixedValue; value uniform {k0:e}; }}")
        );
        assert_eq!(
            entry(&t.omega, "inlet"),
            format!("inlet {{ type fixedValue; value uniform {omega0:e}; }}")
        );
        assert!(entry(&t.k, "outlet").contains("type inletOutlet;"));
        assert!(entry(&t.omega, "outlet").contains("type inletOutlet;"));
        assert!(entry(&t.k, "wall").contains("type kqRWallFunction;"));
        assert!(entry(&t.omega, "wall").contains("type omegaWallFunction; blended true;"));
        assert!(entry(&t.nut, "wall").contains("type nutUSpaldingWallFunction;"));
        assert!(entry(&t.nut, "inlet").contains("type calculated;"));
        for field in [&t.k, &t.omega, &t.nut] {
            assert!(field.contains(&format!("{BACKGROUND_PATCH} {{")), "{field}");
        }
        assert!(prepared.fv_solution.contains("\"(U|k|omega)\""));
        assert!(prepared.fv_solution.contains("\"(U|k|omega)Final\""));
        for line in [
            "    div(phi,U)      Gauss linearUpwind grad(U);\n",
            "    div(phi,k)      Gauss limitedLinear 1;\n",
            "    div(phi,omega)  Gauss limitedLinear 1;\n",
            "\nwallDist\n{\n    method          meshWave;\n}\n",
        ] {
            assert!(prepared.fv_schemes.contains(line), "{line}");
        }
        // Transient PIMPLE: `bounded` is for steady-state (SIMPLE) convection.
        assert!(!prepared.fv_schemes.contains("bounded"));
        // y+ is written with every field write for k-omega SST only.
        assert!(prepared
            .control_dict
            .contains("functions\n{\n    #includeFunc yPlus\n}\n"));
    }

    #[test]
    fn laminar_control_dict_has_no_y_plus() {
        let flow = InternalFlow {
            cell_size: 1.,
            ..Default::default()
        };
        let prepared = prepare(
            &cylinder(5., 20., 16),
            1.,
            &flow,
            &crate::initial::FieldInputs::default(),
        )
        .unwrap();
        assert!(!prepared.control_dict.contains("yPlus"));
        assert!(!prepared.fv_schemes.contains("wallDist"));
    }

    #[test]
    fn automatic_mixing_length_is_7_percent_of_the_inlet_hydraulic_diameter() {
        let surface = cylinder(5., 20., 16);
        let flow = InternalFlow {
            cell_size: 1.,
            momentum: Momentum::KOmegaSst {
                turbulence_intensity: 0.05,
                mixing_length: None,
            },
            ..Default::default()
        };
        flow.validate().unwrap();
        let prepared =
            prepare(&surface, 1., &flow, &crate::initial::FieldInputs::default()).unwrap();
        let inlet = surface.regions.iter().find(|r| r.name == "inlet").unwrap();
        let length = 0.07 * hydraulic_diameter(inlet);
        // A 16-sided inlet's 4A/P is 2 r cos(π/16).
        let polygon = 0.07 * 10. * (std::f64::consts::PI / 16.).cos();
        assert!((length - polygon).abs() < 1e-9, "{length}");
        let k0 = 0.5 * (0.05_f64 * 0.1).powi(2);
        let omega0 = k0.sqrt() / (0.09_f64.powf(0.25) * length);
        let t = prepared.turbulence.unwrap();
        let after = |key: &str| -> f64 {
            let rest = &t.omega[t.omega.find(key).unwrap() + key.len()..];
            rest[..rest.find(';').unwrap()].trim().parse().unwrap()
        };
        assert!(
            (after("internalField uniform") / omega0 - 1.).abs() < 1e-9,
            "{}",
            t.omega
        );
        // The inlet's fixed omega comes from that length too.
        let inlet_omega = t.omega.lines().find(|l| l.starts_with("inlet {")).unwrap();
        let value: f64 = inlet_omega
            .split("uniform ")
            .nth(1)
            .and_then(|v| v.split(';').next())
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!((value / omega0 - 1.).abs() < 1e-9, "{inlet_omega}");
    }

    #[test]
    fn k_omega_sst_needs_a_velocity_inlet_for_its_inflow_turbulence() {
        // Reached only if validation is bypassed: k = 0 would make omega 0 and
        // the SST model singular, so the fields are refused instead.
        let surface = cylinder(5., 20., 16);
        let mut flow = InternalFlow {
            cell_size: 1.,
            momentum: Momentum::KOmegaSst {
                turbulence_intensity: 0.05,
                mixing_length: Some(0.7),
            },
            ..Default::default()
        };
        flow.boundaries.insert("inlet".into(), Boundary::Wall {});
        let err = turbulence_fields(&surface, &flow, None).unwrap_err();
        assert!(err.to_string().contains("flow coming in"), "{err}");
    }
}
