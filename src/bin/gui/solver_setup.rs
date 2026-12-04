//! Set up solver (docs/adr/0018): offered at start when no supported
//! OpenFOAM is found, or when this Fluidcraft pins a newer solver pack than
//! the one installed, and from Preferences → OpenFOAM. A thin view over
//! `fluidcraft::solver_setup`, which runs the setup and says how it ended.
//! Which OpenFOAM is in use stays with the app's install lookup
//! (`Workspace::openfoam`, Preferences → OpenFOAM).
use super::*;
use fluidcraft::solver_setup::{self as setup, Host, Outcome, Running, Solver};
use std::sync::Arc;

/// Why the dialog offers the setup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Offer {
    /// At start: no supported OpenFOAM was found. The text says what was
    /// found instead, if anything.
    Missing(Option<String>),
    /// At start: the installed pack is older than the pinned one.
    Upgrade { installed: String },
    /// From Preferences: install, or repair the installation.
    Requested,
}

enum State {
    Closed,
    Offered(Offer),
    Running(Running),
    Ended(Outcome),
}

/// The start-up look: the solver's state, found on a worker thread (the
/// package query runs a program).
type Looking = std::sync::mpsc::Receiver<Solver>;

pub(super) struct SolverSetup {
    /// The system, the installed pack and the admin prompt.
    pub(super) host: Arc<dyn Host>,
    state: State,
    /// The solver's state as last looked at, if it was.
    pub(super) solver: Option<Solver>,
    looking: Option<(Looking, bool)>,
    focus: bool,
    opener: Option<egui::Id>,
    restore: Option<(egui::Id, u8)>,
    // Escape pressed while the dialog is above Preferences, taken before
    // the Preferences window could close on it.
    escape: bool,
}

/// Tests never reach the real system: their host is no Linux system
/// Set up solver knows, and never runs anything. A test that needs one
/// sets its own host.
#[cfg(test)]
struct NoSystem;

#[cfg(test)]
impl Host for NoSystem {
    fn distro(&self) -> setup::Distro {
        setup::Distro::Other("the test system".into())
    }
    fn installed_pack(&self) -> Option<String> {
        None
    }
    fn as_admin(&self, _: &str) -> std::process::Command {
        unreachable!("a test asked for admin rights on the real system")
    }
}

impl Default for SolverSetup {
    fn default() -> Self {
        #[cfg(not(test))]
        let host: Arc<dyn Host> = Arc::new(setup::System::default());
        #[cfg(test)]
        let host: Arc<dyn Host> = Arc::new(NoSystem);
        Self {
            host,
            state: State::Closed,
            solver: None,
            looking: None,
            focus: false,
            opener: None,
            restore: None,
            escape: false,
        }
    }
}

impl SolverSetup {
    pub(super) fn is_open(&self) -> bool {
        !matches!(self.state, State::Closed)
    }

    #[cfg(test)]
    pub(super) fn running(&self) -> bool {
        matches!(self.state, State::Running(_))
    }

    #[cfg(test)]
    pub(super) fn outcome(&self) -> Option<&Outcome> {
        match &self.state {
            State::Ended(outcome) => Some(outcome),
            _ => None,
        }
    }

    /// Takes Escape for this dialog (see `escape`).
    pub(super) fn take_escape(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.escape = true;
        }
    }

    fn offer(&mut self, offer: Offer) {
        self.state = State::Offered(offer);
        self.focus = true;
    }

    fn start(&mut self) {
        self.state = match Running::start(self.host.clone()) {
            Ok(running) => State::Running(running),
            Err(error) => State::Ended(Outcome::Failed {
                step: None,
                installing: false,
                downloading: false,
                detail: error.to_string(),
            }),
        };
        self.focus = true;
    }

    fn close(&mut self) {
        // Dropping a running setup cancels it.
        self.state = State::Closed;
        self.restore = self.opener.take().map(|id| (id, 8));
    }
}

/// The step the progress names, if it is one of the setup's.
fn step(label: &str) -> Option<setup::Step> {
    setup::UBUNTU_STEPS
        .iter()
        .copied()
        .find(|s| s.label == label)
}

/// The offer's text: its headline, then what the setup does.
fn offer_text(offer: &Offer) -> (String, String) {
    let what = format!(
        "Set up solver installs openfoam.org's OpenFOAM {} (pack {}). It downloads about {} MB, plus any system packages OpenFOAM needs, takes about {} MB of disk space, and asks for your admin password once.",
        fluidcraft::of::install::SUPPORTED_RELEASE,
        setup::PACK,
        setup::DOWNLOAD_MB,
        setup::INSTALLED_MB,
    );
    match offer {
        Offer::Missing(None) => (
            "Fluidcraft needs OpenFOAM to mesh and solve, and didn't find it on this computer.".into(),
            what,
        ),
        Offer::Missing(Some(found)) => (found.clone(), what),
        Offer::Upgrade { installed } => (
            format!(
                "This Fluidcraft is tested with OpenFOAM {} pack {}. You have pack {installed}.",
                fluidcraft::of::install::SUPPORTED_RELEASE,
                setup::PACK
            ),
            "Upgrading installs the newer pack and asks for your admin password once. Until you upgrade, Fluidcraft keeps using the solver you have.".into(),
        ),
        Offer::Requested => (
            "Set up solver installs OpenFOAM, or repairs it if it is already installed.".into(),
            what,
        ),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Clicked {
    Start,
    NotNow,
    Cancel,
    Close,
    Link(&'static str),
}

impl Workspace {
    /// At start: look whether the solver needs setting up, and offer it.
    /// Only where Set up solver can install it (Ubuntu).
    pub(super) fn look_for_solver_at_start(&mut self) {
        self.look_for_solver(true);
    }

    /// Look at the selected OpenFOAM again (after a setup, or when
    /// Preferences → OpenFOAM opens); `offer` opens the dialog if needed.
    fn look_for_solver(&mut self, offer: bool) {
        let install = self.openfoam_install();
        let host = self.solver_setup.host.clone();
        let (send, receive) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("solver-status".into())
            .spawn(move || {
                let _ = send.send(setup::status(&install, || host.installed_pack()));
            });
        if spawned.is_ok() {
            self.solver_setup.looking = Some((receive, offer));
        }
    }

    /// Takes up the look's answer.
    fn poll_solver_look(&mut self) {
        let Some((receiver, offer)) = &self.solver_setup.looking else {
            return;
        };
        let offer = *offer;
        let solver = match receiver.try_recv() {
            Ok(solver) => solver,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.solver_setup.looking = None;
                return;
            }
        };
        self.solver_setup.looking = None;
        self.solver_found(solver, offer);
    }

    /// The solver's state is known; at start (`offer`), offer the setup if
    /// it is needed and the user hasn't put it off.
    pub(super) fn solver_found(&mut self, solver: Solver, offer: bool) {
        self.solver_setup.solver = Some(solver.clone());
        if !offer || self.solver_setup.is_open() || !self.solver_setup.host.distro().can_set_up() {
            return;
        }
        match solver {
            Solver::Missing if !self.prefs.solver_setup_declined => {
                self.solver_setup.offer(Offer::Missing(None));
            }
            Solver::Unsupported(text) if !self.prefs.solver_setup_declined => {
                self.solver_setup.offer(Offer::Missing(Some(text)));
            }
            Solver::Outdated { installed } if self.prefs.solver_upgrade_declined != setup::PACK => {
                self.solver_setup.offer(Offer::Upgrade { installed });
            }
            _ => {}
        }
    }

    /// Preferences → OpenFOAM → Set up solver….
    pub(super) fn request_solver_setup(&mut self, ctx: &egui::Context) {
        if self.solver_setup.is_open() {
            return;
        }
        self.solver_setup.opener = ctx.memory(|m| m.focused());
        let offer = match &self.solver_setup.solver {
            Some(Solver::Outdated { installed }) => Offer::Upgrade {
                installed: installed.clone(),
            },
            _ => Offer::Requested,
        };
        self.solver_setup.offer(offer);
    }

    /// "Not now": the offer isn't made at start again (Preferences still
    /// has it). An upgrade is asked about again for a newer pin only.
    fn decline_solver_setup(&mut self, offer: &Offer) {
        match offer {
            Offer::Missing(_) => self.prefs.solver_setup_declined = true,
            Offer::Upgrade { .. } => self.prefs.solver_upgrade_declined = setup::PACK.into(),
            Offer::Requested => return,
        }
        self.save_recent();
    }

    /// A setup ended: the new solver is the one meshing and solving use.
    fn solver_setup_ended(&mut self, outcome: &Outcome) {
        if *outcome == Outcome::Installed {
            let selected = self.openfoam_install();
            if selected.bashrc() != Some(std::path::Path::new(setup::BASHRC)) {
                self.prefs.openfoam_bashrc = setup::BASHRC.into();
            }
            self.prefs.solver_setup_declined = false;
            self.openfoam.refresh();
            self.prefs_dialog.installs = preferences::Pending::Idle;
            self.save_recent();
            self.status = outcome.headline();
        }
        self.look_for_solver(false);
    }

    /// The Set up solver dialog. It owns Tab while open; focus returns to
    /// the control that opened it.
    pub(super) fn solver_setup_dialog(&mut self, ctx: &egui::Context) {
        self.poll_solver_look();
        let dialog = &mut self.solver_setup;
        if let Some((id, tries)) = dialog.restore.take() {
            if ctx.memory(|m| m.focused()) != Some(id) && tries > 0 {
                ctx.memory_mut(|m| m.request_focus(id));
                dialog.restore = Some((id, tries - 1));
            }
        }
        if let State::Running(running) = &dialog.state {
            match running.poll() {
                Some(outcome) => {
                    dialog.state = State::Ended(outcome.clone());
                    dialog.focus = true;
                    self.solver_setup_ended(&outcome);
                }
                None => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            }
        }
        let dialog = &mut self.solver_setup;
        if !dialog.is_open() {
            dialog.escape = false;
            return;
        }
        let reverse = ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab));
        let tab =
            reverse || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
        if tab {
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        let title = "Set up solver";
        let mut clicked = None;
        let mut focused = false;
        let want_focus = dialog.focus;
        let modal = egui::Modal::new(egui::Id::unique("solver-setup-dialog")).show(ctx, |ui| {
            ui.set_max_width(560.0);
            ui.heading(title);
            ui.ctx().accesskit_node_builder(ui.scope_id(), |node| {
                node.set_role(egui::accesskit::Role::Dialog);
                node.set_label(title);
            });
            let mut controls: Vec<(egui::Response, Clicked)> = Vec::new();
            let mut default = 0;
            match &dialog.state {
                State::Closed => {}
                State::Offered(offer) => {
                    let (headline, what) = offer_text(offer);
                    accessibility::status(ui, &headline);
                    ui.label(what);
                    if !matches!(offer, Offer::Requested) {
                        ui.label(
                            egui::RichText::new("You can also do this later in Preferences → OpenFOAM.")
                                .weak(),
                        );
                    }
                    ui.add_space(8.0);
                    let start = if matches!(offer, Offer::Upgrade { .. }) {
                        "Upgrade solver"
                    } else {
                        "Set up solver"
                    };
                    let not_now = if matches!(offer, Offer::Requested) {
                        "Cancel"
                    } else {
                        "Not now"
                    };
                    ui.horizontal(|ui| {
                        controls.push((ui.button(start), Clicked::Start));
                        controls.push((ui.button(not_now), Clicked::NotNow));
                    });
                }
                State::Running(running) => {
                    let progress = running.progress();
                    let label = progress.step.clone().unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.spinner();
                        accessibility::status(ui, &format!("{label}…"));
                    });
                    let lines: Vec<&String> = progress.tail.iter().rev().take(6).collect();
                    egui::Frame::NONE.show(ui, |ui| {
                        ui.set_min_height(6.0 * ui.text_style_height(&egui::TextStyle::Monospace));
                        for line in lines.into_iter().rev() {
                            ui.label(egui::RichText::new(line).monospace().weak());
                        }
                    });
                    ui.add_space(8.0);
                    let can_cancel = step(&label).is_none_or(|s| s.can_cancel);
                    if !can_cancel {
                        ui.label("The installation can't be stopped part-way. Fluidcraft keeps working meanwhile.");
                    }
                    let cancel = ui.add_enabled(can_cancel, egui::Button::new("Cancel"));
                    controls.push((cancel, Clicked::Cancel));
                }
                State::Ended(outcome) => {
                    accessibility::status(ui, &outcome.headline());
                    if let Some(text) = outcome.explanation() {
                        ui.label(text);
                    }
                    if let Some(detail) = outcome.detail() {
                        ui.label(egui::RichText::new(format!("Details: {detail}")).weak());
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| match outcome {
                        Outcome::Installed => {
                            controls.push((ui.button("Close"), Clicked::Close));
                        }
                        Outcome::Unsupported(_) | Outcome::NotOffered(_) => {
                            controls.push((
                                ui.link("Download OpenFOAM from openfoam.org"),
                                Clicked::Link(fluidcraft::of::install::DOWNLOAD_URL),
                            ));
                            default = controls.len();
                            controls.push((ui.button("Close"), Clicked::Close));
                        }
                        _ => {
                            controls.push((ui.button("Try again"), Clicked::Start));
                            controls.push((ui.button("Close"), Clicked::Close));
                        }
                    });
                }
            }
            clicked = controls
                .iter()
                .find(|(r, _)| r.clicked())
                .map(|(_, what)| *what);
            let controls: Vec<egui::Response> = controls.into_iter().map(|(r, _)| r).collect();
            if want_focus {
                if let Some(control) = controls.get(default).filter(|c| c.enabled()) {
                    control.request_focus();
                    focused = true;
                }
            }
            if tab {
                let enabled: Vec<&egui::Response> = controls.iter().filter(|r| r.enabled()).collect();
                if !enabled.is_empty() {
                    let at = enabled.iter().position(|r| r.has_focus());
                    let n = enabled.len();
                    let next = match (at, reverse) {
                        (Some(i), false) => (i + 1) % n,
                        (Some(i), true) => (i + n - 1) % n,
                        (None, _) => 0,
                    };
                    enabled[next].request_focus();
                }
            }
        });
        if focused {
            dialog.focus = false;
        }
        let running = matches!(dialog.state, State::Running(_));
        let offer = match &dialog.state {
            State::Offered(offer) => Some(offer.clone()),
            _ => None,
        };
        match clicked {
            Some(Clicked::Start) => self.solver_setup.start(),
            Some(Clicked::NotNow) => {
                if let Some(offer) = offer {
                    self.decline_solver_setup(&offer);
                }
                self.solver_setup.close();
            }
            Some(Clicked::Cancel) => {
                if let State::Running(running) = &self.solver_setup.state {
                    running.cancel();
                }
            }
            Some(Clicked::Close) => self.solver_setup.close(),
            Some(Clicked::Link(url)) => self.open_link(url),
            // Escape closes an offer or an answer; a running setup stays
            // until it ends or is cancelled.
            None if (modal.should_close() || std::mem::take(&mut self.solver_setup.escape))
                && !running =>
            {
                self.solver_setup.close()
            }
            None => {}
        }
    }
}

#[cfg(all(test, feature = "gui-tests"))]
#[path = "solver_setup_tests.rs"]
pub(crate) mod tests;
