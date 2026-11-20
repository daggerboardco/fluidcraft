//! The smaller Preferences pages. A page without settings yet says what
//! Fluidcraft does today rather than offering controls that would do nothing.
use super::*;
use fluidcraft::units::{TemperatureUnit, UnitSystem};

/// A labelled dropdown whose accessible name carries its value
/// ("Theme: System"), as the app's other dropdowns do.
fn choice(
    ui: &mut egui::Ui,
    label: &str,
    id: &str,
    selected: &mut usize,
    options: &[&str],
) -> egui::Response {
    kit::row(ui, label, |ui| {
        let response = kit::dropdown_with_keyboard_close(ui, id, selected, options);
        let value = options.get(*selected).copied().unwrap_or_default();
        named(ui, &response, &format!("{label}: {value}"));
        response
    })
}

pub(super) fn general(ui: &mut egui::Ui, app: &mut Workspace) {
    kit::settings_page(ui, |ui| {
        kit::settings_heading(ui, "General", "Saving, recent cases, units and profiles.");
        kit::settings_section(ui, "saving", "Saving", |ui| {
            setting::recovery_interval_secs(app, ui);
        });
        kit::settings_section(ui, "recent", "Recent cases", |ui| {
            setting::recent_limit(app, ui);
        });
        kit::settings_section(ui, "units", "Units", |ui| {
            let labels: Vec<&str> = UnitSystem::ALL.iter().map(|u| u.label()).collect();
            let mut selected = UnitSystem::ALL
                .iter()
                .position(|u| *u == app.prefs.unit_system)
                .unwrap_or(0);
            let before = selected;
            choice(
                ui,
                "Unit system",
                "prefs_unit_system",
                &mut selected,
                &labels,
            );
            if selected != before {
                if let Some(system) = UnitSystem::ALL.get(selected) {
                    app.prefs.unit_system = *system;
                    app.prefs.temperature_unit = system.temperature();
                }
            }
            temperature_unit(ui, app, "prefs_temperature_unit");
            note(
                ui,
                "Fluidcraft keeps every value in SI units, so changing these never changes a case. The Setup stage shows the same temperature unit and can change it too.",
            );
        });
        super::profiles::section(ui, app);
    });
}

/// The temperature unit dropdown. Preferences and the Setup stage both draw
/// it over the one stored field, so a change in either shows in both.
pub(in crate::preferences) fn temperature_unit(
    ui: &mut egui::Ui,
    app: &mut Workspace,
    id: &str,
) -> egui::Response {
    let labels: Vec<&str> = TemperatureUnit::ALL.iter().map(|u| u.label()).collect();
    let mut selected = TemperatureUnit::ALL
        .iter()
        .position(|u| *u == app.prefs.temperature_unit)
        .unwrap_or(1);
    let response = choice(ui, "Temperature unit", id, &mut selected, &labels);
    if let Some(unit) = TemperatureUnit::ALL.get(selected) {
        app.prefs.temperature_unit = *unit;
    }
    response
}

pub(super) fn appearance(ui: &mut egui::Ui, app: &mut Workspace) {
    kit::settings_page(ui, |ui| {
        kit::settings_heading(
            ui,
            "Appearance",
            "How Fluidcraft looks. Changes show at once.",
        );
        kit::settings_section(ui, "theme", "Theme", |ui| {
            let labels: Vec<&str> = Theme::ALL.iter().map(|t| t.label()).collect();
            let mut selected = Theme::ALL
                .iter()
                .position(|t| *t == app.prefs.theme)
                .unwrap_or(0);
            choice(ui, "Theme", "prefs_theme", &mut selected, &labels);
            if let Some(theme) = Theme::ALL.get(selected) {
                app.prefs.theme = *theme;
            }
            kit::settings_row_help(
                ui,
                "Interface scale",
                "Makes text and controls larger or smaller.",
                |ui| {
                    let response = kit::slider(
                        ui,
                        &mut app.prefs.ui_scale,
                        SCALE,
                        kit::Slider {
                            step: Some(0.05),
                            format: |v| format!("{:.0} %", v * 100.0),
                            ..Default::default()
                        },
                    );
                    named(ui, &response, "Interface scale");
                    response
                },
            );
        });
        kit::settings_section(ui, "accessibility", "Accessibility", |ui| {
            let response = setting::reduce_motion(app, ui);
            named(
                ui,
                &response,
                "Reduce motion (no animations or smooth scrolling)",
            );
        });
    });
}

pub(super) fn layout(ui: &mut egui::Ui, _app: &mut Workspace) {
    kit::settings_page(ui, |ui| {
        kit::settings_heading(ui, "Layout", "Where panels and notices go.");
        kit::settings_section(ui, "panels", "Panels", |ui| {
            note(
                ui,
                "Show or hide the stage list and the task pane from the View menu. Layout settings that are kept between sessions come later.",
            );
        });
    });
}

pub(super) fn graphics(ui: &mut egui::Ui, app: &mut Workspace) {
    kit::settings_page(ui, |ui| {
        kit::settings_heading(
            ui,
            "Graphics",
            "How Fluidcraft draws. These settings stay on this computer and apply when Fluidcraft next starts.",
        );
        kit::settings_section(ui, "card", "Graphics card", |ui| {
            let cards = app.prefs_dialog.cards.clone();
            let labels: Vec<String> = std::iter::once("Automatic (the system chooses)".to_owned())
                .chain(cards.iter().map(Card::label))
                .collect();
            let saved = app.prefs.graphics_adapter.clone();
            let position = cards.iter().position(|card| card.name == *saved);
            let missing = !saved.is_empty() && position.is_none();
            let current = match (position, missing) {
                (Some(index), _) => labels[index + 1].clone(),
                (None, true) => format!("{saved} (not found)"),
                (None, false) => labels[0].clone(),
            };
            kit::settings_row_help(
                ui,
                "Graphics card (applies on restart)",
                "The card that draws Fluidcraft's window. Fluidcraft uses it from the next start.",
                |ui| {
                    let mut requested = None;
                    let response = kit::dropdown_menu(ui, "prefs_graphics_card", &current, |ui| {
                        for (index, label) in labels.iter().enumerate() {
                            let selected = if index == 0 {
                                saved.is_empty()
                            } else {
                                position == Some(index - 1)
                            };
                            if kit::list_picker(
                                ui,
                                &format!("graphics_card:{index}"),
                                label,
                                selected,
                            )
                            .clicked()
                            {
                                requested = Some(index);
                            }
                        }
                    });
                    named(
                        ui,
                        &response,
                        &format!("Graphics card (applies on restart): {current}"),
                    );
                    if let Some(index) = requested {
                        app.prefs.graphics_adapter = index
                            .checked_sub(1)
                            .and_then(|i| cards.get(i))
                            .map(|c| c.name.clone())
                            .unwrap_or_default();
                    }
                    response
                },
            );
            if missing {
                note(
                    ui,
                    "That card was not found at start-up, so the system chooses.",
                );
            }
            match &app.prefs_dialog.active_card {
                Some(active) => note(ui, &format!("In use now: {active}")),
                None => note(ui, "The card in use now is not known."),
            }
        });
        kit::settings_section(ui, "quality", "Quality", |ui| {
            let response = setting::vsync(app, ui);
            named(ui, &response, "Vertical sync (applies on restart)");
            let options = ["Off", "4× multisampling"];
            let mut selected = usize::from(app.prefs.msaa >= 4);
            choice(
                ui,
                "Anti-aliasing (applies on restart)",
                "prefs_msaa",
                &mut selected,
                &options,
            );
            app.prefs.msaa = if selected == 1 { 4 } else { 0 };
        });
    });
}

pub(super) fn setup(ui: &mut egui::Ui, app: &mut Workspace) {
    kit::settings_page(ui, |ui| {
        kit::settings_heading(ui, "Setup", "How new cases start.");
        kit::settings_section(ui, "new_cases", "New cases", |ui| {
            kit::settings_row_help(
                ui,
                "Default case folder",
                "Where the case and document choosers start when no case is open.",
                |ui| {
                    let (_, response) = kit::text_field_reserving(
                        ui,
                        &mut app.prefs.default_case_folder,
                        "Folder choosers start here",
                        0.0,
                    );
                    named(ui, &response, "Default case folder");
                    response
                },
            );
            note(
                ui,
                "The number of cores a new case solves on is under Hardware.",
            );
        });
    });
}

pub(super) fn tools(ui: &mut egui::Ui, _app: &mut Workspace) {
    kit::settings_page(ui, |ui| {
        kit::settings_heading(ui, "Tools", "How the setup tools behave.");
        kit::settings_section(ui, "tools", "Tools", |ui| {
            note(ui, "The setup tools have no settings yet.");
        });
    });
}

pub(super) fn navigation(ui: &mut egui::Ui, _app: &mut Workspace) {
    kit::settings_page(ui, |ui| {
        kit::settings_heading(ui, "Navigation", "How the mouse moves the 3D view.");
        kit::settings_section(ui, "mouse", "Mouse", |ui| {
            kit::settings_bindings(
                ui,
                &[
                    (&["Right drag"], "Orbit"),
                    (&["Middle drag"], "Pan"),
                    (&["Wheel"], "Zoom"),
                ],
            );
            note(ui, "Other mouse layouts come later.");
        });
    });
}

pub(super) fn mouse3d(ui: &mut egui::Ui, _app: &mut Workspace) {
    kit::settings_page(ui, |ui| {
        kit::settings_heading(
            ui,
            "3D mouse",
            "Moving the view with a 3D mouse such as a SpaceMouse.",
        );
        kit::settings_section(ui, "device", "Device", |ui| {
            note(ui, "3D mice are not supported yet. Support is planned.");
        });
    });
}

pub(super) fn shortcuts(ui: &mut egui::Ui, _app: &mut Workspace) {
    kit::settings_page(ui, |ui| {
        kit::settings_heading(
            ui,
            "Shortcuts",
            "The keyboard shortcuts. They cannot be changed yet.",
        );
        kit::settings_section(ui, "keys", "Keys", |ui| {
            let rows: Vec<([&str; 1], &str)> = crate::menu_bar::SHORTCUTS
                .iter()
                .map(|(action, keys)| ([*keys], *action))
                .collect();
            let bindings: Vec<(&[&str], &str)> = rows
                .iter()
                .map(|(keys, action)| (&keys[..], *action))
                .collect();
            kit::settings_bindings(ui, &bindings);
        });
    });
}
