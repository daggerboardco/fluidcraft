//! The smaller Preferences pages. A page without settings yet says what
//! Fluidcraft does today rather than offering controls that would do nothing.
use super::*;
use fluidcraft::units::{Quantity, TemperatureUnit, Unit, UnitSystem};

/// A labelled dropdown whose accessible name carries its value
/// ("Theme: System"), as the app's other dropdowns do.
pub(super) fn choice(
    ui: &mut egui::Ui,
    label: &str,
    id: &str,
    selected: &mut usize,
    options: &[&str],
) -> egui::Response {
    named_choice(ui, label, label, id, selected, options)
}

/// [`choice`] whose accessible name (`name`, then the value) differs from
/// the row's visible `label`, for a label repeated in another section.
pub(super) fn named_choice(
    ui: &mut egui::Ui,
    label: &str,
    name: &str,
    id: &str,
    selected: &mut usize,
    options: &[&str],
) -> egui::Response {
    choice_enabled(ui, label, name, id, selected, options, true)
}

/// [`named_choice`], off when `enabled` is false: it cannot be focused or
/// changed, and a screen reader says it is unavailable.
fn choice_enabled(
    ui: &mut egui::Ui,
    label: &str,
    name: &str,
    id: &str,
    selected: &mut usize,
    options: &[&str],
    enabled: bool,
) -> egui::Response {
    kit::row(ui, label, |ui| {
        let response = ui
            .add_enabled_ui(enabled, |ui| {
                kit::dropdown_with_keyboard_close(ui, id, selected, options)
            })
            .inner;
        let value = options.get(*selected).copied().unwrap_or_default();
        named(ui, &response, &format!("{name}: {value}"));
        // The kit's dropdown does not say it is off; a screen reader must.
        if !enabled {
            ui.ctx()
                .accesskit_node_builder(response.id, |node| node.set_disabled());
        }
        response
    })
}

pub(super) fn general(ui: &mut egui::Ui, app: &mut Workspace) {
    kit::settings_page(ui, |ui| {
        kit::settings_heading(ui, "General", "Saving, recent cases and profiles.");
        kit::settings_section(ui, "saving", "Saving", |ui| {
            setting::recovery_interval_secs(app, ui);
            setting::recovery_delete_old(app, ui);
            ui.add_enabled_ui(app.prefs.recovery_delete_old, |ui| {
                setting::recovery_keep_days(app, ui)
            });
        });
        kit::settings_section(ui, "recent", "Recent cases", |ui| {
            setting::recent_limit(app, ui);
        });
        super::profiles::section(ui, app);
    });
}

/// The heading of the Units page's section for the open study.
pub(in crate::preferences) const THIS_STUDY: &str = "This study";
/// The heading over the Units page's settings kept on this computer.
pub(in crate::preferences) const NEW_STUDIES: &str = "New studies and defaults";
/// The Units page's study unit system row, and its accessible name.
pub(in crate::preferences) const STUDY_UNIT_SYSTEM: &str = "Unit system";
pub(in crate::preferences) const STUDY_UNIT_SYSTEM_NAME: &str = "This study's unit system";
/// The Units page's study temperature row (#315), and its accessible name.
pub(in crate::preferences) const STUDY_TEMPERATURE: &str = "Temperature";
pub(in crate::preferences) const STUDY_TEMPERATURE_NAME: &str = "This study's temperature units";
/// What This study's temperature does (#315).
pub(in crate::preferences) const STUDY_TEMPERATURE_NOTE: &str = "The temperature the study's temperature values are shown and typed in, saved with the study, not on this computer. Values are stored in SI, so changing it never changes a case, and Edit → Undo puts it back.";
/// Said in This study when no study is open.
pub(in crate::preferences) const NO_STUDY_OPEN: &str =
    "No study is open. A new study starts in the Startup length units below.";
/// What This study's unit system does.
pub(in crate::preferences) const STUDY_UNITS_NOTE: &str = "Saved with the study, not on this computer. It sets the units lengths and other values are shown and typed in; the model keeps its size, and the case files and results do not change. It applies at once, and the window's Cancel does not undo it: Edit → Undo puts it back. To fix a model read at the wrong size, use Model unit… on Geometry in the Design study tree.";

/// Preferences → Units: the open study's **Unit system** (saved with the
/// study, #172), then the settings kept on this computer: the Startup
/// length units and the **Default units** each setup quantity and each
/// result starts in. "Default" follows the study's **Unit system**
/// (docs/units.md).
pub(super) fn units(ui: &mut egui::Ui, app: &mut Workspace) {
    kit::settings_page(ui, |ui| {
        kit::settings_heading(
            ui,
            "Units",
            "The units this study is shown in, and those new studies, value fields and results start in.",
        );
        kit::settings_section(ui, "this_study", THIS_STUDY, |ui| {
            this_study(ui, app);
        });
        kit::settings_section(ui, "startup", NEW_STUDIES, |ui| {
            let labels: Vec<&str> = UnitSystem::ALL.iter().map(|u| u.label()).collect();
            let mut selected = UnitSystem::ALL
                .iter()
                .position(|u| *u == app.prefs.startup_length_units)
                .unwrap_or(0);
            choice(
                ui,
                "Startup length units",
                "prefs_unit_system",
                &mut selected,
                &labels,
            );
            if let Some(system) = UnitSystem::ALL.get(selected) {
                app.prefs.startup_length_units = *system;
            }
            note(
                ui,
                "The unit system a new study starts in, kept on this computer. The open study's own unit system is under This study above. The temperature is a choice of its own (#315): the Startup temperature below.",
            );
            let temp_labels: Vec<&str> = std::iter::once(DEFAULT_UNIT)
                .chain(TemperatureUnit::ALL.iter().map(|t| t.symbol()))
                .collect();
            let mut selected_temp = match app.prefs.startup_temperature_units {
                None => 0,
                Some(unit) => TemperatureUnit::ALL
                    .iter()
                    .position(|t| *t == unit)
                    .map_or(0, |i| i + 1),
            };
            choice(
                ui,
                "Startup temperature units",
                "prefs_startup_temperature",
                &mut selected_temp,
                &temp_labels,
            );
            app.prefs.startup_temperature_units = selected_temp
                .checked_sub(1)
                .and_then(|i| TemperatureUnit::ALL.get(i).copied());
            note(
                ui,
                "The temperature a new study's values start in, kept on this computer. \"Default\" follows the length: foot and inch take °F, the metric systems °C. The open study's own temperature is under This study above.",
            );
        });
        kit::settings_section(ui, "setup_units", "Default setup units", |ui| {
            for quantity in Quantity::SETUP {
                default_unit(ui, quantity, &mut app.prefs.setup_units, "Setup");
            }
        });
        kit::settings_section(ui, "result_units", "Scalar results default units", |ui| {
            for quantity in Quantity::RESULTS {
                default_unit(ui, quantity, &mut app.prefs.result_units, "Result");
            }
        });
        note(
            ui,
            "Default follows the study's unit system (in the foot and inch systems, pressure and volume flow follow the fluid). Fluidcraft keeps every value in SI units, so changing these never changes a case. Each value field has its own unit selector, and a result legend's unit is changed with right-click → Units.",
        );
    });
}

/// Units → This study: the open study's Unit system, one choice. A change
/// is the named command Change length units (ADR 0015), made at once and
/// undone with Edit → Undo, not with the window's Cancel, which puts back
/// only this computer's settings.
fn this_study(ui: &mut egui::Ui, app: &mut Workspace) {
    if !app.study_open() {
        note(ui, NO_STUDY_OPEN);
        return;
    }
    let labels: Vec<&str> = UnitSystem::ALL.iter().map(|u| u.label()).collect();
    let current = UnitSystem::ALL
        .iter()
        .position(|u| *u == app.unit_system)
        .unwrap_or(0);
    let mut selected = current;
    let why = (!app.case_editable()).then_some("Unavailable while an operation runs.");
    choice_enabled(
        ui,
        STUDY_UNIT_SYSTEM,
        STUDY_UNIT_SYSTEM_NAME,
        "prefs_study_unit_system",
        &mut selected,
        &labels,
        why.is_none(),
    );
    if selected != current {
        if let Some(system) = UnitSystem::ALL.get(selected) {
            app.change_length_units(*system);
        }
    }
    // The temperature is a choice of its own (#315): the length system no
    // longer carries it.
    let temp_labels: Vec<&str> = TemperatureUnit::ALL.iter().map(|t| t.symbol()).collect();
    let current_temp = TemperatureUnit::ALL
        .iter()
        .position(|t| *t == app.temperature)
        .unwrap_or(0);
    let mut selected_temp = current_temp;
    choice_enabled(
        ui,
        STUDY_TEMPERATURE,
        STUDY_TEMPERATURE_NAME,
        "prefs_study_temperature",
        &mut selected_temp,
        &temp_labels,
        why.is_none(),
    );
    if selected_temp != current_temp {
        if let Some(unit) = TemperatureUnit::ALL.get(selected_temp) {
            app.change_temperature(*unit);
        }
    }
    if let Some(why) = why {
        note(ui, why);
    }
    note(ui, STUDY_UNITS_NOTE);
    note(ui, STUDY_TEMPERATURE_NOTE);
}

/// One quantity's default unit: "Default" (no entry) or a unit it offers.
/// Its row shows the quantity; its accessible name also says which section
/// (`kind`, "Setup" or "Result") it is in: "Setup velocity: Default".
fn default_unit(
    ui: &mut egui::Ui,
    quantity: Quantity,
    defaults: &mut std::collections::BTreeMap<Quantity, Unit>,
    kind: &str,
) {
    let units = quantity.units();
    let mut labels = vec![DEFAULT_UNIT];
    labels.extend(units.iter().map(|u| u.symbol()));
    let mut selected = defaults
        .get(&quantity)
        .and_then(|unit| units.iter().position(|u| u == unit))
        .map_or(0, |i| i + 1);
    let id = format!("prefs_{}_{quantity:?}", kind.to_lowercase());
    let label = quantity.table_name();
    let mut lower = label.chars();
    let name = match lower.next() {
        Some(first) => format!("{kind} {}{}", first.to_lowercase(), lower.as_str()),
        None => kind.to_owned(),
    };
    named_choice(ui, label, &name, &id, &mut selected, &labels);
    match selected.checked_sub(1).and_then(|i| units.get(i)) {
        Some(unit) => {
            defaults.insert(quantity, *unit);
        }
        None => {
            defaults.remove(&quantity);
        }
    }
}

/// The choice that follows the study's unit system.
pub(in crate::preferences) const DEFAULT_UNIT: &str = "Default";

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
                "Show or hide the task pane from the View menu. Layout settings that are kept between sessions come later.",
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
                    ui.horizontal(|ui| {
                        // #313: the field stays editable for power users; the
                        // button opens the platform's folder chooser. The
                        // button goes first: the field takes the row's whole
                        // remaining width, so a button after it would be
                        // clipped away.
                        let browse = kit::button(ui, "Browse…", kit::Button::Normal);
                        named(ui, &browse, "Browse for the default case folder");
                        if browse.clicked() {
                            app.browse_case_folder(ui.ctx());
                        }
                        let (_, response) = kit::text_field_reserving(
                            ui,
                            &mut app.prefs.default_case_folder,
                            "Folder choosers start here",
                            0.0,
                        );
                        named(ui, &response, "Default case folder");
                        response
                    })
                    .response
                },
            );
            if let Some(note) = &app.prefs_dialog.case_folder_note {
                kit::text(ui, note, kit::Text::Error("case_folder_pick"));
            }
            note(
                ui,
                "The number of cores a new case solves on is under Hardware.",
            );
        });
    });
}

impl Workspace {
    /// #313: Browse… for the Default case folder, on the platform's folder
    /// chooser; it starts where the setting points.
    fn browse_case_folder(&mut self, ctx: &egui::Context) {
        if self.prefs_dialog.case_folder_pick.is_some() {
            return;
        }
        let start = (!self.prefs.default_case_folder.is_empty())
            .then(|| self.prefs.default_case_folder.clone());
        let ask = crate::file_chooser::Ask::new(crate::file_chooser::Kind::Folder)
            .title("Choose the default case folder")
            .directory(start);
        let pick = self
            .files
            .ask(ask, "case-folder-preferences-picker", ctx, |answer| answer);
        self.prefs_dialog.case_folder_pick = Some(pick);
    }

    pub(in crate::preferences) fn poll_case_folder_pick(&mut self) {
        let Some(receiver) = &self.prefs_dialog.case_folder_pick else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("worker disconnected".into()),
        };
        self.prefs_dialog.case_folder_pick = None;
        self.finish_case_folder_pick(result);
    }

    /// Take up the chosen folder as the default case folder; a cancelled
    /// chooser changes nothing, and a refusal says so. A late answer after
    /// the window closed is discarded: Cancel put the snapshot back, and a
    /// write here would persist a pick the cancelled dialog never confirmed.
    pub(super) fn finish_case_folder_pick(&mut self, result: Result<Option<PathBuf>, String>) {
        if !self.prefs_dialog.state.open {
            return;
        }
        self.prefs_dialog.case_folder_note = match result {
            Ok(None) => None,
            Err(error) => Some(format!("The folder chooser is not available: {error}")),
            Ok(Some(folder)) => match folder.into_os_string().into_string() {
                Ok(folder) => {
                    self.prefs.default_case_folder = folder;
                    None
                }
                Err(_) => Some("This path is not valid UTF-8; the setting was not changed.".into()),
            },
        };
    }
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

pub(super) fn mouse3d(ui: &mut egui::Ui, app: &mut Workspace) {
    kit::settings_page(ui, |ui| {
        kit::settings_heading(
            ui,
            "3D mouse",
            "Moving the view with a 3D mouse such as a SpaceMouse.",
        );
        // Where the keyboard focus goes from a control that greys out when no
        // other is left beside it: the search field, always there, or the
        // check box that turns the 3D mouse on, unless its section is folded.
        let mut fallback = kit::prefs_window::search_id(super::window_id());
        kit::settings_section(ui, "device", "Device", |ui| {
            let response = setting::mouse3d_enabled(app, ui);
            named(ui, &response, "Use a 3D mouse to move the view");
            fallback = response.id;
            setting::mouse3d_sensitivity(app, ui);
        });
        kit::settings_section(ui, "calibration", "Calibration", |ui| {
            let calibrated = app
                .prefs
                .spnav_calibrations
                .contains_key(crate::spnav::DEVICE_KEY);
            note(
                ui,
                if calibrated {
                    "The 3D mouse is calibrated: its saved dead zones, rest positions and settle filter are applied to the view."
                } else {
                    "Not calibrated: the 3D mouse moves the view as it reports. Calibrating records where each axis rests and how far it goes."
                },
            );
            // The wizard reads the device through the listener (#228), so
            // with the 3D mouse off it would never receive a reading: the
            // button is unavailable then, and says why, instead of opening
            // a dialog frozen at its first stage.
            let listening = app.prefs.mouse3d_enabled;
            ui.horizontal(|ui| {
                let calibrate = ui.add_enabled(listening, egui::Button::new("Calibrate…"));
                if calibrate.clicked() {
                    app.start_spnav_calibration();
                }
                // Applies at once, as the page's other settings do: OK or
                // Apply keeps it, Cancel brings the calibration back (#267).
                let reset = ui
                    .add_enabled(calibrated, egui::Button::new("Reset calibration"))
                    .on_hover_text(
                        "Remove the saved calibration, so the 3D mouse moves the view as it reports.",
                    );
                if reset.clicked() {
                    app.prefs
                        .spnav_calibrations
                        .remove(crate::spnav::DEVICE_KEY);
                    // The button greys out: the keyboard focus goes on to
                    // the one beside it, unless that is greyed out too.
                    if reset.has_focus() {
                        let next = if listening { calibrate.id } else { fallback };
                        ui.memory_mut(|memory| memory.request_focus(next));
                    }
                }
            });
            if !listening {
                note(
                    ui,
                    "Turn on the 3D mouse to calibrate it: the wizard reads the device as it moves.",
                );
            }
        });
        kit::settings_section(ui, "modifier", "Modifier button", |ui| {
            note(
                ui,
                "One 3D mouse button acts as a modifier. The number is the \
                 button as spacenavd numbers them, counting from 0.",
            );
            let labels: Vec<&str> = Mouse3dModifier::ALL.iter().map(|m| m.label()).collect();
            let mut selected = Mouse3dModifier::ALL
                .iter()
                .position(|m| *m == app.prefs.mouse3d_modifier)
                .unwrap_or(0);
            choice(
                ui,
                "While held",
                "prefs_mouse3d_modifier",
                &mut selected,
                &labels,
            );
            if let Some(modifier) = Mouse3dModifier::ALL.get(selected) {
                app.prefs.mouse3d_modifier = *modifier;
            }
            setting::mouse3d_modifier_button(app, ui);
        });
        note(
            ui,
            "Fluidcraft reads the device through spacenavd. While spacenavd \
             is not running, the 3D mouse does nothing.",
        );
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
            for (action, keys) in crate::menu_bar::SHORTCUTS {
                // The search gating the kit's binding table used: a row
                // shows when its action or its keys match the query.
                if kit::settings_search::querying(ui) && !kit::settings_search::shows_all(ui) {
                    if !kit::settings_search::texts_hit(ui, &[action, keys]) {
                        continue;
                    }
                    kit::settings_search::reveal(ui);
                }
                // #317: the description gets its own line, and every
                // alternative combination gets its own chip below it,
                // instead of one row with the keys crammed into a chip
                // beside the description.
                ui.label(action);
                for alternative in shortcut_alternatives(keys) {
                    kit::settings_chip(
                        ui,
                        alternative,
                        kit::SettingsChip {
                            monospace: true,
                            ..Default::default()
                        },
                    );
                }
                ui.add_space(8.0);
            }
        });
    });
}

/// Splits a SHORTCUTS key string into its alternative combinations
/// (#317): the table separates alternatives with ";" and " or ". A key
/// string without alternatives yields one entry.
fn shortcut_alternatives(keys: &str) -> Vec<&str> {
    let mut alternatives = Vec::new();
    for group in keys.split(';') {
        for alternative in group.split(" or ") {
            let trimmed = alternative.trim();
            if !trimmed.is_empty() {
                alternatives.push(trimmed);
            }
        }
    }
    alternatives
}
