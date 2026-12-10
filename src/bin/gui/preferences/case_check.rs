//! Preferences → Security, **Run code in cases** and **Case files outside
//! this case folder** (#118, #119): the check before meshing or solving a
//! case, and the question it asks. The scan itself is
//! [`fluidcraft::case_scan`]; nothing in the case is run to check it.
use super::*;
use fluidcraft::case_scan::{self, CodePolicy, Decision, OutsidePolicy};
use fluidcraft::signing;

/// Most items of each kind listed in the question.
const LISTED: usize = 8;

/// Most case folders remembered as created on this computer.
pub(super) const MAX_CREATED: usize = 1000;

/// An operation waiting for the user to allow its case's code or files
/// outside the case folder.
pub(crate) struct CasePrompt {
    command: Command,
    decision: Decision,
    /// What the case's signature says, when it has one.
    pub(super) signature: Option<String>,
    focused: bool,
    return_to: Option<egui::Id>,
}

/// The options of Run code in cases, in the order shown.
pub(super) const CODE_OPTIONS: [(CodePolicy, &str); 3] = [
    (CodePolicy::Ask, "Ask (show the code and its file)"),
    (CodePolicy::AllowCreated, "Allow for cases I created"),
    (
        CodePolicy::Always,
        "Always (cases from elsewhere still ask)",
    ),
];

/// The options of Case files outside this case folder, in the order shown.
pub(super) const OUTSIDE_OPTIONS: [(OutsidePolicy, &str); 3] = [
    (OutsidePolicy::Ask, "Ask"),
    (OutsidePolicy::AllowedFolders, "Only allowed folders"),
    (OutsidePolicy::Allow, "Allow"),
];

/// The case folder an operation meshes or solves, if it is one that does.
fn checked_case(command: &Command) -> Option<PathBuf> {
    match command {
        Command::Mesh { path } | Command::Solve { path, .. } | Command::Parallel { path, .. } => {
            Some(path.clone())
        }
        _ => None,
    }
}

/// The libraries the installation at `root` ships, read once per root.
pub(super) fn installed_libraries(root: &Path) -> std::collections::BTreeSet<String> {
    type Cache = Option<(PathBuf, std::collections::BTreeSet<String>)>;
    static CACHE: std::sync::Mutex<Cache> = std::sync::Mutex::new(None);
    if let Ok(cache) = CACHE.lock() {
        if let Some((seen, names)) = &*cache {
            if seen == root {
                return names.clone();
            }
        }
    }
    let names = case_scan::installed_libraries(root);
    if let Ok(mut cache) = CACHE.lock() {
        *cache = Some((root.to_path_buf(), names.clone()));
    }
    names
}

/// "system/controlDict, line 4" (a link: "0 (a link)").
fn place(file: &Path, line: usize) -> String {
    if line == 0 {
        format!("{} (a link)", file.display())
    } else {
        format!("{}, line {line}", file.display())
    }
}

impl Workspace {
    /// The OpenFOAM installation folder operations use, for its libraries.
    pub(super) fn openfoam_root(&self) -> Option<PathBuf> {
        match self.openfoam_install().bashrc() {
            Some(bashrc) => bashrc.parent()?.parent().map(Path::to_path_buf),
            None => std::env::var_os(fluidcraft::launch::PROJECT_DIR_VAR).map(PathBuf::from),
        }
    }

    /// Whether `case` was created by New case on this computer.
    pub(super) fn case_created_here(&self, case: &Path) -> bool {
        let case = case_scan::normalize(case);
        self.prefs
            .created_cases
            .iter()
            .any(|created| case == case_scan::normalize(Path::new(created)))
    }

    /// Remember a case folder New case created here (Allow for cases I created).
    pub(crate) fn remember_created_case(&mut self, case: &str) {
        let case = case_scan::normalize(Path::new(case))
            .to_string_lossy()
            .into_owned();
        self.prefs.created_cases.retain(|c| *c != case);
        self.prefs.created_cases.insert(0, case);
        self.prefs.created_cases.truncate(MAX_CREATED);
    }

    /// `command` if its case may be meshed or solved now. Otherwise the
    /// question is up, or the refusal is in the status, and None is returned.
    pub(crate) fn allow_case_for(&mut self, command: Command) -> Option<Command> {
        let Some(case) = checked_case(&command) else {
            return Some(command);
        };
        let scan = match case_scan::scan(&case) {
            Ok(scan) => scan,
            // A missing case is the operation's own error to report.
            Err(_) if std::fs::symlink_metadata(&case).is_err() => return Some(command),
            // A link or a file where the case folder should be is never
            // followed, so it can't be checked: refused.
            Err(_) => {
                self.status = format!(
                    "Not started: {} is not a folder (a link, or a file), so it can't be checked. Open the case from its real folder.",
                    case.display()
                );
                return None;
            }
        };
        if scan.is_clean() {
            return Some(command);
        }
        let installed = self
            .openfoam_root()
            .map(|root| installed_libraries(&root))
            .unwrap_or_default();
        let allowed: Vec<PathBuf> = self
            .prefs
            .allowed_case_folders
            .iter()
            .map(PathBuf::from)
            .collect();
        let decide = |signed| {
            case_scan::decide(
                &scan,
                self.prefs.run_code_in_cases,
                self.prefs.outside_case_files,
                &allowed,
                case_scan::Origin {
                    created: self.case_created_here(&case),
                    signed,
                },
                &installed,
            )
        };
        let mut decision = decide(false);
        // A signature only matters when code would be asked about (#120).
        let signature = if decision.ask_code.is_empty()
            && decision.unchecked.is_empty()
            && decision.prebuilt.is_empty()
        {
            None
        } else {
            self.case_signature(&case)
        };
        if matches!(signature, Some(signing::CaseSignature::Trusted { .. })) {
            decision = decide(true);
        }
        if decision.run() {
            return Some(command);
        }
        if let Some(prebuilt) = decision.prebuilt.first() {
            self.status = format!(
                "Not started: {} holds code compiled by an earlier run, which OpenFOAM would load instead of the source it can show. Delete that folder from the case and try again.",
                prebuilt.display()
            );
            return None;
        }
        if let Some(refused) = decision.refused.first() {
            self.status = format!(
                "Not started: {} reads {}, which is outside this case folder and outside the allowed folders. Add its folder in Preferences → Security, or copy the file into the case.",
                place(&refused.file, refused.line),
                refused.target
            );
            return None;
        }
        self.prefs_dialog.case_check = Some(CasePrompt {
            command,
            decision,
            signature: signature.map(|s| s.describe()),
            focused: false,
            return_to: self.commands_focus,
        });
        self.status = "Waiting: check what this case would run before it starts".into();
        None
    }

    /// The question, while one is up. Allow once starts the operation;
    /// Always allow also adds the folders outside the case; Cancel or
    /// Escape starts nothing.
    pub(in crate::preferences) fn case_prompt(&mut self, ctx: &egui::Context) {
        let Some(mut prompt) = self.prefs_dialog.case_check.take() else {
            return;
        };
        let title = "Check this case before it runs";
        let decision = &prompt.decision;
        let per_reference: Vec<PathBuf> = decision
            .ask_outside
            .iter()
            .filter_map(case_scan::folder_to_allow)
            .collect();
        // Always allow only when it answers everything that was asked, and
        // adds exactly the folders it names.
        let always = !decision.ask_outside.is_empty()
            && per_reference.len() == decision.ask_outside.len()
            && decision.ask_code.is_empty()
            && decision.unchecked.is_empty();
        let mut folders: Vec<PathBuf> = Vec::new();
        for folder in per_reference {
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
        let mut answer = None;
        let mut buttons = Vec::new();
        let mut cancel_id = None;
        let modal = egui::Modal::new(egui::Id::unique("case-check-prompt")).show(ctx, |ui| {
            ui.set_max_width(600.0);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::AlertDialog);
                node.set_label(title);
            });
            ui.heading(title);
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                if !decision.ask_code.is_empty() {
                    ui.label("This case holds code that OpenFOAM would compile and run, or libraries it would load:");
                    for code in decision.ask_code.iter().take(LISTED) {
                        ui.label(format!("{}: {}", place(&code.file, code.line), code.what));
                        ui.monospace(&code.snippet);
                    }
                    if decision.ask_code.len() > LISTED {
                        ui.label(format!("…and {} more.", decision.ask_code.len() - LISTED));
                    }
                }
                if !decision.unchecked.is_empty() {
                    ui.label("These files could not be checked, so they may hold code:");
                    for (file, why) in decision.unchecked.iter().take(LISTED) {
                        ui.label(format!("{} ({why})", file.display()));
                    }
                    if decision.unchecked.len() > LISTED {
                        ui.label(format!("…and {} more.", decision.unchecked.len() - LISTED));
                    }
                }
                if !decision.ask_outside.is_empty() {
                    ui.label("These case files read from outside the case folder:");
                    for outside in decision.ask_outside.iter().take(LISTED) {
                        ui.label(format!("{}: {}", place(&outside.file, outside.line), outside.target));
                    }
                    if decision.ask_outside.len() > LISTED {
                        ui.label(format!("…and {} more.", decision.ask_outside.len() - LISTED));
                    }
                }
            });
            if always {
                ui.label("Always allow these folders adds exactly these folders to Preferences → Security:");
                for folder in &folders {
                    ui.monospace(folder.display().to_string());
                }
            }
            if let Some(signature) = &prompt.signature {
                ui.label(signature);
            }
            ui.label("Run it only if you trust where the case came from. What is asked is set in Preferences → Security.");
            ui.horizontal(|ui| {
                let once = kit::button(ui, "Allow once", kit::Button::Normal);
                buttons.push(once.id);
                if once.clicked() {
                    answer = Some(Some(false));
                }
                if always {
                    let button = kit::button(ui, "Always allow these folders", kit::Button::Normal);
                    buttons.push(button.id);
                    if button.clicked() {
                        answer = Some(Some(true));
                    }
                }
                let cancel = kit::button(ui, "Cancel", kit::Button::Normal);
                buttons.push(cancel.id);
                cancel_id = Some(cancel.id);
                if cancel.clicked() {
                    answer = Some(None);
                }
            });
        });
        // Focus starts on Cancel and stays on the buttons.
        let focused = ctx.memory(|m| m.focused());
        let inside = focused.is_some_and(|id| buttons.contains(&id));
        if !std::mem::replace(&mut prompt.focused, true) || !inside {
            if let Some(cancel) = cancel_id {
                ctx.memory_mut(|m| m.request_focus(cancel));
                ctx.request_repaint();
            }
        }
        if answer.is_none() && modal.should_close() {
            answer = Some(None);
        }
        let Some(answer) = answer else {
            self.prefs_dialog.case_check = Some(prompt);
            return;
        };
        self.commands_return = Some((2, focused, prompt.return_to));
        match answer {
            None => {
                self.status =
                    "Not started: this case's code or files outside it were not allowed".into();
            }
            Some(always) => {
                // What was shown and allowed, for signing on Save (#120).
                if let Some(case) = checked_case(&prompt.command) {
                    let keys = signing::review_keys(&case, &prompt.decision);
                    self.prefs_dialog
                        .reviewed
                        .entry(case_scan::normalize(&case))
                        .or_default()
                        .extend(keys);
                }
                if always {
                    for folder in folders {
                        let folder = folder.to_string_lossy().into_owned();
                        if !self.prefs.allowed_case_folders.contains(&folder) {
                            self.prefs.allowed_case_folders.push(folder);
                        }
                    }
                    self.save_recent();
                }
                self.start_checked(prompt.command);
            }
        }
    }

    /// The question is up (tests).
    #[cfg(all(test, feature = "gui-tests"))]
    pub(crate) fn case_check_pending(&self) -> bool {
        self.prefs_dialog.case_check.is_some()
    }
}

/// The Security page's two sections for cases.
pub(super) fn sections(ui: &mut egui::Ui, app: &mut Workspace) {
    kit::settings_section(ui, "case_code", "Code in cases", |ui| {
        kit::row(ui, "Case scripts", |ui| {
            note(
                ui,
                "Fluidcraft never runs Allrun or Allclean scripts; it runs the OpenFOAM tools itself.",
            )
        });
        let mut selected = CODE_OPTIONS
            .iter()
            .position(|(p, _)| *p == app.prefs.run_code_in_cases)
            .unwrap_or(0);
        let labels: Vec<&str> = CODE_OPTIONS.iter().map(|(_, l)| *l).collect();
        pages::choice(
            ui,
            "Run code in cases",
            "prefs_case_code",
            &mut selected,
            &labels,
        );
        app.prefs.run_code_in_cases = CODE_OPTIONS[selected.min(2)].0;
        note(
            ui,
            "Before meshing or solving, Fluidcraft checks every file in the case for code OpenFOAM compiles and runs (#codeStream, #calc, code blocks, code entries, coded boundary conditions and functions, systemCall, directives it does not know) and for libraries it loads other than the installation's own, named without a folder. Ask shows each piece with its file. Allow for cases I created runs it in the folders New case made on this computer and asks for any other. Always also runs it in cases signed by a key you trust (Signing, below); an unsigned case from elsewhere always asks, and code compiled by an earlier run (dynamicCode) is refused when code would be asked about.",
        );
    });
    kit::settings_section(
        ui,
        "case_outside",
        "Case files outside this case folder",
        |ui| {
            let mut selected = OUTSIDE_OPTIONS
                .iter()
                .position(|(p, _)| *p == app.prefs.outside_case_files)
                .unwrap_or(0);
            let labels: Vec<&str> = OUTSIDE_OPTIONS.iter().map(|(_, l)| *l).collect();
            // The section heading says the rest; the name says it all.
            pages::named_choice(
                ui,
                "Files outside the case",
                "Case files outside this case folder",
                "prefs_case_outside",
                &mut selected,
                &labels,
            );
            app.prefs.outside_case_files = OUTSIDE_OPTIONS[selected.min(2)].0;
            note(
            ui,
            "Case files can read other files through #include and file names, and a case can hold links. Fluidcraft checks for any that lead out of the case folder before meshing or solving. Files in an allowed folder are read without asking; Only allowed folders refuses any other.",
        );
            if app.prefs.allowed_case_folders.is_empty() {
                note(ui, "No folders have been allowed yet.");
            }
            let mut forget = None;
            for (index, folder) in app.prefs.allowed_case_folders.iter().enumerate() {
                kit::row(ui, "Allowed folder", |ui| {
                    ui.horizontal(|ui| {
                        ui.label(folder);
                        let button = kit::button(ui, "Forget", kit::Button::Normal);
                        named(ui, &button, &format!("Forget {folder}"));
                        if button.clicked() {
                            forget = Some(index);
                        }
                    })
                });
            }
            if let Some(index) = forget {
                app.prefs.allowed_case_folders.remove(index);
            }
        },
    );
}
