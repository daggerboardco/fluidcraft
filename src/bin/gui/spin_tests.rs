//! Up and Down step a focused spin button, Page Up and Page Down by ten
//! steps, within its range and in its unit (#77), at 900×600 and 1280×800:
//! a Preferences number, the Solve settings' Ranks (each step a named
//! command), a unit field on Boundary conditions, the Edit scenario
//! environment dialog (Apply records the steps as one command), Wall
//! layers on Mesh and a solid's values in the Material Editor. The keys never reach the 3D view or the Design study
//! tree while a spin button has focus.
use super::commands::{self, EDIT_ENVIRONMENT, EDIT_SOLVE_SETTINGS};
use super::stage_layout_tests::{context, focus_label, frame_at, key, tab_to_at, SIZES};
use super::study_tree::Branch;
use super::*;
use egui::accesskit::{Action, ActionRequest, TreeId, TreeUpdate};
use egui::Key::{ArrowDown, ArrowUp, PageDown, PageUp};
use fluidcraft::internal_flow::Boundary;
use fluidcraft::units::{Quantity, Unit};

const NONE: egui::Modifiers = egui::Modifiers::NONE;

fn tree(output: egui::FullOutput) -> TreeUpdate {
    output.platform_output.accesskit_update.unwrap()
}

/// One frame with `k` pressed; the tree that frame published.
fn press(app: &mut Workspace, ctx: &egui::Context, size: egui::Vec2, k: egui::Key) -> TreeUpdate {
    tree(frame_at(app, ctx, size, vec![key(k, NONE)]))
}

/// The value the spin button named `name` publishes.
fn shown(tree: &TreeUpdate, name: &str) -> Option<f64> {
    tree.nodes
        .iter()
        .find(|(_, n)| n.label() == Some(name) && n.role() == egui::accesskit::Role::SpinButton)
        .and_then(|(_, n)| n.numeric_value())
}

/// The screen reader's Increment or Decrement on the spin button `name`.
fn reader(
    app: &mut Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    name: &str,
    action: Action,
) -> TreeUpdate {
    let target = tree(frame_at(app, ctx, size, vec![]))
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(name))
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("{size:?}: {name}"));
    let request = egui::Event::AccessKitActionRequest(ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: target,
        data: None,
    });
    tree(frame_at(app, ctx, size, vec![request]))
}

/// The camera, the page shown and the tree's selection: what an arrow key
/// that leaked to the 3D view or the Design study tree would change.
fn view_and_tree(app: &Workspace) -> (f64, f64, f32, egui::Vec2, Route, Option<Branch>) {
    (
        app.yaw,
        app.pitch,
        app.zoom,
        app.pan,
        app.route(),
        app.study_tree.selected,
    )
}

#[test]
fn up_and_down_step_a_preferences_number_and_page_keys_step_ten() {
    const NAME: &str = "Number of recent files";
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        frame_at(&mut app, &ctx, size, vec![]);
        app.open_preferences();
        assert!(tab_to_at(&mut app, &ctx, size, NAME), "{size:?}");
        assert_eq!(app.prefs.recent_limit, 12);
        for (k, want) in [
            (ArrowUp, 13),
            (ArrowUp, 14),
            (ArrowDown, 13),
            (PageUp, 23),
            (PageDown, 13),
        ] {
            press(&mut app, &ctx, size, k);
            assert_eq!(app.prefs.recent_limit, want, "{size:?}: {k:?}");
            // The reader is told the new value; focus stays on the field.
            let out = frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(focus_label(out.clone()).as_deref(), Some(NAME));
            assert_eq!(shown(&tree(out), NAME), Some(want as f64), "{size:?}");
        }
        // The screen reader's Increment and Decrement step it as Up and Down.
        reader(&mut app, &ctx, size, NAME, Action::Increment);
        assert_eq!(app.prefs.recent_limit, 14, "{size:?}: Increment");
        reader(&mut app, &ctx, size, NAME, Action::Decrement);
        assert_eq!(app.prefs.recent_limit, 13, "{size:?}: Decrement");
        // Never past either end (1..=50), not even for one frame.
        app.prefs.recent_limit = 45;
        frame_at(&mut app, &ctx, size, vec![]);
        for k in [PageUp, ArrowUp] {
            let t = press(&mut app, &ctx, size, k);
            assert_eq!(app.prefs.recent_limit, 50, "{size:?}: {k:?} at the top");
            assert!(shown(&t, NAME).is_none_or(|v| v <= 50.0), "{size:?}");
        }
        app.prefs.recent_limit = 2;
        frame_at(&mut app, &ctx, size, vec![]);
        for k in [ArrowDown, ArrowDown, PageDown] {
            let t = press(&mut app, &ctx, size, k);
            assert_eq!(app.prefs.recent_limit, 1, "{size:?}: {k:?} at the bottom");
            assert!(shown(&t, NAME).is_none_or(|v| v >= 1.0), "{size:?}");
        }
    }
}

#[test]
fn arrow_keys_step_ranks_and_each_step_is_a_named_command() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        app.navigate(Route::Setup(SOLVE));
        app.open_solve_dialog(crate::solve_dialog::SolveTab::Control, None);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(tab_to_at(&mut app, &ctx, size, "Ranks"), "{size:?}");
        let before = view_and_tree(&app);
        assert_eq!(app.ranks, 1);
        // At the bottom of 1..=256, Down changes nothing and records nothing.
        press(&mut app, &ctx, size, ArrowDown);
        assert_eq!(app.ranks, 1, "{size:?}");
        assert_eq!(app.history.undo_name(), None, "{size:?}");
        for (k, want, commands) in [
            (ArrowUp, 2, 1),
            (ArrowUp, 3, 2),
            (ArrowDown, 2, 3),
            (PageUp, 12, 4),
        ] {
            press(&mut app, &ctx, size, k);
            assert_eq!(app.ranks, want, "{size:?}: {k:?}");
            // Each step is its own Edit solve settings, at once, as a
            // value typed and committed is.
            assert_eq!(
                app.history.undo_names(),
                vec![EDIT_SOLVE_SETTINGS; commands],
                "{size:?}: {k:?}"
            );
        }
        let out = frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(focus_label(out.clone()).as_deref(), Some("Ranks"));
        assert_eq!(shown(&tree(out), "Ranks"), Some(12.0), "{size:?}");
        reader(&mut app, &ctx, size, "Ranks", Action::Increment);
        assert_eq!(app.ranks, 13, "{size:?}: Increment");
        assert_eq!(app.history.undo_names().len(), 5, "{size:?}");
        // The keys stayed on Ranks: the camera did not orbit and the tree
        // did not move.
        assert_eq!(view_and_tree(&app), before, "{size:?}");
        app.undo();
        assert_eq!(app.ranks, 12, "{size:?}: Undo takes back one step");
        assert_eq!(app.status, "Undo Edit solve settings. Ranks: 12.");
        // Never past the top.
        app.execute(EDIT_SOLVE_SETTINGS, commands::Change::Ranks(250));
        assert!(tab_to_at(&mut app, &ctx, size, "Ranks"), "{size:?}");
        press(&mut app, &ctx, size, PageUp);
        assert_eq!(app.ranks, 256, "{size:?}");
        press(&mut app, &ctx, size, ArrowUp);
        assert_eq!(app.ranks, 256, "{size:?}");
    }
}

#[test]
fn arrow_keys_step_a_unit_field_by_its_step_in_its_unit() {
    // The Velocity field of the Boundary condition dialog (#150).
    const NAME: &str = "Velocity";
    let speed = |app: &Workspace| match app.boundary_dialog.as_ref().unwrap().boundary {
        Boundary::VelocityInlet { speed, .. } => speed,
        _ => panic!("inlet"),
    };
    let set = |app: &mut Workspace, v: f64| {
        app.boundary_dialog.as_mut().unwrap().boundary = Boundary::velocity(v);
    };
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        app.domain.enabled = true;
        app.domain.setup.internal = Some(Default::default());
        app.navigate(Route::Setup(BOUNDARY_CONDITIONS));
        app.open_boundary_dialog(
            Some(crate::boundary_conditions::Subject::Region {
                original: Some("inlet".into()),
            }),
            None,
        );
        frame_at(&mut app, &ctx, size, vec![]);
        let name = format!("{NAME} [m/s]");
        assert!(tab_to_at(&mut app, &ctx, size, &name), "{size:?}");
        let before = view_and_tree(&app);
        assert_eq!(speed(&app), 0.1);
        // In m/s the field steps by 0.01 m/s, Page Up by 0.1 m/s.
        for (k, want) in [(ArrowUp, 0.11), (ArrowDown, 0.1), (PageUp, 0.2)] {
            press(&mut app, &ctx, size, k);
            assert!(
                (speed(&app) - want).abs() < 1e-12,
                "{size:?}: {k:?} {}",
                speed(&app)
            );
        }
        // Shown in mm/s, it steps by 10 mm/s.
        app.choose_field_unit(
            "inlet_speed:inlet",
            Quantity::Velocity,
            Unit::MillimetrePerSecond,
        );
        let name = format!("{NAME} [mm/s]");
        assert!(tab_to_at(&mut app, &ctx, size, &name), "{size:?}");
        press(&mut app, &ctx, size, ArrowUp);
        assert!(
            (speed(&app) - 0.21).abs() < 1e-12,
            "{size:?}: {}",
            speed(&app)
        );
        let t = tree(frame_at(&mut app, &ctx, size, vec![]));
        assert_eq!(shown(&t, &name), Some(210.0), "{size:?}");
        // Within 1e-4..=100 m/s.
        set(&mut app, 99.995);
        frame_at(&mut app, &ctx, size, vec![]);
        press(&mut app, &ctx, size, PageUp);
        assert_eq!(speed(&app), 100.0, "{size:?}");
        set(&mut app, 0.0001);
        frame_at(&mut app, &ctx, size, vec![]);
        press(&mut app, &ctx, size, ArrowDown);
        assert_eq!(speed(&app), 0.0001, "{size:?}");
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some(name.as_str())
        );
        assert_eq!(view_and_tree(&app), before, "{size:?}: no key leaked");
        // Stepping changes only the dialog: the setup changes on Apply.
        assert!(
            !app.history
                .undo_names()
                .contains(&commands::BOUNDARY_CONDITION),
            "{size:?}"
        );
    }
}

#[test]
fn arrow_keys_in_the_environment_dialog_step_its_value_and_apply_is_one_command() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        app.navigate(Route::Setup(PHYSICS));
        app.open_environment_dialog(None);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            tab_to_at(&mut app, &ctx, size, "Temperature [°C]"),
            "{size:?}"
        );
        let draft = |app: &Workspace| {
            app.environment_dialog
                .as_ref()
                .unwrap()
                .environment
                .temperature_k
        };
        // 20 °C steps by 0.1 °C, Page Down by 1 °C.
        for (k, want) in [(ArrowUp, 293.25), (ArrowUp, 293.35), (PageDown, 292.35)] {
            press(&mut app, &ctx, size, k);
            assert!(
                (draft(&app) - want).abs() < 1e-9,
                "{size:?}: {k:?} {}",
                draft(&app)
            );
        }
        // The dialog holds the value until Apply, as it does a typed one.
        assert_eq!(app.materials.environment.temperature_k, 293.15);
        assert_eq!(app.history.undo_name(), None, "{size:?}");
        let apply = (0..10).any(|_| {
            let at =
                focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref() == Some("Apply");
            if !at {
                frame_at(&mut app, &ctx, size, vec![key(egui::Key::Tab, NONE)]);
            }
            at
        });
        assert!(apply, "{size:?}: Apply");
        frame_at(&mut app, &ctx, size, vec![key(egui::Key::Enter, NONE)]);
        assert!((app.materials.environment.temperature_k - 292.35).abs() < 1e-9);
        assert_eq!(app.history.undo_names(), [EDIT_ENVIRONMENT], "{size:?}");
        // In °F it steps by 0.1 °F; never below absolute zero.
        app.choose_field_unit("temperature", Quantity::Temperature, Unit::Fahrenheit);
        assert!(
            tab_to_at(&mut app, &ctx, size, "Temperature [°F]"),
            "{size:?}"
        );
        let from = draft(&app);
        press(&mut app, &ctx, size, ArrowUp);
        assert!(
            (draft(&app) - from - 0.1 / 1.8).abs() < 1e-6,
            "{size:?}: {}",
            draft(&app) - from
        );
        app.environment_dialog
            .as_mut()
            .unwrap()
            .environment
            .temperature_k = 0.0;
        frame_at(&mut app, &ctx, size, vec![]);
        press(&mut app, &ctx, size, ArrowDown);
        assert_eq!(draft(&app), 0.0, "{size:?}");
    }
}

#[test]
fn arrow_keys_step_wall_layers_within_its_range() {
    // Number of layers in Mesh sizes… (#152), 1 to 20.
    let layers = |app: &Workspace| {
        (app.mesh_dialog.as_ref().unwrap().draft.internal.as_ref())
            .unwrap()
            .wall_layers
    };
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace {
            home_page: false,
            ..Default::default()
        };
        app.domain.enabled = true;
        app.domain.set_internal(true);
        app.domain.setup.internal = Some(Default::default());
        app.navigate(Route::Setup(MESH));
        app.open_mesh_dialog(None);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(
            tab_to_at(&mut app, &ctx, size, "Number of layers"),
            "{size:?}"
        );
        let before = view_and_tree(&app);
        assert_eq!(layers(&app), 3);
        for (k, want) in [
            (ArrowUp, 4),
            (ArrowDown, 3),
            (PageUp, 13),
            (PageUp, 20),
            (ArrowUp, 20),
            (PageDown, 10),
            (PageDown, 1),
            (ArrowDown, 1),
        ] {
            press(&mut app, &ctx, size, k);
            assert_eq!(layers(&app), want, "{size:?}: {k:?}");
        }
        assert_eq!(view_and_tree(&app), before, "{size:?}: no key leaked");
    }
}

/// No accessibility id changes kind from one Setup branch to another, so a
/// spin button never reuses the id of a button or label. egui's automatic
/// ids go by position: Ranks on Solve had the id of the Geometry panel's
/// Import geometry… button, and Orca, which keeps the kind of object it
/// first saw under an id, read no value on it and spoke no step (#77).
#[test]
fn no_accessibility_id_changes_kind_between_setup_branches() {
    for internal in [false, true] {
        for size in SIZES {
            let ctx = context();
            let mut app = Workspace {
                home_page: false,
                ..Default::default()
            };
            app.domain.enabled = true;
            if internal {
                app.domain.setup.internal = Some(Default::default());
            }
            let mut seen = std::collections::BTreeMap::new();
            let mut spins = std::collections::BTreeSet::new();
            for branch in [GEOMETRY, PHYSICS, BOUNDARY_CONDITIONS, MESH, SOLVE] {
                app.navigate(Route::Setup(branch));
                for _ in 0..2 {
                    frame_at(&mut app, &ctx, size, vec![]);
                }
                for (id, node) in tree(frame_at(&mut app, &ctx, size, vec![])).nodes {
                    let role = node.role();
                    if role == egui::accesskit::Role::SpinButton {
                        spins.insert(id);
                    }
                    seen.entry(id).or_insert_with(Vec::new).push((
                        branch,
                        role,
                        node.label().map(str::to_owned),
                    ));
                }
            }
            // No branch draws a spin button outside a dialog any more (the
            // boundary values are in the Boundary condition dialog since
            // #150, the mesh's in Mesh sizes… since #152, Ranks in the
            // Solve dialog since #153); the kinds are still checked.
            let _ = &spins;
            // No node, of any kind, changes kind from one branch to another.
            for (id, kinds) in &seen {
                assert!(
                    kinds.iter().all(|(_, role, _)| *role == kinds[0].1),
                    "{size:?} internal {internal}: {id:?} {kinds:?}"
                );
            }
            for id in spins {
                let kinds = &seen[&id];
                assert!(
                    kinds
                        .iter()
                        .all(|(_, role, _)| *role == egui::accesskit::Role::SpinButton),
                    "{size:?} internal {internal}: {kinds:?}"
                );
            }
        }
    }
}

/// Help → Keyboard shortcuts lists the keys of a focused number field, and
/// the longer list still fits the window's height with Close on screen. (At
/// 900×600 the keys column already started past the window's right half,
/// set by the longest action, so its longer texts run off the right edge;
/// that is not checked here.)
#[test]
fn keyboard_shortcuts_list_the_number_field_keys_and_fit() {
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        frame_at(&mut app, &ctx, size, vec![]);
        app.run_menu_command(super::menu_bar::MenuCommand::Shortcuts, &ctx);
        frame_at(&mut app, &ctx, size, vec![]);
        let out = frame_at(&mut app, &ctx, size, vec![]);
        let ppp = f64::from(out.pixels_per_point);
        let t = tree(out);
        let bounds = |name: &str| {
            t.nodes
                .iter()
                .find(|(_, n)| n.label() == Some(name) || n.value() == Some(name))
                .and_then(|(_, n)| n.bounds())
                .unwrap_or_else(|| panic!("{size:?}: {name}"))
        };
        for name in ["Focused number field", "Close"] {
            let b = bounds(name);
            assert!(
                b.x0 >= 0.0
                    && b.y0 >= 0.0
                    && b.x1 / ppp <= f64::from(size.x)
                    && b.y1 / ppp <= f64::from(size.y),
                "{size:?}: {name} at {b:?}"
            );
        }
        let keys = bounds("Up, Down step it; Page Up, Page Down by ten steps");
        assert!(keys.y1 / ppp <= f64::from(size.y), "{size:?}: {keys:?}");
    }
}

/// The solid's Thermal conductivity and Specific heat in the Material
/// Editor (#114) step as every other number field: Up and Down by their
/// step, Page Up and Page Down by ten, the screen reader's Increment and
/// Decrement by one, never below zero.
#[test]
fn arrow_keys_step_a_solids_conductivity_and_specific_heat_in_the_material_editor() {
    use fluidcraft::my_materials::{Draft, Properties};
    fn values(app: &Workspace) -> (f64, f64) {
        match &app.material_editor.as_ref().unwrap().draft.properties {
            Properties::Solid {
                conductivity_w_m_k,
                specific_heat_j_kg_k,
                ..
            } => (conductivity_w_m_k.unwrap(), specific_heat_j_kg_k.unwrap()),
            other => panic!("{other:?}"),
        }
    }
    const CONDUCTIVITY: &str = "Thermal conductivity [W/(m·K)]";
    const SPECIFIC_HEAT: &str = "Specific heat [J/(kg·K)]";
    for size in SIZES {
        let ctx = context();
        let mut app = Workspace::default();
        frame_at(&mut app, &ctx, size, vec![]);
        app.material_editor = Some(material_editor::MaterialEditor::new(
            Draft {
                name: "Test solid".into(),
                properties: Properties::Solid {
                    density_kg_m3: 7900.0,
                    conductivity_w_m_k: Some(16.0),
                    specific_heat_j_kg_k: Some(500.0),
                },
            },
            None,
        ));
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(tab_to_at(&mut app, &ctx, size, CONDUCTIVITY), "{size:?}");
        for (k, want) in [
            (ArrowUp, 16.1),
            (ArrowDown, 16.0),
            (PageUp, 17.0),
            (PageDown, 16.0),
        ] {
            press(&mut app, &ctx, size, k);
            assert_eq!(values(&app).0, want, "{size:?}: {k:?}");
            let out = frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(focus_label(out.clone()).as_deref(), Some(CONDUCTIVITY));
            assert_eq!(shown(&tree(out), CONDUCTIVITY), Some(want), "{size:?}");
        }
        reader(&mut app, &ctx, size, CONDUCTIVITY, Action::Increment);
        assert_eq!(values(&app).0, 16.1, "{size:?}: Increment");
        reader(&mut app, &ctx, size, CONDUCTIVITY, Action::Decrement);
        assert_eq!(values(&app).0, 16.0, "{size:?}: Decrement");
        assert!(tab_to_at(&mut app, &ctx, size, SPECIFIC_HEAT), "{size:?}");
        press(&mut app, &ctx, size, PageUp);
        assert_eq!(values(&app).1, 501.0, "{size:?}: Page Up");
        // Never below zero.
        if let Some(editor) = app.material_editor.as_mut() {
            if let Properties::Solid {
                specific_heat_j_kg_k,
                ..
            } = &mut editor.draft.properties
            {
                *specific_heat_j_kg_k = Some(0.3);
            }
        }
        frame_at(&mut app, &ctx, size, vec![]);
        for k in [PageDown, ArrowDown] {
            let t = press(&mut app, &ctx, size, k);
            assert_eq!(values(&app).1, 0.0, "{size:?}: {k:?} at zero");
            assert!(
                shown(&t, SPECIFIC_HEAT).is_none_or(|v| v >= 0.0),
                "{size:?}"
            );
        }
    }
}
