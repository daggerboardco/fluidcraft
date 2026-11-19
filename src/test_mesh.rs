//! Small generated meshes and their OpenFOAM files, for tests only.
use crate::fields::{Faces, Mesh, Patch, PatchKind};
use std::{fs, io::Write, path::Path};

/// A structured `n[0] × n[1] × n[2]` hex grid on `[lo, hi]`; patches: inlet
/// (x min), outlet (x max) and walls (the rest).
pub fn grid(n: [usize; 3], lo: [f64; 3], hi: [f64; 3]) -> Mesh {
    let np = |i: usize, j: usize, k: usize| (i + (n[0] + 1) * (j + (n[1] + 1) * k)) as u32;
    let cell = |i: usize, j: usize, k: usize| (i + n[0] * (j + n[1] * k)) as u32;
    let mut points = Vec::new();
    for k in 0..=n[2] {
        for j in 0..=n[1] {
            for i in 0..=n[0] {
                let t = [i, j, k];
                points.push(std::array::from_fn(|a| {
                    lo[a] + (hi[a] - lo[a]) * t[a] as f64 / n[a] as f64
                }));
            }
        }
    }
    // Quad normal to axis `a` at node (i, j, k), oriented along +a.
    let quad = |a: usize, i: usize, j: usize, k: usize| -> [u32; 4] {
        match a {
            0 => [
                np(i, j, k),
                np(i, j + 1, k),
                np(i, j + 1, k + 1),
                np(i, j, k + 1),
            ],
            1 => [
                np(i, j, k),
                np(i, j, k + 1),
                np(i + 1, j, k + 1),
                np(i + 1, j, k),
            ],
            _ => [
                np(i, j, k),
                np(i + 1, j, k),
                np(i + 1, j + 1, k),
                np(i, j + 1, k),
            ],
        }
    };
    let mut faces: Vec<Vec<u32>> = Vec::new();
    let (mut owner, mut neighbour) = (Vec::new(), Vec::new());
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                let c = cell(i, j, k);
                if i + 1 < n[0] {
                    faces.push(quad(0, i + 1, j, k).into());
                    owner.push(c);
                    neighbour.push(cell(i + 1, j, k));
                }
                if j + 1 < n[1] {
                    faces.push(quad(1, i, j + 1, k).into());
                    owner.push(c);
                    neighbour.push(cell(i, j + 1, k));
                }
                if k + 1 < n[2] {
                    faces.push(quad(2, i, j, k + 1).into());
                    owner.push(c);
                    neighbour.push(cell(i, j, k + 1));
                }
            }
        }
    }
    let mut patches = Vec::new();
    let mut boundary = |name: &str, kind, list: Vec<(Vec<u32>, u32)>| {
        patches.push(Patch {
            name: name.into(),
            kind,
            start: faces.len(),
            len: list.len(),
        });
        for (f, c) in list {
            faces.push(f);
            owner.push(c);
        }
    };
    let rev = |q: [u32; 4]| vec![q[0], q[3], q[2], q[1]];
    let mut inlet = Vec::new();
    let mut outlet = Vec::new();
    for k in 0..n[2] {
        for j in 0..n[1] {
            inlet.push((rev(quad(0, 0, j, k)), cell(0, j, k)));
            outlet.push((quad(0, n[0], j, k).into(), cell(n[0] - 1, j, k)));
        }
    }
    let mut walls = Vec::new();
    for k in 0..n[2] {
        for i in 0..n[0] {
            walls.push((rev(quad(1, i, 0, k)), cell(i, 0, k)));
            walls.push((quad(1, i, n[1], k).into(), cell(i, n[1] - 1, k)));
        }
    }
    for j in 0..n[1] {
        for i in 0..n[0] {
            walls.push((rev(quad(2, i, j, 0)), cell(i, j, 0)));
            walls.push((quad(2, i, j, n[2]).into(), cell(i, j, n[2] - 1)));
        }
    }
    boundary("inlet", PatchKind::Inlet, inlet);
    boundary("outlet", PatchKind::Outlet, outlet);
    boundary("walls", PatchKind::Wall, walls);
    from_parts(points, faces, owner, neighbour, patches)
}

/// A mesh from explicit parts; bounds and cell count are derived.
pub fn from_parts(
    points: Vec<[f64; 3]>,
    faces: Vec<Vec<u32>>,
    owner: Vec<u32>,
    neighbour: Vec<u32>,
    patches: Vec<Patch>,
) -> Mesh {
    let mut offsets = vec![0];
    let mut labels = Vec::new();
    for f in &faces {
        labels.extend_from_slice(f);
        offsets.push(labels.len() as u32);
    }
    let mut bounds = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
    for p in &points {
        for i in 0..3 {
            bounds[0][i] = bounds[0][i].min(p[i]);
            bounds[1][i] = bounds[1][i].max(p[i]);
        }
    }
    let cells = owner
        .iter()
        .chain(&neighbour)
        .max()
        .map_or(0, |c| *c as usize + 1);
    Mesh {
        source: Default::default(),
        points,
        faces: Faces { offsets, labels },
        owner,
        neighbour,
        cells,
        patches,
        bounds,
        binary: false,
        compressed: false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Ascii,
    /// faceList written as faceCompactList in ASCII.
    AsciiCompact,
    Binary {
        label64: bool,
    },
}

pub fn header(style: Style, class: &str, object: &str) -> String {
    let format = match style {
        Style::Binary { .. } => "binary",
        _ => "ascii",
    };
    let arch = match style {
        Style::Binary { label64: true } => "    arch \"LSB;label=64;scalar=64\";\n",
        Style::Binary { label64: false } => "    arch \"LSB;label=32;scalar=64\";\n",
        _ => "",
    };
    format!(
        "/* generated */\nFoamFile\n{{\n    version 2.0;\n    format {format};\n{arch}    class {class};\n    location \"constant/polyMesh\";\n    object {object};\n}}\n// * * * //\n\n"
    )
}

fn label_list(style: Style, v: &[u32]) -> Vec<u8> {
    let mut out = format!("{}\n(", v.len()).into_bytes();
    match style {
        Style::Binary { label64 } => {
            for x in v {
                if label64 {
                    out.extend_from_slice(&(*x as i64).to_le_bytes());
                } else {
                    out.extend_from_slice(&(*x as i32).to_le_bytes());
                }
            }
        }
        _ => {
            for x in v {
                out.extend_from_slice(format!("\n{x}").as_bytes());
            }
            out.push(b'\n');
        }
    }
    out.extend_from_slice(b")\n");
    out
}
fn vector_list(style: Style, v: &[[f64; 3]]) -> Vec<u8> {
    let mut out = format!("{}\n(", v.len()).into_bytes();
    match style {
        Style::Binary { .. } => {
            for p in v {
                for c in p {
                    out.extend_from_slice(&c.to_le_bytes());
                }
            }
        }
        _ => {
            for p in v {
                out.extend_from_slice(format!("\n({} {} {})", p[0], p[1], p[2]).as_bytes());
            }
            out.push(b'\n');
        }
    }
    out.extend_from_slice(b")\n");
    out
}
fn scalar_list(style: Style, v: &[f64]) -> Vec<u8> {
    let mut out = format!("{}\n(", v.len()).into_bytes();
    match style {
        Style::Binary { .. } => {
            for c in v {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        _ => {
            for c in v {
                out.extend_from_slice(format!("\n{c}").as_bytes());
            }
            out.push(b'\n');
        }
    }
    out.extend_from_slice(b")\n");
    out
}

fn put(path: &Path, bytes: &[u8], gzip: bool) {
    if gzip {
        let file = fs::File::create(format!("{}.gz", path.display())).unwrap();
        let mut enc = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
        enc.write_all(bytes).unwrap();
        enc.finish().unwrap();
    } else {
        fs::write(path, bytes).unwrap();
    }
}

/// Writes `mesh` as `case/constant/polyMesh`.
pub fn write_mesh(case: &Path, mesh: &Mesh, style: Style, gzip: bool) {
    let dir = case.join("constant/polyMesh");
    fs::create_dir_all(&dir).unwrap();
    let mut points = header(style, "vectorField", "points").into_bytes();
    points.extend(vector_list(style, &mesh.points));
    put(&dir.join("points"), &points, gzip);
    let faces = match style {
        Style::Ascii => {
            let mut f = header(style, "faceList", "faces").into_bytes();
            f.extend_from_slice(format!("{}\n(\n", mesh.faces.len()).as_bytes());
            for i in 0..mesh.faces.len() {
                let face = mesh.faces.face(i);
                let list: Vec<_> = face.iter().map(u32::to_string).collect();
                f.extend_from_slice(format!("{}({})\n", face.len(), list.join(" ")).as_bytes());
            }
            f.extend_from_slice(b")\n");
            f
        }
        _ => {
            let mut f = header(style, "faceCompactList", "faces").into_bytes();
            f.extend(label_list(style, &mesh.faces.offsets));
            f.push(b'\n');
            f.extend(label_list(style, &mesh.faces.labels));
            f
        }
    };
    put(&dir.join("faces"), &faces, gzip);
    for (name, list) in [("owner", &mesh.owner), ("neighbour", &mesh.neighbour)] {
        let mut f = header(style, "labelList", name).into_bytes();
        f.extend(label_list(style, list));
        put(&dir.join(name), &f, gzip);
    }
    // The boundary file is always ASCII in OpenFOAM.
    let mut b = header(Style::Ascii, "polyBoundaryMesh", "boundary");
    b += &format!("{}\n(\n", mesh.patches.len());
    for p in &mesh.patches {
        let kind = if p.kind == PatchKind::Wall {
            "wall"
        } else {
            "patch"
        };
        let groups = if kind == "wall" {
            "        inGroups List<word> 1(wall);\n"
        } else {
            ""
        };
        b += &format!(
            "    {}\n    {{\n        type {kind};\n{groups}        physicalType none;\n        nFaces {};\n        startFace {};\n    }}\n",
            p.name, p.len, p.start
        );
    }
    b += ")\n";
    put(&dir.join("boundary"), b.as_bytes(), gzip);
}

/// Writes a volume field; `vectors` takes precedence over `scalars`.
pub fn write_field(
    case: &Path,
    time: &str,
    name: &str,
    style: Style,
    gzip: bool,
    scalars: &[f64],
    vectors: &[[f64; 3]],
) {
    let dir = case.join(time);
    fs::create_dir_all(&dir).unwrap();
    let vector = !vectors.is_empty();
    let class = if vector {
        "volVectorField"
    } else {
        "volScalarField"
    };
    let mut f = header(style, class, name).into_bytes();
    f.extend_from_slice(
        format!(
            "dimensions [0 {} {} 0 0 0 0];\n\ninternalField nonuniform List<{}> ",
            if vector { 1 } else { 2 },
            if vector { -1 } else { -2 },
            if vector { "vector" } else { "scalar" }
        )
        .as_bytes(),
    );
    if vector {
        f.extend(vector_list(style, vectors));
    } else {
        f.extend(scalar_list(style, scalars));
    }
    f.extend_from_slice(
        b";\n\nboundaryField\n{\n    inlet { type fixedValue; value uniform 0; }\n    outlet { type zeroGradient; }\n    walls { type noSlip; }\n}\n",
    );
    put(&dir.join(name), &f, gzip);
}
