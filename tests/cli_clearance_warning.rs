//! #191: the command line's `solve` and `parallel` warn, on stderr and
//! before the run, when the External volume's clearances are shorter than
//! #17's, in the same words as the app's Solve (#169), and never stop the
//! run. Cases are written by `fluidcraft new`; the solver is a fake script,
//! so no OpenFOAM is needed.
#[path = "../src/test_dirs.rs"]
mod test_dirs;
#[path = "../src/test_scripts.rs"]
mod test_scripts;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The model: a 10 mm cube at the origin, so H = 10 mm and #17 asks for
/// 50 mm on every side and 150 mm downstream (x-max, the Pressure outlet).
const SIDE: f64 = 0.01;

fn cube_stl() -> String {
    let s = SIDE;
    let v = |x: u8, y: u8, z: u8| [f64::from(x) * s, f64::from(y) * s, f64::from(z) * s];
    // Each face as two triangles (winding is not checked here).
    let quads = [
        [v(0, 0, 0), v(0, 1, 0), v(0, 1, 1), v(0, 0, 1)],
        [v(1, 0, 0), v(1, 0, 1), v(1, 1, 1), v(1, 1, 0)],
        [v(0, 0, 0), v(0, 0, 1), v(1, 0, 1), v(1, 0, 0)],
        [v(0, 1, 0), v(1, 1, 0), v(1, 1, 1), v(0, 1, 1)],
        [v(0, 0, 0), v(1, 0, 0), v(1, 1, 0), v(0, 1, 0)],
        [v(0, 0, 1), v(0, 1, 1), v(1, 1, 1), v(1, 0, 1)],
    ];
    let mut text = String::from("solid cube\n");
    for q in quads {
        for tri in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
            text.push_str("facet normal 0 0 0\nouter loop\n");
            for p in tri {
                text.push_str(&format!("vertex {} {} {}\n", p[0], p[1], p[2]));
            }
            text.push_str("endloop\nendfacet\n");
        }
    }
    text.push_str("endsolid cube\n");
    text
}

/// A `--domain` with `downstream` clearance beyond x-max and 50 mm on every
/// other side.
fn domain(downstream: f64) -> String {
    let c = 5. * SIDE;
    format!(
        r#"{{"envelope_min":[{m},{m},{m}],"envelope_max":[{x},{p},{p}],"fluid_point":[{f},{f},{f}],"cell_size":0.01}}"#,
        m = -c,
        p = SIDE + c,
        x = SIDE + downstream,
        f = -c / 2.,
    )
}

/// Run `fluidcraft` with `args`; a run that hangs (a reader waiting on a
/// pipe) is killed after a minute and fails the test.
fn fluidcraft(args: &[&str]) -> Output {
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_fluidcraft"))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("fluidcraft runs");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("fluidcraft {args:?} hung");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `fluidcraft new` with `args`, which must succeed.
fn new_case(dir: &Path, args: &[&str]) -> PathBuf {
    let case = dir.join("case");
    let mut all = vec!["new", case.to_str().unwrap()];
    all.extend_from_slice(args);
    let out = fluidcraft(&all);
    assert!(out.status.success(), "new: {}", text(&out.stderr));
    case
}

/// An external case around the cube with `downstream` clearance.
fn external_case(dir: &Path, downstream: f64) -> PathBuf {
    let stl = dir.join("cube.stl");
    std::fs::write(&stl, cube_stl()).unwrap();
    new_case(
        dir,
        &[
            "--geometry",
            stl.to_str().unwrap(),
            "--domain",
            &domain(downstream),
        ],
    )
}

/// A fake solver printing one converged residual (or failing), which
/// leaves `ran` behind so a test can tell it was started.
fn fake_solver(dir: &Path, fail: bool) -> PathBuf {
    let path = dir.join("solver.sh");
    // The folder's name has an apostrophe: the script finds it from $0.
    let touch = "touch \"$(dirname \"$0\")/ran\"";
    let body = if fail {
        format!("#!/bin/sh\n{touch}\necho 'solver broke' >&2\nexit 3\n")
    } else {
        format!(
            "#!/bin/sh\n{touch}\nprintf 'Ux\\n{{\\n    initial-residual 1.0,\\n    final-residual 4.5e-08,\\n}}\\n'\n"
        )
    };
    test_scripts::write(&path, body);
    path
}

fn solve(case: &Path, solver: &Path) -> Output {
    // The rank count is pinned: the default now chooses this computer's
    // cores (#289), and these tests are about the clearance warning — the
    // test environment has no OpenFOAM to decompose with.
    fluidcraft(&[
        "solve",
        case.to_str().unwrap(),
        "--solver",
        solver.to_str().unwrap(),
        "--parallel",
        "1",
    ])
}

fn parallel(case: &Path, solver: &Path) -> Output {
    fluidcraft(&[
        "parallel",
        case.to_str().unwrap(),
        "--solver",
        solver.to_str().unwrap(),
        "--ranks",
        "1",
    ])
}

/// A command that runs `case` with `solver`.
type Run = fn(&Path, &Path) -> Output;

/// The two commands that run a solver, each on a fresh case (a second
/// run on a solved case asks OpenFOAM for the time left).
const RUNS: [(&str, Run); 2] = [("solve", solve), ("parallel", parallel)];

/// The app's words for a 50 mm downstream clearance where 150 mm is
/// recommended, in metres (the command line's length unit).
const SHORT_DOWNSTREAM: &str = "External volume: the downstream clearance (x-max) is 0.05 m, less than the 0.15 m recommended (15 H downstream, 5 H elsewhere); the box may affect the flow.";

/// A short downstream clearance is named with its face, its clearance and
/// the recommended one, by `solve` and `parallel`, and the run goes on.
#[test]
fn a_short_downstream_clearance_warns_and_the_run_goes_on() {
    for (name, run) in RUNS {
        let dir = test_dirs::tempdir().unwrap();
        let case = external_case(dir.path(), 5. * SIDE);
        let out = run(&case, &fake_solver(dir.path(), false));
        let stderr = text(&out.stderr);
        assert!(out.status.success(), "{name}: {stderr}");
        assert!(dir.path().join("ran").exists(), "{name}: solver not run");
        assert_eq!(
            (stderr.lines())
                .filter(|l| l.contains("External volume"))
                .collect::<Vec<_>>(),
            vec![SHORT_DOWNSTREAM],
            "{name}"
        );
    }
}

/// The warning comes before the run: a solver that fails still finds it
/// printed ahead of the failure, which is the solver's own.
#[test]
fn the_warning_is_printed_before_the_run() {
    let dir = test_dirs::tempdir().unwrap();
    let case = external_case(dir.path(), 5. * SIDE);
    let solver = fake_solver(dir.path(), true);
    let out = solve(&case, &solver);
    let stderr = text(&out.stderr);
    assert!(!out.status.success());
    assert!(dir.path().join("ran").exists());
    let warning = stderr.find(SHORT_DOWNSTREAM).expect(&stderr);
    let failure = stderr.find("failed").expect(&stderr);
    assert!(warning < failure, "{stderr}");
}

/// #17's clearances print nothing.
#[test]
fn seventeens_clearances_print_nothing() {
    for (name, run) in RUNS {
        let dir = test_dirs::tempdir().unwrap();
        let case = external_case(dir.path(), 15. * SIDE);
        let out = run(&case, &fake_solver(dir.path(), false));
        let stderr = text(&out.stderr);
        assert!(out.status.success(), "{name}: {stderr}");
        assert!(dir.path().join("ran").exists(), "{name}: solver not run");
        assert!(!stderr.contains("External volume"), "{name}: {stderr}");
    }
}

/// Internal flow has no External volume: nothing is printed.
#[test]
fn an_internal_flow_case_prints_nothing() {
    let dir = test_dirs::tempdir().unwrap();
    let stl = dir.path().join("fluid.stl");
    std::fs::write(
        &stl,
        fluidcraft::internal_flow::fixtures::cylinder(5., 30., 32).to_ascii(),
    )
    .unwrap();
    let flow = r#"{"cell_size":0.001,"wall_layers":3,"boundaries":{"inlet":{"type":"velocity_inlet","speed":0.1},"outlet":{"type":"pressure_outlet","pressure_pa":0},"wall":{"type":"wall"}}}"#;
    let case = new_case(
        dir.path(),
        &[
            "--geometry",
            stl.to_str().unwrap(),
            "--scale",
            "0.001",
            "--internal-flow",
            flow,
            "--fluid",
            "water",
            "--temperature-k",
            "293.15",
        ],
    );
    let out = solve(&case, &fake_solver(dir.path(), false));
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(dir.path().join("ran").exists());
    assert!(
        !text(&out.stderr).contains("External volume"),
        "{}",
        text(&out.stderr)
    );
}

/// A change made to a case after `fluidcraft new`.
type Breakage = fn(&Path);

/// Move `path` to `elsewhere` (outside the case) and put a link to it in
/// its place: followed, the link would find the real file or folder, so
/// the warning would be printed.
fn replace_with_link(path: &Path, elsewhere: &Path) {
    std::fs::rename(path, elsewhere).unwrap();
    std::os::unix::fs::symlink(elsewhere, path).unwrap();
}

/// The model's surface `fluidcraft new` wrote (cube.stl → cube.stl).
fn surface(case: &Path) -> PathBuf {
    case.join("constant/geometry/cube.stl")
}

/// A case the check can't read prints nothing, never hangs, and is still
/// run (CODING_STANDARDS.md: each refusal has a failure-path test): a
/// damaged record, a missing model surface, a link where the record,
/// `constant`, `constant/geometry` or the surface should be, a surface
/// that is a pipe (FIFO; opened to read, it would wait for a writer), and
/// a second surface (one per case, as the case's files are written again).
#[test]
fn a_case_the_check_cant_read_prints_nothing_and_still_runs() {
    let breakages: [(&str, Breakage); 8] = [
        ("damaged record", |case| {
            std::fs::write(case.join("fluidcraft-domain.json"), "{not json").unwrap()
        }),
        ("no model surface", |case| {
            std::fs::remove_dir_all(case.join("constant/geometry")).unwrap()
        }),
        ("record is a link", |case| {
            let elsewhere = case.parent().unwrap().join("record.json");
            replace_with_link(&case.join("fluidcraft-domain.json"), &elsewhere);
        }),
        ("constant is a link", |case| {
            let elsewhere = case.parent().unwrap().join("constant");
            replace_with_link(&case.join("constant"), &elsewhere);
        }),
        ("constant/geometry is a link", |case| {
            let elsewhere = case.parent().unwrap().join("geometry");
            replace_with_link(&case.join("constant/geometry"), &elsewhere);
        }),
        ("surface is a link", |case| {
            let elsewhere = case.parent().unwrap().join("cube.stl");
            replace_with_link(&surface(case), &elsewhere);
        }),
        ("surface is a pipe", |case| {
            std::fs::remove_file(surface(case)).unwrap();
            let path =
                std::ffi::CString::new(surface(case).as_os_str().as_encoded_bytes()).unwrap();
            // SAFETY: a valid NUL-terminated path; mkfifo only creates it.
            assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o644) }, 0);
        }),
        ("two surfaces", |case| {
            std::fs::copy(surface(case), case.join("constant/geometry/other.stl")).unwrap();
        }),
    ];
    for (name, breakage) in breakages {
        let dir = test_dirs::tempdir().unwrap();
        let case = external_case(dir.path(), 5. * SIDE);
        breakage(&case);
        let out = solve(&case, &fake_solver(dir.path(), false));
        let stderr = text(&out.stderr);
        assert!(out.status.success(), "{name}: {stderr}");
        assert!(dir.path().join("ran").exists(), "{name}");
        assert!(!stderr.contains("External volume"), "{name}: {stderr}");
    }
}

/// A case without the setup record (`fluidcraft new` without `--domain`,
/// whose generated box the app doesn't warn of either) prints nothing and
/// is run, even around a model its box is close to.
#[test]
fn a_case_without_the_setup_record_prints_nothing_and_runs() {
    for record in [true, false] {
        let dir = test_dirs::tempdir().unwrap();
        let case = external_case(dir.path(), 5. * SIDE);
        if !record {
            std::fs::remove_file(case.join("fluidcraft-domain.json")).unwrap();
        }
        let out = solve(&case, &fake_solver(dir.path(), false));
        let stderr = text(&out.stderr);
        assert!(out.status.success(), "{stderr}");
        assert!(dir.path().join("ran").exists());
        // With the record, the same case warns: the record is what is read.
        assert_eq!(stderr.contains(SHORT_DOWNSTREAM), record, "{stderr}");
    }
}
