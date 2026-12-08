//! Bounded source inspection, not an OpenFOAM evaluator; no code is executed.
use std::io::Read;
use std::path::Path;
const LIMIT: u64 = 64 * 1024;
const FILES: &[(&str, &str)] = &[
    ("Material properties", "constant/transportProperties"),
    ("Momentum model", "constant/momentumTransport"),
    ("Time and solver controls", "system/controlDict"),
    ("Discretisation", "system/fvSchemes"),
    ("Solver tolerances and algorithms", "system/fvSolution"),
];
struct Entry {
    title: &'static str,
    path: &'static str,
    source: Result<String, String>,
}
fn inspect(case: &Path) -> Vec<Entry> {
    let alternatives = [
        "constant/physicalProperties",
        "constant/thermophysicalProperties",
    ];
    // Foundation can prefer these over transportProperties. Display every
    // present candidate, never present a stale fallback as the selected model.
    let present: Vec<_> = alternatives.into_iter().filter(|path| {
        !matches!(std::fs::symlink_metadata(case.join(path)), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    }).collect();
    let mut entries: Vec<_> = FILES
        .iter()
        .filter(|(_, path)| {
            *path != "constant/transportProperties"
                || present.is_empty()
                || !matches!(std::fs::symlink_metadata(case.join(path)), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
        })
        .map(|&(title, path)| Entry {
            title,
            path,
            source: read_source(&case.join(path)),
        })
        .collect();
    entries.extend(present.into_iter().map(|path| Entry {
        title: "Higher-priority material candidate (model-dependent)",
        path,
        source: read_source(&case.join(path)),
    }));
    entries
}
fn read_source(path: &Path) -> Result<String, String> {
    // Check type before opening so a FIFO cannot block the UI.
    if !std::fs::metadata(path)
        .map_err(|_| "Unavailable: cannot inspect dictionary")?
        .is_file()
    {
        return Err("Unavailable: dictionary is not a regular file".into());
    }
    let file =
        std::fs::File::open(path).map_err(|_| "Unavailable: cannot read dictionary".to_owned())?;
    let mut bytes = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Unavailable: dictionary read failed".to_owned())?;
    if bytes.len() as u64 > LIMIT {
        return Err("Unavailable: dictionary exceeds 64 KiB display limit (not truncated)".into());
    }
    let source = String::from_utf8(bytes)
        .map_err(|_| "Unavailable: dictionary is not UTF-8 text".to_owned())?;
    if source.trim().is_empty()
        || source
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err("Unavailable: empty or non-text dictionary".into());
    }
    Ok(source)
}
/// Every dictionary the Solve stage's summary shows is readable: the summary
/// gate on Start simulation, also used by the Solve dialog's Solve.
pub(super) fn available(case: &Path) -> bool {
    inspect(case).iter().all(|entry| entry.source.is_ok())
}

impl super::Workspace {
    pub(super) fn start_summary_ui(&self, ui: &mut super::egui::Ui) -> bool {
        let entries = inspect(Path::new(&self.case));
        ui.label("Case configuration, from the case's dictionaries");
        ui.label("Shown as written: not parsed, evaluated or validated. Material precedence, includes and model defaults are not resolved; the tools report errors when they run.");
        ui.label("Material identity and operating temperature are unknown from the dictionaries and saved material snapshots may be stale; restart time and fields follow controlDict.");
        for entry in &entries {
            // A section header does not wrap on its own, and its long names
            // would widen the task pane on Solve (and narrow the 3D view,
            // #132): lay it out wrapped to the pane's width.
            let header = super::egui::WidgetText::from(format!("{} — {}", entry.title, entry.path))
                .into_galley(
                    ui,
                    Some(super::egui::TextWrapMode::Wrap),
                    ui.available_width() - ui.spacing().indent,
                    super::egui::TextStyle::Button,
                );
            let section = ui.collapsing(header, |ui| match &entry.source {
                Ok(source) => {
                    ui.monospace(source);
                }
                Err(error) => {
                    ui.colored_label(super::Color32::LIGHT_RED, error);
                }
            });
            super::accessibility::disclosure_state(ui, &section);
        }
        let available = entries.iter().all(|entry| entry.source.is_ok());
        if !available {
            ui.colored_label(super::Color32::LIGHT_RED, "Cannot start: configuration summary unavailable. Restore readable case dictionaries within the display limit.");
        }
        available
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "gui-tests")]
    #[test]
    fn rendered_summary_labels_parse_unavailable_and_blocks_missing_source() {
        let ctx = super::super::kit::test_support::context();
        ctx.enable_accesskit();
        let app = super::super::Workspace::default();
        let mut available = true;
        let input = super::super::egui::RawInput {
            screen_rect: Some(super::super::Rect::from_min_size(
                super::super::egui::Pos2::ZERO,
                super::super::vec2(1400.0, 1600.0),
            )),
            ..Default::default()
        };
        let mut first = ctx.run_ui(input.clone(), |ui| {
            app.start_summary_ui(ui);
        });
        first.textures_delta.clear();
        let mut output = ctx.run_ui(input, |ui| {
            available = app.start_summary_ui(ui);
        });
        output.textures_delta.clear();
        assert!(!available);
        let tree = output.platform_output.accesskit_update.unwrap();
        let labels: Vec<_> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.value().or_else(|| node.label()))
            .collect();
        assert!(labels
            .iter()
            .any(|s| s.contains("not parsed, evaluated or validated")));
        // Accuracy caveats, not leftovers.
        assert!(labels.iter().any(|s| s.contains("may be stale")
            && s.contains("operating temperature")
            && s.contains("controlDict")));
        assert!(labels
            .iter()
            .any(|s| s.contains("Cannot start: configuration summary unavailable")));
    }
    #[test]
    fn selected_case_source_not_gui_material_or_snapshot() {
        let root = crate::test_dirs::tempdir().unwrap();
        for &(_, path) in FILES {
            let path = root.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(
                path,
                "nu 7e-6; // actual edited case
",
            )
            .unwrap();
        }
        std::fs::write(
            root.path().join("fluidcraft-material.json"),
            "stale water snapshot",
        )
        .unwrap();
        assert!(inspect(root.path())
            .iter()
            .all(|e| e.source.as_ref().unwrap().contains("7e-6")));
        std::fs::write(root.path().join(FILES[0].1), "nu 9e-6;").unwrap();
        assert_eq!(inspect(root.path())[0].source.as_ref().unwrap(), "nu 9e-6;");
    }
    #[test]
    fn higher_priority_material_candidates_are_never_hidden() {
        let root = crate::test_dirs::tempdir().unwrap();
        for &(_, path) in FILES {
            let path = root.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "nu 7e-6;").unwrap();
        }
        let preferred = root.path().join("constant/physicalProperties");
        std::fs::write(&preferred, "nu 9e-6;").unwrap();
        assert!(inspect(root.path())
            .iter()
            .any(|e| e.source.as_deref() == Ok("nu 9e-6;")));
        std::fs::remove_file(root.path().join(FILES[0].1)).unwrap();
        assert!(inspect(root.path()).iter().all(|e| e.source.is_ok()));
        std::fs::write(&preferred, vec![b'x'; LIMIT as usize + 1]).unwrap();
        assert!(inspect(root.path()).iter().any(|e| e.source.is_err()));
        std::fs::remove_file(&preferred).unwrap();
        std::fs::create_dir(&preferred).unwrap();
        assert!(inspect(root.path()).iter().any(|e| e.source.is_err()));
        std::fs::write(
            root.path().join("constant/thermophysicalProperties"),
            "thermoType {};",
        )
        .unwrap();
        assert!(inspect(root.path())
            .iter()
            .any(|e| e.path == "constant/thermophysicalProperties"));
    }
    #[cfg(unix)]
    #[test]
    fn dangling_fallback_is_reported_even_with_readable_preferred_source() {
        let root = crate::test_dirs::tempdir().unwrap();
        std::fs::create_dir(root.path().join("constant")).unwrap();
        std::fs::write(root.path().join("constant/physicalProperties"), "nu 9e-6;").unwrap();
        std::os::unix::fs::symlink("missing", root.path().join("constant/transportProperties"))
            .unwrap();
        let entries = inspect(root.path());
        assert!(entries
            .iter()
            .any(|entry| entry.path == "constant/transportProperties" && entry.source.is_err()));
        assert!(!entries.iter().all(|entry| entry.source.is_ok()));
    }
    #[test]
    fn unavailable_inputs_are_not_silently_truncated_or_defaulted() {
        let root = crate::test_dirs::tempdir().unwrap();
        let path = root.path().join("dictionary");
        assert!(read_source(&path).is_err());
        assert!(read_source(root.path()).is_err());
        for data in [vec![], vec![0xff], vec![0], vec![b'x'; LIMIT as usize + 1]] {
            std::fs::write(&path, data).unwrap();
            assert!(read_source(&path).is_err());
        }
        std::fs::write(
            &path,
            "#include \"elsewhere\"
nu $other;
malformed {",
        )
        .unwrap();
        // Source is shown verbatim, never claimed parsed, evaluated or validated.
        assert!(read_source(&path).unwrap().contains("malformed {"));
    }
}
