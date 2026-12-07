//! Supported single-phase box / external-solid setup, shared by native and CLI.
use crate::meshing::BoundingBox;
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "SetupRepr", into = "SetupRepr")]
pub struct Setup {
    pub envelope_min: [f64; 3],
    pub envelope_max: [f64; 3],
    /// Retained exterior fluid point in metres, not a solid-interior selector.
    pub fluid_point: [f64; 3],
    pub cell_size: f64,
    /// Internal flow (docs/adr/0002): mesh the inside of a named-region Fluid
    /// region STL instead of a box. The box fields above are then unused.
    pub internal: Option<crate::internal_flow::InternalFlow>,
    /// Shapes in the External volume meshed with smaller cells (#129).
    pub refinement_regions: Vec<RefinementRegion>,
    /// Refine near the model (#192): whether Fit to model adds its region
    /// near the model ([`crate::external_volume::FIT_REGION`]) and the case
    /// is meshed with it. Off keeps the region in the setup, unused.
    pub refine_near_model: bool,
    /// The External volume's six faces, each with its Boundary condition
    /// (#182, docs/adr/0010). Kept while Internal flow is selected, so
    /// switching back finds them, but neither saved nor written then.
    pub faces: ExternalFaces,
}

fn on() -> bool {
    true
}
fn is_on(value: &bool) -> bool {
    *value
}

/// [`Setup`] as it is saved: `faces` holds the External volume's faces;
/// the keys before #182 (`inlet_velocity`, `outlet_pressure_pa` and #159's
/// `outer_faces`) are still read, for the faces `faces` leaves out
/// (docs/adr/0026), and no longer written.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SetupRepr {
    envelope_min: [f64; 3],
    envelope_max: [f64; 3],
    fluid_point: [f64; 3],
    cell_size: f64,
    #[serde(default, skip_serializing)]
    inlet_velocity: Option<[f64; 3]>,
    #[serde(default, skip_serializing)]
    outlet_pressure_pa: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    internal: Option<crate::internal_flow::InternalFlow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    refinement_regions: Vec<RefinementRegion>,
    /// Saved only when off (#192): a setup saved without it is on.
    #[serde(default = "on", skip_serializing_if = "is_on")]
    refine_near_model: bool,
    #[serde(default, skip_serializing)]
    outer_faces: Option<OuterFaces>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    faces: Option<FacesGiven>,
}

impl From<Setup> for SetupRepr {
    fn from(setup: Setup) -> Self {
        // Internal flow has no External volume: its faces are not saved.
        let faces = (setup.internal.is_none())
            .then(|| FacesGiven(setup.faces.iter().map(|(f, b)| (f, b.clone())).collect()));
        Self {
            envelope_min: setup.envelope_min,
            envelope_max: setup.envelope_max,
            fluid_point: setup.fluid_point,
            cell_size: setup.cell_size,
            inlet_velocity: None,
            outlet_pressure_pa: None,
            internal: setup.internal,
            refinement_regions: setup.refinement_regions,
            refine_near_model: setup.refine_near_model,
            outer_faces: None,
            faces,
        }
    }
}

impl TryFrom<SetupRepr> for Setup {
    type Error = String;
    /// A setup given by hand (the command line's `--domain`, a case's
    /// `fluidcraft-domain.json`) names each face once: in `faces`, or for
    /// x-min and x-max by the older keys, never both; and Internal flow,
    /// which has no External volume, takes none.
    fn try_from(repr: SetupRepr) -> Result<Self, String> {
        let given = repr.faces.unwrap_or_default();
        if repr.internal.is_some() {
            if !given.0.is_empty() {
                return Err(INTERNAL_FLOW_FACES.into());
            }
            if repr.outer_faces.is_some_and(|o| o.any_given()) {
                return Err(INTERNAL_FLOW_OUTER_FACES.into());
            }
        }
        if !given.0.is_empty() {
            if repr.outer_faces.is_some() {
                return Err("Faces: give the External volume's faces in `faces` only; `outer_faces` is the older form of the same setting".into());
            }
            for (face, key, older) in [
                (Face::XMin, "inlet_velocity", repr.inlet_velocity.is_some()),
                (
                    Face::XMax,
                    "outlet_pressure_pa",
                    repr.outlet_pressure_pa.is_some(),
                ),
            ] {
                if older && given.0.contains_key(&face) {
                    return Err(format!(
                        "Faces: {} is given in `faces` and by the older `{key}`; give it once, in `faces`",
                        face.key()
                    ));
                }
            }
        }
        let faces = ExternalFaces::from_legacy(
            repr.inlet_velocity,
            repr.outlet_pressure_pa,
            &repr.outer_faces.unwrap_or_default(),
        )
        .with_given(&given);
        Ok(Self {
            envelope_min: repr.envelope_min,
            envelope_max: repr.envelope_max,
            fluid_point: repr.fluid_point,
            cell_size: repr.cell_size,
            internal: repr.internal,
            refinement_regions: repr.refinement_regions,
            refine_near_model: repr.refine_near_model,
            faces,
        })
    }
}

/// One of the External volume's six faces (#182). The generated box is
/// axis-aligned; z is up (gravity is −Z), so the ground under a body is
/// z-min.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Face {
    XMin,
    XMax,
    YMin,
    YMax,
    ZMin,
    ZMax,
}

impl Face {
    pub const ALL: [Self; 6] = [
        Self::XMin,
        Self::XMax,
        Self::YMin,
        Self::YMax,
        Self::ZMin,
        Self::ZMax,
    ];
    /// The face's name, in the tree and as its key in `faces`: "x-min".
    pub fn key(self) -> &'static str {
        match self {
            Self::XMin => "x-min",
            Self::XMax => "x-max",
            Self::YMin => "y-min",
            Self::YMax => "y-max",
            Self::ZMin => "z-min",
            Self::ZMax => "z-max",
        }
    }
    /// The face's patch in the generated box: "xMin".
    pub const fn patch(self) -> &'static str {
        match self {
            Self::XMin => "xMin",
            Self::XMax => "xMax",
            Self::YMin => "yMin",
            Self::YMax => "yMax",
            Self::ZMin => "zMin",
            Self::ZMax => "zMax",
        }
    }
    /// The face named `key`, if it is one.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.key() == key)
    }
    /// The axis the face is across: 0 for x, 1 for y, 2 for z.
    pub fn axis(self) -> usize {
        self as usize / 2
    }
    /// Whether the face is its axis's minimum (x-min, y-min, z-min).
    pub fn is_min(self) -> bool {
        (self as usize).is_multiple_of(2)
    }
    /// The sign of the face's outward normal along its axis: −1 for a
    /// minimum face, 1 for a maximum face.
    pub fn sign(self) -> f64 {
        if self.is_min() {
            -1.
        } else {
            1.
        }
    }
    /// The unit normal out of the fluid.
    pub fn outward(self) -> [f64; 3] {
        let mut normal = [0.; 3];
        normal[self.axis()] = self.sign();
        normal
    }
    /// Where this face of `bounds` lies on its axis.
    pub fn coordinate(self, bounds: &BoundingBox) -> f64 {
        if self.is_min() {
            bounds.min[self.axis()]
        } else {
            bounds.max[self.axis()]
        }
    }
    /// Move this face of `bounds` to `value` on its axis.
    pub fn set_coordinate(self, bounds: &mut BoundingBox, value: f64) {
        let axis = self.axis();
        if self.is_min() {
            bounds.min[axis] = value;
        } else {
            bounds.max[axis] = value;
        }
    }
}

/// The External volume's six faces as surfaces (#184: the 3D view draws and
/// picks them), in [`Face::ALL`]'s order: two triangles each, spanning
/// its side of `bounds`.
pub fn external_volume_faces(bounds: &BoundingBox) -> Vec<crate::step_faces::FaceGroup> {
    Face::ALL
        .into_iter()
        .map(|face| {
            let axis = face.axis();
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let plane = face.coordinate(bounds);
            let corner = |a: f64, b: f64| {
                let mut p = [0.; 3];
                p[axis] = plane;
                p[u] = a;
                p[v] = b;
                p
            };
            let (u0, u1, v0, v1) = (bounds.min[u], bounds.max[u], bounds.min[v], bounds.max[v]);
            crate::step_faces::FaceGroup {
                triangles: vec![
                    [corner(u0, v0), corner(u1, v0), corner(u1, v1)],
                    [corner(u0, v0), corner(u1, v1), corner(u0, v1)],
                ],
            }
        })
        .collect()
}

/// The generated box's patches, one per face, in [`Face::ALL`]'s order.
pub const BOX_PATCHES: [&str; 6] = {
    let mut patches = [""; 6];
    let mut i = 0;
    while i < patches.len() {
        patches[i] = Face::ALL[i].patch();
        i += 1;
    }
    patches
};
/// Why Internal flow refuses the older outer faces (#157 story 25).
pub const INTERNAL_FLOW_OUTER_FACES: &str = "Outer faces belong to External flow's External volume; Internal flow has none, so remove `outer_faces` from the setup and set its surfaces' Boundary conditions instead";
/// Why Internal flow refuses `faces` (#182).
pub const INTERNAL_FLOW_FACES: &str = "Faces belong to External flow's External volume; Internal flow has none, so remove `faces` from the setup and set its surfaces' Boundary conditions instead";
/// Why Solve is blocked: no face lets flow in, and none fixes the pressure
/// (docs/adr/0010).
pub const NO_INFLOW_OR_PRESSURE: &str = "Boundary conditions: the External volume needs flow coming in and a pressure condition. Give one face a Velocity, Volume flow rate or Mass flow rate, and one a Pressure.";
/// Why Solve is blocked: no face lets flow in.
pub const NO_INFLOW: &str = "Boundary conditions: no face of the External volume has flow coming in. Give one face a Velocity, Volume flow rate or Mass flow rate.";
/// Why Solve is blocked: flow comes in, but no face fixes the pressure.
pub const NO_PRESSURE: &str = "Boundary conditions: the External volume has flow coming in but no pressure condition. Add a Pressure where the flow leaves.";

/// The External volume's six faces, each with a Boundary condition of
/// Internal flow's types (#182, docs/adr/0010): any face can be the inlet
/// or the outlet. Saved as a map from each face's key to its condition.
#[derive(Clone, Debug, PartialEq)]
pub struct ExternalFaces([Boundary; 6]);

use crate::internal_flow::Boundary;

impl Default for ExternalFaces {
    /// A new External flow study: a Velocity inlet on x-min, a Pressure
    /// outlet on x-max, Slip/Symmetry on the other four (docs/adr/0026).
    fn default() -> Self {
        Self::from_legacy(None, None, &OuterFaces::default())
    }
}

impl Serialize for ExternalFaces {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = s.serialize_map(Some(6))?;
        for (face, boundary) in self.iter() {
            map.serialize_entry(face.key(), boundary)?;
        }
        map.end()
    }
}

impl ExternalFaces {
    /// The faces of a setup saved before #182: x-min a Velocity of the
    /// inlet velocity's x component (0.1 m/s when none was saved), x-max
    /// a static gage Pressure of the outlet pressure (0 Pa), and each
    /// side group as saved, Slip/Symmetry unless a wall (#159). The inlet
    /// velocity's y and z components, along the face, are not kept.
    pub fn from_legacy(
        inlet_velocity: Option<[f64; 3]>,
        outlet_pressure_pa: Option<f64>,
        outer: &OuterFaces,
    ) -> Self {
        let side = |group: SideGroup| match outer.side(group) {
            Side::Slip => Boundary::Slip {},
            Side::Wall => Boundary::Wall {},
        };
        Self([
            Boundary::velocity(inlet_velocity.map_or(0.1, |v| v[0])),
            Boundary::pressure(outlet_pressure_pa.unwrap_or(0.)),
            side(SideGroup::Lower),
            side(SideGroup::Upper),
            side(SideGroup::Sides),
            side(SideGroup::Sides),
        ])
    }
    /// These faces with each face `given` names taking its condition.
    pub fn with_given(mut self, given: &FacesGiven) -> Self {
        for (face, boundary) in &given.0 {
            self.set(*face, boundary.clone());
        }
        self
    }
    /// The faces of a saved document's `domain_setup` object: `faces`
    /// over the older keys, as [`Setup`] reads them, but without refusing
    /// a document that holds both (an older build keeps `faces` and may
    /// have written the older keys beside it): `faces` wins.
    pub fn read(object: &serde_json::Map<String, serde_json::Value>) -> anyhow::Result<Self> {
        let value = |key: &str| object.get(key).filter(|v| !v.is_null()).cloned();
        let inlet = value("inlet_velocity")
            .map(serde_json::from_value)
            .transpose()?;
        let outlet = value("outlet_pressure_pa")
            .map(serde_json::from_value)
            .transpose()?;
        let outer: OuterFaces = value("outer_faces")
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default();
        let given: FacesGiven = value("faces")
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default();
        Ok(Self::from_legacy(inlet, outlet, &outer).with_given(&given))
    }
    pub fn get(&self, face: Face) -> &Boundary {
        &self.0[face as usize]
    }
    pub fn set(&mut self, face: Face, boundary: Boundary) {
        self.0[face as usize] = boundary;
    }
    /// Each face with its condition, in [`Face::ALL`]'s order.
    pub fn iter(&self) -> impl Iterator<Item = (Face, &Boundary)> {
        Face::ALL.into_iter().zip(self.0.iter())
    }
    /// What Solve still needs from the faces (docs/adr/0010): flow coming
    /// in and a pressure condition. None when both are there.
    pub fn missing(&self) -> Option<&'static str> {
        let inflow = self.0.iter().any(Boundary::is_inflow);
        let pressure = self.0.iter().any(Boundary::is_pressure);
        match (inflow, pressure) {
            (true, true) => None,
            (false, false) => Some(NO_INFLOW_OR_PRESSURE),
            (false, true) => Some(NO_INFLOW),
            (true, false) => Some(NO_PRESSURE),
        }
    }
    /// Each face's own values (a speed above 0, a finite pressure): what a
    /// case is written with. Faces without an inflow or a pressure are
    /// written too; only Solve needs them ([`Self::validate`]).
    pub fn validate_values(&self) -> Result<()> {
        for (face, boundary) in self.iter() {
            boundary.validate(face.key())?;
        }
        Ok(())
    }
    /// What Solve needs (docs/adr/0010): each face's own values, then flow
    /// coming in and a pressure condition ([`Self::missing`]). Creating,
    /// updating and meshing the case need only [`Self::validate_values`].
    pub fn validate(&self) -> Result<()> {
        self.validate_values()?;
        match self.missing() {
            Some(why) => anyhow::bail!("{why}"),
            None => Ok(()),
        }
    }
    /// `0/U`, `0/p`, `0/nut` and `0/nuTilda` of an External flow case: each
    /// face's patch with its condition, written for `0/U` and `0/p` as
    /// Internal flow writes the same condition on a surface
    /// ([`crate::internal_flow::boundary_entries`]; the case is laminar, so a
    /// Fully developed value has the laminar profile), and the imported
    /// model's surface `surface`, if any, a no-slip wall. External flow's
    /// `0/nut` and `0/nuTilda` (read by no laminar solver) keep what the
    /// box's faces had before #182: zero gradient, and a fixed 1e-05
    /// `nuTilda` on walls and where flow comes in.
    pub fn fields(
        &self,
        surface: Option<&str>,
        inputs: &crate::initial::FieldInputs,
    ) -> Result<[String; 4]> {
        let start = |class: &str, object: &str, dimensions: &str, value: &str| {
            format!("FoamFile {{ version 2.0; format ascii; class {class}; object {object}; }}\ndimensions {dimensions};\ninternalField uniform {value};\nboundaryField\n{{\n")
        };
        let mut u = start("volVectorField", "U", "[0 1 -1 0 0 0 0]", "(0 0 0)");
        let mut p = start("volScalarField", "p", "[0 2 -2 0 0 0 0]", "0");
        let mut nut = start("volScalarField", "nut", "[0 2 -1 0 0 0 0]", "0");
        let mut nu_tilda = start("volScalarField", "nuTilda", "[0 2 -1 0 0 0 0]", "0");
        const ZERO_GRADIENT: &str = "type zeroGradient;";
        const FIXED: &str = "type fixedValue; value uniform 1e-05;";
        for (face, boundary) in self.iter() {
            let patch = face.patch();
            let (u_entry, p_entry) = crate::internal_flow::boundary_entries(
                patch,
                boundary,
                1.,
                face.outward(),
                "laminarBL",
                inputs,
            )
            .map_err(|e| anyhow::anyhow!("External volume face {}: {e}", face.key()))?;
            u.push_str(&u_entry);
            p.push_str(&p_entry);
            nut.push_str(&format!("{patch} {{ {ZERO_GRADIENT} }}\n"));
            let fixed = matches!(boundary, Boundary::Wall {}) || boundary.is_inflow();
            nu_tilda.push_str(&format!(
                "{patch} {{ {} }}\n",
                if fixed { FIXED } else { ZERO_GRADIENT }
            ));
        }
        if let Some(surface) = surface {
            u.push_str(&format!("{surface} {{ type noSlip; }}\n"));
            p.push_str(&format!("{surface} {{ {ZERO_GRADIENT} }}\n"));
            nut.push_str(&format!("{surface} {{ {ZERO_GRADIENT} }}\n"));
            nu_tilda.push_str(&format!("{surface} {{ {FIXED} }}\n"));
        }
        let mut fields = [u, p, nut, nu_tilda];
        for field in &mut fields {
            field.push_str("}\n");
        }
        Ok(fields)
    }
}

/// The faces a setup names in `faces`, each with its condition: the faces
/// left out keep theirs. A face named twice, or a key that is not a face,
/// is refused with its name; a condition that can't be read is refused
/// with its face's.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct FacesGiven(pub std::collections::BTreeMap<Face, Boundary>);

impl Serialize for Face {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.key())
    }
}

impl<'de> Deserialize<'de> for FacesGiven {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::{Error, MapAccess, Visitor};
        struct Faces;
        impl<'de> Visitor<'de> for Faces {
            type Value = FacesGiven;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("Faces: the External volume's faces (x-min, x-max, y-min, y-max, z-min, z-max), each with a condition")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<FacesGiven, A::Error> {
                let mut faces = FacesGiven::default();
                while let Some(key) = map.next_key::<String>()? {
                    let Some(face) = Face::from_key(&key) else {
                        return Err(A::Error::custom(format!(
                            "Faces: unknown face `{key}`, expected x-min, x-max, y-min, y-max, z-min or z-max"
                        )));
                    };
                    if faces.0.contains_key(&face) {
                        return Err(A::Error::custom(format!("Faces: `{key}` is given twice")));
                    }
                    let boundary = map
                        .next_value::<Boundary>()
                        .map_err(|e: A::Error| A::Error::custom(format!("Faces `{key}`: {e}")))?;
                    faces.0.insert(face, boundary);
                }
                Ok(faces)
            }
        }
        d.deserialize_map(Faces)
    }
}

/// The older condition on each side group of the generated box (#159),
/// still read from setups saved before #182: a group left out is
/// Slip/Symmetry; one given, even as `slip`, is remembered as given, so
/// Internal flow can refuse it (#157 story 25).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OuterFaces {
    /// [`SideGroup::Lower`].
    pub lower: Option<Side>,
    /// [`SideGroup::Upper`].
    pub upper: Option<Side>,
    /// [`SideGroup::Sides`].
    pub sides: Option<Side>,
}
/// A side group of the box before #182: `lower` is y-min, `upper` y-max
/// and `sides` both z-min and z-max.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideGroup {
    Lower,
    Upper,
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
}
/// A side group's older condition: Slip/Symmetry or a no-slip wall.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Slip,
    Wall,
}
impl OuterFaces {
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
pub(crate) const MAX_LEVEL: u32 = 30;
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
    /// About how many cells the region holds with the base cell size
    /// `base`: its box divided at its level's cell size, as
    /// [`cell_count`] divides the External volume. The cells of the
    /// transition around it and of the model inside it are not counted.
    pub fn cell_estimate(&self, base: f64) -> f64 {
        cell_count(&self.bounds(), base / 2f64.powi(self.level(base) as i32))
    }
    /// The box the region covers.
    pub fn bounds(&self) -> BoundingBox {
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
/// Most cells the External volume's mesh before refinement may have
/// ([`Setup::validate_box`]).
pub const CELL_CAP: f64 = 500_000.;

/// How many cells `envelope` is divided into at `cell_size`: each edge's
/// rounded number of cells, at least three, multiplied together.
pub fn cell_count(envelope: &BoundingBox, cell_size: f64) -> f64 {
    (0..3)
        .map(|i| {
            ((envelope.max[i] - envelope.min[i]) / cell_size)
                .round()
                .max(3.)
        })
        .product()
}

/// Why the mesher's seed point (the setup's retained exterior fluid point,
/// `fluid_point`) can't seed the mesh (#198). The app places the point
/// itself (`external_volume::keep_fluid_point_valid`), so this is met in a
/// setup given by hand (`--domain`, a case's `fluidcraft-domain.json`) or
/// an edited document. [`std::fmt::Display`] says it in metres with the
/// command line's fix; [`FluidPointProblem::message`] in any unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FluidPointProblem {
    /// On or beyond face `face` of the External volume: `point` is its
    /// coordinate on that face's axis, `face_at` the face's.
    OutsideBox {
        face: Face,
        point: f64,
        face_at: f64,
    },
    /// Within the model's bounds on every axis: the mesh would keep the
    /// model's inside.
    InsideModel { point: [f64; 3], model: BoundingBox },
}

const AXES: [&str; 3] = ["x", "y", "z"];

impl FluidPointProblem {
    /// The problem in words, each length written by `length` (a value in
    /// metres, with its unit), ending with `fix`: what to do.
    pub fn message(&self, length: impl Fn(f64) -> String, fix: &str) -> String {
        match *self {
            Self::OutsideBox {
                face,
                point,
                face_at,
            } => {
                let axis = AXES[face.axis()];
                let side = match face {
                    Face::ZMin => "bottom".to_owned(),
                    Face::ZMax => "top".to_owned(),
                    _ => format!("{} face", face.key()),
                };
                let place = if point == face_at {
                    "on"
                } else {
                    match face {
                        Face::ZMin => "below",
                        Face::ZMax => "above",
                        _ => "beyond",
                    }
                };
                format!(
                    "The mesher's seed point ({axis} {}) is {place} the External volume's {side} ({axis} {}); {fix}",
                    length(point),
                    length(face_at)
                )
            }
            Self::InsideModel { point, model } => {
                let at: Vec<String> = (0..3)
                    .map(|i| format!("{} {}", AXES[i], length(point[i])))
                    .collect();
                let bounds: Vec<String> = (0..3)
                    .map(|i| {
                        format!(
                            "{} {} to {}",
                            AXES[i],
                            length(model.min[i]),
                            length(model.max[i])
                        )
                    })
                    .collect();
                // The nearest way out of the bounds.
                let (axis, out) = (0..3)
                    .flat_map(|i| [(i, model.min[i]), (i, model.max[i])])
                    .min_by(|a, b| {
                        (a.1 - point[a.0])
                            .abs()
                            .total_cmp(&(b.1 - point[b.0]).abs())
                    })
                    .expect("six sides");
                format!(
                    "The mesher's seed point ({}) is inside the model's bounds ({}), so the mesh would keep the model's inside; it must be outside them on at least one axis, the nearest way out being past {} {}; {fix}",
                    at.join(", "),
                    bounds.join(", "),
                    AXES[axis],
                    length(out)
                )
            }
        }
    }

    /// What to do, on the command line or in a setup given by hand.
    pub fn command_line_fix(&self) -> &'static str {
        match self {
            Self::OutsideBox { .. } => {
                "move `fluid_point` inside the box, or press Fit to model in the app."
            }
            Self::InsideModel { .. } => {
                "move `fluid_point` outside the model's bounds, or press Fit to model in the app."
            }
        }
    }
}

/// `value` in metres, as an error message gives it: at most six decimals,
/// no trailing zeros ("-0.358 m").
pub fn metres_text(value: f64) -> String {
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    let text = if text == "-0" { "0" } else { text };
    format!("{text} m")
}

impl std::fmt::Display for FluidPointProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message(metres_text, self.command_line_fix()))
    }
}

impl std::error::Error for FluidPointProblem {}

impl Default for Setup {
    fn default() -> Self {
        Self {
            envelope_min: [0.; 3],
            envelope_max: [1.; 3],
            fluid_point: [0.05; 3],
            cell_size: 0.1,
            internal: None,
            refinement_regions: Vec::new(),
            refine_near_model: true,
            faces: ExternalFaces::default(),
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
    /// The refinement regions the case is meshed with: every one, but
    /// Fit's region near the model only while Refine near the model is on
    /// (#192).
    pub fn meshed_regions(&self) -> impl Iterator<Item = &RefinementRegion> {
        let fit = crate::external_volume::FIT_REGION;
        (self.refinement_regions.iter()).filter(move |r| self.refine_near_model || r.name() != fit)
    }
    pub fn envelope(&self) -> BoundingBox {
        BoundingBox {
            min: self.envelope_min,
            max: self.envelope_max,
        }
    }
    /// The setup a case is written with: Internal flow's, or the External
    /// volume's size and its faces' own values
    /// ([`ExternalFaces::validate_values`]). Faces without an inflow or a
    /// pressure condition are written; only Solve is blocked by them
    /// ([`ExternalFaces::validate`], docs/adr/0010).
    pub fn validate(&self, solid: Option<BoundingBox>) -> Result<()> {
        self.validate_box(solid)?;
        if self.internal.is_none() {
            self.faces.validate_values()?;
        }
        Ok(())
    }
    /// The setup without the External volume's faces: Internal flow's, or
    /// the box, its cells and refinement regions, and the model inside it.
    pub fn validate_box(&self, solid: Option<BoundingBox>) -> Result<()> {
        if let Some(internal) = &self.internal {
            ensure!(
                self.refinement_regions.is_empty(),
                "Refinement regions are not available for Internal flow yet; remove them from the setup"
            );
            // The fluid region's own regions are checked when its STL is read.
            return internal.validate();
        }
        ensure!(
            self.envelope_min
                .iter()
                .chain(&self.envelope_max)
                .chain(&self.fluid_point)
                .all(|v| v.is_finite())
                && self.cell_size.is_finite(),
            "All domain values must be finite"
        );
        ensure!(self.cell_size > 0., "Background cell size must be positive");
        for i in 0..3 {
            let extent = self.envelope_max[i] - self.envelope_min[i];
            ensure!(
                extent.is_finite() && extent > 0.,
                "Envelope minimum must be below maximum on every axis"
            );
        }
        let cells = cell_count(&self.envelope(), self.cell_size);
        ensure!(
            cells.is_finite() && cells <= CELL_CAP,
            "Background mesh exceeds the supported 500000-cell cap"
        );
        // The model's place first: a model outside the box is named
        // before a region the move left outside it too (#198).
        if let Some(s) = solid {
            ensure!(
                (0..3).all(|i| s.min[i].is_finite()
                    && s.max[i].is_finite()
                    && s.min[i] < s.max[i]
                    && s.min[i] > self.envelope_min[i]
                    && s.max[i] < self.envelope_max[i]),
                "Imported solid bounds must fit strictly inside the envelope"
            );
        }
        let mut names = std::collections::BTreeSet::new();
        for region in &self.refinement_regions {
            // An unused region near the model is kept as it is, unchecked:
            // it is checked again once it is used (#192).
            if self.meshed_regions().any(|r| std::ptr::eq(r, region)) {
                region.validate(&self.envelope(), self.cell_size)?;
            }
            ensure!(
                names.insert(region.name()),
                "Refinement region names must be unique: {:?} is given twice",
                region.name()
            );
        }
        // The seed point after the box and the model's place in it, so a
        // model outside the box is named as such first (#198).
        for i in 0..3 {
            let outside = [Face::ALL[2 * i], Face::ALL[2 * i + 1]]
                .into_iter()
                .find(|face| {
                    (face.coordinate(&self.envelope()) - self.fluid_point[i]) * face.sign() <= 0.
                });
            if let Some(face) = outside {
                return Err(FluidPointProblem::OutsideBox {
                    face,
                    point: self.fluid_point[i],
                    face_at: face.coordinate(&self.envelope()),
                }
                .into());
            }
        }
        if let Some(s) = solid {
            if (0..3).all(|i| self.fluid_point[i] >= s.min[i] && self.fluid_point[i] <= s.max[i]) {
                return Err(FluidPointProblem::InsideModel {
                    point: self.fluid_point,
                    model: s,
                }
                .into());
            }
        }
        Ok(())
    }
    /// The setup checked before the model is read (#190): all of it when
    /// its box is `Given`; with Fit to model, only what Fit keeps (the
    /// faces' values), as the box and its regions are checked once Fit
    /// has sized it. Fit to model needs a model (`model_given`), no region
    /// of the user's named as its own ([`crate::external_volume::FIT_REGION`])
    /// and External flow ([`crate::external_volume::FIT_NEEDS_MODEL`],
    /// [`crate::external_volume::FIT_INTERNAL_FLOW`]).
    pub fn validate_before_model(
        &self,
        sizing: crate::external_volume::Sizing,
        model_given: bool,
    ) -> Result<()> {
        use crate::external_volume::{Sizing, FIT_INTERNAL_FLOW, FIT_NEEDS_MODEL};
        match sizing {
            Sizing::Given => self.validate(None),
            Sizing::FitToModel => {
                ensure!(self.internal.is_none(), FIT_INTERNAL_FLOW);
                ensure!(model_given, FIT_NEEDS_MODEL);
                // Fit replaces its own region (#192), so a region of the
                // user's can't have its name (#190).
                let fit = crate::external_volume::FIT_REGION;
                ensure!(
                    self.refinement_regions.iter().all(|r| r.name() != fit),
                    "Refinement region {fit:?} is given with `fit`: Fit to model makes the region near the model itself, named {fit:?}, and would replace it. Rename the region, or leave out `fit` to give the box yourself"
                );
                self.faces.validate_values()
            }
        }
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
            self.meshed_regions().next().is_none()
                || (dict.matches(GEOMETRY).count() == 1 && dict.matches(REGIONS).count() == 1),
            "the snappyHexMeshDict template has no single place for refinement regions"
        );
        let vector = |v: [f64; 3]| format!("({} {} {})", v[0], v[1], v[2]);
        let (mut shapes, mut levels) = (String::new(), String::new());
        for region in self.meshed_regions() {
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
        assert_eq!(
            resized.faces, setup.faces,
            "speeds and pressures are not lengths"
        );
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
            refine_near_model: true,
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
        let mut setup = Setup {
            envelope_max: [2., 1., 1.],
            ..Default::default()
        };
        setup.faces.set(Face::XMin, Boundary::velocity(0.25));
        // 2000 Pa gage in a fluid of 1000 kg/m³: 2 m²/s² in 0/p.
        setup.faces.set(Face::XMax, Boundary::pressure(2000.));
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
            line("0/U", "xMin"),
            "xMin { type fixedValue; value uniform (0.25 0 0); }"
        );
        assert_eq!(line("0/p", "internalField"), "internalField uniform 0;");
        assert!(read("0/p").contains("value uniform 2;"));
        assert_eq!(
            serde_json::from_str::<Setup>(&read("fluidcraft-domain.json")).unwrap(),
            setup
        );
        for patch in BOX_PATCHES {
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
        let with = |density: Option<f64>| crate::initial::FieldInputs {
            density_kg_m3: density,
            ..Default::default()
        };
        let [u, p, nut, nu_tilda] = setup
            .faces
            .fields(Some("part"), &with(Some(1000.)))
            .unwrap();
        // Without a fluid, a pressure other than 0 Pa is not written.
        let error = setup
            .faces
            .fields(None, &with(None))
            .unwrap_err()
            .to_string();
        assert!(error.contains("Assign a fluid"), "{error}");
        assert!(u.contains("part { type noSlip; }"));
        assert!(p.contains("part { type zeroGradient; }"));
        assert!(nut.contains("part { type zeroGradient; }"));
        assert!(nu_tilda.contains("part { type fixedValue; value uniform 1e-05; }"));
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
        s.faces.set(Face::XMin, Boundary::velocity(-0.1));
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

    /// #198: a seed point the mesher can't use is named with its axis, its
    /// value and the face or the model's bounds it is past, and what to do;
    /// in metres, with the command line's fix, from `validate`.
    #[test]
    fn a_bad_seed_point_is_named_with_its_axis_values_and_fix() {
        // The plate (4 × 80 × 120 mm) fitted, then Below = 290 mm.
        let plate = BoundingBox {
            min: [0.; 3],
            max: [0.004, 0.08, 0.12],
        };
        let mut setup = Setup::default();
        crate::external_volume::fit(&mut setup, &plate);
        setup.envelope_min[2] = -0.29;
        let error = setup.validate(Some(plate)).unwrap_err();
        assert_eq!(
            error.to_string(),
            "The mesher's seed point (z -0.3 m) is below the External volume's bottom (z -0.29 m); move `fluid_point` inside the box, or press Fit to model in the app."
        );
        assert!(error.downcast_ref::<FluidPointProblem>().is_some());
        // Each side of each axis, and on a face.
        let unit = Setup::default();
        for (axis, value, words) in [
            (
                0,
                -0.5,
                "(x -0.5 m) is beyond the External volume's x-min face (x 0 m)",
            ),
            (
                0,
                1.5,
                "(x 1.5 m) is beyond the External volume's x-max face (x 1 m)",
            ),
            (
                1,
                -0.5,
                "(y -0.5 m) is beyond the External volume's y-min face (y 0 m)",
            ),
            (
                1,
                2.,
                "(y 2 m) is beyond the External volume's y-max face (y 1 m)",
            ),
            (
                2,
                1.25,
                "(z 1.25 m) is above the External volume's top (z 1 m)",
            ),
            (2, 0., "(z 0 m) is on the External volume's bottom (z 0 m)"),
        ] {
            let mut s = unit.clone();
            s.fluid_point[axis] = value;
            let text = s.validate(None).unwrap_err().to_string();
            assert!(text.contains(words), "{text}");
        }
        // A model outside the box is named first, not the point it leaves
        // outside too.
        let mut s = setup.clone();
        s.envelope_max[0] = -0.1;
        s.fluid_point[0] = 5.;
        assert_eq!(
            s.validate(Some(plate)).unwrap_err().to_string(),
            "Imported solid bounds must fit strictly inside the envelope"
        );
        // Inside the model's bounds: all three values, the bounds, and the
        // nearest way out (x-max, 1 mm away).
        let mut s = setup.clone();
        s.envelope_min[2] = -0.6;
        s.fluid_point = [0.003, 0.04, 0.06];
        assert_eq!(
            s.validate(Some(plate)).unwrap_err().to_string(),
            "The mesher's seed point (x 0.003 m, y 0.04 m, z 0.06 m) is inside the model's bounds (x 0 m to 0.004 m, y 0 m to 0.08 m, z 0 m to 0.12 m), so the mesh would keep the model's inside; it must be outside them on at least one axis, the nearest way out being past x 0.004 m; move `fluid_point` outside the model's bounds, or press Fit to model in the app."
        );
    }

    #[test]
    fn metres_text_trims_its_zeros() {
        for (value, text) in [
            (-0.358, "-0.358 m"),
            (0.1 + 0.2, "0.3 m"),
            (-0., "0 m"),
            (-1e-9, "0 m"),
            (12., "12 m"),
            (1.5e-6, "0.000002 m"),
        ] {
            assert_eq!(metres_text(value), text);
        }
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
}
#[cfg(test)]
#[path = "domain_faces_tests.rs"]
mod faces_tests;
