//! Read-only saved results: a static reconstructed OpenFOAM `constant/polyMesh`
//! and volume fields, ASCII or binary, optionally gzip-compressed. Streaming,
//! bounded by [`Limits`], cancellable through [`Progress`]; never executes
//! dictionaries or launches tools.
pub use crate::foam::{Cancelled, Faces, Progress};
use crate::foam::{Format, Lexer};
use anyhow::{bail, ensure, Context, Result};
use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

/// Resource bounds for one mesh and field; memory is bounded by them. The
/// defaults admit meshes of about five million cells; at the limits the mesh
/// and one field take about 650 MB (points 24 B, faces 4 B per point label plus 4 B offset, owner and
/// neighbour 4 B per face, field values 8 B per cell). See docs/saved-fields.md.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Bytes read from one file after decompression.
    pub file_bytes: u64,
    pub points: u64,
    pub faces: u64,
    /// Point labels over all faces.
    pub face_points: u64,
    pub cells: u64,
    pub patches: u64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            file_bytes: 4 << 30,
            points: 6_000_000,
            faces: 16_000_000,
            face_points: 64_000_000,
            cells: 5_000_000,
            patches: 10_000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatchKind {
    Inlet,
    Outlet,
    Wall,
    Other,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    pub name: String,
    pub kind: PatchKind,
    /// First face index and face count.
    pub start: usize,
    pub len: usize,
}

#[derive(Debug)]
pub struct Mesh {
    pub source: PathBuf,
    pub points: Vec<[f64; 3]>,
    pub faces: Faces,
    pub owner: Vec<u32>,
    pub neighbour: Vec<u32>,
    pub cells: usize,
    pub patches: Vec<Patch>,
    pub bounds: [[f64; 3]; 2],
    /// Storage formats of points/faces/owner/neighbour/boundary.
    pub binary: bool,
    pub compressed: bool,
}
impl Mesh {
    pub fn internal_faces(&self) -> usize {
        self.neighbour.len()
    }
    /// Bytes held by the mesh arrays.
    pub fn memory_bytes(&self) -> usize {
        self.points.len() * 24
            + (self.faces.offsets.len() + self.faces.labels.len()) * 4
            + (self.owner.len() + self.neighbour.len()) * 4
    }
}

/// A volume field's internal (cell) values; vectors are kept as magnitude.
#[derive(Debug, Clone)]
pub struct Field {
    pub source: PathBuf,
    pub time: String,
    pub name: String,
    pub vector: bool,
    /// Exponents of kg m s K mol A cd.
    pub dimensions: [f64; 7],
    pub values: Vec<f64>,
    pub range: [f64; 2],
    /// The density (kg/m³) an incompressible solver's kinematic pressure
    /// p was multiplied by to give the static gage pressure in Pa these
    /// values are ([`Field::as_static_pressure`]); `None` for any other
    /// field.
    pub density_kg_m3: Option<f64>,
    /// Why the case's fluid density could not be read, for a kinematic
    /// pressure left in m²/s² because of it (not because the case has no
    /// fluid); `None` otherwise.
    pub density_error: Option<String>,
}
impl Field {
    /// An incompressible solver's kinematic pressure p (m²/s²).
    pub fn is_kinematic_pressure(&self) -> bool {
        self.name == "p" && !self.vector && self.dimensions == [0., 2., -2., 0., 0., 0., 0.]
    }
    /// The kinematic pressure p as the static gage pressure p × ρ in Pa,
    /// relative to the Environment pressure (#171); ρ is the case's fluid
    /// density, from its material snapshot. Any other field, or a density
    /// that is not above 0, is returned unchanged.
    pub fn as_static_pressure(mut self, density_kg_m3: f64) -> Self {
        if !self.is_kinematic_pressure() || !(density_kg_m3.is_finite() && density_kg_m3 > 0.) {
            return self;
        }
        for value in &mut self.values {
            *value = crate::pressure::static_pa(*value, density_kg_m3);
        }
        self.range = self
            .range
            .map(|v| crate::pressure::static_pa(v, density_kg_m3));
        self.dimensions = [1., -1., -2., 0., 0., 0., 0.];
        self.density_kg_m3 = Some(density_kg_m3);
        self
    }
    pub fn units(&self) -> String {
        units(&self.dimensions)
    }
    /// The quantity the field's values are, for the unit its legend shows
    /// (docs/units.md); None when the table has no row for it, such as an
    /// incompressible solver's kinematic pressure (m²/s²).
    pub fn quantity(&self) -> Option<crate::units::Quantity> {
        use crate::units::Quantity as Q;
        let d = self.dimensions;
        let only = |kg: f64, m: f64, s: f64, k: f64| d == [kg, m, s, k, 0.0, 0.0, 0.0];
        if only(0., 1., -1., 0.) {
            Some(Q::Velocity)
        } else if only(1., -1., -2., 0.) {
            Some(Q::Pressure)
        } else if only(0., 2., -2., 0.) {
            (self.name == "k").then_some(Q::TurbulentKineticEnergy)
        } else if only(0., 0., -1., 0.) {
            Some(Q::SpecificDissipationRate)
        } else if only(0., 2., -1., 0.) {
            Some(Q::KinematicViscosity)
        } else if only(0., 0., 0., 1.) {
            Some(Q::Temperature)
        } else if only(0., 0., 0., 0.) {
            Some(Q::Dimensionless)
        } else {
            None
        }
    }
    /// "|U|" for vectors, the name otherwise; the solver's pressure says
    /// what it is: "p (gage)" once shown as static gage pressure, "p
    /// (kinematic)" while it is the solver's p/ρ.
    pub fn label(&self) -> String {
        if self.vector {
            format!("|{}|", self.name)
        } else if self.density_kg_m3.is_some() {
            format!("{} (gage)", self.name)
        } else if self.is_kinematic_pressure() {
            format!("{} (kinematic)", self.name)
        } else {
            self.name.clone()
        }
    }
}

/// SI units from OpenFOAM dimension exponents, e.g. `m/s`, `m²/s²`, `Pa`.
pub fn units(d: &[f64; 7]) -> String {
    if *d == [1.0, -1.0, -2.0, 0.0, 0.0, 0.0, 0.0] {
        return "Pa".into();
    }
    let names = ["kg", "m", "s", "K", "mol", "A", "cd"];
    let power = |e: f64| match e {
        1.0 => String::new(),
        2.0 => "²".into(),
        3.0 => "³".into(),
        e => format!("^{e}"),
    };
    let (mut num, mut den) = (Vec::new(), Vec::new());
    for (name, &e) in names.iter().zip(d) {
        if e > 0.0 {
            num.push(format!("{name}{}", power(e)));
        } else if e < 0.0 {
            den.push(format!("{name}{}", power(-e)));
        }
    }
    match (num.is_empty(), den.is_empty()) {
        (true, true) => "dimensionless".into(),
        (false, true) => num.join("·"),
        (true, false) => format!("1/{}", den.join("·")),
        (false, false) => format!("{}/{}", num.join("·"), den.join("·")),
    }
}

fn component(s: &str) -> Result<()> {
    ensure!(
        !s.is_empty()
            && s.len() < 128
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))
            && s != "."
            && s != "..",
        "invalid saved selection"
    );
    Ok(())
}

/// Opens `name` or else `name.gz` inside `root` without following a final
/// symlink; returns the stream, the file size and whether it is compressed.
fn open<'a>(
    root: &Path,
    path: &Path,
    limits: &Limits,
    progress: &'a Progress,
) -> Result<(Lexer<Box<dyn BufRead + 'a>>, bool)> {
    let gz = PathBuf::from(format!("{}.gz", path.display()));
    let (path, compressed) = if fs::symlink_metadata(path).is_ok() {
        (path.to_path_buf(), false)
    } else if fs::symlink_metadata(&gz).is_ok() {
        (gz, true)
    } else {
        bail!(
            "saved file unavailable: {}",
            path.file_name().unwrap_or_default().to_string_lossy()
        );
    };
    let actual = path.canonicalize().context("saved file unavailable")?;
    ensure!(actual.starts_with(root), "saved file escapes case");
    ensure!(
        fs::symlink_metadata(&actual)?.is_file(),
        "not a regular file"
    );
    let file = open_regular(&actual)?;
    let meta = file.metadata()?;
    progress.add_total(meta.len());
    let counted = crate::foam::Counting {
        inner: file,
        progress,
    };
    let stream: Box<dyn BufRead + 'a> = if compressed {
        Box::new(BufReader::with_capacity(
            1 << 16,
            flate2::read::MultiGzDecoder::new(BufReader::new(counted)),
        ))
    } else {
        Box::new(BufReader::with_capacity(1 << 16, counted))
    };
    Ok((Lexer::new(stream, limits.file_bytes), compressed))
}

/// Open the regular file at `path` for reading, never following a link
/// at its last component nor waiting on a pipe or device: anything else is
/// refused ("not a regular file"). Also the External volume's case reader
/// ([`crate::external_volume`], #191).
pub(crate) fn open_regular(path: &Path) -> Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let file = options.open(path)?;
    ensure!(file.metadata()?.is_file(), "not a regular file");
    Ok(file)
}

fn case_root(case: &Path) -> Result<PathBuf> {
    let root = case.canonicalize().context("saved case unavailable")?;
    // A document capture only reads the case; anything else may change it.
    ensure!(
        !crate::reports::locked_for_reading(&root),
        "case operation in progress"
    );
    Ok(root)
}
/// The case root for a reader that holds the case's own run lock: the
/// holder is the case's only writer, so no lock is checked (#241).
fn case_root_held(case: &Path) -> Result<PathBuf> {
    case.canonicalize().context("saved case unavailable")
}
fn unlocked(root: &Path) -> Result<()> {
    ensure!(
        !crate::reports::locked_for_reading(root),
        "case changed during inspection"
    );
    Ok(())
}

/// Numeric time directories; no filesystem changes or external programs.
pub fn times(case: &Path) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for (i, entry) in fs::read_dir(case)?.enumerate() {
        ensure!(i < 4096, "case directory limit exceeded");
        let e = entry?;
        let s = e.file_name().to_string_lossy().into_owned();
        if e.file_type()?.is_dir() && s.parse::<f64>().is_ok_and(|n| n.is_finite() && n >= 0.0) {
            component(&s)?;
            out.push(s);
        }
    }
    out.sort_by(|a, b| {
        a.parse::<f64>()
            .unwrap()
            .total_cmp(&b.parse::<f64>().unwrap())
            .then(a.cmp(b))
    });
    Ok(out)
}

/// Volume fields saved at `time`: (name, is a vector), sorted by name. Only
/// each file's header is read.
pub fn field_names(case: &Path, time: &str) -> Result<Vec<(String, bool)>> {
    field_names_inner(case, time, false)
}

/// [`field_names`] for a caller that holds the case's own run lock
/// ([`crate::plausibility::check_saved_run`], #241): the holder is the
/// case's only writer, so no lock is checked.
pub fn field_names_held(case: &Path, time: &str) -> Result<Vec<(String, bool)>> {
    field_names_inner(case, time, true)
}

fn field_names_inner(case: &Path, time: &str, held: bool) -> Result<Vec<(String, bool)>> {
    component(time)?;
    let root = if held {
        case_root_held(case)?
    } else {
        case_root(case)?
    };
    let dir = root.join(time);
    let progress = Progress::default();
    let limits = Limits {
        file_bytes: 1 << 16,
        ..Limits::default()
    };
    let mut out = Vec::new();
    for (i, entry) in fs::read_dir(&dir)?.enumerate() {
        ensure!(i < 4096, "time directory limit exceeded");
        let e = entry?;
        if !e.file_type()?.is_file() {
            continue;
        }
        let file = e.file_name().to_string_lossy().into_owned();
        let name = file.strip_suffix(".gz").unwrap_or(&file).to_owned();
        if component(&name).is_err() || out.iter().any(|(n, _)| *n == name) {
            continue;
        }
        // The mesher's layer diagnostics (#153), written into the time
        // directories with `writeFlags (layerFields)`: not saved results.
        if crate::wall_layers::LAYER_FIELD_NAMES.contains(&name.as_str()) {
            continue;
        }
        let Ok((mut lexer, _)) = open(&root, &dir.join(&name), &limits, &progress) else {
            continue;
        };
        if let Ok(h) = lexer.header(&["volScalarField", "volVectorField"], Some(&name)) {
            out.push((name, h.class == "volVectorField"));
        }
    }
    out.sort();
    Ok(out)
}

fn kind(p: &crate::foam::RawPatch) -> Result<PatchKind> {
    ensure!(
        !p.kind.starts_with("processor"),
        "decomposed case: reconstruct it first"
    );
    let name = p.name.to_ascii_lowercase();
    Ok(
        if p.kind == "wall" || p.groups.iter().any(|g| g == "wall") {
            PatchKind::Wall
        } else if name.contains("inlet") {
            PatchKind::Inlet
        } else if name.contains("outlet") {
            PatchKind::Outlet
        } else {
            PatchKind::Other
        },
    )
}

/// Sets `progress`'s total to the bytes of everything a load will read (the
/// mesh files when `with_mesh`, and the field file), before reading starts,
/// so the fraction only ever grows. Compressed files count by their size on
/// disk, as reading does.
pub fn presize(
    progress: &Progress,
    case: &Path,
    time: &str,
    field: &str,
    with_mesh: bool,
) -> Result<()> {
    presize_times(progress, case, &[time.to_owned()], field, with_mesh)
}

/// As [`presize`], for `field` at each of `times` (the frames of an
/// Animation, read one after another with one progress).
pub fn presize_times(
    progress: &Progress,
    case: &Path,
    times: &[String],
    field: &str,
    with_mesh: bool,
) -> Result<()> {
    let root = case.canonicalize().context("saved case unavailable")?;
    let size = |path: PathBuf| -> u64 {
        let gz = PathBuf::from(format!("{}.gz", path.display()));
        fs::metadata(&path)
            .or_else(|_| fs::metadata(gz))
            .map_or(0, |m| m.len())
    };
    let mut total = 0;
    if with_mesh {
        let dir = root.join("constant/polyMesh");
        for name in ["points", "faces", "owner", "neighbour", "boundary"] {
            total += size(dir.join(name));
        }
    }
    for time in times {
        component(time)?;
        total += size(root.join(time).join(field));
    }
    progress.set_total(total);
    Ok(())
}

/// Loads `constant/polyMesh`. Moving or time-local meshes are refused.
pub fn load_mesh(case: &Path, limits: &Limits, progress: &Progress) -> Result<Mesh> {
    load_mesh_inner(case, limits, progress, false)
}

/// [`load_mesh`] for a caller that holds the case's own run lock
/// ([`crate::plausibility::check_saved_run`], #241): the holder is the
/// case's only writer, so no lock is checked.
pub fn load_mesh_held(case: &Path, limits: &Limits, progress: &Progress) -> Result<Mesh> {
    load_mesh_inner(case, limits, progress, true)
}

fn load_mesh_inner(case: &Path, limits: &Limits, progress: &Progress, held: bool) -> Result<Mesh> {
    let root = if held {
        case_root_held(case)?
    } else {
        case_root(case)?
    };
    for t in times(&root)? {
        ensure!(
            !root.join(t).join("polyMesh").exists(),
            "time-varying meshes unsupported"
        );
    }
    let dir = root.join("constant/polyMesh");
    let (mut lx, compressed) = open(&root, &dir.join("points"), limits, progress)?;
    let binary = lx.header(&["vectorField"], Some("points"))?.format == Format::Binary;
    let points = lx.vectors(limits.points, "point", |v| v)?;
    lx.end()?;
    ensure!(!points.is_empty(), "empty points");
    progress.check()?;

    let (mut lx, _) = open(&root, &dir.join("faces"), limits, progress)?;
    lx.header(&["faceList", "faceCompactList"], Some("faces"))?;
    let faces = lx.faces(limits, points.len() as u64)?;
    lx.end()?;
    ensure!(!faces.is_empty(), "empty faces");
    progress.check()?;

    let labels = |object: &str, count: u64| -> Result<Vec<u32>> {
        let (mut lx, _) = open(&root, &dir.join(object), limits, progress)?;
        lx.header(&["labelList"], Some(object))?;
        let v = lx.labels(count, limits.cells, "cell")?;
        lx.end()?;
        progress.check()?;
        Ok(v)
    };
    let owner = labels("owner", faces.len() as u64)?;
    let neighbour = labels("neighbour", faces.len() as u64)?;
    ensure!(
        owner.len() == faces.len() && neighbour.len() < faces.len(),
        "mesh addressing mismatch"
    );
    let cells = owner
        .iter()
        .chain(&neighbour)
        .copied()
        .max()
        .context("empty owners")? as usize
        + 1;
    let mut seen = vec![false; cells];
    for &v in owner.iter().chain(&neighbour) {
        seen[v as usize] = true;
    }
    ensure!(seen.iter().all(|v| *v), "noncontiguous cell addressing");
    drop(seen);
    for (o, n) in owner.iter().zip(&neighbour) {
        ensure!(o != n, "self-neighbour face");
    }

    let (mut lx, _) = open(&root, &dir.join("boundary"), limits, progress)?;
    lx.header(&["polyBoundaryMesh"], Some("boundary"))?;
    let raw = lx.boundary(limits.patches)?;
    let mut next = neighbour.len() as u64;
    let mut patches = Vec::with_capacity(raw.len());
    for p in &raw {
        ensure!(
            p.start == next,
            "boundary patches do not follow the internal faces"
        );
        next = p.start.checked_add(p.faces).context("patch range")?;
        ensure!(next <= faces.len() as u64, "patch range exceeds faces");
        patches.push(Patch {
            name: p.name.clone(),
            kind: kind(p)?,
            start: p.start as usize,
            len: p.faces as usize,
        });
    }
    ensure!(
        next == faces.len() as u64,
        "boundary does not cover all faces"
    );

    let mut bounds = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
    for p in &points {
        for i in 0..3 {
            bounds[0][i] = bounds[0][i].min(p[i]);
            bounds[1][i] = bounds[1][i].max(p[i]);
        }
    }
    if !held {
        unlocked(&root)?;
    }
    Ok(Mesh {
        source: root,
        points,
        faces,
        owner,
        neighbour,
        cells,
        patches,
        bounds,
        binary,
        compressed,
    })
}

/// Loads a volume field's internal values at `time` for `mesh`.
pub fn load_field(
    mesh: &Mesh,
    time: &str,
    name: &str,
    limits: &Limits,
    progress: &Progress,
) -> Result<Field> {
    load_field_inner(mesh, time, name, limits, progress, false)
}

/// [`load_field`] for a caller that holds the case's own run lock
/// ([`crate::plausibility::check_saved_run`], #241): the holder is the
/// case's only writer, so no lock is checked.
pub fn load_field_held(
    mesh: &Mesh,
    time: &str,
    name: &str,
    limits: &Limits,
    progress: &Progress,
) -> Result<Field> {
    load_field_inner(mesh, time, name, limits, progress, true)
}

fn load_field_inner(
    mesh: &Mesh,
    time: &str,
    name: &str,
    limits: &Limits,
    progress: &Progress,
    held: bool,
) -> Result<Field> {
    component(time)?;
    component(name)?;
    ensure!(
        time.parse::<f64>().is_ok_and(|n| n.is_finite() && n >= 0.0),
        "invalid time"
    );
    let root = if held {
        case_root_held(&mesh.source)?
    } else {
        case_root(&mesh.source)?
    };
    ensure!(root == mesh.source, "mesh belongs to another case");
    let (mut lx, _) = open(&root, &root.join(time).join(name), limits, progress)?;
    let header = lx.header(&["volScalarField", "volVectorField"], Some(name))?;
    let vector = header.class == "volVectorField";
    let (dimensions, values) = lx.internal_field(mesh.cells, vector)?;
    progress.check()?;
    let range = values
        .iter()
        .fold([f64::INFINITY, f64::NEG_INFINITY], |r, v| {
            [r[0].min(*v), r[1].max(*v)]
        });
    if !held {
        unlocked(&root)?;
    }
    Ok(Field {
        source: root,
        time: time.into(),
        name: name.into(),
        vector,
        dimensions,
        values,
        range,
        density_kg_m3: None,
        density_error: None,
    })
}

/// Loads a volVectorField's internal values at `time` with their components,
/// for flux and profile measurements ([`crate::flow_metrics`]).
pub fn load_vectors(
    mesh: &Mesh,
    time: &str,
    name: &str,
    limits: &Limits,
    progress: &Progress,
) -> Result<Vec<[f64; 3]>> {
    load_vectors_inner(mesh, time, name, limits, progress, false)
}

/// [`load_vectors`] for a caller that holds the case's own run lock
/// ([`crate::plausibility::check_saved_run`], #241): the holder is the
/// case's only writer, so no lock is checked.
pub fn load_vectors_held(
    mesh: &Mesh,
    time: &str,
    name: &str,
    limits: &Limits,
    progress: &Progress,
) -> Result<Vec<[f64; 3]>> {
    load_vectors_inner(mesh, time, name, limits, progress, true)
}

fn load_vectors_inner(
    mesh: &Mesh,
    time: &str,
    name: &str,
    limits: &Limits,
    progress: &Progress,
    held: bool,
) -> Result<Vec<[f64; 3]>> {
    component(time)?;
    component(name)?;
    let root = if held {
        case_root_held(&mesh.source)?
    } else {
        case_root(&mesh.source)?
    };
    ensure!(root == mesh.source, "mesh belongs to another case");
    let (mut lx, _) = open(&root, &root.join(time).join(name), limits, progress)?;
    lx.header(&["volVectorField"], Some(name))?;
    let (_, values) = lx.internal_vectors(mesh.cells)?;
    progress.check()?;
    if !held {
        unlocked(&root)?;
    }
    Ok(values)
}

/// The cell centres of a mesh: the mean of every face's points, attributed
/// to the face's owner cell. For hexahedral cells this is the cell centre:
/// each corner is shared by three of the cell's faces, so the mean of the
/// face points is the mean of the corners.
fn cell_centres(mesh: &Mesh) -> Vec<[f64; 3]> {
    // The cell's corners are the union of its faces' points, and their mean
    // is the cell centre for a hex cell. An internal face is attributed to
    // both its owner and its neighbour (the neighbour array covers the
    // internal faces, which come first), so every face of every cell is
    // seen by that cell.
    let mut corners: Vec<std::collections::BTreeSet<u32>> =
        (0..mesh.cells).map(|_| Default::default()).collect();
    for f in 0..mesh.faces.len() {
        let o = mesh.owner[f] as usize;
        if o >= mesh.cells {
            continue;
        }
        corners[o].extend(mesh.faces.face(f).iter().copied());
        if let Some(&n) = mesh.neighbour.get(f) {
            if (n as usize) < mesh.cells {
                corners[n as usize].extend(mesh.faces.face(f).iter().copied());
            }
        }
    }
    corners
        .iter()
        .map(|set| {
            let mut sum = [0.0; 3];
            let mut n = 0;
            for &p in set {
                let pt = mesh.points[p as usize];
                for a in 0..3 {
                    sum[a] += pt[a];
                }
                n += 1;
            }
            let n = n as f64;
            [sum[0] / n, sum[1] / n, sum[2] / n]
        })
        .collect()
}

/// #334: the whole-model vector arrows — one arrow per cell whose vector is
/// non-zero, as three strokes `((start, end), normalised magnitude)`: the
/// shaft from the cell's centre along the vector, and two arrowhead strokes
/// meeting the shaft's tip. The shaft's length grows with the magnitude;
/// the normalised magnitude spans 0 at the smallest to 1 at the largest,
/// 0.5 when every magnitude is equal. A cell whose vector is zero draws no
/// arrow.
pub type VectorStroke = (([f64; 3], [f64; 3]), f64);

pub fn vector_arrows(mesh: &Mesh, vectors: &[[f64; 3]]) -> Vec<VectorStroke> {
    let centres = cell_centres(mesh);
    let mags: Vec<f64> = vectors
        .iter()
        .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
        .collect();
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for &m in &mags {
        if m > 0.0 {
            min = min.min(m);
            max = max.max(m);
        }
    }
    if min > max {
        return Vec::new(); // every vector is zero: nothing to draw
    }
    let uniform = (max - min).abs() < 1e-12;
    let size: f64 = (0..3)
        .map(|a| mesh.bounds[1][a] - mesh.bounds[0][a])
        .product();
    let spacing = (size / mesh.cells.max(1) as f64).cbrt();
    let mut arrows = Vec::new();
    for (c, v) in vectors.iter().enumerate() {
        let m = mags[c];
        if m <= 0.0 {
            continue;
        }
        let t = if uniform {
            0.5
        } else {
            (m - min) / (max - min)
        };
        let d = [v[0] / m, v[1] / m, v[2] / m];
        // Any direction across the vector: cross with z, or with x when the
        // vector is along z.
        let axis = if d[2].abs() < 0.9 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let mut perp = [
            d[1] * axis[2] - d[2] * axis[1],
            d[2] * axis[0] - d[0] * axis[2],
            d[0] * axis[1] - d[1] * axis[0],
        ];
        let pn = (perp[0] * perp[0] + perp[1] * perp[1] + perp[2] * perp[2]).sqrt();
        perp = [perp[0] / pn, perp[1] / pn, perp[2] / pn];
        let centre = centres[c];
        let len = spacing * (0.35 + 0.45 * t);
        let tip = [
            centre[0] + d[0] * len,
            centre[1] + d[1] * len,
            centre[2] + d[2] * len,
        ];
        arrows.push(((centre, tip), t));
        let (hl, hw) = (0.4 * len, 0.3 * len);
        for sign in [1.0, -1.0] {
            let start = [
                tip[0] - d[0] * hl + sign * perp[0] * hw,
                tip[1] - d[1] * hl + sign * perp[1] * hw,
                tip[2] - d[2] * hl + sign * perp[2] * hw,
            ];
            arrows.push(((start, tip), t));
        }
    }
    arrows
}

#[cfg(test)]
#[path = "fields_tests.rs"]
mod tests;
