//! Preferences → Hardware, in plain words: what this computer has, and how
//! many of its cores a simulation may use.
use super::*;
use fluidcraft::hardware::{format_bytes, Hardware};

/// The detected hardware with the graphics cards named as the driver names
/// them, once detection has finished.
fn hardware(app: &mut Workspace, ctx: &egui::Context) -> Option<Hardware> {
    app.prefs_dialog
        .hardware
        .start(ctx, "hardware-check", fluidcraft::hardware::detect);
    let mut found = app.prefs_dialog.hardware.poll()?.clone();
    let adapters: Vec<(u32, u32, String)> = app
        .prefs_dialog
        .cards
        .iter()
        .map(|card| (card.vendor, card.device, card.name.clone()))
        .collect();
    fluidcraft::hardware::merge_adapter_names(&mut found.gpus, &adapters);
    Some(found)
}

/// "16 cores, 32 threads".
fn cores_text(hw: &Hardware) -> String {
    match hw.cores {
        Some(cores) if cores != hw.threads => format!("{cores} cores, {} threads", hw.threads),
        Some(cores) => format!("{cores} cores"),
        None => format!("{} threads", hw.threads),
    }
}

/// "62.8 GB in total, 28.6 GB free now".
fn memory_text(hw: &Hardware) -> String {
    match (hw.memory_total, hw.memory_available) {
        (Some(total), Some(free)) => format!(
            "{} in total, {} free now",
            format_bytes(total),
            format_bytes(free)
        ),
        (Some(total), None) => format!("{} in total", format_bytes(total)),
        _ => "Unknown".into(),
    }
}

/// One line per graphics card: "NAME, 72.0 GB of memory".
pub(super) fn gpu_lines(hw: &Hardware) -> Vec<String> {
    hw.gpus
        .iter()
        .map(|gpu| match gpu.memory {
            Some(bytes) => format!("{}, {} of memory", gpu.name, format_bytes(bytes)),
            None => gpu.name.clone(),
        })
        .collect()
}

/// A read-only fact row: the value is the control, named "label: value".
fn fact(ui: &mut egui::Ui, label: &str, value: &str) {
    kit::row(ui, label, |ui| {
        let response = ui.label(value);
        named(ui, &response, &format!("{label}: {value}"));
        response
    });
}

/// The Hardware page.
pub(super) fn page(ui: &mut egui::Ui, app: &mut Workspace) {
    let found = hardware(app, &ui.ctx().clone());
    kit::settings_page(ui, |ui| {
        kit::settings_heading(
            ui,
            "Hardware",
            "What this computer has, and how much of it a simulation may use. These settings stay on this computer.",
        );
        let failure = app.prefs_dialog.hardware.failure().map(str::to_owned);
        kit::settings_section(ui, "computer", "This computer", |ui| match &found {
            None if failure.is_some() => {
                kit::status_line(
                    ui,
                    &format!(
                        "The hardware check stopped: {}.",
                        failure.as_deref().unwrap_or_default()
                    ),
                    kit::StatusTone::Error,
                );
                if kit::button(ui, "Check again", kit::Button::Normal).clicked() {
                    app.prefs_dialog.hardware = Pending::Idle;
                }
            }
            None => {
                note(ui, "Checking this computer's hardware…");
            }
            Some(hw) => {
                fact(
                    ui,
                    "Processor",
                    hw.cpu_model.as_deref().unwrap_or("Unknown"),
                );
                fact(ui, "Cores", &cores_text(hw));
                fact(ui, "Memory", &memory_text(hw));
                let gpus = gpu_lines(hw);
                if gpus.is_empty() {
                    fact(ui, "Graphics cards", "None found");
                }
                for (index, line) in gpus.iter().enumerate() {
                    let label = if gpus.len() == 1 {
                        "Graphics card".to_owned()
                    } else {
                        format!("Graphics card {}", index + 1)
                    };
                    fact(ui, &label, line);
                }
                note(
                    ui,
                    "Choose which graphics card draws Fluidcraft's window under Graphics. Solving on a graphics card is not available yet.",
                );
                if kit::button(ui, "Check again", kit::Button::Normal).clicked() {
                    app.prefs_dialog.hardware = Pending::Idle;
                }
            }
        });
        kit::settings_section(ui, "solving", "Solving", |ui| {
            let threads = found
                .as_ref()
                .map_or(settings::cpu().threads, Hardware::max_solver_cores);
            let recommended = found.as_ref().map_or(
                settings::cpu().recommended,
                Hardware::recommended_solver_cores,
            );
            let mut automatic = app.prefs.default_ranks == 0;
            let response = kit::checkbox(ui, "Choose for me", &mut automatic);
            named(ui, &response, "Choose for me");
            note(ui, &format!("Uses {recommended} of {threads} cores."));
            if response.changed() {
                app.prefs.default_ranks = if automatic { 0 } else { recommended };
            }
            let help = format!(
                "Fluidcraft splits a simulation into this many parts and solves them at the same time, one per core. More cores usually finish sooner. This computer can use up to {threads}."
            );
            ui.add_enabled_ui(!automatic, |ui| {
                kit::settings_row_help(ui, "Cores to use for solving", &help, |ui| {
                    let mut cores = if automatic {
                        recommended
                    } else {
                        app.prefs.default_ranks
                    };
                    let most =
                        fluidcraft::hardware::solver_cores_limit(threads, cores, *RANKS.end());
                    let response = kit::settings_whole_number(ui, &mut cores, 1..=most);
                    named(ui, &response, "Cores to use for solving");
                    if response.changed() && !automatic {
                        app.prefs.default_ranks = cores.max(1);
                    }
                    response
                });
            });
            note(
                ui,
                "Choosing for you leaves one core free so the computer stays responsive. New cases start with this number; each case keeps its own. Meshing uses one core.",
            );
        });
    });
}
