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

/// #345 test mesh: two unit cubes with a gap — cell 0 on [0,1]³, cell 1
/// on [2,3]×[0,1]×[0,1]. The bounding box spans [0,3]×[0,1]×[0,1]; the
/// gap between the cubes holds no geometry. Boundary faces only: the two
/// cubes share no face.
fn gap_mesh() -> Mesh {
    let mut points = Vec::new();
    let mut faces = Vec::new();
    let mut owner = Vec::new();
    for (lo, hi, cell) in [
        ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], 0u32),
        ([2.0, 0.0, 0.0], [3.0, 1.0, 1.0], 1u32),
    ] {
        let base = points.len() as u32;
        for k in 0..2 {
            for j in 0..2 {
                for i in 0..2 {
                    points.push([
                        lo[0] + i as f64 * (hi[0] - lo[0]),
                        lo[1] + j as f64 * (hi[1] - lo[1]),
                        lo[2] + k as f64 * (hi[2] - lo[2]),
                    ]);
                }
            }
        }
        // The cube's six quad faces; point order i + 2 j + 4 k. Windings
        // do not matter: the lookup orients each face by the cell's centre.
        let q = |a: u32, b: u32, c: u32, d: u32| vec![base + a, base + b, base + c, base + d];
        faces.extend([
            q(0, 1, 3, 2),
            q(4, 5, 7, 6),
            q(0, 1, 5, 4),
            q(2, 3, 7, 6),
            q(0, 2, 6, 4),
            q(1, 3, 7, 5),
        ]);
        owner.extend(std::iter::repeat_n(cell, 6));
    }
    test_mesh::from_parts(points, faces, owner, Vec::new(), Vec::new())
}

/// #345: the whole-model vector arrows, sampled on a lattice. One stroke
/// per lattice point whose containing cell has a non-zero vector,
/// `((point, tip), magnitude fraction)`: the shaft from the lattice point
/// along the vector, its length proportional to the magnitude and
/// normalised by the field's largest magnitude, the base being the lattice
/// spacing. The spacing decides the count: a coarser lattice draws fewer
/// arrows.
#[test]
fn vector_arrows_sample_the_lattice_at_the_chosen_spacing() {
    let mesh = test_mesh::grid([4, 2, 2], [0.0; 3], [2.0, 1.0, 1.0]);
    // Cell size 0.5 m. A 0.25 m spacing puts a lattice point every 0.25 m
    // over the 2 × 1 × 1 m box: 9 × 5 × 5 = 225 points, all inside the
    // geometry (a point on a face belongs to the cell below it).
    let display = VectorDisplay {
        lattice_spacing: 0.25,
        scale_factor: 1.0,
        filter: None,
    };
    let u: Vec<[f64; 3]> = vec![[1.0, 0.0, 0.0]; mesh.cells];
    let arrows = vector_arrows(&mesh, &u, &display);
    assert_eq!(arrows.len(), 225, "one arrow per lattice point");
    for ((p, tip), t) in &arrows {
        for a in 0..3 {
            let q = p[a] / 0.25;
            assert!(
                (q - q.round()).abs() < 1e-9,
                "the shaft at {p:?} is off the lattice"
            );
            assert!(
                (0.0..=[2.0, 1.0, 1.0][a]).contains(&p[a]),
                "the shaft at {p:?} is outside the box"
            );
        }
        assert!((t - 1.0).abs() < 1e-12, "the uniform field's fraction is 1");
        let len =
            ((tip[0] - p[0]).powi(2) + (tip[1] - p[1]).powi(2) + (tip[2] - p[2]).powi(2)).sqrt();
        assert!(
            (len - 0.8 * 0.25).abs() < 1e-9,
            "the largest arrow spans 0.8 lattice spacings: {len}"
        );
    }
    // A coarser lattice draws fewer arrows: 5 × 3 × 3 = 45 points.
    let coarse = vector_arrows(
        &mesh,
        &u,
        &VectorDisplay {
            lattice_spacing: 0.5,
            scale_factor: 1.0,
            filter: None,
        },
    );
    assert_eq!(coarse.len(), 45, "a coarser spacing draws fewer arrows");
}

/// #345: a lattice point outside the geometry draws nothing, and a
/// zero-vector cell draws no arrow: the two cubes of [`gap_mesh`] leave a
/// gap inside the bounding box, and cell 0 can be zeroed.
#[test]
fn vector_arrows_skip_zero_vectors_and_points_outside() {
    let mesh = gap_mesh();
    let display = VectorDisplay {
        lattice_spacing: 0.25,
        scale_factor: 1.0,
        filter: None,
    };
    let u: Vec<[f64; 3]> = vec![[1.0, 0.0, 0.0]; mesh.cells];
    let arrows = vector_arrows(&mesh, &u, &display);
    // 13 × 5 × 5 = 325 lattice points over the 3 × 1 × 1 m bounding box;
    // the points with x in (1, 2) lie in the gap and draw nothing.
    assert_eq!(arrows.len(), 250, "the gap draws nothing");
    for ((p, _), _) in &arrows {
        assert!(
            p[0] <= 1.0 + 1e-9 || p[0] >= 2.0 - 1e-9,
            "an arrow starts in the gap: {p:?}"
        );
    }
    // A zero-vector cell draws nothing either: cell 0 holds the points
    // with x in [0,1], 5 × 5 × 5 = 125 of them.
    let mut zeroed = u.clone();
    zeroed[0] = [0.0; 3];
    let arrows = vector_arrows(&mesh, &zeroed, &display);
    assert_eq!(arrows.len(), 125, "the zero cell's points draw nothing");
    for ((p, _), _) in &arrows {
        assert!(p[0] >= 2.0 - 1e-9, "the zero cell still draws: {p:?}");
    }
}

/// #345: the shaft length stays proportional to the magnitude, normalised
/// by the field's maximum: the largest arrow spans 0.8 spacings, every
/// other keeps its share, and the stroke carries m/max.
#[test]
fn vector_arrows_length_is_proportional_to_the_magnitude() {
    let mesh = test_mesh::grid([4, 2, 2], [0.0; 3], [2.0, 1.0, 1.0]);
    let display = VectorDisplay {
        lattice_spacing: 0.25,
        scale_factor: 1.0,
        filter: None,
    };
    // +x arrows with magnitudes c + 1.
    let u: Vec<[f64; 3]> = (0..mesh.cells)
        .map(|c| [c as f64 + 1.0, 0.0, 0.0])
        .collect();
    let max = u.iter().map(|v| v[0]).fold(0.0, f64::max);
    let arrows = vector_arrows(&mesh, &u, &display);
    assert_eq!(arrows.len(), 225);
    let mut norms: Vec<(f64, f64)> = Vec::new(); // (magnitude, fraction)
    for ((p, tip), t) in &arrows {
        let len = (tip[0] - p[0]).abs();
        // The containing cell's magnitude: len = 0.8 s m/max.
        let m = len / (0.8 * 0.25) * max;
        assert!(
            (1.0..=16.0).contains(&m.round()) && (m - m.round()).abs() < 1e-6,
            "the shaft's magnitude {m} is not one of the cells'"
        );
        assert!(
            (len - 0.8 * 0.25 * m / max).abs() < 1e-9,
            "the length is proportional to the magnitude, not min–max"
        );
        assert!(
            (t - m / max).abs() < 1e-12,
            "the stroke carries m/max, not a min–max rescale"
        );
        norms.push((m, *t));
    }
    // The fraction is proportional to the magnitude: the largest is 1 and
    // it grows with m.
    norms.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(norms.last().unwrap().1 == 1.0, "the largest magnitude is 1");
    for w in norms.windows(2) {
        assert!(w[0].1 <= w[1].1, "the fraction grows with the magnitude");
    }
}

/// #345: the spacing bounds and the fresh-view default, derived from the
/// model's bounding box: the bounds are [base × 0.005, base × 0.25] with
/// base the smallest extent, and the default is (bbox volume / 100,000)^(1/3)
/// clamped into them.
#[test]
fn spacing_bounds_and_default_come_from_the_bounds() {
    let bounds = [[0.0, 0.0, 0.0], [4.0, 2.0, 1.0]];
    // base = the smallest extent, 1 m.
    assert_eq!(spacing_bounds(bounds), [0.005, 0.25]);
    // The default: (8 m³ / 100,000)^(1/3) ≈ 0.0431 m, inside the bounds.
    let d = default_spacing(bounds);
    assert!((d - (8.0f64 / 100_000.0).cbrt()).abs() < 1e-12, "{d}");
    // A flat slab: the default would exceed the coarse bound; the coarse
    // bound itself is past the density cap there, so the default clamps
    // to the clamp's spacing instead (#346).
    let slab = [[0.0, 0.0, 0.0], [10.0, 10.0, 0.001]];
    assert_eq!(spacing_bounds(slab), [5e-6, 2.5e-4]);
    assert_eq!(default_spacing(slab), guarded_spacing_bounds(slab)[1]);
}

/// #346: the density clamp. On a roughly cubic model the finest spacing
/// asks for far more than 1,000,000 lattice points (bbox volume / s³), so
/// the clamp fires: it keeps the requested spacing for the warning and
/// raises the spacing until the count falls under 1,000,000 ÷ 1.3.
#[test]
fn the_density_clamp_raises_a_pathological_spacing_on_a_cubic_model() {
    let cube = [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]];
    let finest = spacing_bounds(cube)[0];
    // 1 m³ at 5 mm is 8,000,000 lattice points.
    assert!((lattice_point_count(cube, finest) - 8.0e6).abs() < 1.0);
    let clamp = guard_spacing(cube, finest).expect("the finest spacing trips the clamp");
    assert_eq!(
        clamp.requested, finest,
        "the warning keeps the requested spacing"
    );
    assert!(clamp.adjusted > finest, "the spacing is raised");
    let count = lattice_point_count(cube, clamp.adjusted);
    assert!(
        count < LATTICE_POINT_CAP / 1.3,
        "the adjusted count falls under the cap ÷ 1.3: {count}"
    );
    // Raised only as far as needed: just under the headroom, not beyond.
    assert!(
        count > LATTICE_POINT_CAP / 1.3 * 0.999,
        "the spacing is raised just far enough: {count}"
    );
}

/// #346: the clamp only fires on a pathological spacing: a spacing whose
/// count is at or under 1,000,000, the readable default and the coarse
/// bound are left alone, as is a spacing that draws nothing.
#[test]
fn the_density_clamp_leaves_a_spacing_under_the_cap_alone() {
    let cube = [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]];
    // 1 m³ at 10 mm is exactly 1,000,000 points: at the cap, not over it.
    assert_eq!(guard_spacing(cube, 0.01), None);
    assert!(
        guard_spacing(cube, 0.0099).is_some(),
        "just over the cap fires"
    );
    assert_eq!(guard_spacing(cube, default_spacing(cube)), None);
    assert_eq!(guard_spacing(cube, spacing_bounds(cube)[1]), None);
    assert_eq!(guard_spacing(cube, 0.0), None, "no spacing, no lattice");
    assert_eq!(guard_spacing(cube, f64::NAN), None);
    // A degenerate model has no volume and no lattice.
    let flat = [[0.0, 0.0, 0.0], [1.0, 1.0, 0.0]];
    assert_eq!(guard_spacing(flat, 1e-6), None);
}

/// #346: on a very flat model even the coarse bound asks for billions of
/// points (a 10 m × 10 m × 1 mm slab at 0.25 mm is 6.4e9); the clamp
/// still raises it under the cap, past the coarse bound: a responsive view
/// wins over the bounds.
#[test]
fn the_density_clamp_may_raise_past_the_coarse_bound_on_a_flat_model() {
    let slab = [[0.0, 0.0, 0.0], [10.0, 10.0, 0.001]];
    let coarse = spacing_bounds(slab)[1];
    let clamp = guard_spacing(slab, coarse).expect("the slab's coarse bound trips the clamp");
    assert!(clamp.adjusted > coarse, "{clamp:?}");
    assert!(lattice_point_count(slab, clamp.adjusted) < LATTICE_POINT_CAP / 1.3);
    // The admissible range reaches the clamp's spacing there, so a
    // clamped spacing lies inside it and a range clamp keeps it; any
    // request in the range is raised to that same spacing.
    let [lo, hi] = guarded_spacing_bounds(slab);
    assert_eq!(lo, spacing_bounds(slab)[0]);
    assert_eq!(hi, clamp.adjusted);
    assert_eq!(guard_spacing(slab, hi), None);
    assert_eq!(guard_spacing(slab, lo).map(|c| c.adjusted), Some(hi));
    // The fresh-view default stays in that range and so never warns.
    assert_eq!(default_spacing(slab), hi);
    assert_eq!(guard_spacing(slab, default_spacing(slab)), None);
    // Where the coarse bound is not pathological the range is unchanged.
    let cube = [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]];
    assert_eq!(guarded_spacing_bounds(cube), spacing_bounds(cube));
}

/// #346: a clamped spacing is stable: guarding it again does not fire, so
/// the stored value never re-clamps.
#[test]
fn a_clamped_spacing_does_not_clamp_again() {
    for bounds in [
        [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]],
        [[-3.0, 2.0, 0.5], [4.0, 9.0, 1.7]],
        [[0.0, 0.0, 0.0], [10.0, 10.0, 0.001]],
    ] {
        let clamp = guard_spacing(bounds, spacing_bounds(bounds)[0]).expect("fires");
        assert_eq!(guard_spacing(bounds, clamp.adjusted), None, "{bounds:?}");
    }
}

/// #346: the arrows are sampled at the clamped spacing: a spacing past the
/// cap never builds more than 1,000,000 ÷ 1.3 arrows, and the arrows' length
/// follows the spacing actually used.
#[test]
fn vector_arrows_sample_at_the_clamped_spacing() {
    let mesh = test_mesh::grid([1, 1, 1], [0.0; 3], [1.0, 1.0, 1.0]);
    let vectors = vec![[1.0, 0.0, 0.0]];
    // 1 m³ at 9.7 mm is about 1,096,000 points: just past the cap.
    let display = VectorDisplay {
        lattice_spacing: 0.0097,
        scale_factor: 1.0,
        filter: None,
    };
    let clamp = guard_spacing(mesh.bounds, 0.0097).expect("fires");
    let arrows = vector_arrows(&mesh, &vectors, &display);
    assert!(
        (arrows.len() as f64) < LATTICE_POINT_CAP / 1.3 * 1.05,
        "sampled at the clamped spacing: {} arrows",
        arrows.len()
    );
    let ((a, b), _) = arrows[0];
    assert!(
        ((b[0] - a[0]) - 0.8 * clamp.adjusted).abs() < 1e-12,
        "the arrow length follows the clamped spacing"
    );
}

/// #345: a uniform field's every magnitude equals the maximum, so every
/// arrow's fraction is 1 and every shaft spans the full 0.8 spacings; a
/// zero field draws no arrows, and a non-positive spacing draws none.
#[test]
fn vector_arrows_scale_a_uniform_field_to_full_length() {
    let mesh = test_mesh::grid([3, 2, 2], [0.0; 3], [3.0, 2.0, 1.0]);
    let display = VectorDisplay {
        lattice_spacing: 0.5,
        scale_factor: 1.0,
        filter: None,
    };
    let uniform: Vec<[f64; 3]> = vec![[2.0, 0.0, 0.0]; mesh.cells];
    let arrows = vector_arrows(&mesh, &uniform, &display);
    // 7 × 5 × 3 = 105 lattice points over the 3 × 2 × 1 m box.
    assert_eq!(arrows.len(), 105);
    let len = |((a, b), _): &VectorStroke| {
        ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt()
    };
    assert!(
        arrows
            .iter()
            .all(|st| (len(st) - 0.8 * 0.5).abs() < 1e-9 && (st.1 - 1.0).abs() < 1e-12),
        "a uniform field draws every arrow at the full 0.8-spacing span"
    );
    let zero: Vec<[f64; 3]> = vec![[0.0; 3]; mesh.cells];
    assert!(
        vector_arrows(&mesh, &zero, &display).is_empty(),
        "a zero field draws no arrows"
    );
    let none = VectorDisplay {
        lattice_spacing: 0.0,
        scale_factor: 1.0,
        filter: None,
    };
    assert!(
        vector_arrows(&mesh, &uniform, &none).is_empty(),
        "a non-positive spacing draws no arrows"
    );
}

/// #347: the scale factor is a uniform multiplier on every arrow's drawn
/// length: at 1 the arrows keep the merged length base (the largest spans
/// 0.8 lattice spacings), at other values every length scales by the
/// factor while the start points, directions and magnitude fractions stay
/// put. A non-finite or non-positive factor draws no arrows, as a
/// non-positive spacing does.
#[test]
fn vector_arrows_scale_factor_scales_every_length() {
    let mesh = test_mesh::grid([4, 2, 2], [0.0; 3], [2.0, 1.0, 1.0]);
    // +x arrows, one magnitude per cell: the count and the fractions are
    // the merged behaviour's, untouched by the factor.
    let u: Vec<[f64; 3]> = vec![[1.0, 0.0, 0.0]; mesh.cells];
    let display = |scale_factor: f64| VectorDisplay {
        lattice_spacing: 0.25,
        scale_factor,
        filter: None,
    };
    let len = |((p, tip), _): &VectorStroke| {
        ((tip[0] - p[0]).powi(2) + (tip[1] - p[1]).powi(2) + (tip[2] - p[2]).powi(2)).sqrt()
    };
    // The default factor keeps the merged base: the largest arrow spans
    // 0.8 spacings over the 225-point lattice.
    let base = vector_arrows(&mesh, &u, &display(1.0));
    assert_eq!(base.len(), 225, "the lattice is unchanged by the factor");
    assert!(
        base.iter().all(|st| (len(st) - 0.8 * 0.25).abs() < 1e-9),
        "factor 1 keeps the merged 0.8-spacing length base"
    );
    // Every factor scales every length uniformly and changes nothing
    // else: same starts, same directions, same fractions.
    for &k in &[0.5f64, 2.5, 10.0] {
        let arrows = vector_arrows(&mesh, &u, &display(k));
        assert_eq!(arrows.len(), 225, "factor {k} changes no count");
        for (st, b) in arrows.iter().zip(&base) {
            assert!(
                (len(st) - k * 0.8 * 0.25).abs() < 1e-9,
                "factor {k} scales the length: {st:?}"
            );
            assert_eq!(st.0 .0, b.0 .0, "factor {k} moves no start point");
            assert!(
                (st.1 - b.1).abs() < 1e-12,
                "factor {k} changes no magnitude fraction"
            );
        }
    }
    // A non-finite or non-positive factor draws no arrows.
    for &bad in &[0.0f64, -1.0, f64::NAN, f64::INFINITY] {
        assert!(
            vector_arrows(&mesh, &u, &display(bad)).is_empty(),
            "factor {bad} draws no arrows"
        );
    }
}

/// #348: the magnitude filter hides the strokes outside the inclusive
/// range: a cell draws only while its magnitude lies within `[min, max]`,
/// bounds included; `None` filters nothing. Filtering hides geometry
/// only — the length normalisation still uses the whole field's largest
/// magnitude, so the arrows that stay keep their fractions — and an
/// inverted, out-of-reach or non-finite range draws nothing.
#[test]
fn vector_arrows_filter_hides_strokes_outside_the_range() {
    let mesh = test_mesh::grid([4, 2, 2], [0.0; 3], [2.0, 1.0, 1.0]);
    // +x arrows, one magnitude per cell: cell c holds |v| = c + 1, so
    // the field's maximum is 16.
    let u: Vec<[f64; 3]> = (0..mesh.cells)
        .map(|c| [c as f64 + 1.0, 0.0, 0.0])
        .collect();
    let display = |filter: Option<[f64; 2]>| VectorDisplay {
        lattice_spacing: 0.25,
        scale_factor: 1.0,
        filter,
    };
    // No filter: the whole lattice draws, at the whole field's
    // normalisation (the fraction is m/max).
    let all = vector_arrows(&mesh, &u, &display(None));
    assert_eq!(all.len(), 225, "no filter draws every arrow");
    assert!(
        all.iter()
            .all(|st| (1.0..=16.0).contains(&(st.1 * 16.0).round())),
        "the fractions are the whole field's normalisation"
    );
    // A range covering every magnitude draws the same whole lattice.
    assert_eq!(
        vector_arrows(&mesh, &u, &display(Some([0.0, 16.0]))).len(),
        225,
        "a range over every magnitude filters nothing"
    );

    // The range [4, 7] hides the cells outside it: only the magnitudes
    // 4, 5, 6 and 7 draw, and the bounds 4 and 7 are included.
    let filtered = vector_arrows(&mesh, &u, &display(Some([4.0, 7.0])));
    assert!(
        !filtered.is_empty() && filtered.len() < all.len(),
        "the range draws the cells inside it and hides the rest: {}",
        filtered.len()
    );
    let shown: std::collections::BTreeSet<i64> = filtered
        .iter()
        .map(|st| (st.1 * 16.0).round() as i64)
        .collect();
    assert_eq!(
        shown,
        [4, 5, 6, 7].into_iter().collect(),
        "the range's bounds are inclusive"
    );
    // Filtering rescales nothing: the fractions keep the whole field's
    // maximum — the largest drawn arrow is 7/16, not 1.
    let top = filtered.iter().map(|st| st.1).fold(0.0, f64::max);
    assert!(
        (top - 7.0 / 16.0).abs() < 1e-12,
        "the fractions keep the whole field's maximum: {top}"
    );

    // A one-magnitude range draws that magnitude alone.
    let one = vector_arrows(&mesh, &u, &display(Some([5.0, 5.0])));
    assert!(
        !one.is_empty() && one.iter().all(|st| (st.1 - 5.0 / 16.0).abs() < 1e-12),
        "the one-magnitude range draws magnitude 5 alone"
    );

    // An inverted range, a range under every magnitude and a non-finite
    // end draw nothing: the range is unusable, as an unusable spacing or
    // scale factor is.
    for &bad in &[
        Some([10.0, 3.0]),
        Some([0.0, 0.5]),
        Some([f64::NAN, 7.0]),
        Some([4.0, f64::INFINITY]),
    ] {
        assert!(
            vector_arrows(&mesh, &u, &display(bad)).is_empty(),
            "the range {bad:?} draws nothing"
        );
    }
}
