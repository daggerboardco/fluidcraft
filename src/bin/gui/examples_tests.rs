//! The start page's Examples: cards, download with progress and Cancel,
//! refusals, Open at Results with the field loaded, Remove, and focus.
use super::*;
use crate::stage_layout_tests::{context, focus_label, frame, frame_at, key, labels, SIZES};
use fluidcraft::example_pack::test_server::{serve, Gate, Reply};
use fluidcraft::test_mesh::{self, Style};

const ENTER: egui::Key = egui::Key::Enter;

fn press(app: &mut Workspace, ctx: &egui::Context, k: egui::Key) -> egui::FullOutput {
    frame(app, ctx, vec![key(k, egui::Modifiers::NONE)]);
    frame(app, ctx, vec![])
}

/// A built example whose document holds a solved case: a 4×2×2 grid with a
/// saved U at time 1, opening at Results.
fn built_example(root: &std::path::Path) -> PathBuf {
    let case = root.join("case");
    let mesh = test_mesh::grid([4, 2, 2], [0.0; 3], [2.0, 0.5, 1.0]);
    test_mesh::write_mesh(&case, &mesh, Style::Ascii, false);
    let u: Vec<[f64; 3]> = (0..mesh.cells).map(|c| [c as f64, 0.0, 0.0]).collect();
    test_mesh::write_field(&case, "1", "U", Style::Ascii, false, &[], &u);
    // A created case, as the builder captures it.
    std::fs::create_dir_all(case.join("system")).unwrap();
    std::fs::write(
        case.join("system/controlDict"),
        "FoamFile { format ascii; class dictionary; object controlDict; }\napplication foamRun;\n",
    )
    .unwrap();
    let built = root.join("built");
    std::fs::create_dir_all(&built).unwrap();
    std::fs::write(
        built.join("example.json"),
        r#"{"id":"tiny","title":"Tiny duct","description":"A synthetic solved duct."}"#,
    )
    .unwrap();
    // The source geometry: a named-region STL (inlet, outlet, wall).
    let stl = root.join("duct.stl");
    let tri = |name: &str, v: [[f64; 3]; 3]| {
        let v: Vec<String> = v
            .iter()
            .map(|p| format!("vertex {} {} {}", p[0], p[1], p[2]))
            .collect();
        format!("solid {name}\nfacet normal 0 0 0\nouter loop\n{}\nendloop\nendfacet\nendsolid {name}\n", v.join("\n"))
    };
    std::fs::write(
        &stl,
        [
            tri("inlet", [[0., 0., 0.], [0., 0.5, 0.], [0., 0.5, 1.]]),
            tri("outlet", [[2., 0., 0.], [2., 0.5, 0.], [2., 0.5, 1.]]),
            tri("wall", [[0., 0., 0.], [2., 0., 0.], [2., 0., 1.]]),
        ]
        .concat(),
    )
    .unwrap();
    let mut author = Workspace {
        case: case.to_string_lossy().into_owned(),
        geometry: stl.to_string_lossy().into_owned(),
        stage: RESULTS,
        materials: fluidcraft::material_library::StudyMaterials::at(293.15),
        ..Default::default()
    };
    author.domain.enabled = true;
    author
        .domain
        .import_regions(&["inlet".into(), "outlet".into(), "wall".into()]);
    author.domain.set_internal(true);
    author.give_water();
    author.examples.dir = None;
    author.sync_document(true).unwrap();
    author.save_document(built.join("tiny.flc")).unwrap();
    while author.documents.persisting() {
        author.poll_persistence(&egui::Context::default());
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(built.join("tiny.flc").is_file());
    built
}

struct Fixture {
    _root: tempfile::TempDir,
    app: Workspace,
    entry: Entry,
    data: PathBuf,
}

/// A workspace whose catalogue pins one synthetic pack, served by a local
/// server at `path` (or not at all: `None` answers 404).
fn fixture(reply: impl FnOnce(&Arc<Vec<u8>>) -> Option<Reply>) -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let built = built_example(root.path());
    let written = pack::write_pack(
        &built,
        &root.path().join("packs"),
        "0.1.0",
        pack::RELEASE_URL,
    )
    .unwrap();
    let bytes = Arc::new(std::fs::read(&written.archive).unwrap());
    let routes = reply(&bytes)
        .map(|r| vec![(format!("/{}", written.entry.file_name()), r)])
        .unwrap_or_default();
    let base = serve(routes);
    let data = root.path().join("data/fluidcraft/examples");
    let app = Workspace {
        examples: Examples {
            catalogue: vec![written.entry.clone()],
            dir: Some(data.clone()),
            url_base: Some(base),
            ..Examples::default()
        },
        ..Default::default()
    };
    let mut app = app;
    app.examples.refresh();
    Fixture {
        _root: root,
        app,
        entry: written.entry,
        data,
    }
}

fn ok(bytes: &Arc<Vec<u8>>) -> Option<Reply> {
    Some(Reply {
        status: 200,
        body: bytes.clone(),
        pace: Default::default(),
        location: None,
        gate: None,
    })
}

fn polite(output: &egui::FullOutput, text: &str) -> bool {
    let tree = output.platform_output.accesskit_update.as_ref().unwrap();
    tree.nodes.iter().any(|(_, n)| {
        n.role() == egui::accesskit::Role::Status
            && n.live() == Some(egui::accesskit::Live::Polite)
            && n.label().is_some_and(|l| l.contains(text))
    })
}

/// Frames until the download ends, collecting what the live regions said.
fn finish_download(app: &mut Workspace, ctx: &egui::Context) -> Vec<String> {
    finish_held_download(app, ctx, None)
}

/// As [`finish_download`], for a reply held at `gate`: the gate opens once
/// "Downloading…" has been said, so it is seen however fast the machine is.
fn finish_held_download(
    app: &mut Workspace,
    ctx: &egui::Context,
    gate: Option<&Gate>,
) -> Vec<String> {
    let mut said = Vec::new();
    for _ in 0..2000 {
        frame(app, ctx, vec![]);
        if said.last() != Some(&app.examples.status) {
            said.push(app.examples.status.clone());
        }
        if let Some(gate) = gate {
            if said.iter().any(|s| s.starts_with("Downloading Tiny duct")) {
                gate.open();
            }
        }
        if app.examples.downloading().is_none() {
            frame(app, ctx, vec![]);
            return said;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("download did not finish: {said:?}");
}

/// Tab to the example's card on the Examples section and press Enter.
fn open_dialog_by_keyboard(app: &mut Workspace, ctx: &egui::Context) -> egui::Id {
    app.navigate(Route::Examples);
    frame(app, ctx, vec![]);
    for _ in 0..60 {
        let label = focus_label(press(app, ctx, egui::Key::Tab)).unwrap_or_default();
        if label.contains("Tiny duct") {
            let card = ctx.memory(|m| m.focused()).unwrap();
            press(app, ctx, ENTER);
            assert_eq!(app.examples.open, Some(0));
            return card;
        }
    }
    panic!("no keyboard route to the example card");
}

#[test]
fn examples_section_shows_cards_with_size_and_state_at_both_sizes() {
    let ctx = context();
    let mut f = fixture(ok);
    for size in SIZES {
        f.app.navigate(Route::Home);
        let start = frame_at(&mut f.app, &ctx, size, vec![]);
        let start = labels(start);
        // The start page offers the example and an Examples section; Help never does.
        assert!(start.iter().any(|l| l == "Examples"), "{size:?} {start:?}");
        f.app.navigate(Route::Examples);
        frame_at(&mut f.app, &ctx, size, vec![]);
        let section = labels(frame_at(&mut f.app, &ctx, size, vec![]));
        let hint = f.app.examples.card_hint(0);
        assert!(hint.contains("A synthetic solved duct.") && hint.contains("Not downloaded"));
        assert!(hint.contains(&f.entry.size_label()), "{hint}");
        assert!(
            section.iter().any(|l| l.contains("Tiny duct")),
            "{size:?} {section:?}"
        );
    }
}

#[test]
fn download_open_auto_loads_results_and_remove_by_keyboard() {
    let ctx = context();
    let gate = Gate::default();
    let mut f = fixture(|bytes| {
        Some(Reply {
            gate: Some(gate.clone()),
            ..ok(bytes).unwrap()
        })
    });
    let card = open_dialog_by_keyboard(&mut f.app, &ctx);
    let dialog = frame(&mut f.app, &ctx, vec![]);
    assert!(labels(dialog.clone())
        .iter()
        .any(|l| l == "Example: Tiny duct"));
    assert!(focus_label(dialog).unwrap().starts_with("Download ("));
    press(&mut f.app, &ctx, ENTER);
    let said = finish_held_download(&mut f.app, &ctx, Some(&gate));
    assert!(
        said.iter().any(|s| s.starts_with("Downloading Tiny duct")),
        "{said:?}"
    );
    let done = frame(&mut f.app, &ctx, vec![]);
    assert!(
        polite(&done, "checksum verified. Open is ready"),
        "{said:?}"
    );
    assert_eq!(focus_label(done).as_deref(), Some("Open example"));
    assert_eq!(f.app.examples.state(0), "Downloaded");
    assert!(pack::installed(&f.entry, &f.data).is_some());
    // Escape closes the dialog and focus returns to the card.
    press(&mut f.app, &ctx, egui::Key::Escape);
    for _ in 0..4 {
        frame(&mut f.app, &ctx, vec![]);
    }
    assert_eq!(f.app.examples.open, None);
    assert_eq!(ctx.memory(|m| m.focused()), Some(card));
    assert!(f.app.examples.card_hint(0).ends_with("Downloaded"));
    // Open: an unsaved copy at Results, the saved field loaded on Slice 1
    // without Discover or Load.
    press(&mut f.app, &ctx, ENTER);
    let output = press(&mut f.app, &ctx, ENTER);
    drop(output);
    let mut summary = None;
    for _ in 0..2000 {
        let output = frame(&mut f.app, &ctx, vec![]);
        if !f.app.home_page && f.app.fields.status.starts_with("Slice 1:") {
            summary = Some((f.app.fields.status.clone(), output));
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let (summary, output) = summary.expect("the section was not loaded automatically");
    assert_eq!(f.app.stage, RESULTS);
    assert!(
        f.app.documents.path.is_none(),
        "the downloaded example stays pristine"
    );
    assert!(f.app.fields.data.is_some());
    assert!(summary.contains("|U| at time 1"), "{summary}");
    let mut output = output;
    for _ in 0..20 {
        if polite(&output, "|U| at time 1") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
        output = frame(&mut f.app, &ctx, vec![]);
    }
    assert!(polite(&output, "|U| at time 1"), "the summary is announced");
    // Remove the download from its dialog; focus moves to Download.
    f.app.navigate(Route::Examples);
    open_dialog_by_keyboard(&mut f.app, &ctx);
    frame(&mut f.app, &ctx, vec![]);
    for _ in 0..4 {
        if focus_label(frame(&mut f.app, &ctx, vec![])).as_deref() == Some("Remove download") {
            break;
        }
        press(&mut f.app, &ctx, egui::Key::Tab);
    }
    let removed = press(&mut f.app, &ctx, ENTER);
    assert!(polite(&removed, "Removed the downloaded Tiny duct example"));
    let after = frame(&mut f.app, &ctx, vec![]);
    assert!(focus_label(after).unwrap().starts_with("Download ("));
    assert!(pack::installed(&f.entry, &f.data).is_none());
    assert!(std::fs::read_dir(&f.data).unwrap().next().is_none());
}

#[test]
fn private_repository_failure_is_announced_and_installs_nothing() {
    let ctx = context();
    let mut f = fixture(|_| None);
    open_dialog_by_keyboard(&mut f.app, &ctx);
    frame(&mut f.app, &ctx, vec![]);
    press(&mut f.app, &ctx, ENTER);
    finish_download(&mut f.app, &ctx);
    let output = frame(&mut f.app, &ctx, vec![]);
    assert!(
        polite(&output, "available when the repository is public"),
        "{}",
        f.app.examples.status
    );
    assert!(f.app.examples.status.contains("HTTP 404"));
    assert!(focus_label(output).unwrap().starts_with("Download ("));
    assert_eq!(f.app.examples.state(0), "Not downloaded");
}

#[test]
fn checksum_mismatch_is_refused_and_announced() {
    let ctx = context();
    let mut f = fixture(|bytes| {
        let mut bad = (**bytes).clone();
        bad[100] ^= 0xff;
        ok(&Arc::new(bad))
    });
    open_dialog_by_keyboard(&mut f.app, &ctx);
    frame(&mut f.app, &ctx, vec![]);
    press(&mut f.app, &ctx, ENTER);
    finish_download(&mut f.app, &ctx);
    let output = frame(&mut f.app, &ctx, vec![]);
    assert!(
        polite(&output, "SHA-256 checksum does not match"),
        "{}",
        f.app.examples.status
    );
    assert!(std::fs::read_dir(&f.data).unwrap().next().is_none());
}

#[test]
fn progress_is_named_and_spoken_and_cancel_installs_nothing() {
    let ctx = context();
    // A large paced body under the pinned size: progress is observable.
    let mut f = fixture(|_| None);
    let body = Arc::new(vec![0u8; 600_000]);
    let base = serve(vec![(
        format!("/{}", f.entry.file_name()),
        Reply {
            status: 200,
            body: body.clone(),
            pace: std::time::Duration::from_millis(15),
            location: None,
            gate: None,
        },
    )]);
    f.app.examples.url_base = Some(base);
    f.app.examples.catalogue[0].size = body.len() as u64;
    open_dialog_by_keyboard(&mut f.app, &ctx);
    frame(&mut f.app, &ctx, vec![]);
    press(&mut f.app, &ctx, ENTER);
    let mut seen = None;
    for _ in 0..2000 {
        let output = frame(&mut f.app, &ctx, vec![]);
        if f.app.examples.status.contains(" % of ") {
            seen = Some(output);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let output = seen.expect("progress was not announced");
    let names = labels(output.clone());
    assert!(names.iter().any(|l| l == "Download progress"), "{names:?}");
    assert_eq!(focus_label(output).as_deref(), Some("Cancel download"));
    press(&mut f.app, &ctx, ENTER);
    let said = finish_download(&mut f.app, &ctx);
    assert!(
        said.last()
            .unwrap()
            .contains("cancelled; nothing was installed"),
        "{said:?}"
    );
    let output = frame(&mut f.app, &ctx, vec![]);
    assert!(focus_label(output).unwrap().starts_with("Download ("));
    assert!(!f.data.exists() || std::fs::read_dir(&f.data).unwrap().next().is_none());
}

#[test]
fn installed_state_is_cached_and_refreshed_on_install_remove_and_open() {
    let ctx = context();
    let mut f = fixture(ok);
    let url = f
        .entry
        .download_url_with(f.app.examples.url_base.as_deref());
    // Installed behind the app's back: the cards keep their state until a refresh.
    pack::install(&f.entry, &f.data, &url, &Default::default()).unwrap();
    assert_eq!(f.app.examples.state(0), "Not downloaded");
    f.app.examples.refresh();
    assert_eq!(f.app.examples.state(0), "Downloaded");
    // Removed behind its back: Open refreshes, refuses and announces it.
    pack::remove(&f.entry, &f.data).unwrap();
    assert_eq!(f.app.examples.state(0), "Downloaded");
    f.app.open_example(0, &ctx);
    assert_eq!(f.app.examples.state(0), "Not downloaded");
    assert!(f.app.home_page);
    assert_eq!(f.app.status, "This example is not downloaded");
    // The app's own download and removal refresh it.
    f.app.start_example_download(0);
    finish_download(&mut f.app, &ctx);
    assert_eq!(f.app.examples.state(0), "Downloaded");
    f.app.remove_example(0);
    assert_eq!(f.app.examples.state(0), "Not downloaded");
}

/// What every stage of an opened example must show.
struct Expected<'a> {
    regions: &'a [&'a str],
    cell_size: f64,
    inlet_speed: f64,
    cells: usize,
    time: &'a str,
}

/// Waits for the auto-loaded results and the geometry preview, then checks
/// every stage: geometry with its regions previewed in 3D, the domain, the
/// material, the boundaries, the existing mesh and the solved run.
fn assert_every_stage(app: &mut Workspace, ctx: &egui::Context, e: &Expected) {
    let mut ready = false;
    for _ in 0..3000 {
        frame(app, ctx, vec![]);
        if app.fields.data.is_some() && app.preview_mesh.is_some() && app.case_editable() {
            ready = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        ready,
        "results loaded {}, geometry previewed {}, status {:?}",
        app.fields.data.is_some(),
        app.preview_mesh.is_some(),
        app.status
    );
    assert_eq!(app.stage, RESULTS, "the example opens at Results");
    // Results shows Slice 1, selected, with the loaded field.
    let slices = app.fields.slices.items();
    assert_eq!(slices.len(), 1, "one slice");
    assert_eq!(slices[0].name, "Slice 1");
    assert!(slices[0].visible);
    assert_eq!(app.fields.slices.selected(), Some(slices[0].id));
    let mut regions = app.regions.clone().expect("named regions");
    regions.sort();
    assert_eq!(regions, e.regions, "Geometry regions");
    let setup = serde_json::to_value(app.domain.selected().expect("domain setup")).unwrap();
    assert!(app.domain.internal(), "Domain: internal flow");
    assert_eq!(setup["internal"]["cell_size"], e.cell_size, "{setup}");
    assert_eq!(
        setup["internal"]["boundaries"]["inlet"]["speed"],
        e.inlet_speed
    );
    assert_eq!(
        (
            app.scenario_fluid_id(),
            app.materials.environment.temperature_k
        ),
        (Some("water"), 293.15),
        "Physics"
    );
    let mut seen = Vec::new();
    for stage in 0..STAGES.len() {
        app.stage = stage;
        frame(app, ctx, vec![]);
        seen.push(labels(frame(app, ctx, vec![])).join(" | "));
    }
    app.stage = RESULTS;
    frame(app, ctx, vec![]);
    let has = |stage: usize, text: &str| {
        assert!(
            seen[stage].contains(text),
            "{} lacks `{text}`: {}",
            STAGES[stage],
            seen[stage]
        );
    };
    // Geometry has no task pane (#147): its row says the model's regions,
    // and each region is a Geometry piece under it.
    let about = app.branch_description(super::study_tree::Branch::Geometry);
    assert!(about.contains("Boundary regions: "), "{about}");
    for region in e.regions {
        assert!(about.contains(region), "{region} in {about}");
        has(GEOMETRY, &format!("| {region} |"));
    }
    // Materials has no task pane (#153): the tree lists the fluid.
    has(PHYSICS, "| Water |");
    // Each condition is a row under Boundary conditions (#150).
    has(BOUNDARY_CONDITIONS, "| inlet · Velocity |");
    // Mesh has no task pane (#152): its row's description says the mesh.
    let mesh = app.branch_description(super::study_tree::Branch::Mesh);
    assert!(
        mesh.contains(&format!("Existing mesh: {} cells", e.cells)),
        "{mesh}"
    );
    // Solve has no task pane (#153): its row's description says the run.
    let solve = app.branch_description(super::study_tree::Branch::Solve);
    assert!(
        solve.contains(&format!("Solved: saved results at time {}", e.time)),
        "{solve}"
    );
    // Opening changes nothing on disk, so nothing asks to rerun: every
    // stage is complete.
    app.recheck_disk();
    app.refresh_disk();
    for (stage, name) in STAGES.iter().enumerate() {
        assert_eq!(
            app.stage_state(stage),
            super::stages::State::Complete,
            "{name}"
        );
    }
}

#[test]
fn an_opened_example_populates_every_stage() {
    let ctx = context();
    let mut f = fixture(ok);
    f.app.start_example_download(0);
    finish_download(&mut f.app, &ctx);
    f.app.open_example(0, &ctx);
    assert_every_stage(
        &mut f.app,
        &ctx,
        &Expected {
            regions: &["inlet", "outlet", "wall"],
            cell_size: 0.0005,
            inlet_speed: 0.1,
            cells: 16,
            time: "1",
        },
    );
}

/// Opt-in: the built pipe example (`FLUIDCRAFT_PIPE_BUILT`, needs solidcraft-cli
/// to preview the STEP faces).
#[test]
#[ignore = "needs the built pipe example; set FLUIDCRAFT_PIPE_BUILT"]
fn the_pipe_example_populates_every_stage() {
    let built = std::env::var("FLUIDCRAFT_PIPE_BUILT").expect("FLUIDCRAFT_PIPE_BUILT");
    let ctx = context();
    let mut app = Workspace::default();
    app.examples.dir = None;
    let path = std::path::Path::new(&built).join("pipe.flc");
    app.request_document_action(documents::Action::OpenExample(path), &ctx);
    assert_every_stage(
        &mut app,
        &ctx,
        &Expected {
            regions: &["inlet", "outlet", "wall"],
            cell_size: 0.0005,
            inlet_speed: 0.1,
            cells: 250346,
            time: "7.862826",
        },
    );
}
