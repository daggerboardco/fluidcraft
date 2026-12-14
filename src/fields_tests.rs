use super::*;
use crate::foam::{Counting, Lexer};
use crate::test_mesh::{self, Style};
use std::io::BufReader;

fn case() -> tempfile::TempDir {
    crate::test_dirs::tempdir().unwrap()
}
/// A 3×2×2 grid case with U and p at time 1.
fn fixture(style: Style, gzip: bool) -> (tempfile::TempDir, Mesh, Vec<[f64; 3]>, Vec<f64>) {
    let dir = case();
    let mesh = test_mesh::grid([3, 2, 2], [0.0; 3], [3.0, 2.0, 1.0]);
    test_mesh::write_mesh(dir.path(), &mesh, style, gzip);
    let u: Vec<[f64; 3]> = (0..mesh.cells)
        .map(|c| [c as f64 * 0.5, 0.0, -1.25])
        .collect();
    let p: Vec<f64> = (0..mesh.cells).map(|c| 10.0 - c as f64).collect();
    test_mesh::write_field(dir.path(), "1", "U", style, gzip, &[], &u);
    test_mesh::write_field(dir.path(), "1", "p", style, gzip, &p, &[]);
    (dir, mesh, u, p)
}
fn load(dir: &Path) -> Result<Mesh> {
    load_mesh(dir, &Limits::default(), &Progress::default())
}
fn field(mesh: &Mesh, name: &str) -> Result<Field> {
    load_field(mesh, "1", name, &Limits::default(), &Progress::default())
}
fn err(r: Result<impl std::fmt::Debug>) -> String {
    format!("{:#}", r.unwrap_err())
}

#[test]
fn ascii_compact_binary_and_gzip_read_the_same_mesh_and_fields() {
    let styles = [
        Style::Ascii,
        Style::AsciiCompact,
        Style::Binary { label64: false },
        Style::Binary { label64: true },
    ];
    for style in styles {
        for gzip in [false, true] {
            let (dir, expected, u, p) = fixture(style, gzip);
            let mesh = load(dir.path()).unwrap();
            assert_eq!(mesh.points, expected.points, "{style:?} {gzip}");
            assert_eq!(mesh.faces, expected.faces);
            assert_eq!(mesh.owner, expected.owner);
            assert_eq!(mesh.neighbour, expected.neighbour);
            assert_eq!(mesh.cells, 12);
            assert_eq!(mesh.patches, expected.patches);
            assert_eq!(mesh.bounds, [[0.0; 3], [3.0, 2.0, 1.0]]);
            assert_eq!(mesh.binary, matches!(style, Style::Binary { .. }));
            assert_eq!(mesh.compressed, gzip);
            let fu = field(&mesh, "U").unwrap();
            assert!(fu.vector);
            assert_eq!(fu.units(), "m/s");
            assert_eq!(fu.label(), "|U|");
            for (got, want) in fu.values.iter().zip(&u) {
                assert!((got - want[0].hypot(want[2])).abs() < 1e-12);
            }
            let fp = field(&mesh, "p").unwrap();
            assert!(!fp.vector);
            assert_eq!(fp.units(), "m²/s²");
            assert_eq!(fp.values, p);
            assert_eq!(fp.range, [-1.0, 10.0]);
            assert_eq!(fp.source, dir.path().canonicalize().unwrap());
        }
    }
}

#[test]
fn reading_is_read_only() {
    let (dir, ..) = fixture(Style::Ascii, false);
    let snapshot = |d: &Path| {
        let mut v: Vec<_> = walk(d)
            .into_iter()
            .map(|p| (p.clone(), fs::read(&p).unwrap()))
            .collect();
        v.sort();
        v
    };
    let before = snapshot(dir.path());
    let mesh = load(dir.path()).unwrap();
    field(&mesh, "U").unwrap();
    field_names(dir.path(), "1").unwrap();
    assert_eq!(snapshot(dir.path()), before);
}
fn walk(d: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in fs::read_dir(d).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

#[test]
fn uniform_fields_and_uniform_lists() {
    let (dir, mesh, ..) = fixture(Style::Ascii, false);
    let mesh2 = load(dir.path()).unwrap();
    assert_eq!(mesh2.cells, mesh.cells);
    let h = test_mesh::header(Style::Ascii, "volVectorField", "U");
    fs::write(
        dir.path().join("1/U"),
        h.clone() + "dimensions [0 1 -1 0 0 0 0]; internalField uniform (3 4 0); boundaryField {}",
    )
    .unwrap();
    let f = field(&mesh2, "U").unwrap();
    assert_eq!(f.range, [5.0, 5.0]);
    assert_eq!(f.values.len(), 12);
    let h = test_mesh::header(Style::Ascii, "volScalarField", "p");
    fs::write(
        dir.path().join("1/p"),
        h + "dimensions [1 -1 -2 0 0 0 0]; internalField nonuniform List<scalar> 12{2.5};",
    )
    .unwrap();
    let f = field(&mesh2, "p").unwrap();
    assert_eq!(f.values, vec![2.5; 12]);
    assert_eq!(f.units(), "Pa");
}

/// #307: a field file can give its `dimensions` entry as one name
/// (`dimensions [turbulentViscosity];`, as OpenFOAM 14's tutorials and
/// templates ship the turbulence fields); the name is read as the
/// exponents OpenFOAM's own `dimensions::table` gives it.
#[test]
fn named_dimension_sets_are_read() {
    let (dir, ..) = fixture(Style::Ascii, false);
    let mesh = load(dir.path()).unwrap();
    let h = |class: &str, name: &str| test_mesh::header(Style::Ascii, class, name);
    // A turbulent viscosity field as OpenFOAM 14 writes it in 0/.
    fs::write(
        dir.path().join("1/nut"),
        h("volScalarField", "nut")
            + "dimensions [turbulentViscosity]; internalField uniform 0; boundaryField {}",
    )
    .unwrap();
    let f = field(&mesh, "nut").unwrap();
    assert_eq!(f.dimensions, [0.0, 2.0, -1.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(f.units(), "m²/s");
    assert_eq!(f.values, vec![0.0; 12]);
    // A velocity field as a vector, and a dimensionless one.
    fs::write(
        dir.path().join("1/U2"),
        h("volVectorField", "U2")
            + "dimensions [velocity]; internalField uniform (3 4 0); boundaryField {}",
    )
    .unwrap();
    let f = field(&mesh, "U2").unwrap();
    assert_eq!(f.dimensions, [0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(f.range, [5.0, 5.0]);
    fs::write(
        dir.path().join("1/yPlus"),
        h("volScalarField", "yPlus") + "dimensions []; internalField uniform 1; boundaryField {}",
    )
    .unwrap();
    let f = field(&mesh, "yPlus").unwrap();
    assert_eq!(f.dimensions, [0.0; 7]);
    // An unknown name is refused by name.
    fs::write(
        dir.path().join("1/bogus"),
        h("volScalarField", "bogus")
            + "dimensions [notADimensionSet]; internalField uniform 1; boundaryField {}",
    )
    .unwrap();
    let e = err(load_field(
        &mesh,
        "1",
        "bogus",
        &Limits::default(),
        &Progress::default(),
    ));
    assert!(e.contains("notADimensionSet"), "{e}");
    // A quoted name is read the same way an unquoted one is.
    fs::write(
        dir.path().join("1/nuTilda"),
        h("volScalarField", "nuTilda")
            + "dimensions [\"turbulentViscosity\"]; internalField uniform 0; boundaryField {}",
    )
    .unwrap();
    let f = field(&mesh, "nuTilda").unwrap();
    assert_eq!(f.dimensions, [0.0, 2.0, -1.0, 0.0, 0.0, 0.0, 0.0]);
    // A malformed entry that starts with a digit is a bad number, not an
    // unknown set name; the parse error is what gets reported.
    fs::write(
        dir.path().join("1/badNums"),
        h("volScalarField", "badNums")
            + "dimensions [0.5abc 2 -1 0 0 0 0]; internalField uniform 1; boundaryField {}",
    )
    .unwrap();
    let e = err(load_field(
        &mesh,
        "1",
        "badNums",
        &Limits::default(),
        &Progress::default(),
    ));
    assert!(e.contains("invalid number"), "{e}");
}

#[test]
fn field_reading_stops_before_boundary_entries() {
    let (dir, ..) = fixture(Style::Ascii, false);
    let mesh = load(dir.path()).unwrap();
    let path = dir.path().join("1/p");
    let mut s = fs::read_to_string(&path).unwrap();
    // Boundary entries may hold directives; they are never read.
    s = s.replace("type zeroGradient;", "#include \"elsewhere\"");
    fs::write(&path, s).unwrap();
    assert!(field(&mesh, "p").is_ok());
}

#[test]
fn field_names_lists_volume_fields_only() {
    let (dir, ..) = fixture(Style::Binary { label64: false }, true);
    fs::write(
        dir.path().join("1/phi"),
        test_mesh::header(Style::Ascii, "surfaceScalarField", "phi")
            + "dimensions [0 3 -1 0 0 0 0];",
    )
    .unwrap();
    fs::write(dir.path().join("1/notes.txt"), "not a field").unwrap();
    fs::create_dir(dir.path().join("1/uniform")).unwrap();
    assert_eq!(
        field_names(dir.path(), "1").unwrap(),
        vec![("U".into(), true), ("p".into(), false)]
    );
    assert!(field_names(dir.path(), "../1").is_err());
}

#[test]
fn field_names_leave_out_the_mesher_s_layer_diagnostics() {
    // #153: the mesh writes nSurfaceLayers, thickness and thicknessFraction
    // into the time directories with `writeFlags (layerFields)`; they are
    // mesh diagnostics, not saved results.
    let (dir, ..) = fixture(Style::Ascii, true);
    for name in crate::wall_layers::LAYER_FIELD_NAMES {
        fs::write(
            dir.path().join(format!("1/{name}")),
            test_mesh::header(Style::Ascii, "volScalarField", name) + "dimensions [0 0 0 0 0 0 0];",
        )
        .unwrap();
    }
    assert_eq!(
        field_names(dir.path(), "1").unwrap(),
        vec![("U".into(), true), ("p".into(), false)]
    );
}

#[test]
fn each_result_knows_its_quantity() {
    use crate::units::Quantity;
    let field = |name: &str, dimensions: [f64; 7]| Field {
        source: Default::default(),
        time: "1".into(),
        name: name.into(),
        vector: false,
        dimensions,
        values: Vec::new(),
        range: [0.0, 1.0],
        density_kg_m3: None,
        density_error: None,
    };
    let d = |kg: f64, m: f64, s: f64, k: f64| [kg, m, s, k, 0.0, 0.0, 0.0];
    assert_eq!(
        field("U", d(0., 1., -1., 0.)).quantity(),
        Some(Quantity::Velocity)
    );
    assert_eq!(
        field("p", d(1., -1., -2., 0.)).quantity(),
        Some(Quantity::Pressure)
    );
    assert_eq!(
        field("k", d(0., 2., -2., 0.)).quantity(),
        Some(Quantity::TurbulentKineticEnergy)
    );
    assert_eq!(
        field("omega", d(0., 0., -1., 0.)).quantity(),
        Some(Quantity::SpecificDissipationRate)
    );
    assert_eq!(
        field("nut", d(0., 2., -1., 0.)).quantity(),
        Some(Quantity::KinematicViscosity)
    );
    assert_eq!(
        field("T", d(0., 0., 0., 1.)).quantity(),
        Some(Quantity::Temperature)
    );
    assert_eq!(
        field("yPlus", d(0., 0., 0., 0.)).quantity(),
        Some(Quantity::Dimensionless)
    );
    // Kinematic pressure (an incompressible solver's p, m²/s²) has no row
    // in docs/units.md: without a density it stays in m²/s².
    assert_eq!(field("p", d(0., 2., -2., 0.)).quantity(), None);
}

/// #171: the solver's kinematic p, multiplied by the case's density, is the
/// static gage pressure in Pa; nothing else is converted.
#[test]
fn kinematic_pressure_becomes_static_gage_pressure_with_the_density() {
    use crate::units::Quantity;
    let kinematic = Field {
        source: Default::default(),
        time: "1".into(),
        name: "p".into(),
        vector: false,
        dimensions: [0., 2., -2., 0., 0., 0., 0.],
        values: vec![-0.5, 0.0, 2.0],
        range: [-0.5, 2.0],
        density_kg_m3: None,
        density_error: None,
    };
    assert!(kinematic.is_kinematic_pressure());
    assert_eq!(kinematic.label(), "p (kinematic)");
    assert_eq!(kinematic.units(), "m²/s²");
    let rho = 998.2071;
    let p = kinematic.clone().as_static_pressure(rho);
    assert_eq!(p.values, vec![-0.5 * rho, 0.0, 2.0 * rho]);
    assert_eq!(p.range, [-0.5 * rho, 2.0 * rho]);
    assert_eq!(p.units(), "Pa");
    assert_eq!(p.quantity(), Some(Quantity::Pressure));
    assert_eq!(p.density_kg_m3, Some(rho));
    assert_eq!(p.label(), "p (gage)");
    assert!(!p.is_kinematic_pressure());
    // Converted once only, and never with a density that is not above 0.
    assert_eq!(p.clone().as_static_pressure(2.0).values, p.values);
    assert_eq!(
        kinematic.clone().as_static_pressure(0.0).values,
        kinematic.values
    );
    // k has the same dimensions as kinematic pressure: it is not converted.
    let k = Field {
        name: "k".into(),
        ..kinematic.clone()
    };
    assert_eq!(k.clone().as_static_pressure(rho).values, k.values);
    assert_eq!(k.label(), "k");
}

#[test]
fn units_from_dimensions() {
    assert_eq!(units(&[0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0]), "m/s");
    assert_eq!(units(&[0.0, 2.0, -2.0, 0.0, 0.0, 0.0, 0.0]), "m²/s²");
    assert_eq!(units(&[1.0, -1.0, -2.0, 0.0, 0.0, 0.0, 0.0]), "Pa");
    assert_eq!(units(&[0.0; 7]), "dimensionless");
    assert_eq!(units(&[0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0]), "1/s");
}

#[test]
fn malformed_fields_are_rejected() {
    let (dir, ..) = fixture(Style::Ascii, false);
    let mesh = load(dir.path()).unwrap();
    let path = dir.path().join("1/p");
    let original = fs::read_to_string(&path).unwrap();
    for (old, new) in [
        ("12\n(", "13\n("),
        ("\n10\n", "\nnan\n"),
        ("\n10\n", "\n1e400\n"),
        ("format ascii", "format other"),
        ("object p", "object q"),
        ("volScalarField", "surfaceScalarField"),
        ("dimensions", "#include \"x\"\ndimensions"),
        (
            "internalField nonuniform List<scalar> 12",
            "internalField $value",
        ),
        ("List<scalar>", "List<vector>"),
        ("dimensions [0 2 -2 0 0 0 0];", ""),
        ("version 2.0;", "version 2.0; note2 #codeStream {};"),
    ] {
        assert!(original.contains(old), "{old}");
        fs::write(&path, original.replace(old, new)).unwrap();
        let e = err(field(&mesh, "p"));
        if new.contains('#') || new.contains('$') {
            assert!(e.contains("directives"), "{old} -> {new}: {e}");
        }
    }
    // Truncated binary data.
    let (dir, ..) = fixture(Style::Binary { label64: false }, false);
    let mesh = load(dir.path()).unwrap();
    let path = dir.path().join("1/U");
    let bytes = fs::read(&path).unwrap();
    let cut = bytes.windows(2).position(|w| w == b"\n(").unwrap() + 2 + 50;
    fs::write(&path, &bytes[..cut]).unwrap();
    assert!(err(field(&mesh, "U")).contains("truncated"));
}

#[test]
fn malformed_meshes_are_rejected() {
    for (file, old, new) in [
        ("faces", "4(0 ", "4(999 "),
        ("faces", "4(0 ", "2(0 "),
        ("owner", "\n0\n", "\n99\n"),
        ("neighbour", "\n1\n", "\n0\n"),
        ("points", "(0 0 0)", "(inf 0 0)"),
        ("boundary", "nFaces 4;", "nFaces 3;"),
        ("boundary", "type patch;", "type processor;"),
        ("boundary", "startFace", "#include x\nstartFace"),
    ] {
        let (dir, ..) = fixture(Style::Ascii, false);
        let p = dir.path().join("constant/polyMesh").join(file);
        let s = fs::read_to_string(&p).unwrap();
        assert!(s.contains(old), "{file}: {old}");
        fs::write(&p, s.replacen(old, new, 1)).unwrap();
        assert!(load(dir.path()).is_err(), "{file}: {old} -> {new}");
    }
    // Hostile faceCompactList offsets: huge, decreasing, repeated, past the
    // labels. Rejected as errors, never by overflow or a slicing panic.
    for (old, new) in [
        ("(\n0\n4\n", "(\n0\n4294967295\n"),
        ("\n4\n8\n", "\n4\n4294967294\n"),
        ("\n4\n8\n12\n", "\n4\n12\n8\n"),
        ("\n4\n8\n", "\n4\n4\n"),
        ("(\n0\n4\n", "(\n4294967295\n4\n"),
    ] {
        let (dir, ..) = fixture(Style::AsciiCompact, false);
        let p = dir.path().join("constant/polyMesh/faces");
        let s = fs::read_to_string(&p).unwrap();
        assert!(s.contains(old), "{old}");
        fs::write(&p, s.replacen(old, new, 1)).unwrap();
        let e = err(load(dir.path()));
        assert!(
            e.contains("face offsets") || e.contains("face size"),
            "{old} -> {new}: {e}"
        );
    }
}

#[test]
fn repeated_face_vertex_is_rejected() {
    let (dir, ..) = fixture(Style::Ascii, false);
    let p = dir.path().join("constant/polyMesh/faces");
    let s = fs::read_to_string(&p).unwrap();
    let at = s.find("\n4(").unwrap() + 1;
    let end = at + s[at..].find('\n').unwrap();
    let mut v: Vec<&str> = s[at + 2..end - 1].split(' ').collect();
    v[1] = v[0];
    let line = format!("4({})", v.join(" "));
    fs::write(&p, format!("{}{line}{}", &s[..at], &s[end..])).unwrap();
    assert!(err(load(dir.path())).contains("repeated face vertex"));
}

#[test]
fn limits_are_enforced_before_allocation() {
    let (dir, ..) = fixture(Style::Binary { label64: false }, false);
    let d = Limits::default();
    for (limits, message) in [
        (Limits { points: 10, ..d }, "point count"),
        (Limits { faces: 10, ..d }, "face"),
        (
            Limits {
                face_points: 10,
                ..d
            },
            "face point count",
        ),
        (Limits { cells: 5, ..d }, "cell"),
        (
            Limits {
                file_bytes: 200,
                ..d
            },
            "file size limit",
        ),
        (Limits { patches: 2, ..d }, "patch count"),
    ] {
        let e = err(load_mesh(dir.path(), &limits, &Progress::default()));
        assert!(e.contains(message), "{limits:?}: {e}");
    }
    // A forged huge count fails on the limit, not on allocation.
    let p = dir.path().join("constant/polyMesh/owner");
    let mut bytes = fs::read(&p).unwrap();
    let at = bytes.windows(2).position(|w| w == b"\n(").unwrap();
    let start = bytes[..at].iter().rposition(|b| *b == b'\n').unwrap() + 1;
    bytes.splice(start..at, b"999999999999".iter().copied());
    fs::write(&p, bytes).unwrap();
    assert!(err(load(dir.path())).contains("exceeds the limit"));
    // Defaults admit meshes of at least two million cells.
    assert!(d.cells >= 2_000_000 && d.faces >= 6_100_000 && d.face_points >= 24_400_000);
    assert!(d.points >= 2_100_000);
}

#[test]
fn cancel_stops_loading() {
    let (dir, ..) = fixture(Style::Ascii, false);
    let progress = Progress::default();
    progress.cancel();
    let e = load_mesh(dir.path(), &Limits::default(), &progress).unwrap_err();
    assert!(e.is::<Cancelled>(), "{e:#}");
    // Cancelling part-way through a stream stops at the next read.
    struct CancelAfterFirstRead<'a>(&'a Progress, &'a [u8], usize);
    impl std::io::Read for CancelAfterFirstRead<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = buf.len().min(16).min(self.1.len() - self.2);
            buf[..n].copy_from_slice(&self.1[self.2..self.2 + n]);
            self.2 += n;
            self.0.cancel();
            Ok(n)
        }
    }
    let progress = Progress::default();
    let data = format!(
        "{}5\n(1 2 3 4 5)",
        test_mesh::header(Style::Ascii, "labelList", "owner")
    );
    let mut lexer = Lexer::new(
        BufReader::with_capacity(
            16,
            Counting {
                inner: CancelAfterFirstRead(&progress, data.as_bytes(), 0),
                progress: &progress,
            },
        ),
        1 << 20,
    );
    let e = lexer
        .header(&["labelList"], None)
        .and_then(|_| lexer.labels(10, 10, "cell"))
        .unwrap_err();
    assert!(e.is::<Cancelled>(), "{e:#}");
    assert!(progress.fraction() <= 1.0);
}

#[test]
fn progress_reaches_completion() {
    let (dir, ..) = fixture(Style::Ascii, true);
    let progress = Progress::default();
    load_mesh(dir.path(), &Limits::default(), &progress).unwrap();
    assert!(progress.fraction() > 0.99, "{}", progress.fraction());
}

#[test]
fn times_are_sorted_numerically() {
    let dir = case();
    for t in ["0", "10", "2", "0.5", "constant", "processor0"] {
        fs::create_dir(dir.path().join(t)).unwrap();
    }
    assert_eq!(times(dir.path()).unwrap(), ["0", "0.5", "2", "10"]);
}

#[cfg(unix)]
#[test]
fn reject_fifo_without_writer() {
    use std::os::unix::ffi::OsStrExt;
    let (dir, ..) = fixture(Style::Ascii, false);
    let path = dir.path().join("constant/polyMesh/points");
    fs::remove_file(&path).unwrap();
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: name is a valid NUL-terminated path; mkfifo retains no pointer.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    assert!(load(dir.path()).is_err());
}

#[test]
fn reject_paths_locks_and_moving_mesh() {
    let (dir, ..) = fixture(Style::Ascii, false);
    let mesh = load(dir.path()).unwrap();
    assert!(load_field(&mesh, "../1", "p", &Limits::default(), &Progress::default()).is_err());
    assert!(field(&mesh, "../p").is_err());
    fs::write(dir.path().join(".fluidcraft-run.lock"), "").unwrap();
    assert!(load(dir.path()).is_err());
    assert!(field(&mesh, "p").is_err());
    fs::remove_file(dir.path().join(".fluidcraft-run.lock")).unwrap();
    fs::create_dir(dir.path().join("1/polyMesh")).unwrap();
    assert!(load(dir.path()).is_err());
}

#[cfg(unix)]
#[test]
fn reject_symlink_escape() {
    let (dir, ..) = fixture(Style::Ascii, false);
    let (other, ..) = fixture(Style::Ascii, false);
    let mesh = load(dir.path()).unwrap();
    fs::remove_file(dir.path().join("1/p")).unwrap();
    std::os::unix::fs::symlink(other.path().join("1/p"), dir.path().join("1/p")).unwrap();
    assert!(err(field(&mesh, "p")).contains("escapes"));
}

#[test]
fn unknown_header_entries_are_skipped() {
    let (dir, ..) = fixture(Style::Ascii, false);
    let mesh = load(dir.path()).unwrap();
    let path = dir.path().join("1/p");
    let original = fs::read_to_string(&path).unwrap();
    fs::write(
        &path,
        original.replace(
            "version 2.0;",
            "version 2.0; originalName p_0; info { a 1; b (2 3); } note \"x\";",
        ),
    )
    .unwrap();
    assert_eq!(field(&mesh, "p").unwrap().values.len(), mesh.cells);
}

#[test]
fn ascii_file_size_limit_is_enforced() {
    let (dir, ..) = fixture(Style::Ascii, false);
    let limits = Limits {
        file_bytes: 200,
        ..Limits::default()
    };
    let e = err(load_mesh(dir.path(), &limits, &Progress::default()));
    assert!(e.contains("file size limit"), "{e}");
}

/// The total is known before reading starts, so the bar never goes back
/// when the field file is opened after the mesh.
#[test]
fn progress_total_covers_mesh_and_field_up_front() {
    let (dir, ..) = fixture(Style::Ascii, true);
    let progress = Progress::default();
    presize(&progress, dir.path(), "1", "U", true).unwrap();
    let mesh = load_mesh(dir.path(), &Limits::default(), &progress).unwrap();
    let after_mesh = progress.fraction();
    assert!(after_mesh > 0.05 && after_mesh < 0.999, "{after_mesh}");
    load_field(&mesh, "1", "U", &Limits::default(), &progress).unwrap();
    let after_field = progress.fraction();
    assert!(
        after_field >= after_mesh && after_field > 0.99,
        "{after_field}"
    );
}


/// #334: the whole-model vector arrows. One arrow per cell whose vector is
/// non-zero, drawn as three strokes `((start, end), normalised magnitude)`:
/// the shaft from the cell's centre along the vector, and two arrowhead
/// strokes that meet the shaft's tip. The shaft's length grows with the
/// magnitude; the normalised magnitude spans 0 at the smallest to 1 at the
/// largest, 0.5 when every magnitude is equal. A cell whose vector is zero
/// draws no arrow.
#[test]
fn vector_arrows_draw_one_arrow_per_nonzero_cell() {
    let mesh = test_mesh::grid([3, 2, 2], [0.0; 3], [3.0, 2.0, 1.0]);
    // Cell c sits at (0.5 + i, 0.5 + j, 0.25 + 0.5 k), c = i + 3 j + 6 k.
    let centre = |c: usize| {
        [
            0.5 + (c % 3) as f64,
            0.5 + (c / 3 % 2) as f64,
            0.25 + 0.5 * (c / 6) as f64,
        ]
    };
    let near = |a: &[f64; 3], b: &[f64; 3]| {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
    };
    // +x arrows with magnitudes c + 1, except cell 3's zero vector.
    let u: Vec<[f64; 3]> = (0..mesh.cells)
        .map(|c| {
            if c == 3 {
                [0.0; 3]
            } else {
                [c as f64 + 1.0, 0.0, 0.0]
            }
        })
        .collect();
    let arrows = vector_arrows(&mesh, &u);

    // Three strokes per non-zero cell: the shaft and two arrowheads.
    assert_eq!(arrows.len(), 11 * 3, "one arrow per non-zero cell");

    // The zero-vector cell draws nothing: no stroke starts or ends there.
    let z = centre(3);
    assert!(
        !arrows
            .iter()
            .any(|((a, b), _)| near(a, &z) || near(b, &z)),
        "the zero-vector cell draws no arrow"
    );

    let spacing = (3.0 * 2.0 * 1.0 / mesh.cells as f64).cbrt();
    let mut norms: Vec<(f64, f64)> = Vec::new(); // (magnitude, normalised)
    for c in 0..mesh.cells {
        if c == 3 {
            continue;
        }
        let z = centre(c);
        let m = u[c][0];
        // The shaft: the one stroke starting at the cell's centre.
        let shafts: Vec<&((([f64; 3], [f64; 3]), f64))> = arrows
            .iter()
            .filter(|((a, _), _)| near(a, &z))
            .collect();
        assert_eq!(shafts.len(), 1, "cell {c}: one shaft starts at its centre");
        let ((a, b), t) = shafts[0];
        assert!(near(a, &z), "cell {c}: the shaft starts at its centre");
        assert!(b[0] > a[0], "cell {c}: the shaft points along +x");
        assert!(
            (b[1] - a[1]).abs() < 1e-9 && (b[2] - a[2]).abs() < 1e-9,
            "cell {c}: the shaft points along the vector"
        );
        let len = (b[0] - a[0]).abs();
        assert!(
            (0.05..3.0).contains(&(len / spacing)),
            "cell {c}: the shaft length {len} is a sensible few spacings"
        );
        // The arrowheads: two strokes ending at the shaft's tip and starting
        // elsewhere, each shorter than the shaft.
        let heads: Vec<&((([f64; 3], [f64; 3]), f64))> = arrows
            .iter()
            .filter(|((s, e), _)| near(e, b) && !near(s, &z))
            .collect();
        assert_eq!(heads.len(), 2, "cell {c}: two arrowheads meet the tip");
        for ((s, e), ht) in heads {
            assert!(
                (ht - t).abs() < 1e-12,
                "cell {c}: the arrowhead carries the shaft's magnitude"
            );
            let head_len = ((s[0] - e[0]).powi(2)
                + (s[1] - e[1]).powi(2)
                + (s[2] - e[2]).powi(2))
            .sqrt();
            assert!(
                head_len < len && head_len > 0.0,
                "cell {c}: the arrowhead is a sensible stroke"
            );
        }
        norms.push((m, *t));
    }
    // The normalised magnitude spans 0..1 and grows with the magnitude.
    norms.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(norms[0].1.abs() < 1e-12, "the smallest magnitude is 0");
    assert!(
        (norms.last().unwrap().1 - 1.0).abs() < 1e-12,
        "the largest magnitude is 1"
    );
    for w in norms.windows(2) {
        assert!(w[0].1 < w[1].1, "the normalised magnitude grows");
    }
}

/// #334: when every magnitude is equal, every arrow's normalised magnitude
/// is 0.5; a zero field draws no arrows.
#[test]
fn vector_arrows_normalise_a_uniform_field_to_half() {
    let mesh = test_mesh::grid([3, 2, 2], [0.0; 3], [3.0, 2.0, 1.0]);
    let uniform: Vec<[f64; 3]> = vec![[2.0, 0.0, 0.0]; mesh.cells];
    let arrows = vector_arrows(&mesh, &uniform);
    assert_eq!(arrows.len(), mesh.cells * 3);
    assert!(
        arrows.iter().all(|(_, t)| (*t - 0.5).abs() < 1e-12),
        "a uniform field is halfway up its own range"
    );
    let zero: Vec<[f64; 3]> = vec![[0.0; 3]; mesh.cells];
    assert!(
        vector_arrows(&mesh, &zero).is_empty(),
        "a zero field draws no arrows"
    );
}

