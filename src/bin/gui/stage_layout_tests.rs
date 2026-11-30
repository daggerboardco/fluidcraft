//! Stage layout: the stage list and the task pane are the only stage
//! navigation on setup pages (plus Case → stage), a case starts from a
//! template or as a new case, and its Study folder is chosen once.
use super::*;

pub(super) const SIZES: [egui::Vec2; 2] = [vec2(1280.0, 800.0), vec2(900.0, 600.0)];

pub(super) fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

pub(super) fn frame_at(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        },
        |ui| app.render(ui),
    );
    output.textures_delta.clear();
    output
}

pub(super) fn frame(
    app: &mut Workspace,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    frame_at(app, ctx, SIZES[0], events)
}

pub(super) fn context() -> egui::Context {
    let ctx = kit::test_support::context();
    ctx.enable_accesskit();
    solidcraft_look::install(&ctx);
    ctx
}

pub(super) fn focus_label(output: egui::FullOutput) -> Option<String> {
    let tree = output.platform_output.accesskit_update.unwrap();
    tree.nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .and_then(|(_, node)| node.label().map(str::to_owned))
}

pub(super) fn labels(output: egui::FullOutput) -> Vec<String> {
    let tree = output.platform_output.accesskit_update.unwrap();
    tree.nodes
        .iter()
        // A label's text is its value; its text runs repeat it in pieces.
        .filter(|(_, n)| n.role() != egui::accesskit::Role::TextRun)
        .filter_map(|(_, n)| n.label().or(n.value()).map(str::to_owned))
        .collect()
}

pub(super) fn tab_to(app: &mut Workspace, ctx: &egui::Context, target: &str) -> bool {
    for _ in 0..150 {
        frame(app, ctx, vec![key(egui::Key::Tab, egui::Modifiers::NONE)]);
        if focus_label(frame(app, ctx, vec![])).as_deref() == Some(target) {
            return true;
        }
    }
    false
}

pub(super) fn settled_focus(app: &mut Workspace, ctx: &egui::Context) -> Option<String> {
    let mut label = None;
    for _ in 0..4 {
        label = focus_label(frame(app, ctx, vec![]));
    }
    label
}

// Every named Tab stop of one forward lap, in order.
fn tab_stops(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2) -> Vec<String> {
    frame_at(app, ctx, size, vec![]);
    let mut stops = Vec::new();
    let mut first = None;
    for _ in 0..200 {
        frame_at(
            app,
            ctx,
            size,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        let label = focus_label(frame_at(app, ctx, size, vec![])).unwrap_or_default();
        let focused = ctx.memory(|m| m.focused());
        if first.is_none() {
            first = focused;
        } else if focused == first {
            break;
        }
        stops.push(label);
    }
    stops
}

/// Controls that duplicated the stage list or the menu bar.
const REMOVED: [&str; 13] = [
    "Previous",
    "Next",
    "Start page",
    "Check OpenFOAM tools",
    "Workflow help",
    "Diagnostics",
    "Material setup",
    "Simulation tools",
    "Setup",
    "Surface",
    "Run",
    "OpenFOAM case directory (not a .flc document)",
    "Browse…",
];

#[test]
fn stage_tabs_previous_next_and_app_bar_buttons_are_gone() {
    for size in SIZES {
        for stage in 0..STAGES.len() {
            let ctx = context();
            let mut app = Workspace::default();
            app.navigate(Route::Setup(stage));
            let stops = tab_stops(&mut app, &ctx, size);
            for removed in REMOVED {
                assert!(
                    !stops.iter().any(|s| s == removed),
                    "{size:?} stage {stage}: {removed} in {stops:?}"
                );
            }
            // The menu bar's Case is the only Case; the stage list holds the
            // only stop for each stage.
            assert_eq!(
                stops.iter().filter(|s| *s == "Case").count(),
                1,
                "{size:?} stage {stage}: {stops:?}"
            );
            for name in STAGES {
                assert_eq!(
                    stops.iter().filter(|s| *s == name).count(),
                    1,
                    "{size:?} stage {stage}: {name} in {stops:?}"
                );
            }
        }
    }
}

#[test]
fn viewport_actions_are_named_icon_buttons() {
    let ctx = context();
    let mut app = Workspace::default();
    app.navigate(Route::Setup(1));
    let stops = tab_stops(&mut app, &ctx, SIZES[0]);
    assert!(stops.iter().any(|s| s == "Fit view"), "{stops:?}");
    assert!(stops.iter().any(|s| s == "Show surface"), "{stops:?}");
    assert!(tab_to(&mut app, &ctx, "Show surface"));
    let output = frame(&mut app, &ctx, vec![]);
    let tree = output.platform_output.accesskit_update.unwrap();
    let (_, node) = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
    assert_eq!(node.toggled(), Some(egui::accesskit::Toggled::True));
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    assert!(!app.visible);
    assert_eq!(
        settled_focus(&mut app, &ctx).as_deref(),
        Some("Show surface")
    );
    app.zoom = 4.0;
    assert!(tab_to(&mut app, &ctx, "Fit view"));
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    assert_eq!(app.zoom, 1.0);
}

#[test]
fn stage_list_rows_have_no_icons() {
    let ctx = context();
    let mut app = Workspace::default();
    app.navigate(Route::Setup(0));
    let mut output = frame(&mut app, &ctx, vec![]);
    for _ in 0..2 {
        output = frame(&mut app, &ctx, vec![]);
    }
    assert_eq!(app.stage_rows.len(), STAGES.len());
    // Icons are drawn from their own textures; text uses the font atlas.
    let icons: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default() => {
                Some(mesh.calc_bounds())
            }
            _ => None,
        })
        .filter(|bounds| {
            app.stage_rows
                .iter()
                .any(|(row, _)| row.intersects(*bounds))
        })
        .collect();
    assert!(icons.is_empty(), "icons in stage rows: {icons:?}");
}

#[test]
fn stage_list_navigates_by_keyboard_and_pointer() {
    let ctx = context();
    let mut app = Workspace::default();
    app.navigate(Route::Setup(0));
    frame(&mut app, &ctx, vec![]);
    assert!(tab_to(&mut app, &ctx, "Solve"));
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.route(), Route::Setup(4));
    // The task pane shows the chosen stage under its heading.
    assert!(labels(frame(&mut app, &ctx, vec![]))
        .iter()
        .any(|l| l == "Start simulation"));
    let (rect, _) = app
        .stage_rows
        .iter()
        .find(|(_, name)| name == "Mesh")
        .cloned()
        .unwrap();
    for pressed in [true, false] {
        frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::PointerMoved(rect.center()),
                egui::Event::PointerButton {
                    pos: rect.center(),
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    assert_eq!(app.route(), Route::Setup(3));
}

#[test]
fn case_menu_goes_to_stage_and_returns_focus_to_case() {
    let ctx = context();
    let mut app = Workspace::default();
    app.navigate(Route::Setup(0));
    frame(&mut app, &ctx, vec![]);
    assert!(tab_to(&mut app, &ctx, "Case"));
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    frame(&mut app, &ctx, vec![]);
    assert!(tab_to(&mut app, &ctx, "Boundary conditions"));
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    assert_eq!(app.route(), Route::Setup(2));
    assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some("Case"));
}

/// Names that offered a STEP start or the old STEP converter controls.
const STEP_ENTRY: [&str; 7] = [
    "STEP",
    "Import geometry",
    "Import STEP",
    "Advanced geometry path",
    "Scale to metres",
    "Converter",
    "optional for box template",
];

/// A case starts from a template or a new case, never from geometry; the
/// Geometry stage imports STEP or STL into a case that already exists (#87).
#[test]
fn step_entry_points_are_gone() {
    let ctx = context();
    for route in [
        Route::Home,
        Route::New,
        Route::Templates,
        Route::Setup(0),
        Route::Setup(1),
    ] {
        let mut app = Workspace::default();
        app.navigate(route);
        frame(&mut app, &ctx, vec![]);
        let names = labels(frame(&mut app, &ctx, vec![]));
        let geometry_stage = route == Route::Setup(0);
        if geometry_stage {
            assert!(names.iter().any(|n| n == "Import geometry…"), "{names:?}");
        }
        for removed in STEP_ENTRY
            .into_iter()
            .filter(|n| !geometry_stage || !matches!(*n, "STEP" | "Import geometry"))
        {
            assert!(
                !names.iter().any(|n| n.contains(removed)),
                "{route:?}: {removed} in {names:?}"
            );
        }
    }
    let mut app = Workspace::default();
    frame(&mut app, &ctx, vec![]);
    assert!(tab_to(&mut app, &ctx, "File"));
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    let names = labels(frame(&mut app, &ctx, vec![]));
    assert!(names.iter().any(|n| n == "New from template…"), "{names:?}");
    assert!(!names.iter().any(|n| n.contains("Import")), "{names:?}");
}

#[test]
fn templates_are_the_primary_start() {
    let ctx = context();
    for route in [Route::Home, Route::New] {
        let mut app = Workspace::default();
        app.navigate(route);
        frame(&mut app, &ctx, vec![]);
        // The action tiles only: the rail on the left repeats some names.
        let mut tiles = Vec::new();
        for _ in 0..40 {
            frame(
                &mut app,
                &ctx,
                vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
            );
            let label = focus_label(frame(&mut app, &ctx, vec![])).unwrap_or_default();
            let rect = ctx
                .memory(|m| m.focused())
                .and_then(|id| ctx.read_response(id))
                .map(|r| r.rect)
                .unwrap();
            if rect.left() > 260.0 && rect.top() > 60.0 && !tiles.contains(&label) {
                tiles.push(label);
            }
        }
        assert_eq!(
            tiles.get(..2),
            Some(&["New from template".to_owned(), "New case".to_owned()][..]),
            "{route:?}: {tiles:?}"
        );
    }
}

// Type into the focused field.
fn type_text(app: &mut Workspace, ctx: &egui::Context, text: &str) {
    frame(app, ctx, vec![egui::Event::Text(text.into())]);
    frame(app, ctx, vec![]);
}

fn asks_for_the_study_once(template: bool) {
    let ctx = context();
    let root = tempfile::tempdir().unwrap();
    let location = root.path().to_string_lossy().into_owned();
    let study = root.path().join(home::DEFAULT_STUDY_NAME);
    let case = study
        .join("Design 1")
        .join("Scenario 1")
        .to_string_lossy()
        .into_owned();
    let mut app = Workspace::default();
    if template {
        app.run_menu_command(menu_bar::MenuCommand::Templates, &ctx);
        app.choose_home(HomeAction::Box, &ctx);
    } else {
        app.run_menu_command(menu_bar::MenuCommand::New, &ctx);
        app.choose_home(HomeAction::Blank, &ctx);
    }
    frame(&mut app, &ctx, vec![]);
    let tree = frame(&mut app, &ctx, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let title = if template {
        "New case from template"
    } else {
        "New case"
    };
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| n.role() == egui::accesskit::Role::Dialog && n.label() == Some(title)));
    // Safe initial focus; Start is disabled until a location is given.
    assert_eq!(
        settled_focus(&mut app, &ctx).as_deref(),
        Some("Cancel — keep current setup")
    );
    let names = labels(frame(&mut app, &ctx, vec![]));
    for field in [home::MODEL_FIELD, home::NAME_FIELD, home::LOCATION_FIELD] {
        assert!(names.iter().any(|n| n == field), "{names:?}");
    }
    assert!(!names.iter().any(|n| n == "Case directory"), "{names:?}");
    app.request_setup_selection(&ctx);
    assert!(app.case.is_empty() && app.selection_pending());
    // Start is disabled without a location, so Tab from Cancel wraps to
    // the first question: the flow type (a template sets it), then the
    // model, its chooser, the name and the location.
    let mut stops = vec![
        home::MODEL_FIELD,
        home::CHOOSE_MODEL,
        home::NAME_FIELD,
        home::LOCATION_FIELD,
    ];
    if !template {
        stops.splice(0..0, [physics::INTERNAL_FLOW, physics::EXTERNAL_FLOW]);
    }
    for stop in &stops {
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some(*stop));
    }
    type_text(&mut app, &ctx, &location);
    // Back past the start of the dialog wraps to Start new case.
    for _ in 0..stops.len() {
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Tab, egui::Modifiers::SHIFT)],
        );
    }
    assert_eq!(
        settled_focus(&mut app, &ctx).as_deref(),
        Some("Start new case")
    );
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    frame(&mut app, &ctx, vec![]);
    assert!(!app.selection_pending());
    assert_eq!(app.case, case);
    // The Study folder and the first Design's first Case folder exist.
    assert!(std::path::Path::new(&case).is_dir());
    assert_eq!(app.route(), Route::Setup(0));
    // Shown once, in the status area, on every stage; never asked again.
    for stage in 0..STAGES.len() {
        app.navigate(Route::Setup(stage));
        frame(&mut app, &ctx, vec![]);
        let names = labels(frame(&mut app, &ctx, vec![]));
        let shown = format!("Study folder: {}", study.display());
        assert_eq!(
            names.iter().filter(|n| **n == shown).count(),
            1,
            "stage {stage}: {names:?}"
        );
        assert!(
            !names.iter().any(|n| n == home::LOCATION_FIELD
                || n == "Case directory"
                || n.starts_with("Case directory:")),
            "stage {stage} asks again: {names:?}"
        );
    }
}

#[test]
fn new_from_template_asks_for_the_study_once() {
    asks_for_the_study_once(true);
}

#[test]
fn new_case_asks_for_the_study_once() {
    asks_for_the_study_once(false);
}

/// The New case dialog asks for the flow type, defaulting to the last one
/// used; the Box baseline template sets External flow.
#[test]
fn new_case_asks_for_the_flow_type_and_remembers_it() {
    let ctx = context();
    let root = tempfile::tempdir().unwrap();
    let mut prefs = preferences::Preferences::default();
    for (round, choose_internal) in [(0, true), (1, false)] {
        // The preference is what carries over to the next new case.
        let mut app = Workspace {
            prefs: prefs.clone(),
            ..Default::default()
        };
        app.run_menu_command(menu_bar::MenuCommand::New, &ctx);
        app.choose_home(HomeAction::Blank, &ctx);
        frame(&mut app, &ctx, vec![]);
        // The last flow type used is the default: External at first.
        assert_eq!(app.pending_internal, round == 1, "round {round}");
        let target = if choose_internal {
            physics::INTERNAL_FLOW
        } else {
            physics::EXTERNAL_FLOW
        };
        assert!(tab_to(&mut app, &ctx, target), "round {round}");
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Space, egui::Modifiers::NONE)],
        );
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.pending_internal, choose_internal);
        app.pending_location = root
            .path()
            .join(format!("case-{round}"))
            .to_string_lossy()
            .into_owned();
        app.request_setup_selection(&ctx);
        frame(&mut app, &ctx, vec![]);
        assert!(!app.selection_pending());
        assert_eq!(app.domain.internal(), choose_internal, "round {round}");
        assert_eq!(app.prefs.internal_flow, choose_internal);
        prefs = app.prefs.clone();
    }
    // A template sets the flow type: Box baseline is External flow.
    let mut app = Workspace::default();
    app.prefs.internal_flow = true;
    app.run_menu_command(menu_bar::MenuCommand::Templates, &ctx);
    app.choose_home(HomeAction::Box, &ctx);
    frame(&mut app, &ctx, vec![]);
    let names = labels(frame(&mut app, &ctx, vec![]));
    assert!(names
        .iter()
        .any(|n| n == "Flow type: External flow (set by the template)."));
    assert!(!app.pending_internal);
    // Starting from the template does not change the remembered choice: only
    // a flow type chosen in the New case dialog is remembered.
    app.pending_location = root
        .path()
        .join("case-template")
        .to_string_lossy()
        .into_owned();
    app.request_setup_selection(&ctx);
    frame(&mut app, &ctx, vec![]);
    assert!(!app.selection_pending());
    assert!(
        !app.domain.internal(),
        "the template's External flow is used"
    );
    assert!(app.prefs.internal_flow, "the dialog's last choice is kept");
}

#[test]
fn picked_folder_fills_the_dialog_and_focus_returns_to_browse() {
    let ctx = context();
    let mut app = Workspace {
        pending_box: true,
        ..Default::default()
    };
    frame(&mut app, &ctx, vec![]);
    assert!(tab_to(&mut app, &ctx, "Browse…"));
    // Stand in for the native chooser that Enter starts on this control.
    let (sender, receiver) = std::sync::mpsc::channel();
    app.folder_pick = Some(receiver);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    sender.send(Ok(Some("picked-case".into()))).unwrap();
    frame(&mut app, &ctx, vec![]);
    assert!(app.folder_pick.is_none());
    assert_eq!(app.pending_location, "picked-case");
    assert!(app.case.is_empty(), "nothing changes until Start");
    assert_eq!(settled_focus(&mut app, &ctx).as_deref(), Some("Browse…"));
}

// A document with a path, a recent entry and retained-results state, on a setup page.
fn open_case() -> Workspace {
    let mut app = Workspace {
        case: "old-case".into(),
        recent: vec!["old-case".into()],
        ..Default::default()
    };
    app.documents.path = Some("saved.flc".into());
    // No automatic recovery write during the test (it would lock the case).
    app.documents.last_recovery = Some(std::time::Instant::now());
    app.simulations.source = "Simulation 7".into();
    app.navigate(Route::Setup(2));
    app
}

fn assert_case_untouched(app: &Workspace) {
    assert_eq!(app.case, "old-case");
    assert_eq!(app.recent, ["old-case"]);
    assert_eq!(app.route(), Route::Setup(2));
    assert_eq!(
        app.documents.path.as_deref(),
        Some(std::path::Path::new("saved.flc"))
    );
    assert_eq!(app.simulations.source, "Simulation 7");
}

#[test]
fn folder_chosen_after_the_dialog_is_cancelled_is_ignored() {
    let ctx = context();
    let mut app = open_case();
    frame(&mut app, &ctx, vec![]);
    app.choose_home(HomeAction::Blank, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert!(tab_to(&mut app, &ctx, "Browse…"));
    // Stand in for the native chooser that Enter starts on this control.
    let (sender, receiver) = std::sync::mpsc::channel();
    app.folder_pick = Some(receiver);
    frame(&mut app, &ctx, vec![]);
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    frame(&mut app, &ctx, vec![]);
    assert!(!app.selection_pending(), "Escape cancels the dialog");
    sender.send(Ok(Some("late-folder".into()))).unwrap();
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    assert!(app.folder_pick.is_none());
    assert!(app.pending_location.is_empty());
    assert_case_untouched(&app);
}

#[test]
fn template_start_loads_the_template_setup() {
    let ctx = context();
    let mut app = Workspace {
        fluid: "dry_air".into(),
        temperature: 350.0,
        ranks: 7,
        layers: true,
        ..Default::default()
    };
    app.domain.enabled = true;
    app.run_menu_command(menu_bar::MenuCommand::Templates, &ctx);
    app.choose_home(HomeAction::Box, &ctx);
    let root = tempfile::tempdir().unwrap();
    app.pending_location = root.path().to_string_lossy().into_owned();
    app.request_setup_selection(&ctx);
    assert!(!app.selection_pending());
    assert!(app.case.ends_with("Scenario 1"), "{}", app.case);
    let template = Workspace::default();
    assert_eq!(app.fluid, template.fluid);
    assert_eq!(app.temperature, template.temperature);
    assert_eq!(app.ranks, app.prefs.solver_cores());
    assert_eq!(app.layers, template.layers);
    assert!(!app.domain.enabled);
}

fn dialog_with_study(location: &std::path::Path, name: &str) -> (Workspace, Vec<String>, bool) {
    let ctx = context();
    let mut app = Workspace {
        pending_box: true,
        pending_name: name.into(),
        pending_location: location.to_string_lossy().into_owned(),
        ..Default::default()
    };
    frame(&mut app, &ctx, vec![]);
    let tree = frame(&mut app, &ctx, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let start_enabled = tree
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("Start new case") && !n.is_disabled());
    let statuses = tree
        .nodes
        .iter()
        .filter(|(_, n)| {
            n.role() == egui::accesskit::Role::Status
                && n.live() == Some(egui::accesskit::Live::Polite)
        })
        .filter_map(|(_, n)| n.label().map(str::to_owned))
        .collect();
    app.request_setup_selection(&ctx);
    (app, statuses, start_enabled)
}

#[test]
fn non_empty_folder_is_refused_with_an_announced_message() {
    const NOT_EMPTY: &str =
        "A folder with this name already has files. Choose another name or location.";
    let root = tempfile::tempdir().unwrap();
    let full = root.path().join("full");
    std::fs::create_dir(&full).unwrap();
    std::fs::write(full.join("system"), b"x").unwrap();
    let (app, statuses, start) = dialog_with_study(root.path(), "full");
    assert!(!start, "Start disabled for a non-empty folder");
    assert!(statuses.iter().any(|s| s == NOT_EMPTY), "{statuses:?}");
    assert!(app.selection_pending() && app.case.is_empty());
    assert_eq!(
        std::fs::read_dir(&full).unwrap().count(),
        1,
        "nothing written"
    );
    std::fs::write(root.path().join("file"), b"x").unwrap();
    let (app, statuses, start) = dialog_with_study(root.path(), "file");
    assert!(!start && app.case.is_empty());
    assert!(statuses.iter().any(|s| s.contains("file")), "{statuses:?}");
    // A name that cannot be a folder is refused too.
    let (app, statuses, start) = dialog_with_study(root.path(), "a/b");
    assert!(!start && app.case.is_empty());
    assert!(!statuses.is_empty());
    // An empty existing folder and a new name are both fine.
    std::fs::create_dir(root.path().join("empty")).unwrap();
    for name in ["empty", "new"] {
        let (app, statuses, start) = dialog_with_study(root.path(), name);
        assert!(start, "{name}");
        assert!(!statuses.iter().any(|s| s == NOT_EMPTY));
        let case = root.path().join(name).join("Design 1").join("Scenario 1");
        assert_eq!(app.case, case.to_string_lossy());
        assert!(case.is_dir());
    }
}

fn polite_count(output: egui::FullOutput, text: &str) -> (usize, usize) {
    let tree = output.platform_output.accesskit_update.unwrap();
    let status = tree
        .nodes
        .iter()
        .filter(|(_, n)| {
            n.role() == egui::accesskit::Role::Status
                && n.live() == Some(egui::accesskit::Live::Polite)
                && n.label() == Some(text)
        })
        .count();
    let all = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.role() != egui::accesskit::Role::TextRun)
        .filter(|(_, n)| n.label().or(n.value()).is_some_and(|l| l.contains(text)))
        .count();
    (status, all)
}

#[test]
fn folder_notices_are_announced_once_in_the_status_area() {
    let ctx = context();
    // Open Recent on a missing folder from a setup page.
    let mut app = open_case();
    app.recent.push("missing-recent-directory".into());
    app.run_menu_command(menu_bar::MenuCommand::Recent(1), &ctx);
    frame(&mut app, &ctx, vec![]);
    let missing = "Directory is missing; nothing changed.";
    assert_eq!(polite_count(frame(&mut app, &ctx, vec![]), missing), (1, 1));
    assert_eq!(app.recent, ["old-case", "missing-recent-directory"]);
    // Chooser unavailable while the dialog is open on the start page.
    let mut app = Workspace::default();
    app.choose_home(HomeAction::Blank, &ctx);
    app.finish_folder_pick(Err("no portal".into()));
    frame(&mut app, &ctx, vec![]);
    let unavailable = "Folder chooser unavailable: no portal. Retry selection.";
    assert_eq!(app.status, unavailable);
    assert_eq!(
        polite_count(frame(&mut app, &ctx, vec![]), unavailable),
        (1, 1),
        "announced once, not repeated in the Home banner"
    );
}

#[test]
fn invalid_document_scale_names_the_document() {
    let ctx = context();
    let mut app = Workspace {
        case: "case".into(),
        scale: -1.0,
        ..Default::default()
    };
    app.navigate(Route::Setup(0));
    frame(&mut app, &ctx, vec![]);
    let names = labels(frame(&mut app, &ctx, vec![]));
    assert!(
        names
            .iter()
            .any(|n| n == "This document's geometry scale is invalid."),
        "{names:?}"
    );
}

#[test]
fn leftover_setup_text_is_gone() {
    const LEFTOVER: [&str; 6] = [
        "(optional for box template)",
        "(not a .flc document)",
        "Converter coordinates",
        "Needs input —",
        "Material is collected before case generation",
        "OpenFOAM blockMesh + snappyHexMesh pipeline",
    ];
    let ctx = context();
    for stage in 0..STAGES.len() {
        let mut app = Workspace::default();
        app.navigate(Route::Setup(stage));
        frame(&mut app, &ctx, vec![]);
        let names = labels(frame(&mut app, &ctx, vec![]));
        for leftover in LEFTOVER {
            assert!(
                !names.iter().any(|n| n.contains(leftover)),
                "stage {stage}: {leftover} in {names:?}"
            );
        }
    }
}

/// Every painted text in `output`, with its screen rect.
fn painted_texts(output: &egui::FullOutput) -> Vec<(String, Rect)> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some((
                text.galley.text().to_string(),
                text.galley.rect.translate(text.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn stage_names_never_run_into_their_state_words() {
    // "Boundary conditions" met "Complete" in the default-width Stage list.
    let ctx = context();
    for size in SIZES {
        let mut app = Workspace::default();
        app.navigate(Route::Setup(PHYSICS));
        frame_at(&mut app, &ctx, size, vec![]);
        let texts = painted_texts(&frame_at(&mut app, &ctx, size, vec![]));
        let words = ["Complete", "Incomplete", "Review", "Rerun", "Stale"];
        let mut rows = 0;
        for (stage, name_rect) in texts.iter().filter(|(text, rect)| {
            STAGES.iter().any(|s| {
                text == s || (text.ends_with('…') && s.starts_with(text.trim_end_matches('…')))
            }) && rect.left() < 400.0
        }) {
            let Some((word, word_rect)) = texts.iter().find(|(text, rect)| {
                words.contains(&text.as_str())
                    && (rect.center().y - name_rect.center().y).abs() < 4.0
            }) else {
                continue;
            };
            rows += 1;
            assert!(
                name_rect.right() <= word_rect.left(),
                "{size:?}: {stage:?} ends at {} past {word:?} at {}",
                name_rect.right(),
                word_rect.left()
            );
        }
        assert_eq!(
            rows,
            STAGES.len(),
            "{size:?}: a state word on each row: {texts:?}"
        );
    }
}

#[test]
fn every_stage_row_carries_its_state_as_description_without_focus() {
    let ctx = context();
    let mut app = Workspace::default();
    app.navigate(Route::Setup(PHYSICS));
    frame(&mut app, &ctx, vec![]);
    ctx.memory_mut(|m| m.surrender_focus(m.focused().unwrap_or(egui::Id::NULL)));
    let tree = frame(&mut app, &ctx, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    for (index, stage) in STAGES.iter().enumerate() {
        let expected = app.stage_state(index).description();
        let row = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(stage) && n.role() == egui::accesskit::Role::Button);
        let description = row.and_then(|(_, n)| n.description());
        assert_eq!(
            description,
            Some(expected.as_str()),
            "{stage}: {:?}",
            tree.nodes
                .iter()
                .filter(|(_, n)| n.description().is_some()
                    || n.label().is_some_and(|l| STAGES.contains(&l)))
                .map(|(_, n)| (n.role(), n.label(), n.description()))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn stage_state_words_meet_text_contrast_in_both_themes() {
    // Small text (11 px): WCAG AA asks for 4.5:1 against the panel.
    let ctx = context();
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let visuals = ctx.style_of(theme).visuals.clone();
        let ratio = contrast(stage_state_color(&visuals), visuals.panel_fill);
        assert!(ratio >= 4.5, "{theme:?}: {ratio:.2}:1");
    }
}

#[test]
fn stage_state_words_meet_text_contrast_on_the_selected_row_too() {
    let ctx = context();
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let visuals = ctx.style_of(theme).visuals.clone();
        let tokens = Tokens::themed(theme == egui::Theme::Dark, Default::default());
        let accent =
            solidcraft_theme::TabAccent::for_ramp(&tokens, solidcraft_theme::AccentRamp::Main);
        let background = over(accent.soft, visuals.panel_fill);
        let ratio = contrast(selected_stage_state_color(&visuals, accent), background);
        assert!(ratio >= 4.5, "{theme:?}: {ratio:.2}:1 on the selected row");
    }
}

/// The keyboard route through the New case dialog at both window sizes:
/// a model, the default name and a typed location; Start creates the Study
/// folder and Design 1/Scenario 1, imports the model into Design 1 and the
/// status area names the Study folder. Without a model the study is empty.
#[test]
fn new_case_dialog_keyboard_route_creates_the_study_at_both_sizes() {
    for size in SIZES {
        for with_model in [true, false] {
            let ctx = context();
            let place = tempfile::tempdir().unwrap();
            let model = place.path().join("part.stl");
            std::fs::write(
                &model,
                "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n",
            )
            .unwrap();
            let mut app = Workspace::default();
            app.run_menu_command(menu_bar::MenuCommand::New, &ctx);
            app.choose_home(HomeAction::Blank, &ctx);
            let step = |app: &mut Workspace, events| {
                frame_at(app, &ctx, size, events);
                frame_at(app, &ctx, size, vec![])
            };
            let tab = |app: &mut Workspace| {
                focus_label(step(app, vec![key(egui::Key::Tab, egui::Modifiers::NONE)]))
            };
            step(&mut app, vec![]);
            // Every control is inside the window.
            let tree = step(&mut app, vec![])
                .platform_output
                .accesskit_update
                .unwrap();
            for name in [
                home::MODEL_FIELD,
                home::CHOOSE_MODEL,
                home::NAME_FIELD,
                home::LOCATION_FIELD,
                "Browse…",
                "Start new case",
            ] {
                let node = tree
                    .nodes
                    .iter()
                    .find(|(_, n)| n.label() == Some(name))
                    .unwrap_or_else(|| panic!("{size:?}: {name} missing"))
                    .1
                    .clone();
                let bounds = node
                    .bounds()
                    .unwrap_or_else(|| panic!("{name} has no bounds"));
                assert!(
                    bounds.x0 >= 0.0
                        && bounds.y0 >= 0.0
                        && bounds.x1 <= f64::from(size.x)
                        && bounds.y1 <= f64::from(size.y),
                    "{size:?}: {name} outside the window: {bounds:?}"
                );
            }
            // Flow type (two radios), then the model field.
            let mut focus = None;
            for _ in 0..3 {
                focus = tab(&mut app);
            }
            assert_eq!(focus.as_deref(), Some(home::MODEL_FIELD), "{size:?}");
            if with_model {
                step(
                    &mut app,
                    vec![egui::Event::Text(model.to_string_lossy().into())],
                );
            }
            assert_eq!(tab(&mut app).as_deref(), Some(home::CHOOSE_MODEL));
            assert_eq!(tab(&mut app).as_deref(), Some(home::NAME_FIELD));
            assert_eq!(tab(&mut app).as_deref(), Some(home::LOCATION_FIELD));
            step(
                &mut app,
                vec![egui::Event::Text(place.path().to_string_lossy().into())],
            );
            assert_eq!(tab(&mut app).as_deref(), Some("Browse…"));
            assert_eq!(
                tab(&mut app).as_deref(),
                Some("Cancel — keep current setup")
            );
            assert_eq!(tab(&mut app).as_deref(), Some("Start new case"));
            step(&mut app, vec![key(egui::Key::Enter, egui::Modifiers::NONE)]);
            step(&mut app, vec![]);
            assert!(!app.selection_pending(), "{size:?}");
            let root = place.path().join(home::DEFAULT_STUDY_NAME);
            let case = root.join("Design 1").join("Scenario 1");
            assert!(case.is_dir());
            assert_eq!(app.case, case.to_string_lossy());
            let names = labels(step(&mut app, vec![]));
            let shown = format!("Study folder: {}", root.display());
            assert_eq!(
                names.iter().filter(|n| **n == shown).count(),
                1,
                "{names:?}"
            );
            if with_model {
                assert_eq!(
                    app.geometry,
                    model.to_string_lossy(),
                    "imported into Design 1"
                );
            } else {
                assert!(app.geometry.is_empty(), "the study opens empty");
            }
            super::home::tests::drain(&mut app);
        }
    }
}

/// A model that is not a STEP or STL file, or is missing, keeps Start
/// disabled and says why.
#[test]
fn new_case_model_must_be_a_step_or_stl_file() {
    let place = tempfile::tempdir().unwrap();
    let text = place.path().join("notes.txt");
    std::fs::write(&text, "x").unwrap();
    for (model, said) in [
        (text, "STEP or STL"),
        (place.path().join("missing.step"), "not found"),
    ] {
        let mut app = Workspace {
            pending_blank: true,
            pending_model: model.to_string_lossy().into_owned(),
            pending_location: place.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        assert!(!app.selection_ready());
        assert!(app.pending_study_problem().unwrap().contains(said));
        app.accept_selection();
        assert!(app.selection_pending() && app.case.is_empty());
    }
}

/// Choose model… only fills the dialog's model; nothing is imported until
/// Start, and a result after the dialog closed imports as Import geometry.
#[test]
fn chosen_model_fills_the_dialog_until_start() {
    let mut app = Workspace {
        pending_blank: true,
        ..Default::default()
    };
    app.finish_geometry_pick(Ok(Some("part.step".into())));
    assert_eq!(app.pending_model, "part.step");
    assert!(app.geometry.is_empty(), "imported before Start");
    app.cancel_selection();
    assert!(app.pending_model.is_empty());
}
