//! Geometry import for Fluidcraft.
//!
//! Converts CAD STEP models to triangulated surfaces (STL) using the
//! solidcore-backed `solidcraft` CLI — the SMLib Rust-port
//! kernel. The output is normalized to a clean ASCII STL so OpenFOAM's
//! `triSurface` parser reads it deterministically regardless of the upstream
//! exporter's format or header wording. Grammar, finite-coordinate and facet
//! checks do not certify closedness, orientation or absence of intersections;
//! qualify topology and fluid-region selection separately before meshing.
//!
//! This is the Phase 1 geometry-import path. The longer-term goal is to link the
//! `solidcore` Rust crate directly; until that crate is published and stable
//! (currently experimental 0.0.x), we shell out to the `solidcraft-cli` binary
//! that embeds the same kernel.

use crate::error::FluidcraftError;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// A single STL triangle with its normal and three vertices.
#[derive(Debug, Clone, PartialEq)]
pub struct StlTriangle {
    pub normal: [f32; 3],
    pub v0: [f32; 3],
    pub v1: [f32; 3],
    pub v2: [f32; 3],
}

/// A triangulated surface.
#[derive(Debug, Clone, Default)]
pub struct StlMesh {
    pub triangles: Vec<StlTriangle>,
}

impl StlMesh {
    /// Axis-aligned bounding box as `(min_xyz, max_xyz)`.
    pub fn bounding_box(&self) -> ([f32; 3], [f32; 3]) {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        let mut any = false;
        for t in &self.triangles {
            for v in [t.v0, t.v1, t.v2] {
                any = true;
                for i in 0..3 {
                    if v[i] < min[i] {
                        min[i] = v[i];
                    }
                    if v[i] > max[i] {
                        max[i] = v[i];
                    }
                }
            }
        }
        if !any {
            return ([0.0; 3], [0.0; 3]);
        }
        (min, max)
    }

    /// Edge length of the bounding box's largest dimension.
    pub fn max_extent(&self) -> f32 {
        let (min, max) = self.bounding_box();
        (max[0] - min[0]).max(max[1] - min[1]).max(max[2] - min[2])
    }
}

/// A vertex matched to a millionth of the surface's size.
type VertexKey = [i64; 3];

/// Each triangle's three edges, each as its two vertices in order, the
/// vertices matched to a millionth of the surface's size (#40): the one
/// edge rule [`shells`] and [`pieces`] share.
fn edges(mesh: &StlMesh) -> impl Iterator<Item = (usize, (VertexKey, VertexKey))> + '_ {
    let (lo, hi) = mesh.bounding_box();
    let size = (0..3).map(|i| hi[i] - lo[i]).fold(0.0_f32, f32::max);
    let step = if size > 0.0 && size.is_finite() {
        f64::from(size) * 1e-6
    } else {
        1.0
    };
    let key = move |v: [f32; 3]| v.map(|c| (f64::from(c) / step).round() as i64);
    mesh.triangles.iter().enumerate().flat_map(move |(i, t)| {
        let v = [key(t.v0), key(t.v1), key(t.v2)];
        [(0, 1), (1, 2), (2, 0)].map(|(a, b)| {
            let edge = if v[a] <= v[b] {
                (v[a], v[b])
            } else {
                (v[b], v[a])
            };
            (i, edge)
        })
    })
}

/// The connected shells of a triangle surface (#40): triangles that share
/// an edge (both its vertices, matched to a millionth of the surface's size)
/// are one shell; touching at a vertex alone does not join. Returns each
/// triangle's shell, numbered from 0 in the order of each shell's first
/// triangle.
pub fn shells(mesh: &StlMesh) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..mesh.triangles.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut first = std::collections::HashMap::new();
    for (i, edge) in edges(mesh) {
        let other = *first.entry(edge).or_insert(i);
        let (x, y) = (root(&mut parent, i), root(&mut parent, other));
        if x != y {
            parent[x.max(y)] = x.min(y);
        }
    }
    let mut number = std::collections::HashMap::new();
    (0..mesh.triangles.len())
        .map(|i| {
            let r = root(&mut parent, i);
            let next = number.len();
            *number.entry(r).or_insert(next)
        })
        .collect()
}

/// The Geometry pieces of an STL (#40): its [`shells`] when every shell
/// is closed (each edge shared by exactly two triangles); otherwise one
/// piece, as a surface that is not closed does not say where its bodies
/// are.
pub fn pieces(mesh: &StlMesh) -> Vec<usize> {
    let mut uses = std::collections::HashMap::new();
    for (_, edge) in edges(mesh) {
        *uses.entry(edge).or_insert(0u32) += 1;
    }
    if uses.values().all(|n| *n == 2) {
        shells(mesh)
    } else {
        vec![0; mesh.triangles.len()]
    }
}

/// The Euler characteristic χ = V − E + F of the largest closed shell of a
/// triangulated surface, with vertices matched to a millionth of the
/// surface's size ([`edges`]). `None` when no shell is closed — an open or
/// non-manifold surface has no χ — or when the surface has no triangles.
///
/// For a closed orientable surface χ = 2 − 2g, so χ < 2 means genus ≥ 1:
/// a through-hole or a handle. A single-body fluid volume is a sphere
/// (χ = 2); a body of genus ≥ 1 can be a solid part rather than a fluid
/// region (#297). χ is a heuristic, not a verdict: a toroidal fluid domain
/// is legitimate, and a wall solid without a through-hole has χ = 2.
pub fn euler_characteristic(mesh: &StlMesh) -> Option<i64> {
    let shell_of = shells(mesh);
    // Faces (triangles) per shell, the distinct edges of each, and how many
    // triangles use each edge (a closed shell uses every edge exactly twice).
    let mut faces = std::collections::HashMap::<usize, i64>::new();
    for (i, _) in shell_of.iter().enumerate() {
        *faces.entry(shell_of[i]).or_insert(0) += 1;
    }
    let mut edge_uses = std::collections::HashMap::<(VertexKey, VertexKey), i64>::new();
    let mut verts_by_shell =
        std::collections::HashMap::<usize, std::collections::HashSet<VertexKey>>::new();
    for (i, edge) in edges(mesh) {
        *edge_uses.entry(edge).or_insert(0) += 1;
        verts_by_shell
            .entry(shell_of[i])
            .or_default()
            .insert(edge.0);
        verts_by_shell
            .entry(shell_of[i])
            .or_default()
            .insert(edge.1);
    }
    // The largest shell by face count decides χ, and only a closed shell
    // (every edge used exactly twice) has one.
    let shell = faces.iter().max_by_key(|(_, n)| *n).map(|(s, _)| *s)?;
    let f = *faces.get(&shell)?;
    let shell_edges: std::collections::HashSet<(VertexKey, VertexKey)> = edges(mesh)
        .filter(|(i, _)| shell_of[*i] == shell)
        .map(|(_, e)| e)
        .collect();
    if shell_edges.is_empty() || !shell_edges.iter().all(|e| edge_uses.get(e) == Some(&2)) {
        return None;
    }
    let e = shell_edges.len() as i64;
    let v = verts_by_shell.get(&shell).map_or(0, |s| s.len()) as i64;
    Some(v - e + f)
}

/// Read an STL file, auto-detecting binary vs ASCII.
///
/// Handles three real-world layouts:
/// - ASCII STL (`solid` header + `facet`/`vertex` text)
/// - Standard binary STL (80-byte header + u32 count + triangles)
/// - solidcraft's hybrid: 80-byte text header + binary STL body
pub fn read_stl(path: &Path) -> Result<StlMesh> {
    let bytes =
        std::fs::read(path).with_context(|| format!("reading STL file {}", path.display()))?;
    parse_stl(&bytes)
}

/// [`read_stl`] on bytes already read.
pub fn parse_stl(bytes: &[u8]) -> Result<StlMesh> {
    // Binary headers are arbitrary, even when they contain ASCII keywords.
    if binary_stl_len(bytes) == Some(bytes.len()) {
        return read_stl_binary(bytes);
    }
    if bytes
        .iter()
        .copied()
        .skip_while(u8::is_ascii_whitespace)
        .take(5)
        .eq(b"solid".iter().copied())
    {
        return read_stl_ascii(bytes);
    }
    read_stl_binary(bytes)
}

/// The kind of geometry file the Geometry stage imports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    /// A CAD model, converted to one triangulated surface.
    Step,
    /// A triangulated surface; ASCII STL may name its boundary regions.
    Stl,
}

impl SourceKind {
    /// From the file extension: `.step`/`.stp` or `.stl`, any case.
    pub fn of(path: &Path) -> Result<Self> {
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        match extension.as_deref() {
            Some("step" | "stp") => Ok(Self::Step),
            Some("stl") => Ok(Self::Stl),
            _ => Err(FluidcraftError::Geometry(format!(
                "{} is not a STEP (.step, .stp) or STL (.stl) file",
                path.display()
            ))
            .into()),
        }
    }
}

/// An imported surface: its triangles and its named boundary regions.
#[derive(Clone, Debug, Default)]
pub struct Surface {
    pub mesh: StlMesh,
    /// Region names in file order: one per ASCII `solid <name>` block of a
    /// named-region STL (see [`crate::internal_flow::FluidRegion`]). Empty
    /// for a surface whose regions are not named (binary STL, an unnamed
    /// `solid`, or a converted STEP model): it is one region.
    pub regions: Vec<String>,
}

/// Read STL bytes for import, multiplying coordinates by `scale`. A
/// named-region STL keeps its region names; any other STL is one unnamed region.
pub fn parse_surface(bytes: &[u8], scale: f32) -> Result<Surface> {
    validate_scale(scale)?;
    let named = std::str::from_utf8(bytes)
        .ok()
        .filter(|_| binary_stl_len(bytes) != Some(bytes.len()))
        .and_then(|text| crate::internal_flow::FluidRegion::parse(text).ok());
    let (mut mesh, regions) = match named {
        Some(surface) => {
            let regions = surface.region_names();
            let triangles = surface
                .regions
                .iter()
                .flat_map(|r| r.triangles.iter())
                .map(|t| {
                    let [a, b, c] = t.map(|v| v.map(|x| x as f32));
                    StlTriangle {
                        normal: facet_normal(a, b, c),
                        v0: a,
                        v1: b,
                        v2: c,
                    }
                })
                .collect();
            (StlMesh { triangles }, regions)
        }
        None => (parse_stl(bytes)?, Vec::new()),
    };
    for t in &mut mesh.triangles {
        for v in [&mut t.v0, &mut t.v1, &mut t.v2] {
            *v = v.map(|x| x * scale);
        }
        anyhow::ensure!(
            [t.v0, t.v1, t.v2].iter().flatten().all(|x| x.is_finite()),
            "scaled STL coordinates must be finite"
        );
    }
    Ok(Surface { mesh, regions })
}

fn facet_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let u: [f32; 3] = std::array::from_fn(|i| b[i] - a[i]);
    let v: [f32; 3] = std::array::from_fn(|i| c[i] - a[i]);
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = n.iter().map(|x| x * x).sum::<f32>().sqrt();
    if length > 0.0 && length.is_finite() {
        n.map(|x| x / length)
    } else {
        [0.0; 3]
    }
}

/// Normalize an imported STL into one ASCII surface at `output`, scaled by
/// `scale`: the STL counterpart of [`step_to_stl`] for external flow, where
/// every imported surface is a wall.
pub fn stl_to_stl(input: &Path, output: &Path, scale: f32) -> Result<()> {
    validate_scale(scale)?;
    let bytes =
        std::fs::read(input).with_context(|| format!("reading STL file {}", input.display()))?;
    let surface = parse_surface(&bytes, 1.0)?;
    write_stl_ascii(output, &surface.mesh, scale)
}

fn binary_stl_len(bytes: &[u8]) -> Option<usize> {
    let count = u32::from_le_bytes(bytes.get(80..84)?.try_into().ok()?) as usize;
    count.checked_mul(50)?.checked_add(84)
}

/// Parse an STL numeric token, returning a clear error on malformed input.
///
/// Silently substituting zero (the previous behaviour) could corrupt a vertex
/// or normal without warning; failing loudly keeps a malformed surface from
/// silently producing a wrong mesh (audit 2026-11-05).
fn parse_stl_f32(tok: &str) -> Result<f32> {
    let value = tok
        .parse::<f32>()
        .with_context(|| format!("invalid number in STL token: '{tok}'"))?;
    anyhow::ensure!(value.is_finite(), "STL components must be finite");
    Ok(value)
}

fn read_stl_ascii(bytes: &[u8]) -> Result<StlMesh> {
    let text = std::str::from_utf8(bytes).context("ASCII STL is not valid UTF-8")?;
    let mut lines = text.lines().map(str::trim).filter(|s| !s.is_empty());
    let header = lines.next().context("missing STL solid header")?;
    anyhow::ensure!(
        header.split_whitespace().next() == Some("solid"),
        "missing STL solid header"
    );
    // Solid names may contain spaces. Facet grammar itself is token-based.
    let body = lines.collect::<Vec<_>>().join("\n");
    let mut tokens = body.split_whitespace();
    let mut mesh = StlMesh::default();
    fn expect(tokens: &mut std::str::SplitWhitespace<'_>, expected: &str) -> Result<()> {
        anyhow::ensure!(
            tokens.next() == Some(expected),
            "malformed ASCII STL: expected {expected}"
        );
        Ok(())
    }
    fn vector(tokens: &mut std::str::SplitWhitespace<'_>) -> Result<[f32; 3]> {
        let mut v = [0.0; 3];
        for x in &mut v {
            *x = parse_stl_f32(tokens.next().context("incomplete STL vector")?)?;
        }
        Ok(v)
    }
    loop {
        match tokens.next() {
            Some("facet") => {
                expect(&mut tokens, "normal")?;
                let normal = vector(&mut tokens)?;
                expect(&mut tokens, "outer")?;
                expect(&mut tokens, "loop")?;
                expect(&mut tokens, "vertex")?;
                let v0 = vector(&mut tokens)?;
                expect(&mut tokens, "vertex")?;
                let v1 = vector(&mut tokens)?;
                expect(&mut tokens, "vertex")?;
                let v2 = vector(&mut tokens)?;
                expect(&mut tokens, "endloop")?;
                expect(&mut tokens, "endfacet")?;
                mesh.triangles.push(StlTriangle { normal, v0, v1, v2 });
            }
            Some("endsolid") => {
                // Only the optional closing name may follow, matching the header.
                let name = header.split_whitespace().skip(1).collect::<Vec<_>>();
                let closing = tokens.collect::<Vec<_>>();
                anyhow::ensure!(
                    closing.is_empty() || closing == name,
                    "unexpected data after endsolid"
                );
                anyhow::ensure!(!mesh.triangles.is_empty(), "STL contains no triangles");
                return Ok(mesh);
            }
            _ => anyhow::bail!("malformed ASCII STL: expected facet or endsolid"),
        }
    }
}

fn read_stl_binary(bytes: &[u8]) -> Result<StlMesh> {
    if bytes.len() < 84 {
        return Err(anyhow::anyhow!("binary STL too short"));
    }
    anyhow::ensure!(
        binary_stl_len(bytes) == Some(bytes.len()),
        "binary STL length does not match triangle count"
    );
    let n = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    anyhow::ensure!(n > 0, "STL contains no triangles");
    let mut mesh = StlMesh::default();
    let mut off = 84;
    for _ in 0..n {
        if off + 50 > bytes.len() {
            return Err(anyhow::anyhow!(
                "binary STL truncated ({} triangles declared)",
                n
            ));
        }
        let f32_at = |o: usize| f32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
        let normal = [f32_at(off), f32_at(off + 4), f32_at(off + 8)];
        let v0 = [f32_at(off + 12), f32_at(off + 16), f32_at(off + 20)];
        let v1 = [f32_at(off + 24), f32_at(off + 28), f32_at(off + 32)];
        let v2 = [f32_at(off + 36), f32_at(off + 40), f32_at(off + 44)];
        anyhow::ensure!(
            normal
                .iter()
                .chain(v0.iter())
                .chain(v1.iter())
                .chain(v2.iter())
                .all(|v| v.is_finite()),
            "STL components must be finite"
        );
        mesh.triangles.push(StlTriangle { normal, v0, v1, v2 });
        off += 50; // 12-byte normal + 36-byte vertices + 2-byte attribute
    }
    Ok(mesh)
}

/// Validate a positive finite unit conversion (zero is not an identity scale).
pub fn validate_scale(scale: f32) -> Result<()> {
    anyhow::ensure!(
        scale.is_finite() && scale > 0.0,
        "geometry scale must be finite and positive"
    );
    Ok(())
}

/// Write normalized ASCII STL after validating all values, before touching output.
pub fn write_stl_ascii(path: &Path, mesh: &StlMesh, scale: f32) -> Result<()> {
    validate_scale(scale)?;
    for t in &mesh.triangles {
        anyhow::ensure!(
            t.normal.iter().all(|v| v.is_finite()),
            "STL normals must be finite"
        );
        for v in [t.v0, t.v1, t.v2] {
            anyhow::ensure!(
                v.iter().all(|x| x.is_finite() && (x * scale).is_finite()),
                "scaled STL coordinates must be finite"
            );
        }
    }
    for t in &mesh.triangles {
        // Test the actual f32 values that will be written, not unscaled input.
        // Widen before subtraction/products to avoid f32 overflow/underflow.
        let a = t.v0.map(|x| (x * scale) as f64);
        let b = t.v1.map(|x| (x * scale) as f64);
        let c = t.v2.map(|x| (x * scale) as f64);
        // Each origin avoids erasing short edges at a distant vertex.
        let nonzero = [(a, b, c), (b, c, a), (c, a, b)].iter().any(|(a, b, c)| {
            let u = std::array::from_fn::<_, 3, _>(|i| b[i] - a[i]);
            let v = std::array::from_fn::<_, 3, _>(|i| c[i] - a[i]);
            [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ]
            .iter()
            .any(|x| *x != 0.0)
        });
        anyhow::ensure!(nonzero, "normalized STL contains a zero-area facet");
    }
    let mut out = String::new();
    out.push_str("solid fluidcraft\n");
    for t in &mesh.triangles {
        let n = t.normal; // Positive uniform scaling does not change normal direction.
        out.push_str(&format!(
            "facet normal {:.9e} {:.9e} {:.9e}\n",
            n[0], n[1], n[2]
        ));
        out.push_str("  outer loop\n");
        for v in [t.v0, t.v1, t.v2] {
            let p = [v[0] * scale, v[1] * scale, v[2] * scale];
            out.push_str(&format!(
                "    vertex {:.9e} {:.9e} {:.9e}\n",
                p[0], p[1], p[2]
            ));
        }
        out.push_str("  endloop\nendfacet\n");
    }
    out.push_str("endsolid fluidcraft\n");
    std::fs::write(path, out).with_context(|| format!("writing STL file {}", path.display()))?;
    crate::run_log::wrote(path);
    Ok(())
}

/// Locate the `solidcraft-cli` binary.
///
/// Resolution order: explicit path, then `$FLUIDCRAFT_SOLIDCRAFT`, then
/// `$PATH`. Returns `FluidcraftError::SolidcraftMissing` when none is found.
pub fn locate_solidcraft(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(p) = explicit {
        if p.exists() {
            return Ok(p.to_path_buf());
        }
        return Err(FluidcraftError::Geometry(format!(
            "solidcraft binary not found at {}",
            p.display()
        ))
        .into());
    }
    if let Ok(env) = std::env::var("FLUIDCRAFT_SOLIDCRAFT") {
        let p = PathBuf::from(&env);
        if p.exists() {
            return Ok(p);
        }
    }
    // Search PATH.
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join("solidcraft-cli");
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err(FluidcraftError::Geometry(
        "solidcraft-cli not found; set --solidcraft or $FLUIDCRAFT_SOLIDCRAFT".to_string(),
    )
    .into())
}

/// Compute the temporary STL path solidcraft writes to, given the final
/// `output` path.
///
/// The temp path must live in the same directory as `output` and must never
/// equal `output`: if it did, `step_to_stl` would normalize into `output` and
/// then delete `tmp` (== `output`), erasing the file the caller reads back.
fn temp_stl_path(output: &Path) -> PathBuf {
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stem = output
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "geometry".to_string());
    parent.join(format!("{stem}.solidcraft-tmp.stl"))
}

/// Reserve a private per-call directory without reusing prior exporter output.
fn reserve_export_directory(parent: &Path) -> Result<PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    for _ in 0..1024 {
        let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(
            ".fluidcraft-export-{}-{sequence}",
            std::process::id()
        ));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).context("reserving geometry export directory"),
        }
    }
    anyhow::bail!("could not reserve a fresh geometry export directory")
}

/// Convert a STEP file to a normalized ASCII STL via the solidcraft CLI.
///
/// `scale` normalizes units (1.0 = leave as-is; 0.001 = mm->m). `output` is the
/// final normalized STL. A temporary STL is produced by solidcraft and then
/// normalized to ASCII in `output`.
pub async fn step_to_stl(
    input: &Path,
    output: &Path,
    solidcraft_bin: &Path,
    scale: f32,
) -> Result<()> {
    validate_scale(scale)?;
    if !input.exists() {
        return Err(FluidcraftError::Geometry(format!(
            "input STEP file not found: {}",
            input.display()
        ))
        .into());
    }
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;

    // solidcraft writes its own STL next to the requested output; read that back
    // and normalize into `output`. The temp path must differ from `output`.
    let staging = reserve_export_directory(parent)?;
    let tmp = temp_stl_path(&staging.join("geometry.stl"));
    crate::cancellation::check()?;
    let mut args = vec![solidcraft_bin.to_string_lossy().into_owned()];
    args.extend(solidcraft_run_args(input, &tmp));
    let status = crate::cancellation::output(&args, None)
        .await
        .with_context(|| format!("failed to run {}", solidcraft_bin.display()))?;
    crate::cancellation::check()?;

    if !status.status.success() {
        let stderr = String::from_utf8_lossy(&status.stderr);
        return Err(FluidcraftError::Geometry(format!(
            "solidcraft failed to convert STEP (exit {}): {}",
            status.status.code().unwrap_or(-1),
            stderr.trim()
        ))
        .into());
    }

    let mesh = read_stl(&tmp)?;
    crate::cancellation::check()?;
    write_stl_ascii(output, &mesh, scale)?;

    let _ = std::fs::remove_file(&tmp);
    let _ = std::fs::remove_dir(&staging);
    Ok(())
}

/// The `solidcraft-cli run` arguments converting `input` into `tmp`, shared
/// by [`step_to_stl`] and [`step_to_stl_sync`].
fn solidcraft_run_args(input: &Path, tmp: &Path) -> Vec<String> {
    vec![
        "run".into(),
        input.to_string_lossy().into_owned(),
        "--out".into(),
        tmp.to_string_lossy().into_owned(),
    ]
}

/// Convert a STEP file to a normalized ASCII STL via the solidcraft CLI,
/// synchronously: the counterpart of [`step_to_stl`] for callers without a
/// runtime, such as a case-file update re-importing a missing surface (#237).
/// It cannot be cancelled mid-run; the caller waits for it to finish.
pub fn step_to_stl_sync(
    input: &Path,
    output: &Path,
    solidcraft_bin: &Path,
    scale: f32,
) -> Result<()> {
    validate_scale(scale)?;
    if !input.exists() {
        return Err(FluidcraftError::Geometry(format!(
            "input STEP file not found: {}",
            input.display()
        ))
        .into());
    }
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;

    // solidcraft writes its own STL next to the requested output; read that
    // back and normalize into `output`. The temp path must differ from `output`.
    let staging = reserve_export_directory(parent)?;
    let tmp = temp_stl_path(&staging.join("geometry.stl"));
    let mut command = std::process::Command::new(solidcraft_bin);
    command.args(solidcraft_run_args(input, &tmp));
    let status = crate::run_log::output(&mut command)
        .with_context(|| format!("failed to run {}", solidcraft_bin.display()))?;

    if !status.status.success() {
        let stderr = String::from_utf8_lossy(&status.stderr);
        return Err(FluidcraftError::Geometry(format!(
            "solidcraft failed to convert STEP (exit {}): {}",
            status.status.code().unwrap_or(-1),
            stderr.trim()
        ))
        .into());
    }

    let mesh = read_stl(&tmp)?;
    write_stl_ascii(output, &mesh, scale)?;

    let _ = std::fs::remove_file(&tmp);
    let _ = std::fs::remove_dir(&staging);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A triangulated closed surface from indexed triangles.
    fn mesh_of(verts: &[[f32; 3]], tris: &[[usize; 3]]) -> StlMesh {
        StlMesh {
            triangles: tris
                .iter()
                .map(|t| StlTriangle {
                    normal: [0.0, 0.0, 1.0],
                    v0: verts[t[0]],
                    v1: verts[t[1]],
                    v2: verts[t[2]],
                })
                .collect(),
        }
    }

    /// The four vertices of one square face, wound CCW seen from +Z.
    fn square(z: f32) -> Vec<[f32; 3]> {
        vec![[0.0, 0.0, z], [1.0, 0.0, z], [1.0, 1.0, z], [0.0, 1.0, z]]
    }

    /// A closed unit cube: two opposite square faces, four side quads.
    fn cube() -> StlMesh {
        let bottom = square(0.0);
        let top = square(1.0);
        let mut verts = bottom.clone();
        verts.extend_from_slice(&top);
        let tris = [
            // bottom (z = 0), wound down
            [0, 2, 1],
            [0, 3, 2],
            // top (z = 1), wound up
            [4, 5, 6],
            [4, 6, 7],
            // sides
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ];
        mesh_of(&verts, &tris)
    }

    #[test]
    fn euler_characteristic_of_a_cube_is_two() {
        // V = 8, E = 12, F = 12 → χ = 2.
        assert_eq!(euler_characteristic(&cube()), Some(2));
    }

    #[test]
    fn euler_characteristic_of_a_torus_is_zero() {
        // A square torus: 8×8 grid of quads wrapped both ways.
        // V = 64, E = 128, F = 64 → χ = 0 (genus 1).
        let n = 8usize;
        let mut verts = Vec::new();
        for i in 0..n {
            for j in 0..n {
                let a = std::f32::consts::TAU * i as f32 / n as f32;
                let b = std::f32::consts::TAU * j as f32 / n as f32;
                let r = 2.0_f32;
                verts.push([
                    (r + 0.5 * b.cos()) * a.cos(),
                    (r + 0.5 * b.cos()) * a.sin(),
                    0.5 * b.sin(),
                ]);
            }
        }
        let at = |i: usize, j: usize| (i % n) * n + (j % n);
        let mut tris = Vec::new();
        for i in 0..n {
            for j in 0..n {
                tris.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
                tris.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
        }
        assert_eq!(euler_characteristic(&mesh_of(&verts, &tris)), Some(0));
    }

    #[test]
    fn euler_characteristic_of_an_open_surface_is_none() {
        // One triangle is not closed: no χ.
        assert_eq!(euler_characteristic(&sample_mesh()), None);
        // An empty surface has no χ either.
        assert_eq!(euler_characteristic(&StlMesh::default()), None);
    }

    #[test]
    fn euler_characteristic_of_two_cubes_counts_the_largest_shell() {
        // A disjoint second cube does not change the largest shell's χ.
        let mut mesh = cube();
        let mut second = cube();
        for t in &mut second.triangles {
            for v in [&mut t.v0, &mut t.v1, &mut t.v2] {
                v[0] += 10.0;
            }
        }
        mesh.triangles.extend(second.triangles);
        assert_eq!(euler_characteristic(&mesh), Some(2));
    }

    #[test]
    fn named_region_stl_keeps_regions_and_scales_millimetres() {
        let text = crate::internal_flow::fixtures::cylinder(5., 30., 16).to_ascii();
        let surface = parse_surface(text.as_bytes(), 0.001).unwrap();
        assert_eq!(surface.regions, ["inlet", "outlet", "wall"]);
        // 16 facets per cap and 32 around.
        assert_eq!(surface.mesh.triangles.len(), 64);
        let (lo, hi) = surface.mesh.bounding_box();
        let size: Vec<f32> = (0..3).map(|i| hi[i] - lo[i]).collect();
        assert!((size[0] - 0.010).abs() < 1e-6, "{size:?}");
        assert!((size[1] - 0.010).abs() < 1e-4, "{size:?}");
        assert!((size[2] - 0.030).abs() < 1e-6, "{size:?}");
        // Normals come from the winding, unit length.
        let n = surface.mesh.triangles[0].normal;
        assert!(((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() - 1.).abs() < 1e-5);
    }

    #[test]
    fn plain_stl_is_one_unnamed_region_and_scale_is_validated() {
        let mut bytes = vec![0_u8; 80];
        bytes.extend(1_u32.to_le_bytes());
        for v in [0_f32, 0., 1., 0., 0., 0., 2., 0., 0., 0., 3., 0.] {
            bytes.extend(v.to_le_bytes());
        }
        bytes.extend([0, 0]);
        let surface = parse_surface(&bytes, 1.0).unwrap();
        assert!(surface.regions.is_empty());
        assert_eq!(surface.mesh.triangles[0].v2, [0., 3., 0.]);
        let inches = parse_surface(&bytes, 0.0254).unwrap();
        assert!((inches.mesh.triangles[0].v1[0] - 0.0508).abs() < 1e-7);
        let unnamed = "solid\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid\n";
        assert!(parse_surface(unnamed.as_bytes(), 1.0)
            .unwrap()
            .regions
            .is_empty());
        for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(parse_surface(&bytes, scale).is_err(), "{scale}");
        }
    }

    #[test]
    fn source_kind_from_extension() {
        for (name, kind) in [
            ("fluid.stl", Some(SourceKind::Stl)),
            ("FLUID.STL", Some(SourceKind::Stl)),
            ("pipe.step", Some(SourceKind::Step)),
            ("pipe.STP", Some(SourceKind::Step)),
            ("pipe.iges", None),
            ("pipe", None),
        ] {
            assert_eq!(SourceKind::of(Path::new(name)).ok(), kind, "{name}");
        }
    }

    #[test]
    fn stl_import_normalizes_to_one_scaled_ascii_surface() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let input = dir.path().join("fluid.stl");
        std::fs::write(
            &input,
            crate::internal_flow::fixtures::cylinder(5., 30., 16).to_ascii(),
        )
        .unwrap();
        let output = dir.path().join("out.stl");
        stl_to_stl(&input, &output, 0.001).unwrap();
        let mesh = read_stl(&output).unwrap();
        assert_eq!(mesh.triangles.len(), 64);
        assert!((mesh.max_extent() - 0.030).abs() < 1e-6);
    }

    fn sample_mesh() -> StlMesh {
        StlMesh {
            triangles: vec![StlTriangle {
                normal: [0.0, 0.0, 1.0],
                v0: [0.0, 0.0, 0.0],
                v1: [1.0, 0.0, 0.0],
                v2: [0.0, 1.0, 0.0],
            }],
        }
    }

    #[test]
    fn rejects_invalid_scale_without_overwriting_output() {
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let path = test_dir.path().join("scale-reject");
        for scale in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            std::fs::write(&path, "preserved").unwrap();
            assert!(write_stl_ascii(&path, &sample_mesh(), scale).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "preserved");
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_nonfinite_stl_numbers() {
        for token in ["NaN", "inf", "-inf", "1e100"] {
            assert!(parse_stl_f32(token).is_err(), "accepted {token}");
        }
    }

    #[test]
    fn binary_rejects_every_nonfinite_component() {
        for index in 0..12 {
            let mut bytes = vec![0u8; 134];
            bytes[80..84].copy_from_slice(&1u32.to_le_bytes());
            bytes[84 + index * 4..88 + index * 4].copy_from_slice(&f32::NAN.to_le_bytes());
            assert!(read_stl_binary(&bytes).is_err());
        }
    }

    #[test]
    fn overflow_preserves_output_and_scaling_preserves_normal() {
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let path = test_dir.path().join("scale-overflow");
        let mut mesh = sample_mesh();
        mesh.triangles[0].v1[0] = f32::MAX;
        std::fs::write(&path, "preserved").unwrap();
        assert!(write_stl_ascii(&path, &mesh, 2.0).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "preserved");
        write_stl_ascii(&path, &sample_mesh(), 0.001).unwrap();
        assert_eq!(
            read_stl(&path).unwrap().triangles[0].normal,
            [0.0, 0.0, 1.0]
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn incomplete_ascii_facet_is_rejected() {
        let bytes =
            b"solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n";
        assert!(read_stl_ascii(bytes).is_err());
    }

    #[test]
    fn binary_trailing_bytes_are_rejected() {
        let mut bytes = vec![0u8; 135];
        bytes[80..84].copy_from_slice(&1u32.to_le_bytes());
        assert!(read_stl_binary(&bytes).is_err());
    }

    #[test]
    fn temp_stl_path_never_equals_output() {
        // Regression: the previous `with_extension("stl.tmp").with_extension("stl")`
        // collapsed back to `output`, so the normalized file was written and then
        // deleted. The temp path must always differ from `output` and share its
        // directory.
        for out in [
            "mesh.stl",
            "mesh",
            "a/b/c.stl",
            "c.stl",
            "part.v2.stl",
            "noext",
        ] {
            let o = Path::new(out);
            let t = temp_stl_path(o);
            assert_ne!(t, o, "temp path must differ from output: {out}");
            let expected_parent = o
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            assert_eq!(t.parent(), Some(expected_parent), "dir mismatch for {out}");
        }
    }

    // A fake `solidcraft-cli`: writes a valid ASCII STL to the path given after
    // `--out`. Enough to exercise the real `step_to_stl` spawn -> read tmp ->
    // normalize -> delete tmp -> output survives flow without the real tool.
    // Args passed: run <input> --out <tmp>; we read <tmp> from $4.
    const FAKE_SOLIDCRAFT: &str = "#!/bin/sh
# args: run <input> --out <tmp>
out=\"$4\"
cat > \"$out\" <<'STL'
solid fluidcraft
facet normal 0 0 1
outer loop
vertex 0 0 0
vertex 1 0 0
vertex 0 1 0
endloop
endfacet
endsolid fluidcraft
STL
";

    #[cfg(unix)]
    #[tokio::test]
    async fn step_to_stl_output_survives_cleanup() {
        // Regression for the self-deletion defect: after the fix the normalized
        // `output` must remain on disk and the temp STL must be removed.
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let dir = test_dir.path().join("fc-step");
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("part.step");
        std::fs::write(&input, b"FAKE STEP").unwrap();
        let output = dir.join("mesh.stl");

        let fake = dir.join("fake-solidcraft.sh");
        crate::test_scripts::write(&fake, FAKE_SOLIDCRAFT);

        let res = step_to_stl(&input, &output, &fake, 1.0).await;
        assert!(res.is_ok(), "step_to_stl should succeed: {res:?}");

        // The output must survive (this was the bug), be a valid STL, and the
        // temp path must be gone.
        assert!(output.exists(), "output must survive cleanup (regression)");
        let mesh = read_stl(&output).expect("output must be a valid STL");
        assert_eq!(mesh.triangles.len(), 1);
        assert_eq!(mesh.triangles[0].v1, [1.0, 0.0, 0.0]);

        let tmp = temp_stl_path(&output);
        assert!(!tmp.exists(), "tmp must be removed after normalization");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn step_to_stl_sync_matches_the_async_conversion() {
        // #237: the synchronous counterpart of `step_to_stl`, used when a
        // case-file update re-imports a missing surface: the same normalized
        // output survives, and the temp STL is removed.
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let dir = test_dir.path().join("fc-step-sync");
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("part.step");
        std::fs::write(&input, b"FAKE STEP").unwrap();
        let output = dir.join("mesh.stl");

        let fake = dir.join("fake-solidcraft.sh");
        crate::test_scripts::write(&fake, FAKE_SOLIDCRAFT);

        step_to_stl_sync(&input, &output, &fake, 1.0).unwrap();
        assert!(output.exists(), "output must survive cleanup");
        let mesh = read_stl(&output).expect("output must be a valid STL");
        assert_eq!(mesh.triangles.len(), 1);
        assert_eq!(mesh.triangles[0].v1, [1.0, 0.0, 0.0]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ascii_roundtrip_preserves_triangle() {
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let dir = test_dir.path().join("fc-stl-ascii");
        let path = dir.join("tri.stl");
        std::fs::create_dir_all(&dir).unwrap();
        write_stl_ascii(&path, &sample_mesh(), 1.0).unwrap();

        let mesh = read_stl(&path).unwrap();
        assert_eq!(mesh.triangles.len(), 1);
        assert_eq!(mesh.triangles[0].v1, [1.0, 0.0, 0.0]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn binary_stl_reads_correctly() {
        // Build a minimal 1-triangle binary STL in memory.
        let mut bytes: Vec<u8> = vec![0u8; 80];
        bytes.extend_from_slice(&1u32.to_le_bytes());
        let tri = |normal: [f32; 3], a: [f32; 3], b: [f32; 3], c: [f32; 3]| -> Vec<u8> {
            let mut v = Vec::new();
            for f in normal {
                v.extend_from_slice(&f.to_le_bytes());
            }
            for p in [a, b, c] {
                for f in p {
                    v.extend_from_slice(&f.to_le_bytes());
                }
            }
            v.extend_from_slice(&0u16.to_le_bytes());
            v
        };
        bytes.extend_from_slice(&tri(
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
        ));
        let mesh = read_stl_binary(&bytes).unwrap();
        assert_eq!(mesh.triangles.len(), 1);
        assert_eq!(mesh.triangles[0].v2, [0.0, 1.0, 0.0]);
    }

    #[test]
    fn scale_rescales_vertices() {
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let dir = test_dir.path().join("fc-stl-scale");
        let path = dir.join("scaled.stl");
        std::fs::create_dir_all(&dir).unwrap();
        write_stl_ascii(&path, &sample_mesh(), 0.001).unwrap();
        let mesh = read_stl(&path).unwrap();
        assert_eq!(mesh.triangles[0].v1, [0.001, 0.0, 0.0]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bounding_box_of_sample() {
        let mesh = sample_mesh();
        let (min, max) = mesh.bounding_box();
        assert_eq!(min, [0.0, 0.0, 0.0]);
        assert_eq!(max, [1.0, 1.0, 0.0]);
        assert!((mesh.max_extent() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn ascii_roundtrip_preserves_normal() {
        // The parser must read the literal "normal" keyword and its three
        // components. Earlier code consumed the keyword as a component, zeroing
        // every normal (audit 2026-11-05).
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let dir = test_dir.path().join("fc-stl-norm");
        let path = dir.join("tri.stl");
        std::fs::create_dir_all(&dir).unwrap();
        write_stl_ascii(&path, &sample_mesh(), 1.0).unwrap();

        let mesh = read_stl(&path).unwrap();
        assert_eq!(mesh.triangles[0].normal, [0.0, 0.0, 1.0]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ascii_stl_truncated_vertex_errors_not_panics() {
        // A truncated final vertex (missing coordinates) must return an error,
        // not panic on an out-of-bounds index.
        let text = "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0";
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let dir = test_dir.path().join("fc-stl-trunc");
        let path = dir.join("trunc.stl");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, text).unwrap();

        let res = read_stl(&path);
        assert!(res.is_err(), "truncated vertex should error, got {res:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ascii_stl_invalid_coord_errors() {
        // Invalid numeric coordinates must surface an error, not silently
        // become zero (audit 2026-11-05).
        let text = "solid x\nfacet normal 0 0 1\nouter loop\nvertex a b c\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid x\n";
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let dir = test_dir.path().join("fc-stl-bad");
        let path = dir.join("bad.stl");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, text).unwrap();

        let res = read_stl(&path);
        assert!(res.is_err(), "invalid coordinate should error, got {res:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod shell_tests {
    use super::*;

    /// A closed cube of 12 triangles with its low corner at `at`.
    fn cube(at: [f32; 3], side: f32) -> Vec<StlTriangle> {
        let p = |x: f32, y: f32, z: f32| [at[0] + x * side, at[1] + y * side, at[2] + z * side];
        let quads = [
            [p(0., 0., 0.), p(1., 0., 0.), p(1., 1., 0.), p(0., 1., 0.)],
            [p(0., 0., 1.), p(1., 0., 1.), p(1., 1., 1.), p(0., 1., 1.)],
            [p(0., 0., 0.), p(1., 0., 0.), p(1., 0., 1.), p(0., 0., 1.)],
            [p(0., 1., 0.), p(1., 1., 0.), p(1., 1., 1.), p(0., 1., 1.)],
            [p(0., 0., 0.), p(0., 1., 0.), p(0., 1., 1.), p(0., 0., 1.)],
            [p(1., 0., 0.), p(1., 1., 0.), p(1., 1., 1.), p(1., 0., 1.)],
        ];
        quads
            .iter()
            .flat_map(|[a, b, c, d]| {
                [
                    StlTriangle {
                        normal: [0.; 3],
                        v0: *a,
                        v1: *b,
                        v2: *c,
                    },
                    StlTriangle {
                        normal: [0.; 3],
                        v0: *a,
                        v1: *c,
                        v2: *d,
                    },
                ]
            })
            .collect()
    }

    #[test]
    fn disjoint_closed_shells_are_numbered_in_order() {
        let one = StlMesh {
            triangles: cube([0.; 3], 1.),
        };
        assert_eq!(shells(&one), vec![0; 12]);
        let mut triangles = cube([0.; 3], 1.);
        triangles.extend(cube([3., 0., 0.], 1.));
        let two = StlMesh { triangles };
        let found = shells(&two);
        assert_eq!(&found[..12], &[0; 12]);
        assert_eq!(&found[12..], &[1; 12]);
        // Touching at a corner only: still two shells.
        let mut triangles = cube([0.; 3], 1.);
        triangles.extend(cube([1., 1., 1.], 1.));
        assert_eq!(*shells(&StlMesh { triangles }).iter().max().unwrap(), 1);
        // Sharing a face's edge: one shell.
        let mut triangles = cube([0.; 3], 1.);
        triangles.extend(cube([1., 0., 0.], 1.));
        assert_eq!(shells(&StlMesh { triangles }), vec![0; 24]);
        assert!(shells(&StlMesh {
            triangles: Vec::new()
        })
        .is_empty());
    }

    /// Pieces follow the shells only when every shell is closed: loose
    /// triangles (a surface that is not closed) stay one piece.
    #[test]
    fn only_closed_shells_are_separate_pieces() {
        let mut triangles = cube([0.; 3], 1.);
        triangles.extend(cube([3., 0., 0.], 1.));
        let two = StlMesh { triangles };
        assert_eq!(pieces(&two), shells(&two));
        let mut open = cube([0.; 3], 1.);
        open.pop();
        open.extend(cube([3., 0., 0.], 1.));
        assert_eq!(pieces(&StlMesh { triangles: open }), vec![0; 23]);
    }
}
