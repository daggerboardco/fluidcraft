use super::*;
#[cfg(feature = "gui-tests")]
use fluidcraft::test_mesh::{self, Style};

/// A loaded 4×1×2 grid with |U| = cell index, for views that skip the files.
/// The grid is metre-sized, so the view shows a model in metres.
fn loaded(case: &str) -> View {
    loaded_in(case, LengthUnit::Metre)
}
/// [`loaded`], showing lengths in `unit`.
fn loaded_in(case: &str, unit: LengthUnit) -> View {
    let mut view = View::default();
    view.set_length(unit);
    view.synchronize(&egui::Context::default(), case, false);
    let mesh = Arc::new(grid());
    let cells = mesh.cells;
    view.loaded(Ok((
        mesh,
        Arc::new(Field {
            source: case.into(),
            time: "1".into(),
            name: "U".into(),
            vector: true,
            dimensions: [0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0],
            values: (0..cells).map(|c| c as f64).collect(),
            range: [0.0, cells as f64 - 1.0],
            density_kg_m3: None,
            density_error: None,
        }),
    )));
    view.time = "1".into();
    view.times = vec!["0".into(), "1".into()];
    view.fields = vec!["U".into(), "p".into()];
    view.synchronize(&egui::Context::default(), case, false);
    view
}
/// Unit cubes along x (4) and z (2); inlet at x = 0, outlet at x = 4, walls.
fn grid() -> Mesh {
    let (nx, nz) = (4usize, 2usize);
    let id = |i: usize, j: usize, k: usize| (i + (nx + 1) * (j + 2 * k)) as u32;
    let cell = |i: usize, k: usize| (i + nx * k) as u32;
    let mut points = Vec::new();
    for k in 0..=nz {
        for j in 0..2 {
            for i in 0..=nx {
                points.push([i as f64, j as f64, k as f64]);
            }
        }
    }
    let x = |i, k| vec![id(i, 0, k), id(i, 1, k), id(i, 1, k + 1), id(i, 0, k + 1)];
    let y = |i, j, k| {
        vec![
            id(i, j, k),
            id(i, j, k + 1),
            id(i + 1, j, k + 1),
            id(i + 1, j, k),
        ]
    };
    let z = |i, k| vec![id(i, 0, k), id(i + 1, 0, k), id(i + 1, 1, k), id(i, 1, k)];
    let (mut faces, mut owner, mut neighbour) = (Vec::new(), Vec::new(), Vec::new());
    for k in 0..nz {
        for i in 0..nx {
            if i + 1 < nx {
                faces.push(x(i + 1, k));
                owner.push(cell(i, k));
                neighbour.push(cell(i + 1, k));
            }
            if k + 1 < nz {
                faces.push(z(i, k + 1));
                owner.push(cell(i, k));
                neighbour.push(cell(i, k + 1));
            }
        }
    }
    let mut patches = Vec::new();
    let mut patch = |name: &str, kind, list: Vec<(Vec<u32>, u32)>| {
        patches.push(fields::Patch {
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
    patch(
        "inlet",
        PatchKind::Inlet,
        (0..nz).map(|k| (x(0, k), cell(0, k))).collect(),
    );
    patch(
        "outlet",
        PatchKind::Outlet,
        (0..nz).map(|k| (x(nx, k), cell(nx - 1, k))).collect(),
    );
    let mut walls = Vec::new();
    for i in 0..nx {
        for k in 0..nz {
            walls.push((y(i, 0, k), cell(i, k)));
            walls.push((y(i, 1, k), cell(i, k)));
        }
        walls.push((z(i, 0), cell(i, 0)));
        walls.push((z(i, nz), cell(i, nz - 1)));
    }
    patch("walls", PatchKind::Wall, walls);
    let mut offsets = vec![0];
    let mut labels = Vec::new();
    for f in &faces {
        labels.extend_from_slice(f);
        offsets.push(labels.len() as u32);
    }
    Mesh {
        source: Default::default(),
        points,
        faces: fields::Faces { offsets, labels },
        owner,
        neighbour,
        cells: nx * nz,
        patches,
        bounds: [[0.0; 3], [nx as f64, 1.0, nz as f64]],
        binary: false,
        compressed: false,
    }
}
#[cfg(feature = "gui-tests")]
fn wait(view: &mut View, ctx: &egui::Context, case: &str) {
    for _ in 0..2000 {
        view.synchronize(ctx, case, false);
        if view.loading.is_none() && !view.cutting() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("load did not finish");
}

/// The scene of one slice, its range its own.
fn one_slice_scene(mesh: &Mesh, section: &Section, field: &Field, boundary: Boundary) -> Scene {
    scene_with(mesh, section, field, boundary, &Colouring::default())
}

/// [`one_slice_scene`], coloured and labelled by `colouring` (#328, #329).
fn scene_with(
    mesh: &Mesh,
    section: &Section,
    field: &Field,
    boundary: Boundary,
    colouring: &Colouring,
) -> Scene {
    let key = SceneKey {
        sections: vec![],
        field: 0,
        boundary,
        range: None,
        user_range: None,
        colouring: *colouring,
    };
    let range = scene_range(mesh, &[(0, section)], None, field, boundary);
    build_scene(
        mesh,
        &[(0, section)],
        range,
        field,
        boundary,
        key,
        colouring,
    )
}

#[test]
fn loading_chooses_the_default_plane_and_summarises_it() {
    let view = loaded("saved-case");
    // Extents 4 × 1 × 2: the y-normal plane through the middle.
    assert_eq!(view.plane(), Some((Axis::Y, 0.5)));
    let section = view.section().expect("section computed");
    assert_eq!(section.cell_count(), 8);
    assert_eq!(
        view.summary_text(),
        "Plane 1: Y = 0.5000 m, |U| at time 1: min 0 m/s, max 7.000 m/s, area-weighted mean 3.500 m/s, over 8 cells"
    );
    assert_eq!(view.status, view.summary_text(), "the summary is announced");
    assert_eq!((view.yaw, view.pitch), orientation(Axis::Y));
}

#[test]
fn moving_the_plane_recuts_and_reports_a_miss() {
    let mut view = loaded("saved-case");
    let ctx = egui::Context::default();
    view.set_plane(Axis::X, 0.5);
    view.synchronize(&ctx, "saved-case", false);
    let s = view.section().unwrap();
    assert_eq!(s.plane, Some(Plane::axis(Axis::X, 0.5)));
    assert_eq!(s.cell_count(), 2);
    assert!(
        view.summary_text().contains("min 0 m/s, max 4.000 m/s"),
        "{}",
        view.summary_text()
    );
    view.set_plane(Axis::Z, 9.0);
    view.synchronize(&ctx, "saved-case", false);
    assert_eq!(
        view.summary_text(),
        "Plane 1: Z = 9.000 m. Doesn't cut the fluid at this offset"
    );
}

#[test]
fn scene_colours_the_section_and_shows_boundary_patches() {
    let view = loaded("saved-case");
    let (mesh, section, field) = (
        view.mesh.clone().unwrap(),
        view.section().unwrap(),
        view.data.clone().unwrap(),
    );
    let with = one_slice_scene(&mesh, &section, &field, Boundary::Kind);
    let without = one_slice_scene(&mesh, &section, &field, Boundary::Off);
    // Eight square cells, fanned from the centroid: four triangles each.
    assert_eq!(without.triangles.len(), 32);
    let boundary_faces: usize = mesh.patches.iter().map(|p| p.len).sum();
    assert_eq!(with.triangles.len(), 32 + 2 * boundary_faces);
    assert_eq!(without.range, [0.0, 7.0]);
    assert_eq!(with.range_label, "visible planes range");
    assert!(without.colors.contains(&color(0.0)) && without.colors.contains(&color(1.0)));
    assert!(with.colors.contains(&patch_color(PatchKind::Inlet)));
    assert!(with.colors.contains(&patch_color(PatchKind::Outlet)));
    assert!(with.colors.contains(&patch_color(PatchKind::Wall)));
    assert!(
        patch_color(PatchKind::Wall).a() < 64,
        "walls are translucent"
    );
    let projected = project(
        &with,
        Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0)),
        (0.3, 0.2, 0.0),
        1.0,
        egui::Vec2::ZERO,
    );
    assert_eq!(projected.indices.len(), with.triangles.len() * 3);
    assert!(projected.vertices.iter().all(|v| Rect::from_min_size(
        pos2(0.0, 0.0),
        vec2(400.0, 300.0)
    )
    .contains(v.pos)));
}

/// #328: Levels colours the applied range in discrete gradations — the
/// values of one band share a colour, values of different bands differ —
/// where Continuous colours every value its own step of the spectrum.
#[test]
fn levels_colour_the_range_in_discrete_gradations() {
    let view = loaded("saved-case");
    let (mesh, section, field) = (
        view.mesh.clone().unwrap(),
        view.section().unwrap(),
        view.data.clone().unwrap(),
    );
    // Four bands over the range 0..7: the cell values 0..7 fall in bands
    // 0,0,1,1,2,2,3,3.
    let levels = Colouring {
        levels: true,
        max_labels: 4,
        ..Default::default()
    };
    let scene = scene_with(&mesh, &section, &field, Boundary::Off, &levels);
    // One colour per drawn cell polygon: its centroid vertex.
    let cells: Vec<Color32> = scene.colors.iter().step_by(5).copied().collect();
    assert_eq!(cells.len(), 8, "eight cells, one colour each");
    assert_eq!(cells[0], cells[1], "one band, one colour");
    assert_eq!(cells[2], cells[3]);
    assert_ne!(cells[0], cells[2], "different bands, different colours");
    // Continuous: every value its own step.
    let smooth = one_slice_scene(&mesh, &section, &field, Boundary::Off);
    let cells: Vec<Color32> = smooth.colors.iter().step_by(5).copied().collect();
    for pair in cells.windows(2) {
        assert_ne!(pair[0], pair[1], "Continuous keeps the gradations apart");
    }
}

/// #328: the colour options recolour the scene: Inverted reverses the
/// spectrum, the grey ramps go black to white and back.
#[test]
fn colour_options_change_the_scene_colours() {
    let view = loaded("saved-case");
    let (mesh, section, field) = (
        view.mesh.clone().unwrap(),
        view.section().unwrap(),
        view.data.clone().unwrap(),
    );
    let normal = one_slice_scene(&mesh, &section, &field, Boundary::Off);
    assert_eq!(
        normal.colors[0],
        color(0.0),
        "the lowest value is the dark end"
    );
    let inverted = scene_with(
        &mesh,
        &section,
        &field,
        Boundary::Off,
        &Colouring {
            color: ColorOption::Inverted,
            ..Default::default()
        },
    );
    assert_eq!(
        inverted.colors[0],
        color(1.0),
        "Inverted reverses the spectrum"
    );
    let grey = scene_with(
        &mesh,
        &section,
        &field,
        Boundary::Off,
        &Colouring {
            color: ColorOption::BlackToWhite,
            ..Default::default()
        },
    );
    assert_eq!(
        grey.colors[0],
        Color32::from_gray(0),
        "black at the low end"
    );
    assert_eq!(
        *grey.colors.last().unwrap(),
        Color32::from_gray(255),
        "white at the high end"
    );
}

/// #328: the Contours toggle draws a line on each edge shared by cells of
/// differing gradations, and nothing without it.
#[test]
fn contours_line_the_edges_between_differing_gradations() {
    let view = loaded("saved-case");
    let (mesh, section, field) = (
        view.mesh.clone().unwrap(),
        view.section().unwrap(),
        view.data.clone().unwrap(),
    );
    let on = scene_with(
        &mesh,
        &section,
        &field,
        Boundary::Off,
        &Colouring {
            levels: true,
            max_labels: 4,
            contours: true,
            ..Default::default()
        },
    );
    assert!(
        !on.contours.is_empty(),
        "the gradation boundaries are lined"
    );
    assert!(
        on.contours.iter().all(|[a, b]| a != b),
        "every contour line has length"
    );
    let off = scene_with(
        &mesh,
        &section,
        &field,
        Boundary::Off,
        &Colouring {
            levels: true,
            max_labels: 4,
            ..Default::default()
        },
    );
    assert!(off.contours.is_empty(), "no lines without the toggle");
}

/// #328, #329: the legend's labels auto-adjust to the bar's height at the
/// setting's pixel spacing and never exceed Max labels; Levels labels the
/// gradation boundaries; the decimal-places setting formats them.
#[test]
fn legend_labels_auto_adjust_and_respect_the_settings() {
    let plain = Colouring::default();
    // A 200 px bar at 24 px spacing fits eight labels.
    let ts = plain.label_ts(200.0);
    assert_eq!(ts.len(), 8);
    assert_eq!(*ts.first().unwrap(), 0.0);
    assert_eq!(*ts.last().unwrap(), 1.0);
    // A tighter spacing asks for more; Max labels caps it.
    let tight = Colouring {
        min_pixels: 8,
        ..Default::default()
    };
    assert_eq!(tight.label_ts(200.0).len(), 8);
    // A coarse spacing asks for fewer; both ends stay.
    let loose = Colouring {
        min_pixels: 100,
        ..Default::default()
    };
    assert_eq!(loose.label_ts(200.0), vec![0.0, 1.0]);
    // Levels labels the gradation boundaries, both ends kept.
    let levels = Colouring {
        levels: true,
        max_labels: 4,
        ..Default::default()
    };
    assert_eq!(levels.label_ts(200.0), vec![0.0, 0.25, 0.75, 1.0]);
    // The decimal places format a label in the legend's unit.
    assert_eq!(levels.format_label([0.0, 10.0], 0.5), "5.00");
    let whole = Colouring {
        decimals: 0,
        ..Default::default()
    };
    assert_eq!(whole.format_label([0.0, 10.0], 0.3), "3");
}

/// #328, #329: the groups' Reset buttons restore the default colouring
/// and the default label settings, each leaving the other group alone.
#[test]
fn the_group_resets_restore_the_defaults() {
    let mut opts = options::LegendOptions::default();
    opts.colouring.levels = true;
    opts.colouring.max_labels = 20;
    opts.colouring.color = ColorOption::WhiteToBlack;
    opts.colouring.contours = true;
    opts.colouring.min_pixels = 80;
    opts.colouring.decimals = 7;
    opts.reset_colours();
    assert!(
        !opts.colouring.levels
            && opts.colouring.max_labels == Colouring::default().max_labels
            && opts.colouring.color == ColorOption::Normal
            && !opts.colouring.contours,
        "the colouring group is back to its defaults"
    );
    assert_eq!(
        (opts.colouring.min_pixels, opts.colouring.decimals),
        (80, 7),
        "the label format group is left alone"
    );
    opts.reset_labels();
    assert_eq!(
        (opts.colouring.min_pixels, opts.colouring.decimals),
        (
            Colouring::default().min_pixels,
            Colouring::default().decimals
        ),
        "the label format group is back to its defaults"
    );
}

#[test]
fn numbers_keep_four_significant_figures() {
    assert_eq!(number(0.0), "0");
    assert_eq!(number(0.18491), "0.1849");
    assert_eq!(number(12.5), "12.50");
    assert_eq!(number(-2.5e-5), "-2.500e-5");
    assert_eq!(number(1.2e6), "1.200e6");
}

#[cfg(feature = "gui-tests")]
#[test]
fn files_load_off_the_ui_thread_with_progress_and_announcement() {
    let root = crate::test_dirs::tempdir().unwrap();
    let mesh = test_mesh::grid([6, 2, 3], [0.0; 3], [3.0, 0.5, 1.5]);
    test_mesh::write_mesh(root.path(), &mesh, Style::Binary { label64: false }, true);
    let u: Vec<[f64; 3]> = (0..mesh.cells).map(|c| [0.0, 0.0, c as f64]).collect();
    test_mesh::write_field(root.path(), "0", "U", Style::Ascii, false, &[], &u);
    test_mesh::write_field(root.path(), "2", "U", Style::Ascii, false, &[], &u);
    test_mesh::write_field(
        root.path(),
        "2",
        "p",
        Style::Ascii,
        false,
        &vec![1.0; mesh.cells],
        &[],
    );
    let case = root.path().to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    let mut view = View::default();
    view.synchronize(&ctx, &case, false);
    view.discover(&case);
    assert_eq!(view.status, "Found 2 saved times; selected 2");
    assert_eq!(view.fields, ["U", "p"]);
    assert_eq!(view.field, "U");
    view.load(&ctx, &case);
    assert!(view.loading.is_some());
    assert_eq!(view.status, "Loading U at time 2…");
    wait(&mut view, &ctx, &case);
    assert!(view.error.is_empty(), "{}", view.error);
    assert_eq!(view.data.as_ref().unwrap().label(), "|U|");
    assert_eq!(view.plane(), Some((Axis::Y, 0.25)));
    assert!(view
        .summary_text()
        .starts_with("Plane 1: Y = 250.0 mm, |U| at time 2: min 0 m/s, max 29.00 m/s"));
    assert_eq!(view.status, view.summary_text());
    // A second field reuses the loaded mesh.
    let mesh = view.mesh.clone().unwrap();
    view.field = "p".into();
    view.load(&ctx, &case);
    wait(&mut view, &ctx, &case);
    assert!(Arc::ptr_eq(view.mesh.as_ref().unwrap(), &mesh));
    assert!(
        view.summary_text()
            .contains("p (kinematic) at time 2: min 1.000 m²/s²"),
        "{}",
        view.summary_text()
    );
}

/// #171: the solver's kinematic p is shown as static gage pressure p × ρ,
/// with the density of the case's material snapshot, in a pressure unit the
/// legend can change; a case without a snapshot shows p in m²/s², labelled
/// kinematic.
#[cfg(feature = "gui-tests")]
#[test]
fn the_solvers_pressure_is_shown_as_gage_pressure_in_a_pressure_unit() {
    use fluidcraft::units::{Phase, Quantity, TemperatureUnit, Unit, UnitSystem, Units};
    let root = crate::test_dirs::tempdir().unwrap();
    let mesh = test_mesh::grid([2, 2, 2], [0.0; 3], [1.0; 3]);
    test_mesh::write_mesh(root.path(), &mesh, Style::Ascii, false);
    let kinematic: Vec<f64> = (0..8).map(|c| c as f64 * 0.25).collect();
    test_mesh::write_field(root.path(), "1", "p", Style::Ascii, false, &kinematic, &[]);
    let case = root.path().to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    let load = |view: &mut View| {
        view.synchronize(&ctx, &case, false);
        view.discover(&case);
        view.field = "p".into();
        view.load(&ctx, &case);
        wait(view, &ctx, &case);
    };
    // No material snapshot: kinematic, m²/s², no unit choice.
    let mut view = View::default();
    load(&mut view);
    let field = view.data.clone().expect("loaded");
    assert_eq!(field.label(), "p (kinematic)");
    assert_eq!(view.legend_unit(), None);
    assert_eq!(field.values, kinematic);
    assert!(pressure_note(&field, &view.units)
        .unwrap()
        .contains("kinematic pressure"));
    // A snapshot that cannot be read is not taken for "no fluid": p stays
    // kinematic and the note says the density could not be read, and why.
    std::fs::write(root.path().join("fluidcraft-material.json"), "{}").unwrap();
    let mut view = View::default();
    load(&mut view);
    let field = view.data.clone().expect("loaded");
    assert_eq!(field.label(), "p (kinematic)");
    assert_eq!(field.values, kinematic);
    let note = pressure_note(&field, &view.units).unwrap();
    assert!(
        note.contains("could not be read") && note.contains("has no density"),
        "{note}"
    );
    assert!(!note.contains("has no fluid"), "{note}");
    std::fs::remove_file(root.path().join("fluidcraft-material.json")).unwrap();
    // With the case's water snapshot: × its density, in Pa.
    let water = fluidcraft::materials::builtin("water")
        .unwrap()
        .evaluate_clamped(293.15)
        .unwrap();
    fluidcraft::materials::write_case(root.path(), &water).unwrap();
    let mut view = View::default();
    load(&mut view);
    let field = view.data.clone().expect("loaded");
    let rho = water.density_kg_m3;
    assert_eq!(field.label(), "p (gage)");
    let expected: Vec<f64> = kinematic.iter().map(|k| k * rho).collect();
    assert_eq!(field.values, expected);
    assert_eq!(view.legend_unit(), Some((Quantity::Pressure, Unit::Pascal)));
    let note = pressure_note(&field, &view.units).unwrap();
    assert!(
        note.contains("relative to the Environment pressure") && note.contains("kg/m³"),
        "{note}"
    );
    assert!(
        view.summary_text().contains("p (gage) at time 1"),
        "{}",
        view.summary_text()
    );
    assert!(
        view.summary_text().contains(" Pa"),
        "{}",
        view.summary_text()
    );
    // The legend's unit selector: psi, and the foot system's liquid default.
    view.set_legend_unit(Quantity::Pressure, Unit::Psi);
    assert_eq!(view.legend_unit(), Some((Quantity::Pressure, Unit::Psi)));
    let mut foot = View::default();
    foot.set_units(&Units::of(
        UnitSystem::Foot,
        Phase::Liquid,
        TemperatureUnit::Fahrenheit,
    ));
    load(&mut foot);
    assert_eq!(foot.legend_unit(), Some((Quantity::Pressure, Unit::Psi)));
}

#[cfg(feature = "gui-tests")]
#[test]
fn cancel_loading_stops_the_worker_and_is_announced() {
    let root = crate::test_dirs::tempdir().unwrap();
    let mesh = test_mesh::grid([2, 2, 2], [0.0; 3], [1.0; 3]);
    test_mesh::write_mesh(root.path(), &mesh, Style::Ascii, false);
    test_mesh::write_field(root.path(), "1", "p", Style::Ascii, false, &[0.0; 8], &[]);
    let case = root.path().to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    let mut view = View::default();
    view.synchronize(&ctx, &case, false);
    view.discover(&case);
    view.load(&ctx, &case);
    let progress = view.loading.as_ref().unwrap().progress.clone();
    view.cancel_loading();
    assert!(progress.cancelled(), "the worker sees the cancellation");
    assert!(view.loading.is_none() && view.data.is_none());
    assert_eq!(view.status, "Loading cancelled");
    // A busy case also cancels a running load.
    view.load(&ctx, &case);
    let progress = view.loading.as_ref().unwrap().progress.clone();
    view.synchronize(&ctx, &case, true);
    assert!(progress.cancelled());
}

#[cfg(feature = "gui-tests")]
#[test]
fn results_controls_bind_retained_case_not_active_setup() {
    let ctx = crate::text::test_context();
    let retained = crate::test_dirs::tempdir().unwrap();
    let mut app = super::super::Workspace {
        stage: 5,
        case: "mutable-case".into(),
        ..Default::default()
    };
    app.simulations.results = Some(retained);
    app.simulations.source = "Simulation 7".into();
    let expected = app.result_case().to_owned();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.editor(ui));
    output.textures_delta.clear();
    assert_eq!(app.fields.case, expected);
}

#[cfg(feature = "gui-tests")]
pub(super) fn named(
    tree: &egui::accesskit::TreeUpdate,
    node: &egui::accesskit::Node,
    name: &str,
) -> bool {
    node.label()
        .is_some_and(|l| l == name || l.starts_with(&format!("{name}: ")))
        || node.labelled_by().iter().any(|id| {
            tree.nodes.iter().any(|(other, label)| {
                other == id
                    && (label.value() == Some(name)
                        || label.label() == Some(name)
                        || label.children().iter().any(|child| {
                            tree.nodes
                                .iter()
                                .any(|(other, text)| other == child && text.value() == Some(name))
                        }))
            })
        })
}

#[cfg(feature = "gui-tests")]
#[test]
fn results_controls_expose_accessible_names_and_summary() {
    use egui::accesskit::{Action, Role};
    let ctx = crate::text::test_context();
    ctx.enable_accesskit();
    let mut view = loaded("saved-case");
    for _ in 0..2 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1280.0, 800.0),
                )),
                ..Default::default()
            },
            |ui| {
                view.controls(ui, "saved-case", false, false);
                view.show(ui, "saved-case");
            },
        );
        output.textures_delta.clear();
        let tree = output.platform_output.accesskit_update.unwrap();
        for name in [
            "Discover saved times",
            "Saved time",
            "Field",
            "Show boundary surfaces",
        ] {
            assert!(
                tree.nodes.iter().any(
                    |(_, node)| named(&tree, node, name) && node.supports_action(Action::Focus)
                ),
                "missing focusable {name}: {:?}",
                tree.nodes
            );
        }
        assert!(tree.nodes.iter().any(|(_, n)| named(&tree, n, "Field")
            && n.role() == Role::ComboBox
            && n.value() == Some("U")));
        // The saved time (#327): the latest saved time shows as "Last".
        assert!(tree.nodes.iter().any(|(_, n)| named(&tree, n, "Saved time")
            && n.role() == Role::ComboBox
            && n.value() == Some("Last")));
        // The text summary is in the tree, and announced politely.
        let summary = view.summary_text().clone();
        assert!(summary.contains("area-weighted mean"));
        assert!(tree.nodes.iter().any(|(_, n)| n.role() == Role::Status
            && n.live() == Some(egui::accesskit::Live::Polite)
            && n.label() == Some(summary.as_str())));
    }
}

/// The Results tools' strip under the Ribbon (#326, #327): the Planes
/// tool's slice controls, and while the Global tool is open its
/// whole-model picks. The task pane holds neither.
#[cfg(feature = "gui-tests")]
#[test]
fn the_results_strip_holds_the_tool_controls() {
    use egui::accesskit::{Action, Role};
    let ctx = crate::text::test_context();
    ctx.enable_accesskit();
    let screen = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            vec2(1280.0, 800.0),
        )),
        ..Default::default()
    };
    // The Planes tool: the slice chooser and the selected slice's controls.
    let mut view = loaded("saved-case");
    let mut output = ctx.run_ui(screen(), |ui| view.planes_strip(ui, false));
    output.textures_delta.clear();
    let tree = output.platform_output.accesskit_update.unwrap();
    for name in [
        "Selected plane",
        "Show Plane 1",
        "Plane normal",
        "Plane offset [m]",
        "Default plane",
        "Remove Plane 1",
    ] {
        assert!(
            tree.nodes
                .iter()
                .any(|(_, node)| named(&tree, node, name) && node.supports_action(Action::Focus)),
            "missing focusable {name}: {:?}",
            tree.nodes
        );
    }
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| named(&tree, n, "Plane normal") && n.value() == Some("Y")));
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| named(&tree, n, "Plane offset [m]")
            && n.role() == Role::Slider
            && n.numeric_value() == Some(0.5)));
    // While the Global tool is open, its whole-model picks take the strip.
    let mut view = loaded("saved-case");
    view.open_global();
    let mut output = ctx.run_ui(screen(), |ui| {
        view.results_strip(ui, "saved-case", false, false)
    });
    output.textures_delta.clear();
    let tree = output.platform_output.accesskit_update.unwrap();
    assert!(
        tree.nodes
            .iter()
            .any(|(_, n)| n.label() == Some("Whole-model result selection.")
                || n.value() == Some("Whole-model result selection.")),
        "the strip says what it selects: {:?}",
        tree.nodes
    );
    for name in ["Result quantity", "Saved time"] {
        assert!(
            tree.nodes
                .iter()
                .any(|(_, node)| named(&tree, node, name) && node.supports_action(Action::Focus)),
            "missing focusable {name}: {:?}",
            tree.nodes
        );
    }
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| named(&tree, n, "Result quantity")
            && n.role() == Role::ComboBox
            && n.value() == Some("U")));
    assert!(tree.nodes.iter().any(|(_, n)| named(&tree, n, "Saved time")
        && n.role() == Role::ComboBox
        && n.value() == Some("Last")));
}

#[cfg(feature = "gui-tests")]
#[test]
fn loading_shows_named_progress_and_cancel() {
    let ctx = crate::text::test_context();
    ctx.enable_accesskit();
    let mut view = View::default();
    view.synchronize(&ctx, "saved-case", false);
    let (_sender, receiver) = mpsc::channel();
    view.loading = Some(Loading {
        progress: Arc::new(Progress::default()),
        receiver,
        what: "Loading U at time 1…".into(),
    });
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        view.controls(ui, "saved-case", false, false)
    });
    output.textures_delta.clear();
    let tree = output.platform_output.accesskit_update.unwrap();
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("Loading progress") && n.numeric_value() == Some(0.0)));
    assert!(tree.nodes.iter().any(
        |(_, n)| named(&tree, n, "Cancel loading") && n.role() == egui::accesskit::Role::Button
    ));
}

#[cfg(feature = "gui-tests")]
#[test]
fn full_workspace_results_rotation_and_canvas_remain_visible() {
    for size in [vec2(900.0, 600.0), vec2(1280.0, 800.0)] {
        for reverse in [false, true] {
            let ctx = crate::text::test_context();
            ctx.enable_accesskit();
            let mut app = crate::Workspace {
                stage: 5,
                home_page: false,
                case: "saved-case".into(),
                ..Default::default()
            };
            let draw = |app: &mut crate::Workspace, events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        events,
                        ..Default::default()
                    },
                    |ui| app.render(ui),
                );
                output.textures_delta.clear();
                output
            };
            let key = |key, pressed| egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: if reverse {
                    egui::Modifiers::SHIFT
                } else {
                    egui::Modifiers::NONE
                },
            };
            draw(&mut app, vec![]);
            draw(&mut app, vec![]);
            app.fields = loaded("saved-case");
            draw(&mut app, vec![]);
            assert!(
                app.fields.data.is_some(),
                "fixture invalidated: case={} stage={} editable={}",
                app.result_case(),
                app.stage,
                app.case_editable()
            );
            // The field view takes focus by Tab (#131: no view buttons); its
            // arrows orbit it, and it stays visible and focused.
            let arrow = |key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            let mut seen = std::collections::BTreeSet::new();
            for _ in 0..140 {
                draw(&mut app, vec![key(egui::Key::Tab, true)]);
                let output = draw(&mut app, vec![key(egui::Key::Tab, false)]);
                let tree = output.platform_output.accesskit_update.unwrap();
                let name = tree
                    .nodes
                    .iter()
                    .find(|(id, _)| *id == tree.focus)
                    .and_then(|(_, node)| node.label())
                    .unwrap_or_default();
                if name != "Field section view" {
                    continue;
                }
                for _ in 0..30 {
                    draw(&mut app, vec![]);
                }
                let response = ctx
                    .read_response(ctx.memory(|m| m.focused()).unwrap())
                    .unwrap();
                let (canvas, clip) = app.fields.layout.unwrap();
                assert!(
                    clip.contains_rect(response.rect),
                    "{size:?}, reverse={reverse}: {name} clipped: {:?} vs {clip:?}",
                    response.rect
                );
                assert!(
                    clip.contains_rect(canvas) && canvas.height() >= 100.0,
                    "{size:?}: canvas clipped or collapsed: {canvas:?} vs {clip:?}"
                );
                for (arrow_key, delta) in [
                    (egui::Key::ArrowLeft, (-0.1, 0.0)),
                    (egui::Key::ArrowRight, (0.1, 0.0)),
                    (egui::Key::ArrowUp, (0.0, 0.1)),
                    (egui::Key::ArrowDown, (0.0, -0.1)),
                ] {
                    let before = (app.fields.yaw, app.fields.pitch);
                    draw(&mut app, vec![arrow(arrow_key)]);
                    draw(&mut app, vec![]);
                    assert!((app.fields.yaw - before.0 - delta.0).abs() < 1e-10);
                    assert!((app.fields.pitch - before.1 - delta.1).abs() < 1e-10);
                    // The arrows keep keyboard focus on the view.
                    let tree = draw(&mut app, vec![])
                        .platform_output
                        .accesskit_update
                        .unwrap();
                    let after = tree
                        .nodes
                        .iter()
                        .find(|(id, _)| *id == tree.focus)
                        .and_then(|(_, node)| node.label());
                    assert_eq!(after, Some(name), "{size:?}, reverse={reverse}");
                    seen.insert(format!("{arrow_key:?}"));
                }
                break;
            }
            assert_eq!(
                seen.len(),
                4,
                "the field view orbits by its four arrows at {size:?}, reverse={reverse}"
            );
        }
    }
}

#[cfg(feature = "gui-tests")]
#[test]
fn document_write_keeps_loaded_field_and_its_rotation_focus() -> anyhow::Result<()> {
    let ctx = crate::text::test_context();
    ctx.enable_accesskit();
    let root = crate::test_dirs::tempdir()?;
    let mut app = crate::Workspace {
        stage: 5,
        home_page: false,
        case: "saved-case".into(),
        ..Default::default()
    };
    // A study's save leaves the case where it is.
    crate::documents::give_study(&mut app, root.path())?;
    app.sync_document(false)?;
    let draw = |app: &mut crate::Workspace, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1280.0, 800.0),
                )),
                events,
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap()
    };
    draw(&mut app, vec![]);
    app.fields = loaded("saved-case");
    draw(&mut app, vec![]);
    let tab = |pressed| egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let focus = |tree: &egui::accesskit::TreeUpdate| {
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, n)| n.label().map(str::to_owned))
    };
    let mut found = false;
    for _ in 0..140 {
        draw(&mut app, vec![tab(true)]);
        if focus(&draw(&mut app, vec![tab(false)])).as_deref() == Some("Field section view") {
            found = true;
            break;
        }
    }
    assert!(found);
    // The frames above may have started a recovery snapshot: the app queues
    // Save behind it, so wait for it as the app would (#102).
    crate::home::tests::drain(&mut app);
    // An automatic recovery-style write reads the document; the field stays.
    app.save_document(root.path().join("snapshot.flc"))?;
    assert!(app.documents.persisting());
    let tree = draw(&mut app, vec![]);
    assert!(
        app.fields.data.is_some(),
        "document write keeps the loaded field"
    );
    assert_eq!(focus(&tree).as_deref(), Some("Field section view"));
    while app.documents.persisting() {
        std::thread::sleep(std::time::Duration::from_millis(1));
        draw(&mut app, vec![]);
    }
    let tree = draw(&mut app, vec![]);
    assert!(app.fields.data.is_some());
    assert_eq!(focus(&tree).as_deref(), Some("Field section view"));
    // Opening a document replaces the case, so the loaded field goes.
    app.start_open(root.path().join("missing.flc"), false)?;
    assert!(app.documents.persisting() && !app.documents.writing());
    assert!(
        app.discard_saved_field("saved-case"),
        "opening drops the loaded field"
    );
    Ok(())
}

#[test]
fn operation_outside_results_discards_cached_field() {
    let mut app = crate::Workspace {
        stage: 2,
        ..Default::default()
    };
    app.fields = loaded("");
    assert!(app.fields.data.is_some());
    app.start(fluidcraft::cli::Command::Check);
    assert!(app.fields.data.is_none() && app.fields.mesh.is_none());
}

#[test]
fn discover_announces_outcome_in_status() {
    let root = crate::test_dirs::tempdir().unwrap();
    let case = root.path().to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    let mut view = View::default();
    view.synchronize(&ctx, &case, false);
    view.discover(&case);
    assert_eq!(view.status, "No saved times found");
    std::fs::create_dir(root.path().join("0")).unwrap();
    std::fs::create_dir(root.path().join("0.5")).unwrap();
    view.discover(&case);
    assert_eq!(view.status, "Found 2 saved times; selected 0.5");
    view.discover(&root.path().join("missing").to_string_lossy());
    assert_eq!(view.status, "Saved times unavailable — see error");
    view.status = "Loaded p at time 0.5".into();
    view.synchronize(&ctx, &case, true);
    assert!(
        view.status.is_empty(),
        "busy clears stale load announcement"
    );
}

#[cfg(feature = "gui-tests")]
#[test]
fn missing_field_load_fails_with_announcement() {
    let root = crate::test_dirs::tempdir().unwrap();
    std::fs::create_dir(root.path().join("0.5")).unwrap();
    let case = root.path().to_string_lossy().into_owned();
    let ctx = egui::Context::default();
    let mut view = View::default();
    view.synchronize(&ctx, &case, false);
    view.discover(&case);
    view.field = "p".into();
    view.load(&ctx, &case);
    wait(&mut view, &ctx, &case);
    assert!(view.data.is_none());
    assert_eq!(view.status, "Saved field unavailable — see error");
    assert!(!view.error.is_empty());
}

#[cfg(feature = "gui-tests")]
#[test]
fn field_status_is_a_polite_live_region() {
    use egui::accesskit::{Live, Role};
    let ctx = crate::text::test_context();
    ctx.enable_accesskit();
    let mut view = View {
        case: "saved-case".into(),
        status: "Found 2 saved times; selected 1".into(),
        ..Default::default()
    };
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        view.controls(ui, "saved-case", false, false)
    });
    output.textures_delta.clear();
    let tree = output.platform_output.accesskit_update.unwrap();
    assert!(tree.nodes.iter().any(|(_, n)| n.role() == Role::Status
        && n.live() == Some(Live::Polite)
        && n.label() == Some("Found 2 saved times; selected 1")));
}

/// Notices and the loading block come and go above the status (a document
/// write locks the controls; a load shows progress and Cancel). The status
/// live region must stay the same node: a re-added node is announced again,
/// and the real update that follows within a frame is then dropped by Orca as
/// a repeat.
#[cfg(feature = "gui-tests")]
#[test]
fn locking_keeps_the_status_live_region_the_same_node() {
    use egui::accesskit::Role;
    let ctx = crate::text::test_context();
    ctx.enable_accesskit();
    let mut view = loaded("saved-case");
    assert_eq!(view.status, view.summary_text());
    let status_node = |view: &mut View, locked: bool| {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            view.controls(ui, "saved-case", locked, false)
        });
        output.textures_delta.clear();
        let tree = output.platform_output.accesskit_update.unwrap();
        let ids: Vec<_> = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::Status)
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(ids.len(), 1, "one status node (locked: {locked})");
        ids[0]
    };
    let before = status_node(&mut view, false);
    assert_eq!(before, status_node(&mut view, true), "lock notice");
    assert_eq!(before, status_node(&mut view, false));
    let hold = view.start_test_reading();
    view.status = "Loading U at time 1…".into();
    assert_eq!(before, status_node(&mut view, false), "loading block");
    drop(hold);
    view.cancel_loading();
    assert_eq!(before, status_node(&mut view, false), "loading block gone");
}

/// A large mesh is cut on a worker after it loads. The live region must go
/// straight from "Loading …" to the section summary: screen readers drop an
/// update that replaces another within a frame, so an intermediate
/// "Loaded …" would be the only outcome heard.
#[cfg(feature = "gui-tests")]
#[test]
fn a_worker_cut_announces_only_the_summary_after_loading() {
    let mesh = Arc::new(test_mesh::grid([60, 60, 20], [0.0; 3], [6.0, 6.0, 2.0]));
    assert!(
        mesh.faces.len() >= INLINE_CUT_FACES,
        "cut runs on the worker"
    );
    let ctx = egui::Context::default();
    let mut view = View::default();
    view.synchronize(&ctx, "big-case", false);
    view.status = "Loading U at time 1…".into();
    let cells = mesh.cells;
    view.loaded(Ok((
        mesh,
        Arc::new(Field {
            source: "big-case".into(),
            time: "1".into(),
            name: "U".into(),
            vector: true,
            dimensions: [0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0],
            values: vec![1.0; cells],
            range: [1.0, 1.0],
            density_kg_m3: None,
            density_error: None,
        }),
    )));
    view.synchronize(&ctx, "big-case", false);
    assert!(view.cutting(), "the cut is still running");
    assert_eq!(view.status, "Loading U at time 1…");
    wait(&mut view, &ctx, "big-case");
    assert!(
        view.summary_text()
            .starts_with("Plane 1: Z = 1000 mm, |U| at time 1:"),
        "{}",
        view.summary_text()
    );
    assert_eq!(view.status, view.summary_text());
}

/// Choosing a saved time reloads the results for it at once; the combos
/// are disabled while the read runs, which drops keyboard focus, and the
/// activating combo gets focus back when the load ends.
#[cfg(feature = "gui-tests")]
#[test]
fn keyboard_choice_returns_focus_after_the_load_it_starts() {
    use crate::stage_layout_tests::{context, focus_label, frame_at, press, tab_to_at};
    let root = crate::test_dirs::tempdir().unwrap();
    let mesh = test_mesh::grid([4, 2, 2], [0.0; 3], [2.0, 0.5, 1.0]);
    test_mesh::write_mesh(root.path(), &mesh, Style::Ascii, false);
    let u: Vec<[f64; 3]> = (0..mesh.cells).map(|c| [c as f64, 0.0, 0.0]).collect();
    for time in ["0", "1"] {
        test_mesh::write_field(root.path(), time, "U", Style::Ascii, false, &[], &u);
    }
    let case = root.path().to_string_lossy().into_owned();
    let ctx = context();
    ctx.enable_accesskit();
    let size = vec2(1280.0, 800.0);
    let mut app = crate::Workspace {
        stage: 5,
        home_page: false,
        case: case.clone(),
        ..Default::default()
    };
    frame_at(&mut app, &ctx, size, vec![]);
    app.fields.discover(&case);
    frame_at(&mut app, &ctx, size, vec![]);
    // The Saved time combo is reachable by Tab and shows "Last" for the
    // latest saved time.
    assert!(
        tab_to_at(&mut app, &ctx, size, "Saved time: Last"),
        "Saved time is reachable by Tab"
    );
    // Open it and choose "0", as a keyboard user does: Enter opens,
    // ArrowDown moves, Enter chooses. The choice reloads at once.
    press(
        &mut app,
        &ctx,
        size,
        egui::Key::Enter,
        egui::Modifiers::NONE,
    );
    let mut chosen = false;
    for _ in 0..4 {
        if focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref() == Some("0") {
            chosen = true;
            break;
        }
        press(
            &mut app,
            &ctx,
            size,
            egui::Key::ArrowDown,
            egui::Modifiers::NONE,
        );
    }
    assert!(chosen, "0 is in the saved-time list");
    press(
        &mut app,
        &ctx,
        size,
        egui::Key::Enter,
        egui::Modifiers::NONE,
    );
    // Hold the read open across frames, as a real mesh load does.
    let hold = app.fields.start_test_reading();
    for _ in 0..5 {
        frame_at(&mut app, &ctx, size, vec![]);
    }
    assert!(app.fields.reading(), "the chosen time reloads at once");
    assert_eq!(app.fields.time, "0", "the chosen time was selected");
    drop(hold);
    app.fields.cancel_loading();
    for _ in 0..3 {
        frame_at(&mut app, &ctx, size, vec![]);
    }
    assert_eq!(
        focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
        Some("Saved time: 0")
    );
}

/// The section canvas is a named image that describes what it shows and
/// its keys; it is a Tab stop, since its keys move the camera (#131), and
/// every Tab stop in the Results view has a name.
#[cfg(feature = "gui-tests")]
#[test]
fn section_canvas_is_a_named_image_and_a_named_tab_stop() {
    use egui::accesskit::Role;
    let ctx = crate::text::test_context();
    ctx.enable_accesskit();
    let mut view = loaded("saved-case");
    let summary = view.summary_text().clone();
    let frame = |view: &mut View, events: Vec<egui::Event>| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1280.0, 800.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                egui::Panel::top("results_tools")
                    .show(ui, |ui| view.results_strip(ui, "saved-case", false, false));
                egui::Panel::right("task")
                    .show(ui, |ui| view.controls(ui, "saved-case", false, false));
                egui::CentralPanel::default().show(ui, |ui| view.show(ui, "saved-case"));
            },
        );
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap()
    };
    let tree = frame(&mut view, vec![]);
    let canvas: Vec<_> = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::Image && n.label() == Some("Field section view"))
        .collect();
    assert_eq!(canvas.len(), 1, "one named section image");
    assert_eq!(
        canvas[0].1.description(),
        Some(
            format!(
                "{summary} {}Legend in m/s; Shift+F10 for its Units. {}",
                view.handle_description(true),
                super::FIELD_VIEW_KEYS
            )
            .as_str()
        )
    );
    let tab = |pressed| egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let mut stops = Vec::new();
    for _ in 0..40 {
        frame(&mut view, vec![tab(true)]);
        let tree = frame(&mut view, vec![tab(false)]);
        let focused = tree.nodes.iter().find(|(id, _)| *id == tree.focus);
        // A name of its own, or one from the label it is labelled by.
        let name = focused.and_then(|(_, n)| {
            n.label().map(str::to_owned).or_else(|| {
                n.labelled_by().iter().find_map(|by| {
                    tree.nodes
                        .iter()
                        .find(|(id, _)| id == by)
                        .and_then(|(_, l)| l.label().or(l.value()).map(str::to_owned))
                })
            })
        });
        assert!(
            name.as_deref().is_some_and(|n| !n.trim().is_empty()),
            "silent Tab stop: {:?}",
            focused.map(|(_, n)| (n.role(), n.bounds()))
        );
        stops.push(name.unwrap());
    }
    assert!(stops.iter().any(|n| n == "Default plane"), "{stops:?}");
    assert!(
        stops.iter().any(|n| n == "Field section view"),
        "the view takes focus for its keys: {stops:?}"
    );
    // Boundary colouring by field is offered, off by default.
    let tree = frame(&mut view, vec![]);
    let option = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Colour boundary by field"))
        .map(|(_, n)| (n.role(), n.toggled()));
    assert_eq!(
        option,
        Some((Role::CheckBox, Some(egui::accesskit::Toggled::False)))
    );
}

/// Orca drops a second event of a kind from the same app within 0.1 s, so
/// a fast outcome ("Loading p …" then its summary a frame later) went
/// unheard. The live region shows a new status only once the previous one
/// has stood for a moment, and then the latest one.
#[cfg(feature = "gui-tests")]
#[test]
fn status_updates_are_paced_so_the_latest_is_announced() {
    use egui::accesskit::Role;
    let ctx = crate::text::test_context();
    ctx.enable_accesskit();
    let mut view = loaded("saved-case");
    let shown = |view: &mut View| {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            view.controls(ui, "saved-case", false, false)
        });
        output.textures_delta.clear();
        let tree = output.platform_output.accesskit_update.unwrap();
        tree.nodes
            .iter()
            .find(|(_, n)| n.role() == Role::Status)
            .and_then(|(_, n)| n.label().map(str::to_owned))
    };
    let summary = view.summary_text().clone();
    assert_eq!(shown(&mut view).as_deref(), Some(summary.as_str()));
    view.status = "Loading p at time 1…".into();
    std::thread::sleep(STATUS_GAP);
    assert_eq!(shown(&mut view).as_deref(), Some("Loading p at time 1…"));
    // The outcome arrives at once: it waits, superseding nothing heard.
    view.status = "Plane 1: Y = 0.5000 m, p at time 1: …".into();
    assert_eq!(shown(&mut view).as_deref(), Some("Loading p at time 1…"));
    std::thread::sleep(STATUS_GAP);
    assert_eq!(
        shown(&mut view).as_deref(),
        Some("Plane 1: Y = 0.5000 m, p at time 1: …")
    );
    // A message replaced while waiting is skipped; the latest is shown.
    view.status = "first".into();
    view.status = "second".into();
    std::thread::sleep(STATUS_GAP);
    assert_eq!(shown(&mut view).as_deref(), Some("second"));
    assert!(STATUS_GAP >= std::time::Duration::from_millis(200));
}

/// Colouring the boundary by the field: each boundary face takes its
/// owner cell's value (cell-centred, as the section), on the colour scale
/// shared with the section; the kind colouring stays the default.
#[test]
fn boundary_can_be_coloured_by_the_field() {
    let view = loaded("saved-case");
    let (mesh, section, field) = (
        view.mesh.clone().unwrap(),
        view.section().unwrap(),
        view.data.clone().unwrap(),
    );
    assert!(!view.boundary_by_field, "kind colouring is the default");
    let by = one_slice_scene(&mesh, &section, &field, Boundary::Field);
    let kind = one_slice_scene(&mesh, &section, &field, Boundary::Kind);
    assert_eq!(by.triangles.len(), kind.triangles.len());
    assert_eq!(by.range, [0.0, 7.0]);
    assert_eq!(by.range_label, "planes and boundary range");
    for k in [PatchKind::Inlet, PatchKind::Outlet, PatchKind::Wall] {
        assert!(!by.colors.contains(&patch_color(k)), "{k:?}");
    }
    // The outlet faces' owners are cells 3 and 7; inlet 0 and 4.
    for value in [0.0, 3.0, 4.0, 7.0] {
        assert!(
            by.colors.contains(&boundary_tint(color(value / 7.0))),
            "{value}"
        );
    }
}

/// A cut that finishes after the plane moved on is not shown or announced
/// as the new plane; the summary names the plane the section was cut at.
#[cfg(feature = "gui-tests")]
#[test]
fn a_stale_cut_is_discarded_and_summaries_name_their_own_plane() {
    let mesh = Arc::new(test_mesh::grid([60, 60, 20], [0.0; 3], [6.0, 6.0, 2.0]));
    let ctx = egui::Context::default();
    let mut view = View::default();
    view.synchronize(&ctx, "big-case", false);
    let cells = mesh.cells;
    view.loaded(Ok((
        mesh,
        Arc::new(Field {
            source: "big-case".into(),
            time: "1".into(),
            name: "U".into(),
            vector: true,
            dimensions: [0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0],
            values: (0..cells).map(|c| c as f64).collect(),
            range: [0.0, cells as f64 - 1.0],
            density_kg_m3: None,
            density_error: None,
        }),
    )));
    view.synchronize(&ctx, "big-case", false);
    assert_eq!(view.plane(), Some((Axis::Z, 1.0)));
    assert!(view.cutting());
    // The plane moves before the running cut is collected.
    view.set_plane(Axis::Z, 0.55);
    std::thread::sleep(std::time::Duration::from_millis(300));
    view.poll(&ctx);
    if let Some(s) = &view.section() {
        assert_eq!(s.plane, view.current_plane(), "stale section shown");
    }
    assert!(
        !view.status.starts_with("Plane 1: Z = 0.5500 m") || view.section().is_some(),
        "{}",
        view.status
    );
    wait(&mut view, &ctx, "big-case");
    assert!(
        view.summary_text().starts_with("Plane 1: Z = 550.0 mm"),
        "{}",
        view.summary_text()
    );
    // A summary is built from the section's own plane.
    let old = section::cut(
        view.mesh.as_ref().unwrap(),
        Plane::axis(Axis::Z, 1.0),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(
        view.selected_summary_for(&old)
            .starts_with("Plane 1: Z = 1000 mm"),
        "{}",
        view.selected_summary_for(&old)
    );
}

/// The same outcome again (Default plane pressed twice) is announced
/// again: the live region empties for a moment and refills. The node stays.
#[cfg(feature = "gui-tests")]
#[test]
fn a_repeated_outcome_is_announced_again() {
    use egui::accesskit::Role;
    let ctx = crate::text::test_context();
    ctx.enable_accesskit();
    let mut view = loaded("saved-case");
    let summary = view.summary_text().clone();
    let shown = |view: &mut View| {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            view.controls(ui, "saved-case", false, false)
        });
        output.textures_delta.clear();
        let tree = output.platform_output.accesskit_update.unwrap();
        let status: Vec<_> = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::Status)
            .map(|(_, n)| n.label().unwrap_or_default().to_owned())
            .collect();
        assert_eq!(status.len(), 1, "the live region stays one node");
        status[0].clone()
    };
    assert_eq!(shown(&mut view), summary);
    std::thread::sleep(STATUS_GAP);
    // What Default plane does when the plane is already the default.
    view.announce_section = true;
    let mut seen = vec![shown(&mut view)];
    for _ in 0..3 {
        std::thread::sleep(STATUS_GAP);
        seen.push(shown(&mut view));
    }
    let blank = seen.iter().position(String::is_empty);
    assert!(blank.is_some(), "{seen:?}");
    assert_eq!(seen.last(), Some(&summary), "{seen:?}");
    // Nothing more to say: no further blanking.
    std::thread::sleep(STATUS_GAP);
    assert_eq!(shown(&mut view), summary);
}

/// The Options dialog's range logic (#309): min and max are typed in the
/// legend's display units, an invalid range is rejected with a visible
/// message and the last valid one stays applied, and dropping the loaded
/// results (a new result, time or field) drops the override.
#[cfg(feature = "gui-tests")]
#[test]
fn the_user_range_is_validated_in_display_units_and_dropped_on_reload() {
    use fluidcraft::units::{Quantity, Unit};
    let mut view = loaded("saved-case");
    let field = view.data.clone().expect("a field");
    assert_eq!(view.user_range, None, "the automatic range by default");
    // Invalid: max not greater than min.
    view.legend_options.enabled = true;
    view.legend_options.min_text = "5".into();
    view.legend_options.max_text = "1".into();
    view.try_apply_user_range(&field);
    assert!(
        view.legend_options.error.is_some(),
        "a visible message on the rejection"
    );
    assert_eq!(view.user_range, None, "the invalid range was not applied");
    // Unparseable numbers are rejected too.
    view.legend_options.min_text = "abc".into();
    view.legend_options.max_text = "2".into();
    view.try_apply_user_range(&field);
    assert!(view.legend_options.error.is_some());
    // Valid, in the legend's display units (m/s for |U| here): kept as SI.
    view.legend_options.min_text = "1".into();
    view.legend_options.max_text = "2.5".into();
    view.try_apply_user_range(&field);
    assert_eq!(view.user_range, Some([1.0, 2.5]));
    assert!(view.legend_options.error.is_none());
    // The legend's unit converts what is typed: 100 to 200 mm/s is 0.1..0.2.
    view.set_legend_unit(Quantity::Velocity, Unit::MillimetrePerSecond);
    view.legend_options.min_text = "100".into();
    view.legend_options.max_text = "200".into();
    view.try_apply_user_range(&field);
    assert_eq!(
        view.user_range,
        Some([0.1, 0.2]),
        "typed in mm/s, kept as SI"
    );
    // Dropping the results (a new result, time or field) drops the override.
    view.drop_results();
    assert_eq!(view.user_range, None);
    assert!(!view.legend_options.enabled);
    assert!(!view.legend_options.open);
}

/// The legend's Options dialog (#309), opened from the legend's
/// right-click menu: its "User specified range" checkbox and min/max
/// inputs (in the legend's display units) set the colour scale and the
/// legend's labels; an invalid range is rejected on screen and the last
/// valid one stays applied; Reset restores the automatic range.
#[cfg(feature = "gui-tests")]
#[test]
fn the_legend_options_dialog_sets_the_range_at_both_sizes() {
    use crate::stage_layout_tests::{click_named, frame_at, key};
    for size in [vec2(900.0, 600.0), vec2(1280.0, 800.0)] {
        let ctx = crate::stage_layout_tests::context();
        let (mut app, draw) = results_app(&ctx, size);
        draw(&mut app, vec![]);
        let auto = app.fields.scene_range().expect("an automatic range");
        assert_eq!(auto.1, "visible planes range", "{size:?}");
        // Right-click on the legend: the menu offers Options next to Units.
        let legend = app.fields.legend.expect("a legend").center();
        click_with(&mut app, &ctx, size, legend, egui::PointerButton::Secondary);
        let tree = draw(&mut app, vec![]);
        tree_node(&tree, "Units");
        assert_eq!(
            tree_node(&tree, "Options").role(),
            egui::accesskit::Role::Button,
            "{size:?}"
        );
        assert!(click_named(&mut app, &ctx, size, "Options"), "{size:?}");
        // The dialog: its group, inputs in the legend's units, and Reset.
        let tree = draw(&mut app, vec![]);
        tree_node(&tree, "User specified range");
        tree_node(&tree, "Min (m/s)");
        tree_node(&tree, "Max (m/s)");
        tree_node(&tree, "Reset");
        // Tick the checkbox: the range it shows becomes user-specified.
        assert!(
            click_named(&mut app, &ctx, size, "User specified range"),
            "{size:?}"
        );
        draw(&mut app, vec![]);
        let (range, label) = app.fields.scene_range().expect("a range");
        assert_eq!(label, "user-specified range", "{size:?}");
        assert_eq!(range, auto.0, "{size:?}: the automatic range frozen");
        assert!(app.fields.user_range.is_some(), "{size:?}");
        // Type an invalid max (not greater than the min): rejected on
        // screen; the applied range stays.
        assert!(
            crate::stage_layout_tests::tab_to_at(&mut app, &ctx, size, "Max (m/s)"),
            "{size:?}"
        );
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::A, egui::Modifiers::COMMAND)],
        );
        frame_at(&mut app, &ctx, size, vec![egui::Event::Text("0".into())]);
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        let tree = draw(&mut app, vec![]);
        tree_node(
            &tree,
            "The range must be two numbers with a maximum greater than its minimum.",
        );
        assert_eq!(
            app.fields.user_range,
            Some(auto.0),
            "{size:?}: the last valid range stays applied"
        );
        // Type a valid range: 1 to 2 m/s, applied with Enter in Max.
        assert!(
            crate::stage_layout_tests::tab_to_at(&mut app, &ctx, size, "Min (m/s)"),
            "{size:?}"
        );
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::A, egui::Modifiers::COMMAND)],
        );
        frame_at(&mut app, &ctx, size, vec![egui::Event::Text("1".into())]);
        assert!(
            crate::stage_layout_tests::tab_to_at(&mut app, &ctx, size, "Max (m/s)"),
            "{size:?}"
        );
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::A, egui::Modifiers::COMMAND)],
        );
        frame_at(&mut app, &ctx, size, vec![egui::Event::Text("2".into())]);
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        draw(&mut app, vec![]);
        assert_eq!(
            app.fields.scene_range(),
            Some(([1.0, 2.0], "user-specified range".into())),
            "{size:?}"
        );
        assert!(
            app.fields.status.contains("Colour range: 1 to 2 m/s."),
            "{size:?}: {}",
            app.fields.status
        );
        // Reset restores the automatic range.
        assert!(click_named(&mut app, &ctx, size, "Reset"), "{size:?}");
        draw(&mut app, vec![]);
        assert_eq!(app.fields.user_range, None, "{size:?}");
        assert_eq!(
            app.fields.scene_range(),
            Some(auto),
            "{size:?}: the automatic range is back"
        );
        assert!(
            app.fields.status.contains("Colour range: automatic"),
            "{size:?}: {}",
            app.fields.status
        );
    }
}

/// The Global tool (#326, #327), opened from the Results tab's Global
/// tool: its strip under the Ribbon holds the Result quantity and Saved
/// time combos (the saved-time combo's first entry is "Last"), the
/// read-only mode is announced while it is open with the Plane tool
/// disabled, and the toggle ends the strip and the mode.
#[cfg(feature = "gui-tests")]
#[test]
fn the_global_tool_strip_offers_quantity_and_time_at_both_sizes() {
    use crate::stage_layout_tests::click_named;
    for size in [vec2(900.0, 600.0), vec2(1280.0, 800.0)] {
        let ctx = crate::stage_layout_tests::context();
        let (mut app, draw) = results_app(&ctx, size);
        // The case folder holds no results on disk, so the tab does not
        // switch on its own: show the Results tab, as a case with results
        // would.
        app.ribbon.tab = crate::ribbon::Tab::Results;
        draw(&mut app, vec![]);
        // The Plane tool is enabled before the tool opens.
        let tree = draw(&mut app, vec![]);
        assert!(!tree_node(&tree, "Plane").is_disabled(), "{size:?}");
        // The Results tab's Global tool opens the strip under the Ribbon.
        assert!(click_named(&mut app, &ctx, size, "Global"), "{size:?}");
        let tree = draw(&mut app, vec![]);
        tree_node(&tree, "Whole-model result selection.");
        tree_node(&tree, "Result quantity");
        tree_node(&tree, "Saved time");
        assert!(app.fields.global.open, "{size:?}");
        // The mode is announced and the Plane tool is read-only (#326).
        assert!(
            app.fields.status.contains("cannot be modified"),
            "{size:?}: {}",
            app.fields.status
        );
        let tree = draw(&mut app, vec![]);
        assert!(tree_node(&tree, "Plane").is_disabled(), "{size:?}");
        // The toggle closes the strip again and announces the end of the
        // mode.
        assert!(click_named(&mut app, &ctx, size, "Global"), "{size:?}");
        draw(&mut app, vec![]);
        assert!(!app.fields.global.open, "{size:?}");
        assert!(
            app.fields.status.contains("can be modified"),
            "{size:?}: {}",
            app.fields.status
        );
        let tree = draw(&mut app, vec![]);
        assert!(!tree_node(&tree, "Plane").is_disabled(), "{size:?}");
    }
}

/// The legend's Options dialog (#328, #329): the "Levels and coloring"
/// and "Label format" groups — Continuous/Levels, Max labels, Colour
/// options, Contours, Min pixels between labels and Number of decimal
/// places — each with its Reset; choosing Levels rebuilds the scene in
/// discrete gradations.
#[cfg(feature = "gui-tests")]
#[test]
fn the_options_dialog_offers_levels_and_label_format_at_both_sizes() {
    use crate::stage_layout_tests::click_named;
    for size in [vec2(900.0, 600.0), vec2(1280.0, 800.0)] {
        let ctx = crate::stage_layout_tests::context();
        let (mut app, draw) = results_app(&ctx, size);
        draw(&mut app, vec![]);
        // Open as the #309 route does: the legend's right-click menu. The
        // task pane's button is below the fold at 900×600.
        let legend = app.fields.legend.expect("a legend").center();
        click_with(&mut app, &ctx, size, legend, egui::PointerButton::Secondary);
        let tree = draw(&mut app, vec![]);
        tree_node(&tree, "Options");
        assert!(click_named(&mut app, &ctx, size, "Options"), "{size:?}");
        let tree = draw(&mut app, vec![]);
        tree_node(&tree, "Continuous");
        tree_node(&tree, "Levels");
        tree_node(&tree, "Max labels");
        tree_node(&tree, "Colour options");
        tree_node(&tree, "Contours");
        tree_node(&tree, "Min pixels between labels");
        tree_node(&tree, "Number of decimal places");
        // Levels: the scene is rebuilt in discrete gradations (#328).
        assert!(click_named(&mut app, &ctx, size, "Levels"), "{size:?}");
        draw(&mut app, vec![]);
        assert!(
            app.fields.legend_options.colouring.levels,
            "{size:?}: Levels is chosen"
        );
        let scene = app.fields.scene.as_ref().expect("a scene");
        assert!(scene.key.colouring.levels, "{size:?}: the scene follows");
        // The Contours toggle (#328).
        assert!(click_named(&mut app, &ctx, size, "Contours"), "{size:?}");
        draw(&mut app, vec![]);
        assert!(
            app.fields.legend_options.colouring.contours,
            "{size:?}: Contours is ticked"
        );
    }
}

/// The Options dialog's keyboard route (#309): Shift+F10 on the focused
/// view goes to the legend's unit selector as before, and Tab from it
/// reaches "Legend options…", which opens the dialog.
#[cfg(feature = "gui-tests")]
#[test]
fn the_legend_options_dialog_has_a_keyboard_route() {
    use crate::stage_layout_tests::{focus_label, frame_at, press, tab_to_at};
    for size in [vec2(900.0, 600.0), vec2(1280.0, 800.0)] {
        let ctx = crate::stage_layout_tests::context();
        let (mut app, draw) = results_app(&ctx, size);
        draw(&mut app, vec![]);
        assert!(
            tab_to_at(&mut app, &ctx, size, "Field section view"),
            "{size:?}"
        );
        // The Menu key takes the same route as Shift+F10.
        press(&mut app, &ctx, size, egui::Key::Menu, egui::Modifiers::NONE);
        let focused = (0..4)
            .map(|_| focus_label(frame_at(&mut app, &ctx, size, vec![])))
            .last()
            .flatten();
        assert_eq!(focused.as_deref(), Some("Legend unit: m/s"), "{size:?}");
        press(&mut app, &ctx, size, egui::Key::F10, egui::Modifiers::SHIFT);
        let focused = (0..4)
            .map(|_| focus_label(frame_at(&mut app, &ctx, size, vec![])))
            .last()
            .flatten();
        assert_eq!(focused.as_deref(), Some("Legend unit: m/s"), "{size:?}");
        assert!(
            tab_to_at(&mut app, &ctx, size, "Legend options…"),
            "{size:?}"
        );
        press(
            &mut app,
            &ctx,
            size,
            egui::Key::Space,
            egui::Modifiers::NONE,
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(app.fields.legend_options.open, "{size:?}");
        let tree = draw(&mut app, vec![]);
        tree_node(&tree, "User specified range");
    }
}

/// A user-specified colour range (#309): while set it replaces the
/// automatic range of the colour scale, and the legend says so.
#[cfg(feature = "gui-tests")]
#[test]
fn a_user_range_replaces_the_automatic_colour_range() {
    let mut view = loaded("saved-case");
    let mesh = view.mesh.clone().expect("a mesh");
    let field = view.data.clone().expect("a field");
    view.ensure_scene(&mesh, &field);
    let auto = view.scene_range().expect("an automatic range");
    assert_eq!(auto.1, "visible planes range", "{auto:?}");
    view.user_range = Some([1.0, 2.0]);
    view.ensure_scene(&mesh, &field);
    assert_eq!(
        view.scene_range(),
        Some(([1.0, 2.0], "user-specified range".into()))
    );
    // Changing it rebuilds the scene: the cache key carries the range.
    view.user_range = Some([1.0, 3.0]);
    view.ensure_scene(&mesh, &field);
    assert_eq!(
        view.scene_range(),
        Some(([1.0, 3.0], "user-specified range".into()))
    );
    // Dropped: the automatic range is back.
    view.user_range = None;
    view.ensure_scene(&mesh, &field);
    assert_eq!(view.scene_range(), Some(auto));
}

/// Results in the full workspace with a loaded field, at `size`.
#[cfg(feature = "gui-tests")]
/// A legend shows one unit, changed with right-click → Units on it, or by
/// keyboard with Shift+F10 on the focused view, which goes to the Legend
/// unit selector (#148); the summaries follow.
#[test]
fn a_legends_unit_changes_by_keyboard_or_right_click() {
    use fluidcraft::units::{Quantity, Unit};
    for size in [vec2(1280.0, 800.0), vec2(900.0, 600.0)] {
        let ctx = crate::stage_layout_tests::context();
        let (mut app, draw) = results_app(&ctx, size);
        draw(&mut app, vec![]);
        assert_eq!(
            app.fields.legend_unit(),
            Some((Quantity::Velocity, Unit::MetrePerSecond)),
            "results start in the study's units"
        );
        assert!(
            tab_to_at(&mut app, &ctx, size, "Field section view"),
            "{size:?}"
        );
        let description = node_description(&draw(&mut app, vec![]), "Field section view");
        assert!(
            description.is_some_and(|d| d.contains("Legend in m/s; Shift+F10 for its Units.")),
            "{size:?}"
        );
        crate::stage_layout_tests::press(
            &mut app,
            &ctx,
            size,
            egui::Key::F10,
            egui::Modifiers::SHIFT,
        );
        let focused = (0..4)
            .map(|_| crate::stage_layout_tests::focus_label(frame_at_size(&mut app, &ctx, size)))
            .last()
            .flatten();
        assert_eq!(focused.as_deref(), Some("Legend unit: m/s"), "{size:?}");
        let press = |app: &mut crate::Workspace, key| {
            crate::stage_layout_tests::press(app, &ctx, size, key, egui::Modifiers::NONE)
        };
        press(&mut app, egui::Key::Enter);
        let found = (0..8).any(|_| {
            let focused = (0..3)
                .map(|_| {
                    crate::stage_layout_tests::focus_label(frame_at_size(&mut app, &ctx, size))
                })
                .last()
                .flatten();
            focused.as_deref() == Some("mm/s") || {
                press(&mut app, egui::Key::ArrowDown);
                false
            }
        });
        assert!(found, "{size:?}: mm/s in the list");
        press(&mut app, egui::Key::Enter);
        frame_at_size(&mut app, &ctx, size);
        assert_eq!(
            app.fields.legend_unit(),
            Some((Quantity::Velocity, Unit::MillimetrePerSecond)),
            "{size:?}"
        );
        assert!(
            app.fields.status.ends_with("in mm/s"),
            "{}",
            app.fields.status
        );
        assert!(app.fields.summary_text().contains(" mm/s"), "{size:?}");
        // Right-click on the legend: Units, the current one checked.
        draw(&mut app, vec![]);
        let legend = app.fields.legend.expect("a legend").center();
        click_with(&mut app, &ctx, size, legend, egui::PointerButton::Secondary);
        let tree = draw(&mut app, vec![]);
        tree_node(&tree, "Units");
        let radio = tree
            .nodes
            .iter()
            .map(|(_, n)| n)
            .find(|n| n.role() == egui::accesskit::Role::RadioButton && named(&tree, n, "m/s"))
            .expect("m/s in the Units menu");
        assert_eq!(
            tree.nodes
                .iter()
                .filter(|(_, n)| n.role() == egui::accesskit::Role::RadioButton)
                .count(),
            2,
            "{size:?}: m/s and mm/s"
        );
        let b = radio.bounds().expect("drawn");
        let at = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
        click_with(&mut app, &ctx, size, at, egui::PointerButton::Primary);
        assert_eq!(
            app.fields.legend_unit(),
            Some((Quantity::Velocity, Unit::MetrePerSecond)),
            "{size:?}"
        );
        // Saved with the document view.
        app.fields
            .set_legend_unit(Quantity::Velocity, Unit::MillimetrePerSecond);
        assert_eq!(
            app.fields.legend_units[&Quantity::Velocity],
            Unit::MillimetrePerSecond
        );
    }
}

fn frame_at_size(
    app: &mut crate::Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
) -> egui::FullOutput {
    crate::stage_layout_tests::frame_at(app, ctx, size, vec![])
}

fn click_with(
    app: &mut crate::Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    at: egui::Pos2,
    button: egui::PointerButton,
) {
    crate::geometry_import::gui_tests::click_at(app, ctx, size, at, button, egui::Modifiers::NONE);
    crate::stage_layout_tests::frame_at(app, ctx, size, vec![]);
}

fn tree_node<'a>(tree: &'a egui::accesskit::TreeUpdate, label: &str) -> &'a egui::accesskit::Node {
    tree.nodes
        .iter()
        .map(|(_, n)| n)
        .find(|n| n.label() == Some(label) || n.value() == Some(label))
        .unwrap_or_else(|| panic!("no {label}"))
}

fn results_app(
    ctx: &egui::Context,
    size: egui::Vec2,
) -> (
    crate::Workspace,
    impl Fn(&mut crate::Workspace, Vec<egui::Event>) -> egui::accesskit::TreeUpdate + '_,
) {
    let mut app = crate::Workspace {
        stage: 5,
        home_page: false,
        case: "saved-case".into(),
        ..Default::default()
    };
    let draw = move |app: &mut crate::Workspace, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap()
    };
    draw(&mut app, vec![]);
    app.fields = loaded("saved-case");
    draw(&mut app, vec![]);
    (app, draw)
}

/// Results has no view buttons (#131): the field view's own keys and
/// View → Camera and surface orbit, zoom, pan and fit its camera.
#[cfg(feature = "gui-tests")]
#[test]
fn results_view_is_navigated_by_its_keys_and_the_view_menu_not_buttons() {
    use crate::stage_layout_tests::{
        camera_menu_click, focus_label, frame_at, press, tab_to_at, REMOVED_VIEW_BUTTONS,
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    for size in [vec2(1280.0, 800.0), vec2(900.0, 600.0)] {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let (mut app, draw) = results_app(&ctx, size);
        let tree = draw(&mut app, vec![]);
        for old in REMOVED_VIEW_BUTTONS.iter().chain(&[
            "Rotate field left",
            "Rotate field right",
            "Rotate field up",
            "Rotate field down",
            "Zoom field in",
            "Zoom field out",
            "Fit field view",
        ]) {
            assert!(
                !tree.nodes.iter().any(|(_, n)| named(&tree, n, old)),
                "{size:?}: the button {old} is still there"
            );
        }
        // Keys, on the focused view; they say so in its description.
        assert!(
            tab_to_at(&mut app, &ctx, size, "Field section view"),
            "{size:?}"
        );
        let description = node_description(&draw(&mut app, vec![]), "Field section view");
        assert!(
            description.is_some_and(|d| d.ends_with(super::FIELD_VIEW_KEYS)),
            "{size:?}"
        );
        let none = egui::Modifiers::NONE;
        let geometry = (app.yaw, app.pitch, app.zoom);
        let (yaw, pitch, zoom) = (app.fields.yaw, app.fields.pitch, app.fields.zoom);
        press(&mut app, &ctx, size, egui::Key::ArrowRight, none);
        assert!(near(app.fields.yaw, yaw + 0.1), "{size:?}");
        press(&mut app, &ctx, size, egui::Key::ArrowDown, none);
        assert!(near(app.fields.pitch, (pitch - 0.1).clamp(-1.55, 1.55)));
        press(&mut app, &ctx, size, egui::Key::Plus, none);
        assert!((app.fields.zoom - zoom * 1.25).abs() < 1e-5);
        press(&mut app, &ctx, size, egui::Key::Minus, none);
        assert!((app.fields.zoom - zoom).abs() < 1e-5);
        press(
            &mut app,
            &ctx,
            size,
            egui::Key::ArrowLeft,
            egui::Modifiers::SHIFT,
        );
        assert_eq!(app.fields.pan.x, -10.0, "{size:?}: Shift+arrow pans");
        assert_eq!(
            focus_label(frame_at(&mut app, &ctx, size, vec![])).as_deref(),
            Some("Field section view"),
            "the arrows stay on the view"
        );
        press(&mut app, &ctx, size, egui::Key::Home, none);
        // As on Geometry: the one shared orientation (#240), whatever plane
        // is selected, and zoom and pan reset.
        assert_eq!(app.fields.zoom, 1.0);
        assert_eq!(app.fields.pan, egui::Vec2::ZERO);
        let facing = (crate::HOME_YAW, crate::HOME_PITCH);
        assert_eq!((app.fields.yaw, app.fields.pitch), facing);
        // The View menu, on the field view's camera.
        let click = |app: &mut crate::Workspace, name| {
            assert!(camera_menu_click(app, &ctx, size, name), "{size:?}: {name}")
        };
        click(&mut app, "Orbit left");
        assert!(near(app.fields.yaw, facing.0 - 0.1), "{size:?}");
        click(&mut app, "Orbit up");
        assert!(near(app.fields.pitch, (facing.1 + 0.1).clamp(-1.55, 1.55)));
        click(&mut app, "Zoom in");
        assert!((app.fields.zoom - 1.25).abs() < 1e-5);
        click(&mut app, "Zoom out");
        assert!((app.fields.zoom - 1.0).abs() < 1e-5);
        click(&mut app, "Pan up");
        assert_eq!(app.fields.pan.y, -10.0);
        click(&mut app, "View +Z");
        assert!(near(app.fields.pitch, std::f64::consts::FRAC_PI_2));
        click(&mut app, "Fit view");
        assert_eq!((app.fields.yaw, app.fields.pitch), facing);
        assert_eq!(app.fields.pan, egui::Vec2::ZERO);
        // The surface camera is left alone on Results.
        assert_eq!((app.yaw, app.pitch, app.zoom), geometry, "{size:?}");
    }
}

/// #240: Home gives every 3D view the one shared orientation — the
/// Geometry view's — whatever plane Results has selected; facing the
/// selected plane stays available as the separate "Look at plane" action.
#[cfg(feature = "gui-tests")]
#[test]
fn home_is_the_one_shared_orientation_in_every_view() {
    use crate::stage_layout_tests::{camera_menu_click, context, SIZES};
    let home = (crate::HOME_YAW, crate::HOME_PITCH, 0.0, 1.0, vec2(0.0, 0.0));
    // The Geometry view and every setup branch share the one surface
    // camera: Home puts it at the shared orientation from any turn.
    for stage in 0..=crate::SOLVE {
        let mut app = crate::Workspace {
            stage,
            ..Default::default()
        };
        app.yaw = 2.0;
        app.pitch = 1.0;
        app.roll = 0.7;
        app.zoom = 4.0;
        app.pan = vec2(30.0, -10.0);
        app.camera_key(egui::Key::Home, false);
        assert_eq!(
            (app.yaw, app.pitch, app.roll, app.zoom, app.pan),
            home,
            "stage {stage}"
        );
    }
    for size in SIZES {
        let ctx = context();
        // The Results view: the same orientation whatever plane is selected.
        let mut app = slices_app(&ctx, size);
        for axis in Axis::ALL {
            app.fields.set_plane(axis, 0.5);
            app.fields.yaw = 2.0;
            app.fields.pitch = 1.0;
            app.fields.roll = 0.7;
            app.fields.zoom = 4.0;
            app.fields.pan = vec2(30.0, -10.0);
            app.camera_key(egui::Key::Home, false);
            assert_eq!(
                (
                    app.fields.yaw,
                    app.fields.pitch,
                    app.fields.roll,
                    app.fields.zoom,
                    app.fields.pan
                ),
                home,
                "{size:?}: a {} plane is selected",
                axis.name()
            );
        }
        // "Look at plane" faces the selected plane, as its own action.
        app.fields.set_plane(Axis::X, 0.5);
        let facing = orientation(Axis::X);
        assert!(
            camera_menu_click(&mut app, &ctx, size, "Look at plane"),
            "{size:?}: Look at plane"
        );
        assert_eq!(
            (app.fields.yaw, app.fields.pitch, app.fields.roll),
            (facing.0, facing.1, 0.0),
            "{size:?}: Look at plane faces the selected plane"
        );
    }
}

/// #306: Changing a plane must not move the view. Choosing another
/// normal in the Plane normal combo leaves the camera — orientation,
/// zoom and pan — where the user left it; "Look at plane" stays the
/// explicit action for facing a plane.
#[cfg(feature = "gui-tests")]
#[test]
fn changing_the_plane_normal_does_not_move_the_view() {
    use crate::stage_layout_tests::{context, focus_label, frame_at, key, press, SIZES};
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        // The camera the user left somewhere of their own.
        app.fields.yaw = 2.0;
        app.fields.pitch = 1.0;
        app.fields.roll = 0.7;
        app.fields.zoom = 4.0;
        app.fields.pan = vec2(30.0, -10.0);
        let before = (
            app.fields.yaw,
            app.fields.pitch,
            app.fields.roll,
            app.fields.zoom,
            app.fields.pan,
        );
        // Tab to the Plane normal combo, whose name carries its value.
        let mut on_combo = false;
        for _ in 0..150 {
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
            );
            if focus_label(frame_at(&mut app, &ctx, size, vec![]))
                .as_deref()
                .is_some_and(|f| f.starts_with("Plane normal"))
            {
                on_combo = true;
                break;
            }
        }
        assert!(on_combo, "{size:?}: the Plane normal combo is a Tab stop");
        // Open it, walk to another axis and choose it, as a keyboard
        // user does: Enter opens, ArrowDown moves, Enter chooses.
        press(
            &mut app,
            &ctx,
            size,
            egui::Key::Enter,
            egui::Modifiers::NONE,
        );
        let mut chosen = None;
        for _ in 0..4 {
            let focused = focus_label(frame_at(&mut app, &ctx, size, vec![]));
            if focused.as_deref().is_some_and(|f| f == "X" || f == "Z") {
                press(
                    &mut app,
                    &ctx,
                    size,
                    egui::Key::Enter,
                    egui::Modifiers::NONE,
                );
                chosen = focused;
                break;
            }
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::ArrowDown,
                egui::Modifiers::NONE,
            );
        }
        let chosen = chosen.unwrap_or_else(|| panic!("{size:?}: no axis chosen in the combo"));
        // The plane changed its normal; the camera stayed put.
        let after = (
            app.fields.yaw,
            app.fields.pitch,
            app.fields.roll,
            app.fields.zoom,
            app.fields.pan,
        );
        assert_eq!(before, after, "{size:?}: the camera moved with the plane");
        let (axis, offset) = app.fields.plane().expect("a plane");
        assert_eq!(axis.name(), chosen, "{size:?}: the combo's choice");
        let bounds = app.fields.mesh.clone().expect("a mesh").bounds;
        assert!(
            (offset - section::centre(&bounds, axis)).abs() < 1e-9,
            "{size:?}: the offset follows the new normal"
        );
    }
}

/// #306: The Default plane button puts the plane back on the default
/// plane without moving the view.
#[cfg(feature = "gui-tests")]
#[test]
fn the_default_plane_button_does_not_move_the_view() {
    use crate::stage_layout_tests::{context, frame_at, SIZES};
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        // The plane away from the default, the camera somewhere of its own.
        app.fields.set_plane(Axis::X, 1.0);
        app.fields.yaw = 2.0;
        app.fields.pitch = 1.0;
        app.fields.roll = 0.7;
        app.fields.zoom = 4.0;
        app.fields.pan = vec2(30.0, -10.0);
        let before = (
            app.fields.yaw,
            app.fields.pitch,
            app.fields.roll,
            app.fields.zoom,
            app.fields.pan,
        );
        frame_at(&mut app, &ctx, size, vec![]);
        // Press it as assistive technology does: its Click action, so a
        // button scrolled out of view still works.
        let tree = frame_at(&mut app, &ctx, size, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let target = tree
            .nodes
            .iter()
            .filter(|(_, n)| {
                n.label() == Some("Default plane")
                    && n.supports_action(egui::accesskit::Action::Click)
            })
            .map(|(id, _)| *id)
            .next()
            .unwrap_or_else(|| panic!("{size:?}: no Default plane button"));
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::AccessKitActionRequest(
                egui::accesskit::ActionRequest {
                    action: egui::accesskit::Action::Click,
                    target_tree: egui::accesskit::TreeId::ROOT,
                    target_node: target,
                    data: None,
                },
            )],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        // The plane is back on the default plane; the camera stayed put.
        let after = (
            app.fields.yaw,
            app.fields.pitch,
            app.fields.roll,
            app.fields.zoom,
            app.fields.pan,
        );
        assert_eq!(before, after, "{size:?}: the camera moved with the plane");
        let (axis, offset) = app.fields.plane().expect("a plane");
        assert_eq!(axis, Axis::Y, "{size:?}: the default plane");
        assert!((offset - 0.5).abs() < 1e-9, "{size:?}: offset {offset}");
    }
}

#[cfg(feature = "gui-tests")]
#[test]
fn slice_adds_a_selected_slice_and_says_so_when_nothing_is_loaded() {
    use super::super::toolbar::Slice;
    let ctx = crate::text::test_context();
    ctx.enable_accesskit();
    let (mut app, draw) = results_app(&ctx, vec2(900.0, 600.0));
    app.menu_bar.task_pane = false;
    assert_eq!(
        app.fields.slices.items().len(),
        1,
        "the default slice on load"
    );
    assert_eq!(app.toolbar_slice(), Slice::Created);
    assert!(app.menu_bar.task_pane, "the slice's controls are shown");
    let names: Vec<&str> = app
        .fields
        .slices
        .items()
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(names, ["Plane 1", "Plane 2"]);
    let new = app.fields.slices.selected_slice().unwrap();
    assert_eq!(
        (new.name.as_str(), new.axis),
        ("Plane 2", Axis::X),
        "selected, on an unused axis"
    );
    let mut focus = None;
    for _ in 0..4 {
        let tree = draw(&mut app, vec![]);
        focus = tree
            .nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, n)| n.label().map(str::to_owned));
    }
    assert!(
        focus
            .as_deref()
            .is_some_and(|f| f.starts_with("Plane normal")),
        "{focus:?}"
    );
    assert!(
        app.fields.status.starts_with("Plane 2: X = 2000 mm"),
        "{}",
        app.fields.status
    );
    // Nothing to slice before a field is loaded: said, nothing else.
    app.fields = View::default();
    assert_eq!(app.toolbar_slice(), Slice::NothingLoaded);
    assert_eq!(app.status, "Load a saved field first, then add a plane.");
}

/// A Results page with the grid loaded (Plane 1 on the default plane),
/// drawn with the Design study tree and task pane at `size`.
#[cfg(feature = "gui-tests")]
pub(super) fn slices_app(ctx: &egui::Context, size: egui::Vec2) -> crate::Workspace {
    use crate::stage_layout_tests::frame_at;
    let mut app = crate::Workspace {
        stage: 5,
        home_page: false,
        case: "saved-case".into(),
        ..Default::default()
    };
    // The Materials rows (its flow box) are folded away, so every slice
    // row fits the tree at 900×600 without scrolling.
    app.study_tree
        .closed
        .insert(crate::study_tree::Branch::Materials);
    frame_at(&mut app, ctx, size, vec![]);
    app.fields = loaded("saved-case");
    for _ in 0..3 {
        frame_at(&mut app, ctx, size, vec![]);
    }
    app
}
#[cfg(feature = "gui-tests")]
fn click(app: &mut crate::Workspace, ctx: &egui::Context, size: egui::Vec2, at: egui::Pos2) {
    use crate::stage_layout_tests::frame_at;
    for pressed in [true, false] {
        frame_at(
            app,
            ctx,
            size,
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    frame_at(app, ctx, size, vec![egui::Event::PointerGone]);
}
#[cfg(feature = "gui-tests")]
fn tab_to_at(
    app: &mut crate::Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    target: &str,
) -> bool {
    use crate::stage_layout_tests::{focus_label, frame_at, key};
    for _ in 0..150 {
        frame_at(
            app,
            ctx,
            size,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        if focus_label(frame_at(app, ctx, size, vec![])).as_deref() == Some(target) {
            return true;
        }
    }
    false
}
#[cfg(feature = "gui-tests")]
fn node_description(tree: &egui::accesskit::TreeUpdate, label: &str) -> Option<String> {
    tree.nodes
        .iter()
        .find(|(_, n)| n.label() == Some(label))
        .and_then(|(_, n)| n.description().map(str::to_owned))
}

/// Slices are rows nested under Results in the Design study tree, after it, each
/// with an eye; the eye shows and hides the slice, a click (or Tab and
/// Enter) selects it, and every row says whether it is shown and its
/// summary.
#[cfg(feature = "gui-tests")]
#[test]
fn the_tree_nests_slices_under_results_with_eye_toggles() {
    use crate::stage_layout_tests::{context, frame_at, key, SIZES};
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        app.toolbar_slice();
        // A long tree scrolls (#182): the Results rows as shown. The
        // strip under the Ribbon leaves the tree shorter, so the last
        // slice row is revealed; Results and the rows above it follow.
        let last = app.fields.slices.items().last().unwrap().id;
        let out = crate::stage_layout_tests::reveal_row(
            &mut app,
            &ctx,
            size,
            crate::study_tree::slice_row_id(last),
        );
        let names: Vec<&str> = app.slice_rows.iter().map(|(_, _, n)| n.as_str()).collect();
        assert_eq!(names, ["Plane 1", "Plane 2"], "{size:?}");
        let results = app.branch_rect(crate::study_tree::Branch::Results);
        for (rect, _, _) in &app.slice_rows {
            assert!(
                rect.top() >= results.bottom() - 0.5,
                "{size:?}: below Results"
            );
        }
        let tree = out.platform_output.accesskit_update.unwrap();
        let one = node_description(&tree, "Plane 1").unwrap_or_default();
        assert!(
            one.starts_with("Shown. Plane 1: Y = 500.0 mm, |U| at time 1:"),
            "{size:?}: {one}"
        );
        // The eye: the one icon drawn in the slice's row.
        let (row, id, _) = app.slice_rows[0].clone();
        let eye = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => {
                    Some(m.calc_bounds())
                }
                _ => None,
            })
            .find(|b| row.contains(b.center()))
            .expect("an eye in the row");
        click(&mut app, &ctx, size, eye.center());
        assert!(
            !app.fields.slices.get(id).unwrap().visible,
            "{size:?}: hidden"
        );
        assert_eq!(app.fields.status, "Plane 1 hidden");
        assert_eq!(app.fields.slices.selected_slice().unwrap().name, "Plane 2");
        let tree = frame_at(&mut app, &ctx, size, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        assert!(
            node_description(&tree, "Plane 1").is_some_and(|d| d.starts_with("Hidden. Plane 1:"))
        );
        click(&mut app, &ctx, size, eye.center());
        assert!(
            app.fields.slices.get(id).unwrap().visible,
            "{size:?}: shown again"
        );
        // A click on the name selects the slice.
        click(&mut app, &ctx, size, row.left_center() + vec2(40.0, 0.0));
        assert_eq!(app.fields.slices.selected(), Some(id), "{size:?}");
        assert!(app
            .fields
            .status
            .starts_with("Plane 1 selected. Plane 1: Y"));
        // By keyboard: Tab to the row, Enter.
        let two = app.slice_rows[1].1;
        assert!(
            crate::stage_layout_tests::tree_row_to(&mut app, &ctx, size, "Plane 2"),
            "{size:?}"
        );
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        frame_at(&mut app, &ctx, size, vec![]);
        assert_eq!(app.fields.slices.selected(), Some(two), "{size:?}");
    }
}

/// Showing, hiding and removing a slice by keyboard in the task pane:
/// announced, and focus goes to the control that takes the removed
/// slice's place.
#[cfg(feature = "gui-tests")]
#[test]
fn slices_hide_and_remove_by_keyboard_with_focus_returned() {
    use crate::stage_layout_tests::{context, frame_at, key, settled_focus, SIZES};
    let space = || key(egui::Key::Space, egui::Modifiers::NONE);
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        app.toolbar_slice();
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(tab_to_at(&mut app, &ctx, size, "Show Plane 2"), "{size:?}");
        frame_at(&mut app, &ctx, size, vec![space()]);
        frame_at(&mut app, &ctx, size, vec![]);
        assert!(!app.fields.slices.selected_slice().unwrap().visible);
        assert_eq!(app.fields.status, "Plane 2 hidden");
        assert!(
            tab_to_at(&mut app, &ctx, size, "Remove Plane 2"),
            "{size:?}"
        );
        frame_at(&mut app, &ctx, size, vec![space()]);
        assert_eq!(app.fields.status, "Removed Plane 2. Plane 1 selected");
        let focus = settled_focus_at(&mut app, &ctx, size);
        assert_eq!(
            focus.as_deref(),
            Some("Selected plane: Plane 1"),
            "{size:?}"
        );
        assert!(
            tab_to_at(&mut app, &ctx, size, "Remove Plane 1"),
            "{size:?}"
        );
        frame_at(&mut app, &ctx, size, vec![space()]);
        assert!(app.fields.slices.items().is_empty());
        assert!(app
            .fields
            .status
            .starts_with("Removed Plane 1. No planes left"));
        let focus = settled_focus_at(&mut app, &ctx, size);
        assert!(
            focus
                .as_deref()
                .is_some_and(|f| f.starts_with("Colour range")),
            "{size:?}: {focus:?}"
        );
        assert!(app.slice_rows.is_empty(), "no rows left under Results");
        let _ = settled_focus;
    }
}
#[cfg(feature = "gui-tests")]
fn settled_focus_at(
    app: &mut crate::Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
) -> Option<String> {
    use crate::stage_layout_tests::{focus_label, frame_at};
    let mut label = None;
    for _ in 0..4 {
        label = focus_label(frame_at(app, ctx, size, vec![]));
    }
    label
}

/// Inside the extent of a connected fluid every plane cuts it: the offset
/// slider reaches 5 % past each side so a slice can be moved off it.
#[cfg(feature = "gui-tests")]
#[test]
fn the_offset_slider_reaches_past_the_fluid() {
    use crate::stage_layout_tests::{context, frame_at};
    let size = vec2(1280.0, 800.0);
    let ctx = context();
    let mut app = slices_app(&ctx, size);
    let tree = frame_at(&mut app, &ctx, size, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    // Plane 1 is y-normal; the grid spans y 0 to 1 m. With no geometry
    // the offset is in millimetres (the default unit).
    let (lo, hi) = tree
        .nodes
        .iter()
        .find(|(_, n)| named(&tree, n, "Plane offset [mm]"))
        .map(|(_, n)| {
            (
                n.min_numeric_value().unwrap(),
                n.max_numeric_value().unwrap(),
            )
        })
        .unwrap();
    assert!(
        (lo + 50.).abs() < 1e-9 && (hi - 1050.).abs() < 1e-9,
        "{lo}..{hi}"
    );
}

/// A slice that misses the fluid no longer puts a message over the view:
/// its row and the task pane say so, accessibly.
#[cfg(feature = "gui-tests")]
#[test]
fn a_slice_that_misses_says_so_in_its_row_and_pane_not_over_the_view() {
    use crate::stage_layout_tests::{context, SIZES};
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        app.fields.set_plane(Axis::Z, 9.0);
        // A long tree scrolls (#182): the Results rows as shown.
        let out = crate::stage_layout_tests::reveal_row(
            &mut app,
            &ctx,
            size,
            crate::study_tree::Branch::Results.id(),
        );
        let (canvas, _) = app.fields.layout.unwrap();
        let texts: Vec<(String, Rect)> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect();
        assert!(
            !texts
                .iter()
                .any(|(t, r)| canvas.intersects(*r) && t.contains("cut")),
            "{size:?}: a message over the view: {texts:?}"
        );
        assert!(!texts
            .iter()
            .any(|(t, _)| t.contains("does not cut the fluid region")));
        let rows = app.fields.slice_rows();
        assert!(rows[0].misses);
        assert!(
            rows[0].description.ends_with(super::MISSES),
            "{}",
            rows[0].description
        );
        let tree = out.platform_output.accesskit_update.unwrap();
        assert!(
            node_description(&tree, "Plane 1").is_some_and(|d| d.contains(super::MISSES)),
            "{size:?}: the row says it"
        );
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| n.value() == Some(super::MISSES) || n.label() == Some(super::MISSES)),
            "{size:?}: the task pane says it"
        );
    }
}

/// Every visible slice is drawn (its polygons), hidden ones are not, the
/// canvas describes every visible slice, and the colour range is shared
/// over the visible slices or the selected slice's own.
#[cfg(feature = "gui-tests")]
#[test]
fn every_visible_slice_is_drawn_and_described() {
    use crate::stage_layout_tests::{context, frame_at};
    let size = vec2(1280.0, 800.0);
    let ctx = context();
    let mut app = slices_app(&ctx, size);
    app.toolbar_slice();
    app.toolbar_slice();
    let tree = (0..3)
        .map(|_| frame_at(&mut app, &ctx, size, vec![]))
        .last()
        .unwrap()
        .platform_output
        .accesskit_update
        .unwrap();
    let ids: Vec<u32> = app.fields.slices.items().iter().map(|s| s.id).collect();
    let counts = |app: &crate::Workspace| -> Vec<(u32, usize)> {
        ids.iter()
            .filter(|id| app.fields.slices.get(**id).unwrap().visible)
            .map(|id| (*id, app.fields.cuts[id].section.as_ref().unwrap().len()))
            .collect()
    };
    let drawn = app.fields.scene_polygons().unwrap();
    assert_eq!(drawn, counts(&app));
    // Y = 0.5 cuts all eight cells; X = 2 two; Z = 1 four.
    assert_eq!(drawn.iter().map(|(_, n)| *n).collect::<Vec<_>>(), [8, 2, 4]);
    let canvas = node_description(&tree, "Field section view").unwrap();
    for name in ["Plane 1:", "Plane 2:", "Plane 3:"] {
        assert!(canvas.contains(name), "{canvas}");
    }
    assert_eq!(app.fields.scene.as_ref().unwrap().range, [0.0, 7.0]);
    app.fields.set_slice_visible(ids[0], false);
    let tree = frame_at(&mut app, &ctx, size, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let drawn = app.fields.scene_polygons().unwrap();
    assert_eq!(drawn, counts(&app));
    assert_eq!(drawn.len(), 2, "the hidden slice is not drawn");
    let canvas = node_description(&tree, "Field section view").unwrap();
    assert!(
        !canvas.contains("Plane 1:") && canvas.contains("Plane 3:"),
        "{canvas}"
    );
    // The selected slice's own range.
    app.fields.slices.range = Range::Selected;
    frame_at(&mut app, &ctx, size, vec![]);
    let stats = |id: u32| {
        let s = app.fields.cuts[&id].section.clone().unwrap();
        let s = s.stats(app.fields.data.as_ref().unwrap()).unwrap();
        [s.min, s.max]
    };
    let (own, other) = (stats(ids[2]), stats(ids[1]));
    let scene = app.fields.scene.as_ref().unwrap();
    assert_eq!(
        (scene.range, scene.range_label.as_str()),
        (own, "Plane 3 range")
    );
    assert_ne!(own, other);
    // Shared over the visible slices.
    app.fields.slices.range = Range::Visible;
    frame_at(&mut app, &ctx, size, vec![]);
    let scene = app.fields.scene.as_ref().unwrap();
    let shared = [own[0].min(other[0]), own[1].max(other[1])];
    assert_eq!(
        (scene.range, scene.range_label.as_str()),
        (shared, "visible planes range")
    );
}

/// Tab passing through the offset's value box leaves the offset exact: the
/// box shows four significant figures, and reading them back would move
/// the plane (onto another layer of mesh nodes, cutting other cells).
#[cfg(feature = "gui-tests")]
#[test]
fn tabbing_through_the_offset_box_keeps_the_offset() {
    use crate::stage_layout_tests::{context, frame_at, key};
    let size = vec2(1280.0, 800.0);
    let ctx = context();
    let mut app = slices_app(&ctx, size);
    app.fields.set_plane(Axis::Y, 0.123456789);
    frame_at(&mut app, &ctx, size, vec![]);
    let mut on_slider = false;
    for _ in 0..80 {
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        let tree = frame_at(&mut app, &ctx, size, vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        if tree
            .nodes
            .iter()
            .any(|(id, n)| *id == tree.focus && n.role() == egui::accesskit::Role::Slider)
        {
            on_slider = true;
            break;
        }
    }
    assert!(on_slider, "the offset slider takes focus");
    for _ in 0..3 {
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
        );
        frame_at(&mut app, &ctx, size, vec![]);
    }
    assert_eq!(app.fields.plane(), Some((Axis::Y, 0.123456789)));
}

/// A loaded grid big enough to be cut on worker threads.
#[cfg(feature = "gui-tests")]
fn loaded_big(ctx: &egui::Context) -> View {
    let mesh = Arc::new(test_mesh::grid([60, 30, 40], [0.0; 3], [6.0, 3.0, 4.0]));
    assert!(mesh.faces.len() >= INLINE_CUT_FACES);
    let cells = mesh.cells;
    let mut view = View::default();
    view.synchronize(ctx, "saved-case", false);
    view.loaded(Ok((
        mesh,
        Arc::new(Field {
            source: "saved-case".into(),
            time: "1".into(),
            name: "U".into(),
            vector: true,
            dimensions: [0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0],
            values: (0..cells).map(|c| c as f64).collect(),
            range: [0.0, cells as f64 - 1.0],
            density_kg_m3: None,
            density_error: None,
        }),
    )));
    view
}

/// At most `MAX_WORKER_CUTS` slices are cut on worker threads at once; the
/// rest are cut as those finish.
#[cfg(feature = "gui-tests")]
#[test]
fn worker_cuts_are_limited_and_all_finish() {
    let ctx = egui::Context::default();
    let mut view = loaded_big(&ctx);
    let mesh = view.mesh.clone().unwrap();
    for k in 0..9 {
        let id = view.slices.add_default(&mesh.bounds).unwrap();
        view.slices.get_mut(id).unwrap().offset = 0.1 + 0.05 * k as f64;
    }
    view.cuts.clear();
    let mut most = 0;
    for _ in 0..2000 {
        view.synchronize(&ctx, "saved-case", false);
        let running = view.cuts.values().filter(|c| c.cutting.is_some()).count();
        most = most.max(running);
        if running == 0 && view.cuts.values().all(|c| c.section.is_some()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(most <= MAX_WORKER_CUTS && most > 0, "{most} at once");
    assert_eq!(view.cuts.len(), 10);
    assert!(view.cuts.values().all(|c| c.section.is_some()), "all cut");
}

/// A pending cut is not a miss: the shown section is for an older plane.
#[test]
fn a_stale_miss_is_not_reported_for_a_moved_slice() {
    let mut view = loaded("saved-case");
    view.set_plane(Axis::Z, 9.0);
    view.synchronize(&egui::Context::default(), "saved-case", false);
    assert!(view.slice_rows()[0].misses);
    // Moved back onto the fluid, not yet cut.
    view.set_plane(Axis::Z, 1.0);
    assert!(
        !view.slice_rows()[0].misses,
        "the old miss is not the new plane's"
    );
}

/// A slice hidden before its field loads is still cut and summarised.
#[test]
fn a_hidden_slice_keeps_its_summary() {
    let bounds = [[0.0, 0.0, 0.0], [4.0, 1.0, 2.0]];
    let mut slices = Slices::default();
    let id = slices.add_default(&bounds).unwrap();
    slices.set_visible(id, false);
    let mut view = View {
        slices,
        ..Default::default()
    };
    view.synchronize(&egui::Context::default(), "saved-case", false);
    let mut loaded = loaded("saved-case");
    std::mem::swap(&mut loaded.slices, &mut view.slices);
    loaded.cuts.clear();
    loaded.synchronize(&egui::Context::default(), "saved-case", false);
    let row = &loaded.slice_rows()[0];
    assert!(
        row.description
            .starts_with("Hidden. Plane 1: Y = 0.5000 m, |U|"),
        "{}",
        row.description
    );
}

/// With no slice values to scale by, the colour bar says it is the whole
/// field's range.
#[cfg(feature = "gui-tests")]
#[test]
fn the_colour_bar_names_the_field_range_when_it_falls_back() {
    use crate::stage_layout_tests::{context, frame_at};
    let size = vec2(1280.0, 800.0);
    let ctx = context();
    let mut app = slices_app(&ctx, size);
    let id = app.fields.slices.selected().unwrap();
    app.fields.set_slice_visible(id, false);
    frame_at(&mut app, &ctx, size, vec![]);
    let scene = app.fields.scene.as_ref().unwrap();
    assert_eq!(
        (scene.range, scene.range_label.as_str()),
        ([0.0, 7.0], "field range")
    );
    // The selected slice misses: its own range falls back too.
    app.fields.set_slice_visible(id, true);
    app.fields.set_plane(Axis::Z, 9.0);
    app.fields.slices.range = Range::Selected;
    for _ in 0..2 {
        frame_at(&mut app, &ctx, size, vec![]);
    }
    let scene = app.fields.scene.as_ref().unwrap();
    assert_eq!(scene.range_label, "field range");
}

/// Two slices with one name: each row says its own state (rows are matched
/// by id, not name).
#[cfg(feature = "gui-tests")]
#[test]
fn rows_with_one_name_keep_their_own_descriptions() {
    use crate::stage_layout_tests::{context, frame_at};
    let size = vec2(1280.0, 800.0);
    let ctx = context();
    let mut app = slices_app(&ctx, size);
    app.toolbar_slice();
    let ids: Vec<u32> = app.fields.slices.items().iter().map(|s| s.id).collect();
    for id in &ids {
        app.fields.slices.get_mut(*id).unwrap().name = "Same".into();
    }
    app.fields.set_slice_visible(ids[1], false);
    // The strip under the Ribbon leaves the tree shorter: reveal the
    // last slice row so both rows are drawn (#182).
    crate::stage_layout_tests::reveal_row(
        &mut app,
        &ctx,
        size,
        crate::study_tree::slice_row_id(*ids.last().unwrap()),
    );
    let tree = (0..3)
        .map(|_| frame_at(&mut app, &ctx, size, vec![]))
        .last()
        .unwrap()
        .platform_output
        .accesskit_update
        .unwrap();
    let mut described: Vec<String> = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.label() == Some("Same"))
        .filter_map(|(_, n)| n.description().map(|d| d[..6].to_owned()))
        .collect();
    described.sort();
    assert_eq!(described, ["Hidden", "Shown."]);
}

/// The Slice tool says when the list is full.
#[cfg(feature = "gui-tests")]
#[test]
fn slice_refuses_past_the_limit() {
    use super::super::toolbar::Slice;
    let ctx = crate::text::test_context();
    ctx.enable_accesskit();
    let (mut app, _draw) = results_app(&ctx, vec2(1280.0, 800.0));
    while app.fields.slices.items().len() < fluidcraft::slices::MAX_SLICES {
        assert_eq!(app.toolbar_slice(), Slice::Created);
    }
    assert_eq!(app.toolbar_slice(), Slice::Full);
    assert_eq!(app.status, "64 planes at most; remove one first.");
}

/// The slice offset is shown and typed in the model's unit and stored in
/// metres; the summary names only that unit (#148).
#[cfg(feature = "gui-tests")]
#[test]
fn the_slice_offset_shows_and_takes_the_model_unit() {
    use egui::accesskit::{Action, ActionData, ActionRequest, Role, TreeId};
    for (unit, label, summary) in [
        (
            LengthUnit::Millimetre,
            "Plane offset [mm]",
            "Plane 1: Y = 500.0 mm, |U|",
        ),
        (
            LengthUnit::Metre,
            "Plane offset [m]",
            "Plane 1: Y = 0.5000 m, |U|",
        ),
        (
            LengthUnit::Inch,
            "Plane offset [in]",
            "Plane 1: Y = 19.69 in, |U|",
        ),
    ] {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        let mut view = loaded_in("saved-case", unit);
        let run = |view: &mut View, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1280.0, 800.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    // The planes' controls live in the strip under the
                    // Ribbon (#326): the offset slider is there.
                    view.results_strip(ui, "saved-case", false, false);
                    view.controls(ui, "saved-case", false, false);
                    view.show(ui, "saved-case");
                },
            );
            output.textures_delta.clear();
            output.platform_output.accesskit_update.unwrap()
        };
        run(&mut view, vec![]);
        let tree = run(&mut view, vec![]);
        let (id, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| named(&tree, n, label) && n.role() == Role::Slider)
            .unwrap_or_else(|| panic!("{unit:?}: no {label}"));
        let shown = node.numeric_value().unwrap();
        assert!(
            (shown - unit.from_metres(0.5)).abs() < 1e-9,
            "{unit:?}: {shown}"
        );
        // The grid spans y 0 to 1 m; the slider reaches 5 % past each side.
        let (lo, hi) = (
            node.min_numeric_value().unwrap(),
            node.max_numeric_value().unwrap(),
        );
        assert!(
            (lo - unit.from_metres(-0.05)).abs() < 1e-9,
            "{unit:?}: {lo}"
        );
        assert!((hi - unit.from_metres(1.05)).abs() < 1e-9, "{unit:?}: {hi}");
        assert!(
            view.summary_text().starts_with(summary),
            "{}",
            view.summary_text()
        );
        // No text names a second unit.
        for (_, n) in &tree.nodes {
            for text in [n.label(), n.value()].into_iter().flatten() {
                if unit != LengthUnit::Metre {
                    assert!(!text.contains("[m]") && !text.contains(" m,"), "{text}");
                }
            }
        }
        // A summary already announced follows a change of unit.
        let other = if unit == LengthUnit::Metre {
            LengthUnit::Millimetre
        } else {
            LengthUnit::Metre
        };
        let before = view.status.clone();
        assert_eq!(before, view.summary_text());
        view.set_length(other);
        assert_eq!(view.status, view.summary_text());
        assert_ne!(view.status, before);
        view.set_length(unit);
        assert_eq!(view.status, before);
        // A typed offset is in the unit and is stored in metres.
        let id = *id;
        run(
            &mut view,
            vec![egui::Event::AccessKitActionRequest(ActionRequest {
                action: Action::SetValue,
                target_tree: TreeId::ROOT,
                target_node: id,
                data: Some(ActionData::NumericValue(unit.from_metres(0.25))),
            })],
        );
        let id = view.slices.selected().unwrap();
        let offset = view.slices.get(id).unwrap().offset;
        assert!((offset - 0.25).abs() < 1e-12, "{unit:?}: stored {offset}");
        // Unedited, the offset keeps its exact value in metres.
        run(&mut view, vec![]);
        assert_eq!(view.slices.get(id).unwrap().offset, offset);
    }
}

/// The field view's rect and its compass's centre, as drawn at `size`.
#[cfg(feature = "gui-tests")]
fn field_compass(
    app: &mut crate::Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
) -> (Rect, egui::Pos2) {
    crate::stage_layout_tests::frame_at(app, ctx, size, vec![]);
    let (rect, _) = app.fields.layout.expect("the field view");
    (rect, crate::compass_centre(rect))
}

/// A click (press and release) at `at`.
#[cfg(feature = "gui-tests")]
pub(super) fn click_at(
    app: &mut crate::Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    at: egui::Pos2,
) {
    for pressed in [true, false] {
        crate::stage_layout_tests::frame_at(
            app,
            ctx,
            size,
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    crate::stage_layout_tests::frame_at(app, ctx, size, vec![]);
}

/// The compass is on Results too (#131), top right as on Geometry, named,
/// and the colour legend stays clear of it, inside the view.
#[cfg(feature = "gui-tests")]
#[test]
fn results_has_the_named_compass_top_right_clear_of_the_legend() {
    use crate::stage_layout_tests::{context, frame_at, labels, SIZES};
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        assert!(app.fields.slices.selected().is_some(), "a slice");
        let (rect, _) = field_compass(&mut app, &ctx, size);
        let compass = crate::compass_rect(rect);
        assert_eq!(
            (rect.right() - compass.right(), compass.top() - rect.top()),
            (8.0, 8.0),
            "{size:?}: top right, as on Geometry"
        );
        assert!(rect.contains_rect(compass), "{size:?}");
        let shown = labels(frame_at(&mut app, &ctx, size, vec![]));
        assert!(
            shown.iter().any(|l| l == "Fit view (compass)")
                && shown.iter().any(|l| l == "Field section view"),
            "{size:?}: {shown:?}"
        );
        let legend = app.fields.legend.expect("the legend is drawn");
        assert!(
            rect.contains_rect(legend),
            "{size:?}: {legend:?} in {rect:?}"
        );
        assert!(
            !legend.intersects(compass),
            "{size:?}: legend {legend:?} under the compass {compass:?}"
        );
    }
}

/// A click on a tip looks along it on the field view's camera; the Home
/// chip fits it at the one shared orientation (#240). The surface camera
/// stays.
#[cfg(feature = "gui-tests")]
#[test]
fn results_compass_tip_snaps_and_home_fits_the_field_view() {
    use crate::stage_layout_tests::{context, SIZES};
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        let geometry = (app.yaw, app.pitch, app.zoom);
        app.fields.roll = 0.8;
        let (_, centre) = field_compass(&mut app, &ctx, size);
        let axes = crate::view_axes(app.fields.orientation());
        let (_, direction, at, _) = *solidcraft_ui_kit::view_compass::tips(&axes, centre)
            .last()
            .unwrap();
        click_at(&mut app, &ctx, size, at);
        assert!(
            near(app.fields.yaw, (-direction[0]).atan2(-direction[1]))
                && near(app.fields.pitch, direction[2].asin())
                && app.fields.roll == 0.0,
            "{size:?}: ({}, {}) for {direction:?}",
            app.fields.yaw,
            app.fields.pitch
        );
        app.fields.zoom = 3.0;
        app.fields.pan = vec2(20.0, 0.0);
        app.fields.roll = 0.8;
        click_at(&mut app, &ctx, size, centre + vec2(-37.0, -37.0));
        // The one shared orientation (#240), whatever plane is selected.
        let facing = (crate::HOME_YAW, crate::HOME_PITCH);
        assert_eq!((app.fields.yaw, app.fields.pitch), facing, "{size:?}");
        assert_eq!(app.fields.roll, 0.0, "{size:?}: Home is level");
        assert_eq!(
            (app.fields.zoom, app.fields.pan),
            (1.0, egui::Vec2::ZERO),
            "{size:?}"
        );
        assert_eq!((app.yaw, app.pitch, app.zoom), geometry, "{size:?}");
    }
}

/// #258: on its side, the field view dragged to the right, or turned with the
/// right arrow, tips the model instead of turning it: it follows the screen.
#[cfg(feature = "gui-tests")]
#[test]
fn a_rolled_field_view_orbits_on_screen() {
    use crate::stage_layout_tests::{context, drag, SIZES};
    let side = std::f64::consts::FRAC_PI_2;
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        let (rect, centre) = field_compass(&mut app, &ctx, size);
        // Away from the Plane's handle, and on the compass.
        let away = rect.left_bottom() + vec2(30.0, -30.0);
        for from in [away, centre + vec2(-6.0, 22.0)] {
            (app.fields.yaw, app.fields.pitch, app.fields.roll) = (0.3, 0.0, side);
            let steps = [10.0, 30.0, 50.0].map(|x| from + vec2(x, 0.0));
            let primary = egui::PointerButton::Primary;
            let none = egui::Modifiers::NONE;
            drag(&mut app, &ctx, size, primary, from, &steps, none);
            assert!((app.fields.yaw - 0.3).abs() < 1e-9, "{size:?} {from:?}");
            assert!(app.fields.pitch < -0.3, "{size:?} {from:?}");
        }
        for (key, pitch) in [(egui::Key::ArrowRight, -0.1), (egui::Key::ArrowLeft, 0.1)] {
            (app.fields.yaw, app.fields.pitch, app.fields.roll) = (0.3, 0.0, side);
            app.fields.camera_key(key, false);
            assert!((app.fields.yaw - 0.3).abs() < 1e-9, "{key:?}");
            assert!((app.fields.pitch - pitch).abs() < 1e-9, "{key:?}");
        }
    }
}

/// A drag on the compass orbits the field view as on Geometry (Shift snaps
/// to the nearest axis view) and nothing else; a drag elsewhere is as before.
#[cfg(feature = "gui-tests")]
#[test]
fn results_compass_drag_orbits_and_a_drag_elsewhere_is_unchanged() {
    use crate::stage_layout_tests::{context, drag, SIZES};
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        let (_, centre) = field_compass(&mut app, &ctx, size);
        let (yaw, pitch) = (app.fields.yaw, app.fields.pitch);
        let (zoom, pan) = (app.fields.zoom, app.fields.pan);
        let from = centre + vec2(-6.0, 22.0);
        let steps = [vec2(10.0, 0.0), vec2(30.0, 4.0), vec2(50.0, 8.0)].map(|d| from + d);
        let primary = egui::PointerButton::Primary;
        drag(
            &mut app,
            &ctx,
            size,
            primary,
            from,
            &steps,
            egui::Modifiers::NONE,
        );
        assert!(
            near(app.fields.yaw, yaw + 0.5),
            "{size:?}: yaw {} from {yaw}",
            app.fields.yaw
        );
        assert!(
            near(app.fields.pitch, (pitch + 0.08).clamp(-1.55, 1.55)),
            "{size:?}: pitch {} from {pitch}",
            app.fields.pitch
        );
        assert_eq!((app.fields.zoom, app.fields.pan), (zoom, pan), "{size:?}");
        // With Shift it snaps to the nearest axis view.
        let steps = [vec2(10.0, 0.0), vec2(20.0, 0.0)].map(|d| from + d);
        drag(
            &mut app,
            &ctx,
            size,
            primary,
            from,
            &steps,
            egui::Modifiers::SHIFT,
        );
        let snapped = solidcraft_ui_kit::view_compass::AXES.iter().any(|(_, d)| {
            near(app.fields.yaw, (-d[0]).atan2(-d[1])) && near(app.fields.pitch, d[2].asin())
        });
        assert!(
            snapped,
            "{size:?}: ({}, {})",
            app.fields.yaw, app.fields.pitch
        );
        // Elsewhere the left button orbits and the middle one pans, as before
        // (away from the selected Plane's handle at the centre, #195).
        let (rect, _) = field_compass(&mut app, &ctx, size);
        let from = rect.center() + vec2(-90.0, 60.0);
        let steps = [vec2(10.0, 0.0), vec2(30.0, 4.0), vec2(50.0, 8.0)].map(|d| from + d);
        let (yaw, pitch) = (app.fields.yaw, app.fields.pitch);
        drag(
            &mut app,
            &ctx,
            size,
            primary,
            from,
            &steps,
            egui::Modifiers::NONE,
        );
        assert!(
            app.fields.yaw > yaw && app.fields.pitch != pitch,
            "{size:?}: ({}, {}) from ({yaw}, {pitch})",
            app.fields.yaw,
            app.fields.pitch
        );
        let (yaw, pitch, pan) = (app.fields.yaw, app.fields.pitch, app.fields.pan);
        drag(
            &mut app,
            &ctx,
            size,
            egui::PointerButton::Middle,
            from,
            &steps,
            egui::Modifiers::NONE,
        );
        assert!(app.fields.pan.x > pan.x, "{size:?}: middle pans");
        assert_eq!((app.fields.yaw, app.fields.pitch), (yaw, pitch), "{size:?}");
    }
}

/// A click or drag in the Field section view focuses it without its focus
/// ring; Tab to it shows the ring (#131). Its keys work either way.
#[cfg(feature = "gui-tests")]
#[test]
fn the_field_view_shows_its_focus_ring_after_tab_but_not_after_a_click_or_drag() {
    use crate::stage_layout_tests::{context, drag, focus_label, frame_at, press, SIZES};
    use crate::view_focus_tests::{
        focus_ring_at, focus_ring_painted, keyboard_activation_keeps_the_ring,
    };
    // The focus after a few frames; in the last, whether the ring is painted
    // around the view, or anywhere at all.
    let settled = |app: &mut crate::Workspace, ctx: &egui::Context, size, view| {
        let mut output = frame_at(app, ctx, size, vec![]);
        for _ in 0..3 {
            output = frame_at(app, ctx, size, vec![]);
        }
        let ring = (focus_ring_at(&output, view), focus_ring_painted(&output));
        (focus_label(output), ring)
    };
    let name = Some("Field section view");
    for size in SIZES {
        let ctx = context();
        let mut app = slices_app(&ctx, size);
        field_compass(&mut app, &ctx, size);
        let (rect, clip) = app.fields.layout.expect("the field view");
        let view = rect.intersect(clip);
        let inside = view.center() + vec2(0.0, 40.0);

        click_at(&mut app, &ctx, size, inside);
        let (focus, (_, ring)) = settled(&mut app, &ctx, size, view);
        assert_eq!(focus.as_deref(), name, "{size:?}: a click focuses");
        assert!(!ring, "{size:?}: no focus ring after a click");
        let yaw = app.fields.yaw;
        press(
            &mut app,
            &ctx,
            size,
            egui::Key::ArrowLeft,
            egui::Modifiers::NONE,
        );
        assert!(
            app.fields.yaw != yaw,
            "{size:?}: arrows orbit after a click"
        );
        assert!(!settled(&mut app, &ctx, size, view).1 .1, "{size:?}");

        // Tab away and back: focus arrives by keyboard.
        assert!(
            tab_to_at(&mut app, &ctx, size, "Field section view"),
            "{size:?}"
        );
        let (focus, (ring, any)) = settled(&mut app, &ctx, size, view);
        assert_eq!(focus.as_deref(), name, "{size:?}");
        assert!(ring, "{size:?}: the focus ring after Tab");
        assert!(any, "{size:?}: the no-ring check sees the ring");
        // Space, Enter and an accessibility Click are not pointer clicks.
        keyboard_activation_keeps_the_ring(
            &mut app,
            &ctx,
            size,
            "Field section view",
            &|app, _| {
                let (rect, clip) = app.fields.layout.expect("the field view");
                rect.intersect(clip)
            },
        );
        let zoom = app.fields.zoom;
        press(&mut app, &ctx, size, egui::Key::Plus, egui::Modifiers::NONE);
        assert!(app.fields.zoom > zoom, "{size:?}: plus zooms after Tab");

        click_at(&mut app, &ctx, size, inside);
        let (focus, (_, ring)) = settled(&mut app, &ctx, size, view);
        assert_eq!(focus.as_deref(), name, "{size:?}");
        assert!(!ring, "{size:?}: a click hides the ring");

        // A drag (orbit) from an unfocused view focuses it, without a ring.
        assert!(
            tab_to_at(&mut app, &ctx, size, "Solve"),
            "{size:?}: Tab away"
        );
        let yaw = app.fields.yaw;
        drag(
            &mut app,
            &ctx,
            size,
            egui::PointerButton::Primary,
            inside,
            &[inside + vec2(20.0, 0.0), inside + vec2(40.0, 0.0)],
            egui::Modifiers::NONE,
        );
        assert!(app.fields.yaw != yaw, "{size:?}: the drag orbited");
        let (focus, (_, ring)) = settled(&mut app, &ctx, size, view);
        assert_eq!(focus.as_deref(), name, "{size:?}: a drag focuses");
        assert!(!ring, "{size:?}: no focus ring after a drag");
        let yaw = app.fields.yaw;
        press(
            &mut app,
            &ctx,
            size,
            egui::Key::ArrowRight,
            egui::Modifiers::NONE,
        );
        assert!(app.fields.yaw != yaw, "{size:?}: arrows orbit after a drag");
    }
}

/// #311: a completed solve lands on Results and loads the saved field
/// without an extra click: U by default, at the latest saved time.
#[cfg(feature = "gui-tests")]
#[test]
fn solve_completion_loads_the_saved_field() {
    use crate::animation::tests::{saved_case, settle, TIMES};
    let ctx = crate::stage_layout_tests::context();
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let mut app = crate::Workspace {
        stage: crate::RESULTS,
        home_page: false,
        case: case.clone(),
        ..Default::default()
    };
    for _ in 0..3 {
        crate::stage_layout_tests::frame_at(
            &mut app,
            &ctx,
            crate::stage_layout_tests::SIZES[0],
            vec![],
        );
    }
    assert!(app.fields.data.is_none(), "{}", app.fields.status);
    // The solve finishes outside a frame, as the job's poll does.
    app.solving = true;
    app.finish_terminal(&ctx, Ok(()));
    settle(&mut app, &ctx, crate::stage_layout_tests::SIZES[0]);
    assert!(app.fields.data.is_some(), "{}", app.fields.status);
    assert_eq!(app.fields.field, "U");
    assert_eq!(app.fields.time, *TIMES.last().unwrap());
    assert!(app.status.starts_with("Solve completed"), "{}", app.status);
}

/// #311: the field the user last selected wins when the results have it.
#[cfg(feature = "gui-tests")]
#[test]
fn solve_completion_keeps_the_last_selected_field() {
    use crate::animation::tests::{saved_case, settle, TIMES};
    let ctx = crate::stage_layout_tests::context();
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    // A saved pressure beside the velocity: the user's last pick wins.
    let mesh = test_mesh::grid([4, 2, 2], [0.0; 3], [2.0, 1.0, 1.0]);
    let pressure: Vec<f64> = (0..mesh.cells).map(|c| c as f64).collect();
    for time in &TIMES {
        test_mesh::write_field(dir.path(), time, "p", Style::Ascii, false, &pressure, &[]);
    }
    let mut app = crate::Workspace {
        stage: crate::RESULTS,
        home_page: false,
        case: case.clone(),
        ..Default::default()
    };
    for _ in 0..3 {
        crate::stage_layout_tests::frame_at(
            &mut app,
            &ctx,
            crate::stage_layout_tests::SIZES[0],
            vec![],
        );
    }
    // The first frame synchronised the View to the case; the pick comes
    // after that, as selecting the field in the Results view does.
    app.fields.field = "p".into();
    app.solving = true;
    app.finish_terminal(&ctx, Ok(()));
    settle(&mut app, &ctx, crate::stage_layout_tests::SIZES[0]);
    assert!(app.fields.data.is_some(), "{}", app.fields.status);
    assert_eq!(app.fields.field, "p");
}

/// #333: the saved-time and result-quantity controls have two homes — the
/// Results controls in the task pane and the Global tool's strip under
/// the Ribbon — and the contract (owner decision, 2026-12-14) makes them
/// one: one state, one handler (`choose_global_time` /
/// `choose_global_field`), and choosing reloads the results at once
/// everywhere. There is no "Load saved field" button and no staging step:
/// a pick in either home is the other's next frame.
#[cfg(feature = "gui-tests")]
#[test]
fn the_synced_result_selection_reloads_at_once_from_both_homes() {
    use crate::animation::tests::{results, saved_case, settle, tree, TIMES};
    use crate::stage_layout_tests::{click_named, context};
    use egui::accesskit::Role;

    // A saved case with U and p at every saved time: two result quantities
    // to choose between, as both homes offer.
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let cells = test_mesh::grid([4, 2, 2], [0.0; 3], [2.0, 1.0, 1.0]).cells;
    for time in TIMES {
        test_mesh::write_field(
            dir.path(),
            time,
            "p",
            Style::Ascii,
            false,
            &vec![1.0; cells],
            &[],
        );
    }
    let latest = *TIMES.last().unwrap();
    // The choices list both time combos offer (#327): "Last" first, then
    // the saved times.
    let mut choices = vec!["Last".to_owned()];
    choices.extend(TIMES.iter().map(|&time| time.to_owned()));

    for size in [vec2(900.0, 600.0), vec2(1280.0, 800.0)] {
        let ctx = context();
        let mut app = results(&ctx, size, &case);
        // The latest saved time and the default quantity are loaded.
        assert_eq!(app.fields.time, latest, "{size:?}");
        assert_eq!(app.fields.field, "U", "{size:?}");

        // --- The Results controls: choosing is the load. ---
        // No staging step: the old "Load saved field" button is gone from
        // the window, and no button of any Load name takes its place.
        let has_load_button = |app: &mut crate::Workspace, ctx: &egui::Context| {
            let t = tree(app, ctx, size);
            t.nodes.iter().any(|(_, n)| {
                n.label().is_some_and(|l| l.starts_with("Load saved"))
                    || (n.role() == Role::Button
                        && n.label().is_some_and(|l| l.starts_with("Load")))
            })
        };
        assert!(
            !has_load_button(&mut app, &ctx),
            "{size:?}: no Load button is present"
        );
        let t = tree(&mut app, &ctx, size);
        for name in ["Discover saved times", "Saved time: Last", "Field: U"] {
            assert!(
                t.nodes.iter().any(|(_, n)| n.label() == Some(name)),
                "{size:?}: {name} is there"
            );
        }
        // The Results controls' time combo offers the choices list.
        assert_eq!(
            combo_choices(&mut app, &ctx, size, "Saved time", Home::Pane),
            choices,
            "{size:?}: the Results controls' time choices"
        );

        // Choosing a saved time reloads at once: on the pick's own frame
        // the read is either in flight or already collected into the new
        // result — there is no staging step between choosing and loading,
        // and the old result is never what stands after the pick.
        pick(&mut app, &ctx, size, "Saved time", "1.5", Home::Pane);
        assert!(
            app.fields.loading.is_some()
                || app.fields.data.as_ref().is_some_and(|d| d.time == "1.5"),
            "{size:?}: the chosen time reloads at once"
        );
        settle(&mut app, &ctx, size);
        assert_eq!(app.fields.time, "1.5", "{size:?}");
        assert!(
            app.fields.summary_text().contains("|U| at time 1.5"),
            "{size:?}: {}",
            app.fields.summary_text()
        );

        // Choosing the result quantity reloads at once too.
        pick(&mut app, &ctx, size, "Field", "p", Home::Pane);
        assert!(
            app.fields.loading.is_some() || app.fields.data.as_ref().is_some_and(|d| d.name == "p"),
            "{size:?}: the chosen quantity reloads at once"
        );
        settle(&mut app, &ctx, size);
        assert_eq!(app.fields.data.as_ref().unwrap().name, "p", "{size:?}");
        assert_eq!(app.fields.data.as_ref().unwrap().time, "1.5", "{size:?}");

        // --- The Global tool's strip: one state, one handler. ---
        assert!(click_named(&mut app, &ctx, size, "Global"), "{size:?}");
        assert!(app.fields.global.open, "{size:?}");
        assert!(
            !has_load_button(&mut app, &ctx),
            "{size:?}: no Load button is present with the strip open"
        );
        // The picks made in the Results controls are the strip's next
        // frame: the shared state, visible in the other home.
        let t = tree(&mut app, &ctx, size);
        assert_eq!(
            combo_value(&t, "Saved time", Home::Strip).as_deref(),
            Some("1.5"),
            "{size:?}: the strip shows the Results controls' time"
        );
        assert_eq!(
            combo_value(&t, "Result quantity", Home::Strip).as_deref(),
            Some("p"),
            "{size:?}: the strip shows the Results controls' quantity"
        );
        // The strip's time combo offers the same choices list.
        assert_eq!(
            combo_choices(&mut app, &ctx, size, "Saved time", Home::Strip),
            choices,
            "{size:?}: the Global tool's time choices"
        );

        // A pick in the strip behaves identically: the read is in flight
        // on the pick's own frame, and "Last" resolves to the latest
        // saved time.
        pick(&mut app, &ctx, size, "Saved time", "Last", Home::Strip);
        assert!(
            app.fields.loading.is_some()
                || app.fields.data.as_ref().is_some_and(|d| d.time == latest),
            "{size:?}: the strip's pick reloads at once"
        );
        settle(&mut app, &ctx, size);
        assert_eq!(
            app.fields.time, latest,
            "{size:?}: Last resolves to the latest saved time"
        );
        // ... and the Results controls show the strip's pick.
        let t = tree(&mut app, &ctx, size);
        assert_eq!(
            combo_value(&t, "Saved time", Home::Pane).as_deref(),
            Some("Last"),
            "{size:?}: the Results controls show the strip's time"
        );

        // "Last" resolves to the latest in the Results controls too: move
        // the time away from it with the strip, then choose "Last" there.
        pick(&mut app, &ctx, size, "Saved time", "1.5", Home::Strip);
        settle(&mut app, &ctx, size);
        assert_eq!(app.fields.time, "1.5", "{size:?}");
        pick(&mut app, &ctx, size, "Saved time", "Last", Home::Pane);
        assert!(
            app.fields.loading.is_some()
                || app.fields.data.as_ref().is_some_and(|d| d.time == latest),
            "{size:?}: the Results controls' Last reloads at once"
        );
        settle(&mut app, &ctx, size);
        assert_eq!(
            app.fields.time, latest,
            "{size:?}: Last resolves to the latest saved time in the Results controls too"
        );
        let t = tree(&mut app, &ctx, size);
        assert_eq!(
            combo_value(&t, "Saved time", Home::Strip).as_deref(),
            Some("Last"),
            "{size:?}: the strip shows the Results controls' Last"
        );

        // The quantity crosses back the same way.
        pick(&mut app, &ctx, size, "Result quantity", "U", Home::Strip);
        settle(&mut app, &ctx, size);
        assert_eq!(app.fields.data.as_ref().unwrap().name, "U", "{size:?}");
        let t = tree(&mut app, &ctx, size);
        assert_eq!(
            combo_value(&t, "Field", Home::Pane).as_deref(),
            Some("U"),
            "{size:?}: the Results controls show the strip's quantity"
        );
    }
}

// #333 helpers: the two homes' combos, driven by pointer as a user
// drives them.

/// The home a combo lives in: the Global tool's strip under the Ribbon,
/// or the Results controls in the task pane. With the Global tool open
/// both homes have a "Saved time" combo; the home selects which one a
/// helper drives. The strip is docked under the Ribbon: its combo is the
/// topmost, the task pane's the lowest.
#[cfg(feature = "gui-tests")]
#[derive(Clone, Copy)]
enum Home {
    /// The Global tool's strip under the Ribbon.
    Strip,
    /// The Results controls in the task pane.
    Pane,
}

/// The centre of an accesskit rect, as a pointer position.
#[cfg(feature = "gui-tests")]
fn combo_centre(b: egui::accesskit::Rect) -> egui::Pos2 {
    egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
}

/// The `combo_label` combos in `tree`, ordered by the home `home`
/// selects: [`Home::Strip`] first (the strip docks under the Ribbon),
/// else [`Home::Pane`].
#[cfg(feature = "gui-tests")]
fn combo_candidates<'a>(
    tree: &'a egui::accesskit::TreeUpdate,
    combo_label: &str,
    home: Home,
) -> Vec<(f64, &'a egui::accesskit::Node)> {
    use egui::accesskit::Role;
    let named = format!("{combo_label}: ");
    let mut candidates: Vec<(f64, &egui::accesskit::Node)> = tree
        .nodes
        .iter()
        .map(|(_, n)| n)
        .filter(|n| {
            n.role() == Role::ComboBox
                && n.label()
                    .is_some_and(|l| l == combo_label || l.starts_with(&named))
        })
        .filter_map(|n| Some((n.bounds()?.y0, n)))
        .collect();
    candidates.sort_by(|a, b| match home {
        Home::Strip => a.0.total_cmp(&b.0),
        Home::Pane => b.0.total_cmp(&a.0),
    });
    candidates
}

/// The bounds of the `combo_label` combo, by the home `home` selects.
#[cfg(feature = "gui-tests")]
fn combo_bounds(
    app: &mut crate::Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    combo_label: &str,
    home: Home,
) -> egui::accesskit::Rect {
    let tree = crate::animation::tests::tree(app, ctx, size);
    let candidates = combo_candidates(&tree, combo_label, home);
    let (_, n) = candidates
        .first()
        .unwrap_or_else(|| panic!("no {combo_label} combo"));
    n.bounds().expect("the combo has bounds")
}

/// The value the `combo_label` combo shows in `tree`, by the home `home`
/// selects: its accessible value ("Last" for the latest saved time).
#[cfg(feature = "gui-tests")]
fn combo_value(
    tree: &egui::accesskit::TreeUpdate,
    combo_label: &str,
    home: Home,
) -> Option<String> {
    let candidates = combo_candidates(tree, combo_label, home);
    let (_, n) = candidates.first()?;
    Some(n.value()?.to_owned())
}

/// The Button nodes in `tree` as (label, rect), in tree order: the
/// popup's items are among them while a combo is open.
#[cfg(feature = "gui-tests")]
fn buttons(tree: &egui::accesskit::TreeUpdate) -> Vec<(&str, egui::accesskit::Rect)> {
    use egui::accesskit::Role;
    tree.nodes
        .iter()
        .map(|(_, n)| n)
        .filter(|n| n.role() == Role::Button)
        .filter_map(|n| Some((n.label()?, n.bounds()?)))
        .collect()
}

/// The choices the `combo_label` combo offers while open, top to bottom:
/// open it with a click, and the popup's items are the Button labels the
/// window did not have before, in y order. Escape closes it again without
/// choosing.
#[cfg(feature = "gui-tests")]
fn combo_choices(
    app: &mut crate::Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    combo_label: &str,
    home: Home,
) -> Vec<String> {
    use crate::stage_layout_tests::press;
    let tree = crate::animation::tests::tree(app, ctx, size);
    let before: Vec<String> = buttons(&tree)
        .into_iter()
        .map(|(label, _)| label.to_owned())
        .collect();
    let at = combo_centre(combo_bounds(app, ctx, size, combo_label, home));
    click_with(app, ctx, size, at, egui::PointerButton::Primary);
    // A frame for the popup to lay out.
    frame_at_size(app, ctx, size);
    let tree = crate::animation::tests::tree(app, ctx, size);
    let after = buttons(&tree);
    let mut items: Vec<(f64, String)> = after
        .into_iter()
        .filter(|(label, _)| !before.iter().any(|b| b == *label))
        .map(|(label, b)| (b.y0, label.to_owned()))
        .collect();
    items.sort_by(|a, b| a.0.total_cmp(&b.0));
    press(app, ctx, size, egui::Key::Escape, egui::Modifiers::NONE);
    frame_at_size(app, ctx, size);
    items.into_iter().map(|(_, label)| label).collect()
}

/// Presses and releases the primary button at `at`, one frame each, and
/// stops: no frame follows the release, so a combo item's choice handler
/// has run but nothing has collected its result yet.
#[cfg(feature = "gui-tests")]
fn press_release_at(
    app: &mut crate::Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    at: egui::Pos2,
) {
    for pressed in [true, false] {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events: vec![
                    egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                    egui::Event::PointerMoved(at),
                    egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
    }
}

/// Picks `item` in the `combo_label` combo, by pointer: the combo opens
/// and the item is clicked, stopping at the release frame — the pick's
/// handler has run by then, so the caller can see the reload it started
/// still in flight.
#[cfg(feature = "gui-tests")]
fn pick(
    app: &mut crate::Workspace,
    ctx: &egui::Context,
    size: egui::Vec2,
    combo_label: &str,
    item: &str,
    home: Home,
) {
    let combo = combo_bounds(app, ctx, size, combo_label, home);
    let at = combo_centre(combo);
    click_with(app, ctx, size, at, egui::PointerButton::Primary);
    // A frame for the popup to lay out.
    frame_at_size(app, ctx, size);
    let tree = crate::animation::tests::tree(app, ctx, size);
    let item_at = buttons(&tree)
        .into_iter()
        .find(|(label, b)| *label == item && b.y0 > combo.y1)
        .map(|(_, b)| combo_centre(b))
        .unwrap_or_else(|| panic!("no {item} in the {combo_label} popup"));
    press_release_at(app, ctx, size, item_at);
}

/// #334, #345: the Global tool's strip offers a vector result quantity
/// choice alongside the scalar one. Choosing a vector quantity loads its
/// components off-thread and draws the arrows over the whole model at
/// the current grid spacing; a new saved time reloads the arrows at that
/// time; "None" clears them. The scalar quantity choices are unchanged
/// (#326, #333): the vector quantity is added alongside, not instead of
/// them.
/// #334: the arrows are drawn on the model, not off it: every endpoint
/// goes through the scene's own frame (`picture::local` — centred on the
/// bounds, unit extent), so no endpoint leaves the model's extent. In raw
/// metres the arrows drew as a lattice spilling outside the boundary.
#[cfg(feature = "gui-tests")]
#[test]
fn the_global_vector_arrows_land_on_the_model() {
    use crate::animation::tests::{results, saved_case, settle, TIMES};
    use crate::stage_layout_tests::{click_named, context};

    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let size = vec2(1280.0, 800.0);
    let ctx = context();
    let mut app = results(&ctx, size, &case);
    // #345: a coarse grid spacing keeps the drawn arrows few: this test
    // is about where arrows land, not how many.
    app.fields.vector_spacing = Some(0.25);
    assert!(click_named(&mut app, &ctx, size, "Global"));
    pick(&mut app, &ctx, size, "Vector quantity", "U", Home::Strip);
    settle(&mut app, &ctx, size);
    assert!(!app.fields.arrows.is_empty(), "{}", app.fields.status);

    let limit = 0.75; // the unit-extent model plus one arrow's reach
    for ((a, b), _) in app.fields.scene_arrows() {
        for p in [a, b] {
            for c in p {
                assert!(
                    c.abs() <= limit,
                    "an arrow endpoint is off the model: {p:?}"
                );
            }
        }
    }
}

/// #345: the Global strip's grid spacing control samples the vector
/// arrows on a lattice. The strip offers the spacing slider, its numeric
/// entry and Reset; the spacing decides the arrow count (one arrow per
/// lattice point whose containing cell is non-zero); an out-of-range
/// entry is rejected with a message naming the bounds while the last
/// valid spacing stays applied; a valid entry applies in the display
/// unit and resamples; Reset restores the readable default; and the
/// changes are announced.
#[cfg(feature = "gui-tests")]
#[test]
fn the_grid_spacing_control_samples_the_vector_arrows() {
    use crate::animation::tests::{results, saved_case, settle, TIMES};
    use crate::stage_layout_tests::{click_named, context};

    // A saved case with only the vector quantity U at every saved time:
    // a 4 × 2 × 2 grid on [0,2] × [0,1] × [0,1], cell size 0.5 m. The
    // spacing bounds are [5, 250] mm (base = the 1 m smallest extent),
    // and the default is (2 m³ / 100,000)^(1/3) ≈ 27.14 mm.
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);

    for size in [vec2(900.0, 600.0), vec2(1280.0, 800.0)] {
        let ctx = context();
        let mut app = results(&ctx, size, &case);
        // The Global tool's strip is open and offers both quantities: the
        // scalar choices are unchanged, the vector choices are new.
        assert!(click_named(&mut app, &ctx, size, "Global"), "{size:?}");
        assert_eq!(
            combo_choices(&mut app, &ctx, size, "Result quantity", Home::Strip),
            ["U".to_owned()],
            "{size:?}: the scalar quantity choices are unchanged"
        );
        assert_eq!(
            combo_choices(&mut app, &ctx, size, "Vector quantity", Home::Strip),
            ["None".to_owned(), "U".to_owned()],
            "{size:?}: the vector quantity choices"
        );
        // #345: the strip offers the grid spacing: the slider, its entry
        // and Reset.
        let tree = crate::animation::tests::tree(&mut app, &ctx, size);
        assert!(
            tree.nodes.iter().any(|(_, n)| {
                named(&tree, n, "Grid spacing [mm]") && n.role() == egui::accesskit::Role::Slider
            }),
            "{size:?}: the spacing slider is labelled in the length unit"
        );
        assert!(
            buttons(&tree)
                .iter()
                .any(|(label, _)| *label == "Reset grid spacing"),
            "{size:?}: Reset is offered"
        );

        // A coarse spacing chosen before the load keeps the drawn arrows
        // few and the counts exact: at 250 mm the lattice is 9 × 5 × 5 =
        // 225 points over the box, and at the latest saved time every
        // cell's velocity is non-zero.
        app.fields.vector_spacing = Some(0.25);
        pick(&mut app, &ctx, size, "Vector quantity", "U", Home::Strip);
        settle(&mut app, &ctx, size);
        assert_eq!(
            app.fields.arrows.len(),
            225,
            "{size:?}: one arrow per lattice point: {}",
            app.fields.status
        );

        // An out-of-range entry is rejected with a message naming the
        // bounds; the last valid spacing stays applied and the arrows
        // stand.
        app.fields.vector_spacing_text = "300".into();
        assert!(
            !app.fields.apply_spacing_entry(),
            "{size:?}: 300 mm is beyond the coarse bound"
        );
        let error = app
            .fields
            .vector_spacing_error
            .clone()
            .expect("a rejection message");
        assert!(
            error.contains("250"),
            "{size:?}: the message names the bounds: {error}"
        );
        assert_eq!(
            app.fields.vector_spacing,
            Some(0.25),
            "{size:?}: the spacing stays"
        );
        assert_eq!(app.fields.arrows.len(), 225, "{size:?}: the arrows stand");

        // Below the fine bound and unparseable text are refused too, with
        // the bounds named and the last valid spacing kept.
        app.fields.vector_spacing_text = "1".into();
        assert!(
            !app.fields.apply_spacing_entry(),
            "{size:?}: 1 mm is below the fine bound"
        );
        let error = app
            .fields
            .vector_spacing_error
            .clone()
            .expect("a rejection message");
        assert!(
            error.contains("5") && error.contains("250"),
            "{size:?}: the message names the bounds: {error}"
        );
        app.fields.vector_spacing_text = "abc".into();
        assert!(
            !app.fields.apply_spacing_entry(),
            "{size:?}: unparseable text is refused"
        );
        assert_eq!(
            app.fields.vector_spacing,
            Some(0.25),
            "{size:?}: the spacing stays after a refusal"
        );

        // A model change re-clamps a chosen spacing into the new bounds.
        app.fields.vector_spacing = Some(10.0);
        app.fields.clamp_spacing();
        assert!(
            (app.fields.vector_spacing.unwrap() - 0.25).abs() < 1e-12,
            "{size:?}: the choice is clamped: {:?}",
            app.fields.vector_spacing
        );
        app.fields.vector_spacing = Some(0.25);

        // A valid entry applies in the display unit and resamples: at
        // 125 mm the lattice is 17 × 9 × 9 = 1377 points.
        app.fields.vector_spacing_text = "125".into();
        assert!(
            app.fields.apply_spacing_entry(),
            "{size:?}: 125 mm is within the bounds"
        );
        assert!(
            (app.fields.vector_spacing.unwrap() - 0.125).abs() < 1e-12,
            "{size:?}: typed in mm, kept as SI: {:?}",
            app.fields.vector_spacing
        );
        assert_eq!(
            app.fields.arrows.len(),
            1377,
            "{size:?}: resampled at 125 mm"
        );
        assert!(
            app.fields.status.contains("Grid spacing set to"),
            "{size:?}: the change is announced: {}",
            app.fields.status
        );

        // A new saved time reloads the arrows at that time: at time 0 the
        // first cell's velocity is zero (speed 100·t + c). The 64 lattice
        // points strictly inside it (4 × 4 × 4 at 125 mm) draw no arrow;
        // points on its faces belong to the non-zero neighbour cell and
        // are drawn.
        pick(&mut app, &ctx, size, "Saved time", "0", Home::Strip);
        settle(&mut app, &ctx, size);
        assert_eq!(
            app.fields.arrows.len(),
            1313,
            "{size:?}: the zero cell's interior points draw no arrow: {}",
            app.fields.status
        );

        // "None" clears the arrows and the loaded components.
        pick(&mut app, &ctx, size, "Vector quantity", "None", Home::Strip);
        settle(&mut app, &ctx, size);
        assert_eq!(
            app.fields.arrows.len(),
            0,
            "{size:?}: None clears the arrows"
        );
        assert!(
            app.fields.vectors.is_none(),
            "{size:?}: None drops the loaded components"
        );

        // Reset restores the readable default for the model.
        app.fields.reset_spacing();
        assert!(
            app.fields.vector_spacing.is_none(),
            "{size:?}: Reset unsets the choice"
        );
        let dflt = (2.0f64 / 100_000.0).cbrt();
        assert!(
            (app.fields.spacing_m() - dflt).abs() < 1e-9,
            "{size:?}: the default spacing: {}",
            app.fields.spacing_m()
        );
    }
}

/// #347: the painter seam's arrowhead: a filled triangle built from the
/// projected shaft. At size 1 the head keeps the merged VTK unit-arrow
/// proportions (head length 0.35·L, head width 0.20·L); other sizes are
/// a fixed multiplier on the head. A shaft too short to draw, or a size
/// that is not a positive number, draws no head; hiding the heads removes
/// the triangle whatever the size.
#[test]
fn the_arrowhead_scales_with_its_size_and_hides_when_off() {
    let a = egui::pos2(10.0, 20.0);
    let b = egui::pos2(40.0, 60.0); // a 50 px shaft along (0.6, 0.8)
    let len = 50.0f32;
    let u = egui::vec2(0.6, 0.8);
    let p = egui::vec2(-u.y, u.x);
    let head_at = |size: f64| {
        let size = size as f32;
        let base = b - u * (size * 0.35 * len);
        let hw = size * 0.10 * len;
        [b, base + p * hw, base - p * hw]
    };
    // Size 1: the merged proportions, the tip at the shaft's end.
    let head = arrow_head(a, b, 1.0).expect("a 50 px shaft draws a head");
    for (got, want) in head.iter().zip(head_at(1.0)) {
        assert!(
            (*got - want).length() < 1e-3,
            "size 1 keeps the VTK proportions: {got:?} vs {want:?}"
        );
    }
    // Other sizes are a fixed multiplier on the head.
    for &size in &[0.5f64, 2.0, 4.0] {
        let head = arrow_head(a, b, size).expect("a 50 px shaft draws a head");
        for (got, want) in head.iter().zip(head_at(size)) {
            assert!(
                (*got - want).length() < 1e-3,
                "size {size} scales the head: {got:?} vs {want:?}"
            );
        }
    }
    // A shaft too short to draw, or an unusable size: no head.
    assert!(arrow_head(a, a + egui::vec2(1e-4, 0.0), 1.0).is_none());
    for &bad in &[0.0f64, -1.0, f64::NAN, f64::INFINITY] {
        assert!(arrow_head(a, b, bad).is_none(), "size {bad} draws no head");
    }
    // The toggle removes the heads whatever the size.
    let mut view = View::default();
    assert!(
        view.arrow_head_for(a, b).is_some(),
        "the heads show by default"
    );
    view.arrowheads_visible = Some(false);
    assert!(
        view.arrow_head_for(a, b).is_none(),
        "hidden heads draw nothing"
    );
    view.arrowheads_visible = None;
    view.arrowhead_size = Some(3.0);
    assert!(
        view.arrow_head_for(a, b).is_some(),
        "the heads draw at any size"
    );
}

/// #347: the size scalers' state: the scale factor defaults to 1, the
/// arrowheads show at the default size 1, and each Reset restores its
/// default.
#[test]
fn the_size_scalers_default_to_one_and_reset_restores_them() {
    let mut view = View::default();
    assert_eq!(view.scale_factor(), 1.0, "the default scale factor is 1");
    assert!(view.arrowheads_visible(), "the arrowheads show by default");
    assert_eq!(view.arrowhead_size(), 1.0, "the default head size is 1");
    view.vector_scale = Some(2.5);
    view.arrowheads_visible = Some(false);
    view.arrowhead_size = Some(0.5);
    assert_eq!(view.scale_factor(), 2.5);
    assert!(!view.arrowheads_visible());
    assert_eq!(view.arrowhead_size(), 0.5);
    view.reset_scale();
    assert_eq!(view.scale_factor(), 1.0, "Reset restores the factor 1");
    view.reset_arrowheads();
    assert!(view.arrowheads_visible(), "Reset shows the heads again");
    assert_eq!(view.arrowhead_size(), 1.0, "Reset restores the head size 1");
}

/// #347: the scale factor scales the drawn arrows end to end: with the
/// vector quantity loaded at a coarse spacing, the arrows keep their
/// count and their magnitude fractions, and every length grows by the
/// factor.
#[cfg(feature = "gui-tests")]
#[test]
fn the_scale_factor_scales_the_drawn_arrows() {
    use crate::animation::tests::{results, saved_case, settle, TIMES};
    use crate::stage_layout_tests::{click_named, context};

    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let size = vec2(1280.0, 800.0);
    let ctx = context();
    let mut app = results(&ctx, size, &case);
    // The coarse spacing keeps the count exact (9 × 5 × 5 = 225), and
    // the factor is set before the load so the drawn arrows carry it.
    app.fields.vector_spacing = Some(0.25);
    app.fields.vector_scale = Some(2.5);
    assert!(click_named(&mut app, &ctx, size, "Global"));
    pick(&mut app, &ctx, size, "Vector quantity", "U", Home::Strip);
    settle(&mut app, &ctx, size);
    assert_eq!(app.fields.arrows.len(), 225, "{}", app.fields.status);
    for ((p, tip), t) in &app.fields.arrows {
        let len =
            ((tip[0] - p[0]).powi(2) + (tip[1] - p[1]).powi(2) + (tip[2] - p[2]).powi(2)).sqrt();
        assert!(
            (len - 2.5 * 0.8 * 0.25 * t).abs() < 1e-9,
            "the arrow is scaled by the factor: {len}"
        );
    }
}

/// #347: the Global strip offers the size scalers: the Scale factor
/// slider, the Show arrowheads checkbox and the Arrowhead size slider,
/// each with its Reset; the checkbox and the sliders announce their
/// changes and the Resets announce the restored defaults.
#[cfg(feature = "gui-tests")]
#[test]
fn the_size_scaler_controls_are_offered_and_announce() {
    use crate::animation::tests::{results, saved_case, TIMES};
    use crate::stage_layout_tests::{click_named, context};

    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    for size in [vec2(900.0, 600.0), vec2(1280.0, 800.0)] {
        let ctx = context();
        let mut app = results(&ctx, size, &case);
        assert!(click_named(&mut app, &ctx, size, "Global"), "{size:?}");
        // The strip offers the three controls and their Resets.
        let tree = crate::animation::tests::tree(&mut app, &ctx, size);
        assert!(
            tree.nodes.iter().any(|(_, n)| {
                named(&tree, n, "Scale factor") && n.role() == egui::accesskit::Role::Slider
            }),
            "{size:?}: the scale factor slider is offered"
        );
        assert!(
            tree.nodes.iter().any(|(_, n)| {
                named(&tree, n, "Arrowhead size") && n.role() == egui::accesskit::Role::Slider
            }),
            "{size:?}: the arrowhead size slider is offered"
        );
        assert!(
            tree.nodes.iter().any(|(_, n)| {
                named(&tree, n, "Show arrowheads") && n.role() == egui::accesskit::Role::CheckBox
            }),
            "{size:?}: the Show arrowheads checkbox is offered"
        );
        for label in ["Reset scale factor", "Reset arrowheads"] {
            assert!(
                buttons(&tree).iter().any(|(l, _)| *l == label),
                "{size:?}: {label} is offered"
            );
        }
        // The checkbox hides the heads and says so …
        assert!(click_named(&mut app, &ctx, size, "Show arrowheads"));
        assert!(
            !app.fields.arrowheads_visible(),
            "{size:?}: the checkbox hides the heads"
        );
        assert!(
            app.fields.status.contains("Arrowheads hidden"),
            "{size:?}: the hiding is announced: {}",
            app.fields.status
        );
        // … and Reset arrowheads shows them at the default size again.
        app.fields.arrowhead_size = Some(3.0);
        assert!(click_named(&mut app, &ctx, size, "Reset arrowheads"));
        assert!(
            app.fields.arrowheads_visible(),
            "{size:?}: Reset shows the heads"
        );
        assert_eq!(app.fields.arrowhead_size(), 1.0, "{size:?}");
        assert!(
            app.fields.status.contains("Arrowheads reset"),
            "{size:?}: the reset is announced: {}",
            app.fields.status
        );
        // The scale factor's Reset restores the default 1 and announces it.
        app.fields.vector_scale = Some(4.0);
        assert!(click_named(&mut app, &ctx, size, "Reset scale factor"));
        assert_eq!(app.fields.scale_factor(), 1.0, "{size:?}");
        assert!(
            app.fields.status.contains("Arrow scale factor set to 1"),
            "{size:?}: the reset announces the restored factor: {}",
            app.fields.status
        );
    }
}

/// #346: the density clamp. On the 2 × 1 × 1 m model the finest spacing,
/// 5 mm, asks for 16,000,000 lattice points; the spacing is raised to
/// (2 m³ × 1.3 / 1,000,000)^(1/3) ≈ 13.75 mm, stored as the current
/// spacing (later frames keep it and do not warn again), and a visible
/// warning naming both spacings is shown and said in the live region. A
/// spacing under the cap clears the warning. Through the slider as through
/// the entry.
#[cfg(feature = "gui-tests")]
#[test]
fn the_density_clamp_raises_the_finest_spacing_and_warns() {
    use crate::animation::tests::{results, saved_case, settle, tree, TIMES};
    use crate::stage_layout_tests::{click_named, context, frame_at};
    use egui::accesskit::{Action, ActionData, ActionRequest, Role, TreeId};

    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);
    let adjusted = (2.0f64 * 1.3 / 1_000_000.0).cbrt();
    // The clamped spacing: the closed form, up to the nudge under the cap.
    let near = |s: f64| (s / adjusted - 1.0).abs() < 1e-6;

    for size in [vec2(900.0, 600.0), vec2(1280.0, 800.0)] {
        let ctx = context();
        let mut app = results(&ctx, size, &case);
        assert!(click_named(&mut app, &ctx, size, "Global"), "{size:?}");
        app.fields.vector_spacing = Some(0.25);
        pick(&mut app, &ctx, size, "Vector quantity", "U", Home::Strip);
        settle(&mut app, &ctx, size);
        assert!(
            app.fields.vector_spacing_warning.is_none(),
            "{size:?}: no clamp at a coarse spacing"
        );

        // The finest spacing typed in the entry: within the bounds, so it
        // applies, and the clamp raises it.
        app.fields.vector_spacing_text = "5".into();
        assert!(
            app.fields.apply_spacing_entry(),
            "{size:?}: 5 mm is in range"
        );
        let stored = app.fields.vector_spacing.expect("a stored spacing");
        assert!(
            near(stored),
            "{size:?}: the clamped value is stored: {stored}"
        );
        assert!(
            (app.fields.arrows.len() as f64) < 1_000_000.0 / 1.3 * 1.05,
            "{size:?}: sampled at the clamped spacing: {}",
            app.fields.arrows.len()
        );
        let warning = app
            .fields
            .vector_spacing_warning
            .clone()
            .expect("a clamp warning");
        assert!(
            warning.contains("5.000 mm") && warning.contains("13.75 mm"),
            "{size:?}: the warning names both spacings: {warning}"
        );
        assert_eq!(app.fields.status, warning, "{size:?}: and says it");

        // Later frames keep the stored value: no re-clamp, no new warning
        // said; the warning is on screen for the accessibility tree.
        let said = app.fields.said;
        for _ in 0..3 {
            frame_at(&mut app, &ctx, size, vec![]);
        }
        assert_eq!(app.fields.vector_spacing, Some(stored), "{size:?}");
        assert_eq!(app.fields.said, said, "{size:?}: no re-clamp loop");
        let t = tree(&mut app, &ctx, size);
        assert!(
            t.nodes
                .iter()
                .any(|(_, n)| n.value() == Some(warning.as_str())
                    || n.label() == Some(warning.as_str())),
            "{size:?}: the warning is visible"
        );

        // A spacing under the cap clears the warning.
        app.fields.vector_spacing_text = "125".into();
        assert!(app.fields.apply_spacing_entry());
        assert!(
            app.fields.vector_spacing_warning.is_none(),
            "{size:?}: a spacing under the cap clears the warning"
        );

        // The slider at its fine end clamps the same way.
        let slider = t
            .nodes
            .iter()
            .find(|(_, n)| named(&t, n, "Grid spacing [mm]") && n.role() == Role::Slider)
            .map(|(id, _)| *id)
            .expect("the spacing slider");
        frame_at(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::AccessKitActionRequest(ActionRequest {
                action: Action::SetValue,
                target_tree: TreeId::ROOT,
                target_node: slider,
                data: Some(ActionData::NumericValue(5.0)),
            })],
        );
        let stored = app.fields.vector_spacing.expect("a stored spacing");
        assert!(
            near(stored),
            "{size:?}: the slider's finest end is clamped too: {stored}"
        );
        assert!(
            app.fields.status.contains("13.75 mm"),
            "{size:?}: and the clamp is said: {}",
            app.fields.status
        );

        // A load at a pathological spacing clamps before it samples, and
        // the warning leads the load's announcement.
        pick(&mut app, &ctx, size, "Vector quantity", "None", Home::Strip);
        settle(&mut app, &ctx, size);
        app.fields.vector_spacing = Some(0.005);
        pick(&mut app, &ctx, size, "Vector quantity", "U", Home::Strip);
        settle(&mut app, &ctx, size);
        let stored = app.fields.vector_spacing.expect("a stored spacing");
        assert!(
            near(stored),
            "{size:?}: the load stores the clamped value: {stored}"
        );
        assert!(
            app.fields
                .status
                .starts_with("Grid spacing 5.000 mm would sample more than")
                && app.fields.status.contains("Drew "),
            "{size:?}: the warning leads the load's announcement: {}",
            app.fields.status
        );
    }
}

/// #346: on a model so flat that even the coarse bound is past the density
/// cap (a 10 m × 10 m × 1 mm slab: 6.4e9 points at 0.25 mm), the fresh
/// view opens at a safe spacing without a warning; a clamped spacing is
/// kept across a reload (no re-clamp, the warning not said again); and the
/// slider shows the spacing in use.
#[cfg(feature = "gui-tests")]
#[test]
fn the_density_clamp_holds_across_reloads_on_a_flat_model() {
    use crate::animation::tests::{results, settle, tree, TIMES};
    use crate::stage_layout_tests::{click_named, context};
    use egui::accesskit::Role;
    use fluidcraft::test_mesh::{self, Style};

    let dir = crate::test_dirs::tempdir().unwrap();
    let mesh = test_mesh::grid([4, 4, 1], [0.0; 3], [10.0, 10.0, 0.001]);
    test_mesh::write_mesh(dir.path(), &mesh, Style::Ascii, false);
    for time in TIMES {
        let u = vec![[1.0, 0.5, 0.0]; mesh.cells];
        test_mesh::write_field(dir.path(), time, "U", Style::Ascii, false, &[], &u);
    }
    let case = dir.path().to_string_lossy().into_owned();
    let safe = (0.1f64 * 1.3 / 1_000_000.0).cbrt(); // ≈ 5.07 mm

    let size = vec2(1280.0, 800.0);
    let ctx = context();
    let mut app = results(&ctx, size, &case);
    assert!(click_named(&mut app, &ctx, size, "Global"));
    pick(&mut app, &ctx, size, "Vector quantity", "U", Home::Strip);
    settle(&mut app, &ctx, size);
    assert!(
        app.fields.vector_spacing_warning.is_none() && app.fields.status.starts_with("Drew "),
        "the fresh view's default needs no clamp: {}",
        app.fields.status
    );
    let default = app.fields.spacing_m();
    assert!(
        (default - safe).abs() < safe * 1e-6,
        "the default is the safe spacing: {default}"
    );

    // The entry shows the coarse end rounded (5.066 mm, the end itself
    // 5.0658 mm); applying what it shows, as tabbing through it does, is
    // accepted and snaps onto the end, with no error and no clamp.
    app.fields.vector_spacing_text = "5.066".into();
    assert!(
        app.fields.apply_spacing_entry(),
        "the displayed coarse end is accepted: {:?}",
        app.fields.vector_spacing_error
    );
    assert_eq!(
        app.fields.vector_spacing,
        Some(default),
        "snapped onto the end"
    );
    assert!(app.fields.vector_spacing_warning.is_none(), "no clamp");

    // The finest spacing is clamped to the same safe spacing.
    app.fields.vector_spacing_text = "0.006".into();
    assert!(app.fields.apply_spacing_entry(), "{}", app.fields.status);
    let stored = app.fields.vector_spacing.expect("a stored spacing");
    assert_eq!(stored, default, "the clamp lands on the safe spacing");
    let warning = app
        .fields
        .vector_spacing_warning
        .clone()
        .expect("a clamp warning");
    assert!(
        warning.contains("0.006000 mm") && warning.contains("5.066 mm"),
        "the warning names what was asked for: {warning}"
    );

    // A reload at another saved time keeps the stored spacing and does not
    // clamp or warn again.
    pick(&mut app, &ctx, size, "Saved time", "1", Home::Strip);
    settle(&mut app, &ctx, size);
    assert_eq!(
        app.fields.vector_spacing,
        Some(stored),
        "kept across a reload"
    );
    assert!(
        !app.fields.status.contains("would sample"),
        "no re-clamp on reload: {}",
        app.fields.status
    );

    // The slider shows the spacing in use, not the geometric coarse bound.
    let t = tree(&mut app, &ctx, size);
    let shown = t
        .nodes
        .iter()
        .find(|(_, n)| named(&t, n, "Grid spacing [mm]") && n.role() == Role::Slider)
        .and_then(|(_, n)| n.numeric_value())
        .expect("the spacing slider");
    assert!(
        (shown - stored * 1000.0).abs() < 1e-6,
        "the slider shows the spacing in use: {shown}"
    );
}

/// #348: the magnitude filter. The Global strip offers the toggle, the
/// Min/Max entries in the active quantity's display unit and Reset; only
/// arrows whose magnitude falls inside the inclusive range draw; an empty
/// or invalid entry is refused with a message and the last valid range
/// stays applied; unchecking or Reset shows the whole model; and the
/// changes are announced. Filtering is independent of the colour range:
/// the arrows keep the whole field's normalisation.
#[cfg(feature = "gui-tests")]
#[test]
fn the_magnitude_filter_hides_arrows_outside_the_range() {
    use crate::animation::tests::{results, saved_case, settle, TIMES};
    use crate::stage_layout_tests::{click_named, context};

    // A saved case with only the vector quantity U at every saved time:
    // a 4 × 2 × 2 grid on [0,2] × [0,1] × [0,1], cell size 0.5 m. At the
    // latest saved time (t = 2) every cell's magnitude is 200 + c m/s:
    // 200 to 215 across the 16 cells, in the velocity display unit.
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);

    for size in [vec2(900.0, 600.0), vec2(1280.0, 800.0)] {
        let ctx = context();
        let mut app = results(&ctx, size, &case);
        assert!(click_named(&mut app, &ctx, size, "Global"), "{size:?}");

        // The strip offers the filter: the toggle, its entries labelled
        // in the velocity unit, and Reset.
        let tree = crate::animation::tests::tree(&mut app, &ctx, size);
        assert!(
            tree.nodes.iter().any(|(_, n)| {
                named(&tree, n, "Filter by magnitude")
                    && n.role() == egui::accesskit::Role::CheckBox
            }),
            "{size:?}: the filter toggle is offered"
        );
        for label in ["Filter min (m/s)", "Filter max (m/s)"] {
            assert!(
                tree.nodes.iter().any(|(_, n)| named(&tree, n, label)),
                "{size:?}: the {label} entry is offered"
            );
        }
        assert!(
            buttons(&tree)
                .iter()
                .any(|(label, _)| *label == "Reset filter"),
            "{size:?}: Reset filter is offered"
        );

        // The coarse spacing keeps the count exact: 9 × 5 × 5 = 225
        // arrows at the latest saved time.
        app.fields.vector_spacing = Some(0.25);
        pick(&mut app, &ctx, size, "Vector quantity", "U", Home::Strip);
        settle(&mut app, &ctx, size);
        assert_eq!(
            app.fields.arrows.len(),
            225,
            "{size:?}: one arrow per lattice point: {}",
            app.fields.status
        );

        // Toggling on with empty entries is refused with a message; the
        // arrows stand and filtering stays off.
        assert!(
            click_named(&mut app, &ctx, size, "Filter by magnitude"),
            "{size:?}: the toggle is clickable"
        );
        assert!(
            !app.fields.filtering(),
            "{size:?}: an empty range is refused"
        );
        assert!(
            app.fields.vector_filter_error.is_some(),
            "{size:?}: the refusal has a message"
        );
        assert!(
            app.fields.status.contains("must be numbers"),
            "{size:?}: the refusal is announced: {}",
            app.fields.status
        );
        assert_eq!(app.fields.arrows.len(), 225, "{size:?}: the arrows stand");

        // The range [205, 210] m/s: only the cells whose magnitude falls
        // inside draw, bounds included, and the fractions keep the whole
        // field's normalisation (the maximum is 215).
        app.fields.vector_filter_min_text = "205".into();
        app.fields.vector_filter_max_text = "210".into();
        assert!(
            click_named(&mut app, &ctx, size, "Filter by magnitude"),
            "{size:?}: the toggle is clickable"
        );
        assert!(app.fields.filtering(), "{size:?}: the range applies");
        assert_eq!(
            app.fields.vector_filter,
            Some([205.0, 210.0]),
            "{size:?}: the range is kept in SI: {:?}",
            app.fields.vector_filter
        );
        assert!(
            !app.fields.arrows.is_empty() && app.fields.arrows.len() < 225,
            "{size:?}: the range hides the cells outside it: {}",
            app.fields.arrows.len()
        );
        let shown: std::collections::BTreeSet<i64> = app
            .fields
            .arrows
            .iter()
            .map(|st| (st.1 * 215.0).round() as i64)
            .collect();
        assert_eq!(
            shown,
            (205..=210).collect(),
            "{size:?}: the range's bounds are inclusive"
        );
        for ((_, _), t) in &app.fields.arrows {
            assert!(
                (205.0 / 215.0 - 1e-9..=210.0 / 215.0 + 1e-9).contains(t),
                "{size:?}: the fraction {t} is outside the range"
            );
        }
        assert!(
            app.fields.status.contains("Filtering on"),
            "{size:?}: the range is announced: {}",
            app.fields.status
        );

        // An unparseable entry while filtering is on is refused with a
        // message; the last valid range stays applied and the arrows stand.
        let before = app.fields.arrows.len();
        app.fields.vector_filter_min_text = "abc".into();
        assert!(
            !app.fields.apply_filter_entries(),
            "{size:?}: unparseable text is refused"
        );
        assert!(
            app.fields
                .vector_filter_error
                .as_deref()
                .is_some_and(|e| e.contains("must be numbers")),
            "{size:?}: the refusal has a message: {:?}",
            app.fields.vector_filter_error
        );
        assert_eq!(
            app.fields.vector_filter,
            Some([205.0, 210.0]),
            "{size:?}: the range stays after a refusal"
        );
        assert_eq!(
            app.fields.arrows.len(),
            before,
            "{size:?}: the arrows stand"
        );

        // An inverted range is refused too, and the range stays.
        app.fields.vector_filter_min_text = "210".into();
        app.fields.vector_filter_max_text = "205".into();
        assert!(
            !app.fields.apply_filter_entries(),
            "{size:?}: an inverted range is refused"
        );
        assert!(
            app.fields
                .vector_filter_error
                .as_deref()
                .is_some_and(|e| e.contains("greater than Max")),
            "{size:?}: the refusal has a message: {:?}",
            app.fields.vector_filter_error
        );
        assert_eq!(
            app.fields.vector_filter,
            Some([205.0, 210.0]),
            "{size:?}: the range stays after a refusal"
        );

        // Unchecking shows the whole model again, and says so.
        app.fields.vector_filter_min_text = "205".into();
        app.fields.vector_filter_max_text = "210".into();
        assert!(click_named(&mut app, &ctx, size, "Filter by magnitude"));
        assert!(
            !app.fields.filtering(),
            "{size:?}: unchecking clears the range"
        );
        assert_eq!(
            app.fields.arrows.len(),
            225,
            "{size:?}: unchecking shows the whole model"
        );
        assert!(
            app.fields.status.contains("Filtering off"),
            "{size:?}: the end is announced: {}",
            app.fields.status
        );

        // Reset shows the whole model again, and says so.
        app.fields.set_filtering(true);
        assert!(app.fields.filtering(), "{size:?}: the range applies");
        assert!(click_named(&mut app, &ctx, size, "Reset filter"));
        assert!(!app.fields.filtering(), "{size:?}: Reset clears the range");
        assert_eq!(
            app.fields.arrows.len(),
            225,
            "{size:?}: Reset shows the whole model"
        );
        assert!(
            app.fields.status.contains("Filter reset"),
            "{size:?}: the reset is announced: {}",
            app.fields.status
        );
    }
}

/// #349: the vector view comes back exactly as it was left: the settings
/// as the document saves them — spacing, scale factor, arrowheads and the
/// filter — the view reset to what a document from before the settings
/// opens with, and restored from that saved value; the arrows and the
/// strip's state come back as they were. At both sizes.
#[test]
fn the_vector_view_comes_back_from_the_saved_settings() {
    use crate::animation::tests::{results, saved_case, settle, TIMES};
    use crate::stage_layout_tests::{click_named, context};

    // A saved case with only the vector quantity U at every saved time:
    // a 4 × 2 × 2 grid on [0,2] × [0,1] × [0,1], cell size 0.5 m. At the
    // latest saved time (t = 2) every cell's magnitude is 200 + c m/s:
    // 200 to 215 across the 16 cells, in the velocity display unit.
    let dir = crate::test_dirs::tempdir().unwrap();
    let case = saved_case(dir.path(), &TIMES);

    for size in [vec2(900.0, 600.0), vec2(1280.0, 800.0)] {
        let ctx = context();
        let mut app = results(&ctx, size, &case);
        assert!(click_named(&mut app, &ctx, size, "Global"), "{size:?}");

        // The coarse spacing keeps the count exact: 9 × 5 × 5 = 225
        // arrows at the latest saved time.
        app.fields.vector_spacing = Some(0.25);
        pick(&mut app, &ctx, size, "Vector quantity", "U", Home::Strip);
        settle(&mut app, &ctx, size);
        assert_eq!(
            app.fields.arrows.len(),
            225,
            "{size:?}: one arrow per lattice point: {}",
            app.fields.status
        );

        // The settings as the user left them: a scale factor, hidden
        // arrowheads at a size, and the range [205, 210] m/s.
        app.fields.vector_scale = Some(2.0);
        app.fields.arrowheads_visible = Some(false);
        app.fields.arrowhead_size = Some(1.5);
        app.fields.vector_filter_min_text = "205".into();
        app.fields.vector_filter_max_text = "210".into();
        assert!(
            click_named(&mut app, &ctx, size, "Filter by magnitude"),
            "{size:?}: the toggle is clickable"
        );
        assert!(app.fields.filtering(), "{size:?}: the range applies");
        let filtered = app.fields.arrows.len();
        assert!(
            (1..225).contains(&filtered),
            "{size:?}: the range hides some arrows: {filtered}"
        );

        // What the document saves: every setting, off its default only,
        // in the units the app keeps them in.
        let saved = app.fields.vector_settings_value();
        assert_eq!(saved["spacing"], 0.25, "{size:?}");
        assert_eq!(saved["scale_factor"], 2.0, "{size:?}");
        assert_eq!(saved["arrowheads_visible"], false, "{size:?}");
        assert_eq!(saved["arrowhead_size"], 1.5, "{size:?}");
        assert_eq!(
            saved["filter"],
            serde_json::json!([205.0, 210.0]),
            "{size:?}"
        );

        // Reopened as a document from before the settings: every setting
        // unset, and the arrows at the readable defaults.
        app.fields.restore_vector_settings(&serde_json::Value::Null);
        app.fields.load_vectors(&ctx, &case);
        settle(&mut app, &ctx, size);
        assert_eq!(app.fields.vector_spacing, None, "{size:?}");
        assert_eq!(app.fields.scale_factor(), 1.0, "{size:?}");
        assert!(app.fields.arrowheads_visible(), "{size:?}");
        assert!(!app.fields.filtering(), "{size:?}");
        assert!(
            !app.fields.arrows.is_empty(),
            "{size:?}: the whole model draws"
        );
        let defaults = app.fields.arrows.len();
        assert_ne!(defaults, filtered, "{size:?}: the defaults differ");

        // Restored from the saved value: the view comes back exactly as
        // it was left — the same arrows, and the same settings.
        app.fields.restore_vector_settings(&saved);
        app.fields.load_vectors(&ctx, &case);
        settle(&mut app, &ctx, size);
        assert_eq!(app.fields.vector_spacing, Some(0.25), "{size:?}");
        assert_eq!(app.fields.scale_factor(), 2.0, "{size:?}");
        assert!(!app.fields.arrowheads_visible(), "{size:?}");
        assert_eq!(app.fields.arrowhead_size(), 1.5, "{size:?}");
        assert_eq!(
            app.fields.vector_filter,
            Some([205.0, 210.0]),
            "{size:?}: the range is kept in SI"
        );
        assert_eq!(
            app.fields.arrows.len(),
            filtered,
            "{size:?}: the same arrows draw"
        );
        let shown: std::collections::BTreeSet<i64> = app
            .fields
            .arrows
            .iter()
            .map(|st| (st.1 * 215.0).round() as i64)
            .collect();
        assert_eq!(
            shown,
            (205..=210).collect(),
            "{size:?}: the range's bounds are inclusive"
        );

        // A density-clamp-adjusted spacing (#346) rides with the rest:
        // the clamp raises the spacing it stores, and the saved entry is
        // the value it was adjusted to, which the reopen gives back.
        let finest = app.fields.spacing_bounds_m().expect("a model")[0];
        app.fields.vector_spacing = Some(finest * 1.001);
        assert!(
            app.fields.apply_spacing_entry(),
            "{size:?}: the entry applies: {}",
            app.fields.status
        );
        let adjusted = app.fields.vector_spacing.expect("a spacing");
        assert!(
            adjusted > finest * 1.001,
            "{size:?}: the clamp raised the spacing: {adjusted} vs {}",
            finest * 1.001
        );
        let saved = app.fields.vector_settings_value();
        assert_eq!(
            saved["spacing"], adjusted,
            "{size:?}: the adjusted spacing saves"
        );
        app.fields.restore_vector_settings(&serde_json::Value::Null);
        assert_eq!(app.fields.vector_spacing, None, "{size:?}");
        app.fields.restore_vector_settings(&saved);
        assert_eq!(
            app.fields.vector_spacing,
            Some(adjusted),
            "{size:?}: the adjusted spacing comes back as it was adjusted"
        );
    }
}
