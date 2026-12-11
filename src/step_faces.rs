//! STEP faces as selectable groups for internal flow.
//!
//! The STEP converter ([`crate::geometry::locate_solidcraft`]) exports a
//! face-tagged 3MF: every triangle carries the index of the B-rep face it
//! came from. Each face becomes one [`FaceGroup`]. The user names the groups
//! (for a pipe `inlet`, `outlet` and `wall`); groups with the same name merge
//! into one boundary region, and the result is the same named-region
//! [`FluidRegion`] a named-region STL gives.
//!
//! Coordinates stay in the model's units, as an imported STL's do; the case's
//! unit scale applies later, exactly as for an STL.
use crate::error::FluidcraftError;
use crate::internal_flow::{FluidRegion, Region};
use anyhow::{ensure, Context, Result};
use std::path::Path;

type Vec3 = [f64; 3];
type Triangle = [Vec3; 3];

/// Largest 3MF model part read, uncompressed.
const MODEL_LIMIT: u64 = 512 * 1024 * 1024;
/// Most triangles imported from one STEP model, and listed as faces.
pub const TRIANGLE_LIMIT: usize = 500_000;
/// Most vertices read from one model: three per triangle at most.
pub const VERTEX_LIMIT: usize = 3 * TRIANGLE_LIMIT;
/// Most triangles drawn as a 3D preview. A larger model's faces are still
/// listed and named; only the drawing is left out.
pub const PREVIEW_TRIANGLE_LIMIT: usize = 100_000;
/// Largest face-tagged ASCII STL the preview reads: [`TRIANGLE_LIMIT`]
/// facets of at most 512 bytes each, and the `solid` lines.
pub const FACE_FILE_LIMIT: u64 = TRIANGLE_LIMIT as u64 * 512 + 16 * 1024 * 1024;
// Every model the import accepts can be listed by the preview's reader.
const _: () = assert!(PREVIEW_TRIANGLE_LIMIT <= TRIANGLE_LIMIT);

/// How much of a 3MF model [`parse_tagged_3mf`] reads.
#[derive(Clone, Copy, Debug)]
struct ReadLimits {
    triangles: usize,
    vertices: usize,
    /// Face slots made for the `ft:face` indices, over every object: a
    /// face index makes room for every face below it, so this bounds the
    /// memory a model of many objects with high face indices asks for.
    faces: usize,
}
/// Most faces a model may number, over all its bodies.
pub const FACE_LIMIT: usize = 100_000;
const READ_LIMITS: ReadLimits = ReadLimits {
    triangles: TRIANGLE_LIMIT,
    vertices: VERTEX_LIMIT,
    faces: FACE_LIMIT,
};

/// The triangles of one B-rep face, in model units.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceGroup {
    pub triangles: Vec<Triangle>,
}

/// What the Geometry stage shows of a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceSummary {
    /// Area in model units squared.
    pub area: f64,
    /// Area-weighted centre in model units.
    pub centroid: Vec3,
    /// Unit normal along the facets' winding, for a planar face only.
    pub normal: Option<Vec3>,
}

/// What a saved face name is checked against: the face's area and
/// centre, in model units.
pub type FaceFingerprint = [f64; 4];

impl FaceSummary {
    pub fn fingerprint(&self) -> FaceFingerprint {
        [
            self.area,
            self.centroid[0],
            self.centroid[1],
            self.centroid[2],
        ]
    }
}

/// Relative tolerance of a face fingerprint: a re-tessellation of the same
/// model moves areas and centres by far less.
const FINGERPRINT_TOLERANCE: f64 = 1e-4;

/// Whether `saved` fingerprints describe the faces summarised, one for one:
/// each area within [`FINGERPRINT_TOLERANCE`] of the total area, each centre
/// within it of the model's characteristic length (√ total area).
/// Each body's faces' fingerprints, by body number (#165): what a saved
/// body name is checked against when the model is read again.
pub fn per_body_fingerprints(
    summaries: &[FaceSummary],
    bodies: &[usize],
) -> Vec<Vec<FaceFingerprint>> {
    let count = body_count(bodies);
    let mut out = vec![Vec::new(); count];
    for (face, body) in summaries.iter().zip(bodies) {
        if *body < count {
            out[*body].push(face.fingerprint());
        }
    }
    out
}

/// Whether a saved body's faces still describe a body: each area within
/// [`FINGERPRINT_TOLERANCE`] of the body's total area, each centre within
/// it of the body's characteristic length.
fn body_fingerprints_match(saved: &[FaceFingerprint], now: &[FaceFingerprint]) -> bool {
    let total: f64 = now.iter().map(|f| f[0]).sum();
    let (area_tol, length_tol) = (
        FINGERPRINT_TOLERANCE * total,
        FINGERPRINT_TOLERANCE * total.sqrt(),
    );
    saved.len() == now.len()
        && saved.iter().zip(now).all(|(saved, now)| {
            (saved[0] - now[0]).abs() <= area_tol
                && (1..4).all(|i| (saved[i] - now[i]).abs() <= length_tol)
        })
}

/// Which saved bodies are still the same bodies (#165): for each saved
/// body, the one body now it matches by its faces' fingerprints, or
/// `None` when it changed or two bodies could match.
pub fn match_bodies(
    saved: &[Vec<FaceFingerprint>],
    now: &[Vec<FaceFingerprint>],
) -> Vec<Option<usize>> {
    saved
        .iter()
        .map(|saved| {
            let hits: Vec<usize> = now
                .iter()
                .enumerate()
                .filter(|(_, now)| body_fingerprints_match(saved, now))
                .map(|(index, _)| index)
                .collect();
            (hits.len() == 1).then(|| hits[0])
        })
        .collect()
}

pub fn fingerprints_match(saved: &[FaceFingerprint], faces: &[FaceSummary]) -> bool {
    let total: f64 = faces.iter().map(|f| f.area).sum();
    let (area_tol, length_tol) = (
        FINGERPRINT_TOLERANCE * total,
        FINGERPRINT_TOLERANCE * total.sqrt(),
    );
    saved.len() == faces.len()
        && saved.iter().zip(faces).all(|(saved, face)| {
            let now = face.fingerprint();
            (saved[0] - now[0]).abs() <= area_tol
                && (1..4).all(|i| (saved[i] - now[i]).abs() <= length_tol)
        })
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn length(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}

impl FaceGroup {
    /// Area, centre and, when every facet lies in one plane, its normal.
    pub fn summary(&self) -> FaceSummary {
        let mut area = 0.;
        let mut centroid = [0.; 3];
        let mut normal = [0.; 3];
        for t in &self.triangles {
            let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
            let a = length(n) / 2.;
            area += a;
            for i in 0..3 {
                centroid[i] += a * (t[0][i] + t[1][i] + t[2][i]) / 3.;
                normal[i] += n[i] / 2.;
            }
        }
        if area > 0. {
            centroid = centroid.map(|c| c / area);
        }
        let size = self.size().max(f64::MIN_POSITIVE);
        let normal_length = length(normal);
        // Planar: the summed normal is (almost) as long as the area, so no
        // facet turns away, and every vertex lies on the plane.
        let planar = area > 0.
            && normal_length >= area * (1. - 1e-9)
            && self
                .triangles
                .iter()
                .flatten()
                .all(|v| (dot(sub(*v, centroid), normal) / normal_length).abs() <= 1e-7 * size);
        FaceSummary {
            area,
            centroid,
            normal: planar.then(|| normal.map(|c| c / normal_length)),
        }
    }

    /// Largest bounding-box edge.
    fn size(&self) -> f64 {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for v in self.triangles.iter().flatten() {
            for i in 0..3 {
                lo[i] = lo[i].min(v[i]);
                hi[i] = hi[i].max(v[i]);
            }
        }
        (0..3).map(|i| hi[i] - lo[i]).fold(0., f64::max)
    }
}

/// The faces of a face-tagged surface, one per region, in order.
pub fn faces_of(surface: &FluidRegion) -> Vec<FaceGroup> {
    surface
        .regions
        .iter()
        .map(|r| FaceGroup {
            triangles: r.triangles.clone(),
        })
        .collect()
}

/// A face-tagged surface: one region per face, named `face_1`, `face_2`, …
pub fn tagged_surface(faces: &[FaceGroup]) -> FluidRegion {
    FluidRegion {
        regions: faces
            .iter()
            .enumerate()
            .map(|(i, f)| Region {
                name: format!("face_{}", i + 1),
                triangles: f.triangles.clone(),
            })
            .collect(),
    }
}

/// A face-tagged surface whose region names also say each face's body
/// (#39): `face_1_body_1`, `face_2_body_1`, … (bodies from 1), so a
/// stored preview keeps bodies that touch apart.
pub fn tagged_surface_with_bodies(faces: &[FaceGroup], bodies: &[usize]) -> FluidRegion {
    debug_assert_eq!(faces.len(), bodies.len(), "a body for every face");
    let mut surface = tagged_surface(faces);
    for (region, body) in surface.regions.iter_mut().zip(bodies) {
        region.name = format!("{}_body_{}", region.name, body + 1);
    }
    surface
}

/// The body of each face of a face-tagged surface whose names say them
/// ([`tagged_surface_with_bodies`]), renumbered from 0 in face order as
/// [`bodies_of`] numbers them; None when any name does not (a preview
/// stored before #39).
pub fn bodies_from_names(surface: &FluidRegion) -> Option<Vec<usize>> {
    let tagged: Option<Vec<usize>> = (surface.regions.iter())
        .map(|r| {
            let (face, body) = r.name.split_once("_body_")?;
            face.strip_prefix("face_")?.parse::<usize>().ok()?;
            body.parse::<usize>().ok().filter(|b| *b >= 1)
        })
        .collect();
    let tagged = tagged?;
    let mut number = std::collections::HashMap::new();
    Some(
        tagged
            .into_iter()
            .map(|b| {
                let next = number.len();
                *number.entry(b).or_insert(next)
            })
            .collect(),
    )
}

/// Which body each face belongs to (#147), numbered from 0 in face order:
/// faces that share a vertex are one body. The converter tessellates the
/// edges two faces share once, so their vertices coincide; positions are
/// compared after rounding to a millionth of the model's size, so a value
/// written and read back as text still meets its neighbour. A face with no
/// triangles touches nothing: it is counted with the first body rather
/// than making a body of its own.
pub fn bodies_of(faces: &[FaceGroup]) -> Vec<usize> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for v in faces.iter().flat_map(|f| f.triangles.iter().flatten()) {
        for i in 0..3 {
            lo[i] = lo[i].min(v[i]);
            hi[i] = hi[i].max(v[i]);
        }
    }
    let size = (0..3).map(|i| hi[i] - lo[i]).fold(0., f64::max);
    let step = if size > 0. && size.is_finite() {
        size * 1e-6
    } else {
        1.
    };
    let key = |v: &Vec3| v.map(|c| (c / step).round() as i64);
    // Union-find over faces, joined through the first face seen at each
    // rounded vertex.
    let mut parent: Vec<usize> = (0..faces.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut seen: std::collections::HashMap<[i64; 3], usize> = Default::default();
    for (index, face) in faces.iter().enumerate() {
        for v in face.triangles.iter().flatten() {
            let other = *seen.entry(key(v)).or_insert(index);
            let (a, b) = (root(&mut parent, index), root(&mut parent, other));
            if a != b {
                parent[a.max(b)] = a.min(b);
            }
        }
    }
    let mut number: std::collections::HashMap<usize, usize> = Default::default();
    (0..faces.len())
        .map(|i| {
            if faces[i].triangles.is_empty() {
                return 0;
            }
            let r = root(&mut parent, i);
            let next = number.len();
            *number.entry(r).or_insert(next)
        })
        .collect()
}

/// How many bodies [`bodies_of`] found.
pub fn body_count(bodies: &[usize]) -> usize {
    bodies.iter().max().map_or(0, |b| b + 1)
}

/// Starting names for the faces: open-end caps are the inlet and the outlet,
/// everything else is wall.
///
/// A cap candidate is a planar face with the whole body on its inner side, so
/// it closes an end. Of the candidates the two smallest are the caps (a
/// duct's ends are smaller than its flat sides). The lower cap (smaller
/// centre z) is the inlet, and on a tie the first face. One candidate is the
/// inlet alone; none leaves every face a wall. It is only a guess: the user
/// names each face.
pub fn guess_names(faces: &[FaceGroup]) -> Vec<String> {
    let summaries: Vec<FaceSummary> = faces.iter().map(FaceGroup::summary).collect();
    let all: Vec<Vec3> = faces
        .iter()
        .flat_map(|f| f.triangles.iter().flatten().copied())
        .collect();
    let volume: f64 = faces
        .iter()
        .flat_map(|f| &f.triangles)
        .map(|t| dot(t[0], cross(t[1], t[2])) / 6.)
        .sum();
    // Outward normals follow the winding when the enclosed volume is positive.
    let outward = if volume < 0. { -1. } else { 1. };
    let size = faces.iter().map(FaceGroup::size).fold(0., f64::max);
    let mut caps: Vec<usize> = (0..faces.len())
        .filter(|&i| {
            summaries[i].normal.is_some_and(|n| {
                let n = n.map(|c| c * outward);
                all.iter()
                    .all(|v| dot(sub(*v, summaries[i].centroid), n) <= 1e-7 * size)
            })
        })
        .collect();
    caps.sort_by(|&a, &b| {
        summaries[a]
            .area
            .total_cmp(&summaries[b].area)
            .then(a.cmp(&b))
    });
    caps.truncate(2);
    caps.sort_by(|&a, &b| {
        let (za, zb) = (summaries[a].centroid[2], summaries[b].centroid[2]);
        if (za - zb).abs() <= 1e-9 * size.max(1.) {
            a.cmp(&b)
        } else {
            za.total_cmp(&zb)
        }
    });
    (0..faces.len())
        .map(|i| match caps.iter().position(|&c| c == i) {
            Some(0) => "inlet",
            Some(_) => "outlet",
            None => "wall",
        })
        .map(String::from)
        .collect()
}

/// The named-region surface from the faces and one name per face. Faces with
/// the same name merge into one region; regions are in the order their first
/// face appears.
pub fn named_region(faces: &[FaceGroup], names: &[String]) -> Result<FluidRegion> {
    ensure!(
        faces.len() == names.len(),
        "{} faces but {} names",
        faces.len(),
        names.len()
    );
    let mut regions: Vec<Region> = Vec::new();
    for (face, name) in faces.iter().zip(names) {
        crate::internal_flow::validate_region_name(name)?;
        match regions.iter_mut().find(|r| &r.name == name) {
            Some(region) => region.triangles.extend_from_slice(&face.triangles),
            None => regions.push(Region {
                name: name.clone(),
                triangles: face.triangles.clone(),
            }),
        }
    }
    ensure!(!regions.is_empty(), "The geometry has no faces");
    Ok(FluidRegion { regions })
}

/// The boundary regions of named faces: each name once, in the order of its
/// first face.
pub fn region_names(names: &[String]) -> Vec<String> {
    let mut regions: Vec<String> = Vec::new();
    for name in names {
        if !regions.contains(name) {
            regions.push(name.clone());
        }
    }
    regions
}

/// The face a ray meets first: `origin` and `direction` in the faces' units.
/// Both sides of a facet count, so a cap is picked from inside or outside;
/// `None` when the ray misses every face.
pub fn pick_face(faces: &[FaceGroup], origin: Vec3, direction: Vec3) -> Option<usize> {
    let mut nearest: Option<(f64, usize)> = None;
    for (index, face) in faces.iter().enumerate() {
        for t in &face.triangles {
            if let Some(distance) = ray_triangle(origin, direction, t) {
                if nearest.is_none_or(|(d, _)| distance < d) {
                    nearest = Some((distance, index));
                }
            }
        }
    }
    nearest.map(|(_, index)| index)
}

/// Distance along the ray (in units of `direction`) to where it meets the
/// triangle, either side (Moeller-Trumbore).
fn ray_triangle(origin: Vec3, direction: Vec3, t: &Triangle) -> Option<f64> {
    let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let p = cross(direction, e2);
    let det = dot(e1, p);
    // A facet seen edge-on (or degenerate) is never picked.
    let scale = length(e1) * length(e2) * length(direction);
    if det.abs() <= 1e-12 * scale {
        return None;
    }
    let s = sub(origin, t[0]);
    let u = dot(s, p) / det;
    if !(0. ..=1.).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = dot(direction, q) / det;
    if v < 0. || u + v > 1. {
        return None;
    }
    let distance = dot(e2, q) / det;
    (distance > 0.).then_some(distance)
}

/// The faces picked in the 3D view or ticked in the face list: indices in
/// ascending order, each once. Picking and the list share it, so both show
/// the same faces.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FaceSelection(Vec<usize>);

impl FaceSelection {
    pub fn faces(&self) -> &[usize] {
        &self.0
    }
    pub fn contains(&self, face: usize) -> bool {
        self.0.binary_search(&face).is_ok()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    /// Add `face`, or remove it when selected.
    pub fn toggle(&mut self, face: usize) {
        match self.0.binary_search(&face) {
            Ok(i) => {
                self.0.remove(i);
            }
            Err(i) => self.0.insert(i, face),
        }
    }
    /// A click on `face`, or on empty space (`None`). A plain click selects
    /// that face alone, or clears on empty space; with `extend` (Shift or
    /// Ctrl held) it toggles the face and empty space keeps the selection.
    pub fn click(&mut self, face: Option<usize>, extend: bool) {
        match (face, extend) {
            (Some(face), true) => self.toggle(face),
            (Some(face), false) => self.0 = vec![face],
            (None, true) => {}
            (None, false) => self.clear(),
        }
    }
    /// Drop faces past `count`, after the model changed.
    pub fn truncate(&mut self, count: usize) {
        self.0.retain(|&f| f < count);
    }
}

/// Name every selected face `name`. Returns how many faces were assigned.
pub fn assign(names: &mut [String], selection: &FaceSelection, name: &str) -> Result<usize> {
    crate::internal_flow::validate_region_name(name)?;
    let mut count = 0;
    for &face in selection.faces() {
        if let Some(slot) = names.get_mut(face) {
            *slot = name.to_string();
            count += 1;
        }
    }
    Ok(count)
}

/// Colours of the regions without a fixed one, in turn: green, purple,
/// teal, magenta, olive, brown, then again.
/// The colour of a region named inlet (#184: and of an External volume
/// face with a Velocity), outlet (and a face with a Pressure) and wall.
pub const INLET_COLOUR: [u8; 3] = [51, 120, 222];
pub const OUTLET_COLOUR: [u8; 3] = [242, 140, 40];
pub const WALL_COLOUR: [u8; 3] = [150, 150, 150];

/// The colours of other region names, in the order the names were added
/// (#184: and of the External volume faces' other condition types).
pub const PALETTE: [[u8; 3]; 6] = [
    [76, 175, 80],
    [149, 117, 205],
    [38, 166, 154],
    [216, 67, 160],
    [175, 180, 43],
    [141, 110, 99],
];

/// Display colour of a boundary region: inlet blue, outlet orange, wall
/// grey, and other names from a palette by their place in `custom`, the
/// custom names in the order they were added, so a name keeps its colour as
/// faces change. Fixed names in `custom` are skipped.
pub fn region_colour(name: &str, custom: &[String]) -> [u8; 3] {
    match name {
        "inlet" => INLET_COLOUR,
        "outlet" => OUTLET_COLOUR,
        "wall" => WALL_COLOUR,
        _ => {
            let custom = custom
                .iter()
                .filter(|r| !["inlet", "outlet", "wall"].contains(&r.as_str()))
                .position(|r| r == name)
                .unwrap_or(0);
            PALETTE[custom % PALETTE.len()]
        }
    }
}

/// Convert a STEP model to its faces with the STEP converter, in the
/// model's units (millimetres for the converter's export).
pub async fn step_to_faces(input: &Path, solidcraft_bin: &Path) -> Result<Vec<FaceGroup>> {
    Ok(step_to_faces_with_bodies(input, solidcraft_bin).await?.0)
}

/// [`step_to_faces`] with each face's body (#39).
pub async fn step_to_faces_with_bodies(
    input: &Path,
    solidcraft_bin: &Path,
) -> Result<(Vec<FaceGroup>, Vec<usize>)> {
    if !input.is_file() {
        return Err(FluidcraftError::Geometry(format!(
            "input STEP file not found: {}",
            input.display()
        ))
        .into());
    }
    // The app's own working folder, not a test folder (see clippy.toml).
    #[allow(clippy::disallowed_methods)]
    let staging = tempfile::Builder::new()
        .prefix(".fluidcraft-faces-")
        .tempdir()
        .context("reserving face export directory")?;
    let model = staging.path().join("faces.3mf");
    let script = staging.path().join("export.json");
    std::fs::write(
        &script,
        serde_json::to_vec(&serde_json::json!([{
            "command": "file.export",
            "params": {"path": model, "format": "3mf-tagged"}
        }]))?,
    )?;
    crate::cancellation::check()?;
    let args = vec![
        solidcraft_bin.to_string_lossy().into_owned(),
        "run".into(),
        script.to_string_lossy().into_owned(),
        "--in".into(),
        input.to_string_lossy().into_owned(),
        "--quiet".into(),
    ];
    let status = crate::cancellation::output(&args, None)
        .await
        .with_context(|| format!("failed to run {}", solidcraft_bin.display()))?;
    crate::cancellation::check()?;
    if !status.status.success() {
        return Err(FluidcraftError::Geometry(format!(
            "solidcraft failed to export the STEP faces (exit {}): {}",
            status.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&status.stderr).trim()
        ))
        .into());
    }
    let bytes = std::fs::read(&model).context("reading the face-tagged export")?;
    parse_tagged_3mf_bodies(&bytes)
}

/// Write the faces of a STEP model as a face-tagged ASCII STL (one solid per
/// face, `face_1_body_1`, `face_2_body_1`, …, #39) in model units.
pub async fn step_to_face_stl(input: &Path, output: &Path, solidcraft_bin: &Path) -> Result<usize> {
    let (faces, bodies) = step_to_faces_with_bodies(input, solidcraft_bin).await?;
    let text = tagged_surface_with_bodies(&faces, &bodies).to_ascii();
    std::fs::write(output, text).with_context(|| format!("writing {}", output.display()))?;
    crate::run_log::wrote(output);
    Ok(faces.len())
}

/// The faces of a face-tagged 3MF, whose triangles carry `ft:face`
/// indices: each model object's faces, the objects in order.
pub fn parse_tagged_3mf(bytes: &[u8]) -> Result<Vec<FaceGroup>> {
    Ok(parse_tagged_3mf_within(bytes, READ_LIMITS)?.0)
}

/// [`parse_tagged_3mf`] with the body of each face (#39): the converter
/// writes one model object per body, so bodies that touch stay apart.
/// Bodies are numbered from 0 in object order.
pub fn parse_tagged_3mf_bodies(bytes: &[u8]) -> Result<(Vec<FaceGroup>, Vec<usize>)> {
    parse_tagged_3mf_within(bytes, READ_LIMITS)
}

fn parse_tagged_3mf_within(
    bytes: &[u8],
    limits: ReadLimits,
) -> Result<(Vec<FaceGroup>, Vec<usize>)> {
    let model = zip_entry(bytes, "3D/3dmodel.model")?;
    let text = std::str::from_utf8(&model).context("3MF model is not UTF-8")?;
    let mut vertices: Vec<Vec3> = Vec::new();
    // The faces of the object being read; each object's are added when it
    // ends, with its body number.
    let mut faces: Vec<FaceGroup> = Vec::new();
    let mut all: Vec<FaceGroup> = Vec::new();
    let mut bodies: Vec<usize> = Vec::new();
    let mut body = 0_usize;
    let mut triangles = 0_usize;
    // Running totals over every object, for the limits.
    let mut vertex_total = 0_usize;
    let mut face_slots = 0_usize;
    let mut finish = |faces: &mut Vec<FaceGroup>, body: &mut usize| {
        faces.retain(|f| !f.triangles.is_empty());
        if !faces.is_empty() {
            bodies.extend(std::iter::repeat_n(*body, faces.len()));
            all.append(faces);
            *body += 1;
        }
    };
    // Objects are read as meshes in model coordinates: `<build>` item
    // transforms and `<components>` are not applied (the converter writes
    // neither), and an object without triangles is no body.
    for tag in text.split('<').skip(1) {
        if tag.starts_with("object ") {
            // Vertex indices are each object's own.
            finish(&mut faces, &mut body);
            vertices.clear();
        } else if tag.starts_with("vertex ") {
            vertex_total += 1;
            ensure!(
                vertex_total <= limits.vertices,
                "The model has more than {} vertices",
                limits.vertices
            );
            let mut v: Vec3 = [0.; 3];
            for (i, name) in ["x", "y", "z"].iter().enumerate() {
                v[i] = attribute(tag, name)
                    .with_context(|| format!("3MF vertex without {name}"))?
                    .parse()
                    .context("3MF vertex coordinate")?;
                ensure!(v[i].is_finite(), "3MF coordinates must be finite");
            }
            vertices.push(v);
        } else if tag.starts_with("triangle ") {
            let index = |name: &str| -> Result<usize> {
                attribute(tag, name)
                    .with_context(|| format!("3MF triangle without {name}"))?
                    .parse()
                    .with_context(|| format!("3MF triangle {name}"))
            };
            let face = index("ft:face").context("The converter's export has no face tags")?;
            ensure!(face < FACE_LIMIT, "3MF face index out of range");
            let corners = [index("v1")?, index("v2")?, index("v3")?];
            let mut t = [[0.; 3]; 3];
            for (k, c) in corners.into_iter().enumerate() {
                t[k] = *vertices
                    .get(c)
                    .context("3MF triangle vertex out of range")?;
            }
            if faces.len() <= face {
                face_slots += face + 1 - faces.len();
                ensure!(
                    face_slots <= limits.faces,
                    "The model has more than {} faces",
                    limits.faces
                );
                faces.resize(
                    face + 1,
                    FaceGroup {
                        triangles: Vec::new(),
                    },
                );
            }
            triangles += 1;
            ensure!(
                triangles <= limits.triangles,
                "The model has more than {} triangles",
                limits.triangles
            );
            faces[face].triangles.push(t);
        }
    }
    finish(&mut faces, &mut body);
    ensure!(!all.is_empty(), "The STEP model has no faces");
    Ok((all, bodies))
}

/// The value of ` name="…"` in a tag's attribute text.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let mut search = tag;
    loop {
        let at = search.find(&key)?;
        let before = search[..at].chars().next_back();
        let rest = &search[at + key.len()..];
        if before.is_some_and(char::is_whitespace) {
            return rest.split('"').next();
        }
        search = rest;
    }
}

/// One entry of a ZIP archive (stored or deflated), as 3MF packages are.
fn zip_entry(bytes: &[u8], wanted: &str) -> Result<Vec<u8>> {
    use std::io::Read;
    let u16_at = |at: usize| -> Result<usize> {
        Ok(
            u16::from_le_bytes(bytes.get(at..at + 2).context("truncated 3MF")?.try_into()?)
                as usize,
        )
    };
    let u32_at = |at: usize| -> Result<usize> {
        Ok(
            u32::from_le_bytes(bytes.get(at..at + 4).context("truncated 3MF")?.try_into()?)
                as usize,
        )
    };
    ensure!(
        bytes.len() >= 22,
        "The converter's export is not a 3MF package"
    );
    let floor = bytes.len().saturating_sub(22 + 65_535);
    let end = (floor..=bytes.len() - 22)
        .rev()
        .find(|&i| bytes[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
        .context("The converter's export is not a 3MF package")?;
    let entries = u16_at(end + 10)?;
    let mut at = u32_at(end + 16)?;
    for _ in 0..entries {
        ensure!(u32_at(at)? == 0x0201_4b50, "corrupt 3MF directory");
        let method = u16_at(at + 10)?;
        let compressed = u32_at(at + 20)?;
        let size = u32_at(at + 24)?;
        let name_length = u16_at(at + 28)?;
        let skip = name_length + u16_at(at + 30)? + u16_at(at + 32)?;
        let local = u32_at(at + 42)?;
        let name = bytes
            .get(at + 46..at + 46 + name_length)
            .context("truncated 3MF")?;
        at += 46 + skip;
        if name != wanted.as_bytes() {
            continue;
        }
        ensure!(
            compressed != u32::MAX as usize && size != u32::MAX as usize,
            "ZIP64 3MF packages are not supported"
        );
        ensure!(size as u64 <= MODEL_LIMIT, "3MF model is too large");
        ensure!(u32_at(local)? == 0x0403_4b50, "corrupt 3MF entry");
        let start = local + 30 + u16_at(local + 26)? + u16_at(local + 28)?;
        let data = bytes
            .get(start..start.checked_add(compressed).context("corrupt 3MF")?)
            .context("truncated 3MF")?;
        let mut out = Vec::with_capacity(size);
        match method {
            0 => out.extend_from_slice(data),
            8 => {
                flate2::read::DeflateDecoder::new(data)
                    .take(MODEL_LIMIT + 1)
                    .read_to_end(&mut out)
                    .context("inflating the 3MF model")?;
            }
            _ => anyhow::bail!("unsupported 3MF compression {method}"),
        }
        ensure!(out.len() == size, "3MF model length mismatch");
        return Ok(out);
    }
    anyhow::bail!("The converter's export has no {wanted}")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::internal_flow::fixtures;

    /// The fixture cylinder as B-rep faces: caps 0 (z = 0) and 1 (z = 30),
    /// the side in halves 2 (y ≥ 0) and 3.
    pub(crate) fn cylinder_faces() -> Vec<FaceGroup> {
        let surface = fixtures::cylinder(5., 30., 16);
        let mut faces = vec![
            FaceGroup {
                triangles: Vec::new()
            };
            4
        ];
        for region in &surface.regions {
            for t in &region.triangles {
                let face = match region.name.as_str() {
                    "inlet" => 0,
                    "outlet" => 1,
                    _ if (t[0][1] + t[1][1] + t[2][1]) >= 0. => 2,
                    _ => 3,
                };
                faces[face].triangles.push(*t);
            }
        }
        faces
    }

    #[test]
    fn faces_that_share_a_vertex_are_one_body_and_apart_are_another() {
        let mut faces = cylinder_faces();
        assert_eq!(bodies_of(&faces), [0, 0, 0, 0], "one cylinder");
        // A second cylinder beside it: its faces are a second body, and
        // bodies are numbered in face order.
        let moved: Vec<FaceGroup> = cylinder_faces()
            .into_iter()
            .map(|f| FaceGroup {
                triangles: f
                    .triangles
                    .iter()
                    .map(|t| t.map(|v| [v[0] + 20., v[1], v[2]]))
                    .collect(),
            })
            .collect();
        faces.insert(1, moved[2].clone());
        faces.extend(moved.iter().cloned());
        assert_eq!(bodies_of(&faces), [0, 1, 0, 0, 0, 1, 1, 1, 1]);
        assert_eq!(body_count(&bodies_of(&faces)), 2);
        assert_eq!(body_count(&[]), 0);
        // A face with no triangles makes no body of its own (review of
        // #147, finding 11): it is counted with the first body, never a
        // panic, so a degenerate face adds no "Body N" piece.
        let empty = vec![
            FaceGroup {
                triangles: Vec::new()
            };
            2
        ];
        assert_eq!(bodies_of(&empty), [0, 0]);
        let mut one = cylinder_faces();
        one.insert(
            1,
            FaceGroup {
                triangles: Vec::new(),
            },
        );
        assert_eq!(bodies_of(&one), [0, 0, 0, 0, 0]);
        assert_eq!(body_count(&bodies_of(&one)), 1);
    }

    /// The rounding step is one millionth of the model's extent — the
    /// largest hi - lo across the axes. In a model centred on the origin
    /// (hi + lo is 0 on every axis, hi / lo is -1) two faces 0.1 apart are
    /// still two bodies: the extent is 20, the step 2e-5, and 0.1 is five
    /// thousand steps from 0.2. A step that forgets the extent rounds both
    /// faces to the same integer keys and merges them into one body.
    #[test]
    fn the_rounding_step_is_the_extent_so_apart_faces_stay_apart() {
        let face = |tri: Triangle| FaceGroup {
            triangles: vec![tri],
        };
        // Two big corner triangles span the model from -10 to 10 on every
        // axis; the two small faces sit 0.1 apart near the origin.
        let faces = vec![
            face([[0.1, 0., 0.], [0.1001, 0., 0.], [0.1, 0.0001, 0.]]),
            face([[0.2, 0., 0.], [0.2001, 0., 0.], [0.2, 0.0001, 0.]]),
            face([[-10., -10., -10.], [10., -10., -10.], [-10., 10., -10.]]),
            face([[10., 10., 10.], [-10., 10., 10.], [10., -10., 10.]]),
        ];
        assert_eq!(bodies_of(&faces), [0, 1, 2, 3]);
    }

    #[test]
    fn a_ray_picks_the_nearest_face_cap_or_wall() {
        let faces = cylinder_faces();
        // Down the axis from above: the top cap, not the bottom one behind it.
        assert_eq!(pick_face(&faces, [0., 0., 100.], [0., 0., -1.]), Some(1));
        // Up the axis from below: the bottom cap.
        assert_eq!(pick_face(&faces, [0., 0., -100.], [0., 0., 1.]), Some(0));
        // From the side at mid-height: the near half of the wall.
        assert_eq!(pick_face(&faces, [0., 50., 15.], [0., -1., 0.]), Some(2));
        assert_eq!(pick_face(&faces, [0., -50., 15.], [0., 1., 0.]), Some(3));
        // Past the radius, or pointing away: nothing.
        assert_eq!(pick_face(&faces, [8., 50., 15.], [0., -1., 0.]), None);
        assert_eq!(pick_face(&faces, [0., 0., 100.], [0., 0., 1.]), None);
        // From inside the bore the far cap is met first (both sides count).
        assert_eq!(pick_face(&faces, [0., 0., 10.], [0., 0., 1.]), Some(1));
        // A slanted ray through the top rim region hits the cap, not the wall.
        assert_eq!(pick_face(&faces, [0., 0., 40.], [0.1, 0., -1.]), Some(1));
    }

    #[test]
    fn clicks_select_extend_toggle_and_clear() {
        let mut s = FaceSelection::default();
        s.click(Some(3), false);
        assert_eq!(s.faces(), [3]);
        s.click(Some(1), false);
        assert_eq!(s.faces(), [1], "a plain click replaces the selection");
        s.click(Some(4), true);
        s.click(Some(0), true);
        assert_eq!(s.faces(), [0, 1, 4], "Shift or Ctrl adds, kept in order");
        s.click(Some(1), true);
        assert_eq!(
            s.faces(),
            [0, 4],
            "Shift or Ctrl on a selected face removes it"
        );
        s.click(None, true);
        assert_eq!(s.faces(), [0, 4], "empty space with a modifier keeps it");
        s.toggle(2);
        s.toggle(0);
        assert_eq!(s.faces(), [2, 4]);
        assert!(s.contains(4) && !s.contains(0));
        s.truncate(3);
        assert_eq!(s.faces(), [2]);
        s.click(None, false);
        assert!(s.is_empty(), "empty space clears");
    }

    #[test]
    fn assigned_faces_with_one_name_merge_into_one_region() {
        let faces = cylinder_faces();
        let mut names: Vec<String> = ["wall"; 4].map(String::from).into();
        let mut selection = FaceSelection::default();
        selection.click(Some(0), false);
        selection.click(Some(1), true);
        assert_eq!(assign(&mut names, &selection, "ends").unwrap(), 2);
        assert_eq!(names, ["ends", "ends", "wall", "wall"]);
        assert_eq!(region_names(&names), ["ends", "wall"]);
        let surface = named_region(&faces, &names).unwrap();
        assert_eq!(surface.regions.len(), 2);
        assert_eq!(
            surface.regions[0].triangles.len(),
            faces[0].triangles.len() + faces[1].triangles.len()
        );
        // A refused name changes nothing.
        assert!(assign(&mut names, &selection, "two words").is_err());
        assert_eq!(names[0], "ends");
        // An empty selection assigns nothing.
        assert_eq!(
            assign(&mut names, &FaceSelection::default(), "inlet").unwrap(),
            0
        );
    }

    #[test]
    fn regions_have_fixed_colours_and_custom_names_a_palette() {
        let regions: Vec<String> = ["wall", "bend", "inlet", "tee", "outlet"]
            .map(String::from)
            .into();
        let (inlet, outlet, wall) = (
            region_colour("inlet", &regions),
            region_colour("outlet", &regions),
            region_colour("wall", &regions),
        );
        assert!(inlet[2] > inlet[0] && inlet[2] > inlet[1], "inlet blue");
        assert!(
            outlet[0] > outlet[1] && outlet[1] > outlet[2],
            "outlet orange"
        );
        assert!(wall[0] == wall[1] && wall[1] == wall[2], "wall grey");
        let (bend, tee) = (
            region_colour("bend", &regions),
            region_colour("tee", &regions),
        );
        let all = [inlet, outlet, wall, bend, tee];
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b, "every region its own colour");
            }
        }
        // The colour follows the name's place among custom names, so it is
        // stable as other faces change.
        assert_eq!(region_colour("bend", &["bend".into()]), bend);
    }

    /// A face-tagged 3MF of two cubes side by side, each its own model
    /// object (body), touching on a face: the converter's export of two
    /// STEP bodies.
    pub(crate) fn two_touching_bodies() -> Vec<u8> {
        model_of(&[cube_object(0.), cube_object(1.)])
    }

    /// A unit cube at x `x0` as one model object, faces 0 to 5.
    fn cube_object(x0: f64) -> String {
        {
            let v = |x: f64, y: f64, z: f64| [x0 + x, y, z];
            let points = [
                v(0., 0., 0.),
                v(1., 0., 0.),
                v(1., 1., 0.),
                v(0., 1., 0.),
                v(0., 0., 1.),
                v(1., 0., 1.),
                v(1., 1., 1.),
                v(0., 1., 1.),
            ];
            let faces: [[usize; 4]; 6] = [
                [0, 3, 2, 1],
                [4, 5, 6, 7],
                [0, 1, 5, 4],
                [2, 3, 7, 6],
                [0, 4, 7, 3],
                [1, 2, 6, 5],
            ];
            let mut xml =
                String::from("  <object id=\"1\" type=\"model\">\n   <mesh>\n    <vertices>\n");
            for p in points {
                xml += &format!(
                    "     <vertex x=\"{}\" y=\"{}\" z=\"{}\"/>\n",
                    p[0], p[1], p[2]
                );
            }
            xml += "    </vertices>\n    <triangles>\n";
            for (face, [a, b, c, d]) in faces.iter().enumerate() {
                for (p, q, r) in [(a, b, c), (a, c, d)] {
                    xml += &format!(
                        "     <triangle v1=\"{p}\" v2=\"{q}\" v3=\"{r}\" ft:face=\"{face}\"/>\n"
                    );
                }
            }
            xml + "    </triangles>\n   </mesh>\n  </object>\n"
        }
    }

    /// A 3MF package of these model objects.
    fn model_of(objects: &[String]) -> Vec<u8> {
        let xml = format!(
            "<?xml version=\"1.0\"?>\n<model>\n <resources>\n{} </resources>\n</model>\n",
            objects.concat()
        );
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        use std::io::Write;
        zip.start_file("3D/3dmodel.model", options).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        zip.finish().unwrap().into_inner()
    }

    /// #39: bodies come from the converter's objects, so two that touch
    /// stay two (sharing vertices would merge them), and the face-tagged
    /// surface keeps them in its names.
    #[test]
    fn touching_bodies_stay_apart_from_the_converter_objects_to_the_names() {
        let (faces, bodies) = parse_tagged_3mf_bodies(&two_touching_bodies()).unwrap();
        assert_eq!(faces.len(), 12);
        assert_eq!(bodies, [0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1]);
        assert_eq!(
            body_count(&bodies_of(&faces)),
            1,
            "shared vertices merge them"
        );
        let surface = tagged_surface_with_bodies(&faces, &bodies);
        assert_eq!(surface.regions[6].name, "face_7_body_2");
        let read = FluidRegion::parse(&surface.to_ascii()).unwrap();
        assert_eq!(bodies_from_names(&read), Some(bodies.clone()));
        assert_eq!(faces_of(&read).len(), 12);
        // A surface stored before #39 says no bodies: None.
        assert_eq!(bodies_from_names(&tagged_surface(&faces)), None);
        // Renumbered in face order, as bodies_of numbers them.
        let mut later = surface.clone();
        for region in &mut later.regions {
            region.name = region
                .name
                .replace("body_1", "body_x")
                .replace("body_2", "body_1")
                .replace("body_x", "body_2");
        }
        assert_eq!(bodies_from_names(&later), Some(bodies));
    }

    /// Review of #58: objects that are no body (empty, or only
    /// components) number no body, so the bodies stay 0 and 1; a triangle
    /// is read on its own object's vertices only.
    #[test]
    fn objects_without_triangles_are_no_body_and_vertices_are_per_object() {
        let empty = "  <object id=\"7\" type=\"model\">\n   <mesh><vertices/><triangles/></mesh>\n  </object>\n";
        let components = "  <object id=\"8\" type=\"model\">\n   <components><component objectid=\"1\"/></components>\n  </object>\n";
        let (faces, bodies) = parse_tagged_3mf_bodies(&model_of(&[
            cube_object(0.),
            empty.into(),
            components.into(),
            cube_object(5.),
        ]))
        .unwrap();
        assert_eq!(faces.len(), 12);
        assert_eq!(bodies, [0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1]);
        // The second cube's triangles are on its own vertices (x from 5).
        assert!(faces[6..]
            .iter()
            .flat_map(|f| f.triangles.iter().flatten())
            .all(|v| v[0] >= 5.));
        // A vertex index past its own object's vertices, though the object
        // before had that many, is refused.
        let stray = "  <object id=\"9\" type=\"model\">\n   <mesh>\n    <vertices>\n     <vertex x=\"0\" y=\"0\" z=\"0\"/>\n     <vertex x=\"1\" y=\"0\" z=\"0\"/>\n     <vertex x=\"0\" y=\"1\" z=\"0\"/>\n    </vertices>\n    <triangles>\n     <triangle v1=\"0\" v2=\"1\" v3=\"7\" ft:face=\"0\"/>\n    </triangles>\n   </mesh>\n  </object>\n";
        let error = parse_tagged_3mf_bodies(&model_of(&[cube_object(0.), stray.into()]))
            .unwrap_err()
            .to_string();
        assert!(error.contains("vertex out of range"), "{error}");
    }

    /// Review of #58: the vertex, triangle and face limits count every
    /// object together, so many small objects cannot each use the whole
    /// allowance.
    #[test]
    fn the_limits_count_every_object_together() {
        let bytes = model_of(&[cube_object(0.), cube_object(1.)]);
        let within = |triangles, vertices, faces| {
            parse_tagged_3mf_within(
                &bytes,
                ReadLimits {
                    triangles,
                    vertices,
                    faces,
                },
            )
        };
        // Two cubes: 24 triangles, 16 vertices, 12 faces.
        assert!(within(24, 16, 12).is_ok());
        let error = within(24, 15, 12).unwrap_err().to_string();
        assert!(error.contains("more than 15 vertices"), "{error}");
        let error = within(23, 16, 12).unwrap_err().to_string();
        assert!(error.contains("more than 23 triangles"), "{error}");
        let error = within(24, 16, 11).unwrap_err().to_string();
        assert!(error.contains("more than 11 faces"), "{error}");
        // A high face index in each of many objects makes room for every
        // face below it: refused once the slots run out, not per object.
        let high = |n: usize| {
            format!("  <object id=\"{n}\" type=\"model\">\n   <mesh>\n    <vertices>\n     <vertex x=\"0\" y=\"0\" z=\"0\"/>\n     <vertex x=\"1\" y=\"0\" z=\"0\"/>\n     <vertex x=\"0\" y=\"1\" z=\"0\"/>\n    </vertices>\n    <triangles>\n     <triangle v1=\"0\" v2=\"1\" v3=\"2\" ft:face=\"{}\"/>\n    </triangles>\n   </mesh>\n  </object>\n", FACE_LIMIT - 1)
        };
        let error = parse_tagged_3mf_bodies(&model_of(&[high(1), high(2)]))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(&format!("more than {FACE_LIMIT} faces")),
            "{error}"
        );
        assert!(parse_tagged_3mf_bodies(&model_of(&[high(1)])).is_ok());
    }

    /// A face-tagged 3MF of the fixture cylinder: caps as faces 0 and 1,
    /// the side split into two half faces 2 and 3, as a B-rep cylinder is.
    pub(crate) fn tagged_cylinder(deflate: bool) -> Vec<u8> {
        let surface = fixtures::cylinder(5., 30., 16);
        let mut vertices: Vec<Vec3> = Vec::new();
        let mut index = |v: Vec3| -> usize {
            match vertices.iter().position(|w| *w == v) {
                Some(i) => i,
                None => {
                    vertices.push(v);
                    vertices.len() - 1
                }
            }
        };
        let mut triangles = Vec::new();
        for region in &surface.regions {
            for t in &region.triangles {
                let face = match region.name.as_str() {
                    "inlet" => 0,
                    "outlet" => 1,
                    _ if (t[0][1] + t[1][1] + t[2][1]) >= 0. => 2,
                    _ => 3,
                };
                triangles.push((t.map(&mut index), face));
            }
        }
        let mut xml = String::from("<?xml version=\"1.0\"?>\n<model unit=\"millimeter\" xmlns:ft=\"x\">\n <resources>\n  <object id=\"2\" type=\"model\" ft:faces=\"4\">\n   <mesh>\n    <vertices>\n");
        for v in &vertices {
            xml += &format!(
                "     <vertex x=\"{}\" y=\"{}\" z=\"{}\"/>\n",
                v[0], v[1], v[2]
            );
        }
        xml += "    </vertices>\n    <triangles>\n";
        for (t, face) in &triangles {
            xml += &format!(
                "     <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\" ft:face=\"{face}\"/>\n",
                t[0], t[1], t[2]
            );
        }
        xml += "    </triangles>\n   </mesh>\n  </object>\n </resources>\n</model>\n";
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default().compression_method(if deflate {
            zip::CompressionMethod::Deflated
        } else {
            zip::CompressionMethod::Stored
        });
        use std::io::Write;
        zip.start_file("[Content_Types].xml", options).unwrap();
        zip.write_all(b"<Types/>").unwrap();
        zip.start_file("3D/3dmodel.model", options).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        zip.finish().unwrap().into_inner()
    }

    /// The triangle and vertex caps refuse a model past them, before it is
    /// read whole.
    #[test]
    fn a_model_past_the_triangle_or_vertex_cap_is_refused() {
        let bytes = tagged_cylinder(false);
        let all = parse_tagged_3mf(&bytes).unwrap();
        let count: usize = all.iter().map(|f| f.triangles.len()).sum();
        let within = |triangles, vertices| {
            parse_tagged_3mf_within(
                &bytes,
                ReadLimits {
                    triangles,
                    vertices,
                    faces: FACE_LIMIT,
                },
            )
        };
        assert!(within(count, 3 * count).is_ok());
        let error = within(count - 1, 3 * count).unwrap_err().to_string();
        assert!(
            error.contains(&format!("more than {} triangles", count - 1)),
            "{error}"
        );
        let error = within(count, 10).unwrap_err().to_string();
        assert!(error.contains("more than 10 vertices"), "{error}");
    }

    /// A re-tessellated model moves areas and centres slightly: within a
    /// ten-thousandth (relative) the saved names still apply; beyond, not.
    #[test]
    fn fingerprints_match_within_a_relative_ten_thousandth() {
        let faces: Vec<FaceSummary> = parse_tagged_3mf(&tagged_cylinder(false))
            .unwrap()
            .iter()
            .map(FaceGroup::summary)
            .collect();
        let total: f64 = faces.iter().map(|f| f.area).sum();
        let shifted = |by: f64| -> Vec<FaceFingerprint> {
            faces
                .iter()
                .map(|f| {
                    let mut p = f.fingerprint();
                    p[0] += by * total;
                    p[3] += by * total.sqrt();
                    p
                })
                .collect()
        };
        assert!(fingerprints_match(&shifted(0.), &faces));
        assert!(fingerprints_match(&shifted(5e-5), &faces));
        assert!(!fingerprints_match(&shifted(2e-4), &faces));
    }

    /// #165: a saved body name follows its body across a re-read: each
    /// saved body matches the one body now it still describes. A changed
    /// body, a body whose faces changed in number, and a body that could
    /// match more than one body now are `None` (dropped, not guessed).
    #[test]
    fn saved_bodies_are_matched_by_their_faces_fingerprints() {
        let summary = |area: f64, z: f64| FaceSummary {
            area,
            centroid: [0., 0., z],
            normal: None,
        };
        let per_body =
            |summaries: &[FaceSummary], bodies: &[usize]| per_body_fingerprints(summaries, bodies);
        // Two bodies: one face each, areas 1 and 2.
        let saved_summaries = [summary(1., 0.), summary(2., 5.)];
        let saved = per_body(&saved_summaries, &[0, 1]);
        // The same model read again: each body matches itself.
        assert_eq!(match_bodies(&saved, &saved), [Some(0), Some(1)]);
        // The bodies swapped: each name follows its own body.
        let swapped = per_body(&saved_summaries, &[1, 0]);
        assert_eq!(match_bodies(&saved, &swapped), [Some(1), Some(0)]);
        // A slightly re-tessellated body still matches.
        let jittered: Vec<FaceSummary> = saved_summaries
            .iter()
            .map(|f| FaceSummary {
                area: f.area * (1. + 1e-6),
                centroid: [f.centroid[0], f.centroid[1], f.centroid[2] * (1. + 1e-6)],
                normal: None,
            })
            .collect();
        assert_eq!(
            match_bodies(&saved, &per_body(&jittered, &[0, 1])),
            [Some(0), Some(1)]
        );
        // The second body changed beyond tolerance: it no longer matches.
        let changed = [summary(1., 0.), summary(9., 5.)];
        assert_eq!(
            match_bodies(&saved, &per_body(&changed, &[0, 1])),
            [Some(0), None]
        );
        // The second body's faces changed in number: no match.
        let extra = [summary(1., 0.), summary(1., 5.), summary(1., 9.)];
        assert_eq!(
            match_bodies(&saved, &per_body(&extra, &[0, 1, 1])),
            [Some(0), None]
        );
        // Two bodies now that both describe a saved body: ambiguous, none.
        let twins = per_body(&[summary(1., 0.), summary(1., 0.)], &[0, 1]);
        assert_eq!(
            match_bodies(&per_body(&[summary(1., 0.)], &[0]), &twins),
            [None]
        );
    }

    #[test]
    fn tagged_3mf_keeps_every_face_stored_or_deflated() {
        for deflate in [false, true] {
            let faces = parse_tagged_3mf(&tagged_cylinder(deflate)).unwrap();
            assert_eq!(faces.len(), 4, "deflate={deflate}");
            assert_eq!(faces[0].triangles.len(), 16);
            assert_eq!(faces[1].triangles.len(), 16);
            assert_eq!(
                faces[2].triangles.len() + faces[3].triangles.len(),
                32,
                "the side's facets"
            );
        }
        assert!(parse_tagged_3mf(b"not a zip at all, long enough to scan").is_err());
    }

    #[test]
    fn summaries_give_area_centre_and_a_normal_for_planar_faces_only() {
        let faces = parse_tagged_3mf(&tagged_cylinder(true)).unwrap();
        let inlet = faces[0].summary();
        // A 16-gon of radius 5: area 8 r² sin(π/8) ≈ 76.54.
        let polygon = 8. * 25. * (std::f64::consts::PI / 8.).sin();
        assert!((inlet.area - polygon).abs() < 1e-9, "{inlet:?}");
        assert!(inlet.centroid.iter().all(|c| c.abs() < 1e-9), "{inlet:?}");
        let n = inlet.normal.expect("a cap is planar");
        assert!((n[2].abs() - 1.).abs() < 1e-12, "{n:?}");
        let outlet = faces[1].summary();
        assert!((outlet.centroid[2] - 30.).abs() < 1e-9);
        // The two caps face opposite ways.
        assert!(n[2] * outlet.normal.unwrap()[2] < 0.);
        let side = faces[2].summary();
        assert_eq!(side.normal, None, "a half cylinder is curved");
        assert!(side.centroid[1] > 0.);
    }

    #[test]
    fn caps_are_guessed_lowest_first_and_the_rest_is_wall() {
        let mut faces = parse_tagged_3mf(&tagged_cylinder(false)).unwrap();
        assert_eq!(guess_names(&faces), ["inlet", "outlet", "wall", "wall"]);
        // The lower cap is the inlet whatever the face order.
        faces.swap(0, 1);
        assert_eq!(guess_names(&faces), ["outlet", "inlet", "wall", "wall"]);
        // Inward winding: the caps are still found.
        let flipped: Vec<FaceGroup> = faces
            .iter()
            .map(|f| FaceGroup {
                triangles: f.triangles.iter().map(|t| [t[0], t[2], t[1]]).collect(),
            })
            .collect();
        assert_eq!(guess_names(&flipped), ["outlet", "inlet", "wall", "wall"]);
        // A unit box (all faces planar): the two smallest ends are the caps.
        let duct = fixtures::cuboid([0.; 3], [2., 2., 10.]);
        let faces: Vec<FaceGroup> = duct
            .regions
            .iter()
            .flat_map(|r| {
                // One face per box side: split the wall by normal.
                let mut sides: Vec<(Vec3, FaceGroup)> = Vec::new();
                for t in &r.triangles {
                    let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
                    let n = n.map(|c| (c / length(n)).round());
                    match sides.iter_mut().find(|(m, _)| *m == n) {
                        Some((_, f)) => f.triangles.push(*t),
                        None => sides.push((
                            n,
                            FaceGroup {
                                triangles: vec![*t],
                            },
                        )),
                    }
                }
                sides.into_iter().map(|(_, f)| f)
            })
            .collect();
        assert_eq!(faces.len(), 6);
        let names = guess_names(&faces);
        assert_eq!(
            names.iter().filter(|n| *n == "wall").count(),
            4,
            "{names:?}"
        );
        let inlet = names.iter().position(|n| n == "inlet").unwrap();
        let outlet = names.iter().position(|n| n == "outlet").unwrap();
        assert!(faces[inlet].summary().centroid[2] < faces[outlet].summary().centroid[2]);
    }

    #[test]
    fn same_names_merge_into_one_region_that_internal_flow_accepts() {
        let faces = parse_tagged_3mf(&tagged_cylinder(true)).unwrap();
        let names: Vec<String> = ["intake", "exhaust", "wall", "wall"]
            .map(String::from)
            .into();
        let surface = named_region(&faces, &names).unwrap();
        assert_eq!(surface.region_names(), ["intake", "exhaust", "wall"]);
        assert_eq!(surface.regions[2].triangles.len(), 32);
        // The merged surface is the same closed fluid region as the
        // named-region STL, and the internal-flow case is prepared from it.
        let mut flow = crate::internal_flow::InternalFlow {
            cell_size: 0.0005,
            ..Default::default()
        };
        flow.assign_regions(&surface.region_names());
        flow.boundaries.insert(
            "intake".into(),
            crate::internal_flow::Boundary::velocity(0.1),
        );
        flow.boundaries.insert(
            "exhaust".into(),
            crate::internal_flow::Boundary::pressure(0.),
        );
        let reparsed = FluidRegion::parse(&surface.to_ascii()).unwrap();
        crate::internal_flow::prepare(
            &reparsed,
            0.001,
            &flow,
            &crate::initial::FieldInputs::default(),
        )
        .unwrap();
        // Names are checked, and one name per face is required.
        let bad: Vec<String> = ["in let", "outlet", "wall", "wall"]
            .map(String::from)
            .into();
        assert!(named_region(&faces, &bad).is_err());
        assert!(named_region(&faces, &names[..3]).is_err());
    }

    #[test]
    fn face_tagged_stl_round_trips_the_faces() {
        let faces = parse_tagged_3mf(&tagged_cylinder(true)).unwrap();
        let text = tagged_surface(&faces).to_ascii();
        let back = faces_of(&FluidRegion::parse(&text).unwrap());
        assert_eq!(back.len(), 4);
        for (a, b) in faces.iter().zip(&back) {
            assert_eq!(a.triangles.len(), b.triangles.len());
            assert!((a.summary().area - b.summary().area).abs() < 1e-9);
        }
    }

    // A fake converter: copies the prepared 3MF to the path in the script.
    /// A stand-in converter in `dir` whose face-tagged export is `model`.
    #[cfg(unix)]
    pub(crate) fn fake_converter(dir: &Path, model: &[u8]) -> std::path::PathBuf {
        // The 3MF beside the script, which finds it whatever the folder's
        // name.
        std::fs::write(dir.join("prepared.3mf"), model).unwrap();
        let fake = dir.join("fake-solidcraft");
        crate::test_scripts::write(&fake,
            "#!/bin/sh\n# args: run <script> --in <step> --quiet\n[ \"$1\" = run ] && [ \"$3\" = --in ] || exit 9\nout=$(sed 's/.*\"path\":\"\\([^\"]*\\)\".*/\\1/' \"$2\")\ngrep -q 3mf-tagged \"$2\" || exit 8\ncp \"$(dirname \"$0\")/prepared.3mf\" \"$out\"\n",
        );
        fake
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn step_faces_come_through_the_converter_script() {
        // The test folder's name has a space and an apostrophe.
        let dir = crate::test_dirs::tempdir().unwrap();
        let fake = fake_converter(dir.path(), &tagged_cylinder(true));
        let step = dir.path().join("part.step");
        std::fs::write(&step, b"ISO-10303-21;").unwrap();
        let out = dir.path().join("faces.stl");
        assert_eq!(step_to_face_stl(&step, &out, &fake).await.unwrap(), 4);
        let surface = FluidRegion::read(&out).unwrap();
        // Each face says its body too (#39).
        assert_eq!(
            surface.region_names(),
            [
                "face_1_body_1",
                "face_2_body_1",
                "face_3_body_1",
                "face_4_body_1"
            ]
        );
        assert_eq!(bodies_from_names(&surface), Some(vec![0; 4]));
        assert!(step_to_faces(&dir.path().join("missing.step"), &fake)
            .await
            .is_err());
    }
}
