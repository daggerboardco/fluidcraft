//! Set up solver's dialog and Preferences entry, read from the
//! accessibility tree. The host is scripted: its "admin prompt" runs a
//! canned script that reports as the real one does.
use super::*;
use crate::stage_layout_tests::{click_named, context, focus_label, frame, key, labels, SIZES};
use fluidcraft::solver_setup::Distro;

pub(crate) const UBUNTU: &str = "ID=ubuntu\nVERSION_ID=\"26.04\"\nVERSION_CODENAME=resolute\n";

/// A setup held at the download until it is cancelled.
pub(crate) const DOWNLOADING: &str = "printf 'fluidcraft:started\\nfluidcraft:step 1\\nfluidcraft:step 2\\nGet:1 http://dl.openfoam.org/ubuntu resolute InRelease\\nfluidcraft:step 3\\ndlstatus:1:42.5:Downloading file 1 of 1 (1min 10s remaining)\\n'; cat >/dev/null; printf 'fluidcraft:removed-source\\nfluidcraft:cancelled\\n'; exit 130";
/// A setup held while it installs (until the test ends).
pub(crate) const INSTALLING: &str = "printf 'fluidcraft:started\\nfluidcraft:step 4\\npmstatus:openfoam14:60:Preparing to configure openfoam14\\n'; cat >/dev/null; exit 0";
pub(crate) const INSTALLED: &str =
    "printf 'fluidcraft:started\\nfluidcraft:step 5\\nfluidcraft:done\\n'";
/// The Arch setup held while it builds, then while it installs the
/// libraries the solver needs (each until its input closes).
pub(crate) const ARCH_BUILDING: &str = "printf 'fluidcraft:started\\nfluidcraft:step 1\\nfluidcraft:step 2\\nfluidcraft:step 3\\nfluidcraft:step 4\\n==> Starting check()...\\ncheck-libraries: all 311 programs and libraries find their libraries.\\n'; cat >/dev/null; printf 'fluidcraft:removed-packages\\nfluidcraft:cancelled\\n'; exit 130";
/// The Arch setup's library check failed: Arch's libraries changed.
pub(crate) const ARCH_FAILED_CHECK: &str = "printf 'fluidcraft:started\\nfluidcraft:step 1\\nfluidcraft:step 2\\nfluidcraft:step 3\\nfluidcraft:step 4\\n==> Starting check()...\\n'; printf 'platforms/linux64GccDPInt32Opt/bin/foamRun:\\n    libmpi.so.40 => not found\\ncheck-libraries: 214 of 311 files need libraries this system does not have.\\ncheck-libraries: Arch packages have changed since this package was made; it needs a new release.\\n==> ERROR: A failure occurred in check().\\n' >&2; printf 'fluidcraft:removed-packages\\nfluidcraft:failed 4\\n'; exit 1";
pub(crate) const ARCH_INSTALLING_LIBRARIES: &str =
    "printf 'fluidcraft:started\\nfluidcraft:step 3\\n'; cat >/dev/null; exit 0";
pub(crate) const FAILED: &str = "printf 'fluidcraft:started\\nfluidcraft:step 2\\n'; echo 'E: The repository is not signed.' >&2; printf 'fluidcraft:failed 2\\n'; exit 1";
/// The package lists were read, but openfoam.org's source doesn't list the package.
pub(crate) const NOT_OFFERED: &str = "printf 'fluidcraft:started\\nfluidcraft:step 3\\nReading package lists...\\n'; echo 'E: Unable to locate package openfoam14' >&2; printf 'fluidcraft:removed-source\\nfluidcraft:failed 3\\n'; exit 1";

pub(crate) struct Scripted {
    pub(crate) distro: Distro,
    pub(crate) script: &'static str,
}

impl Host for Scripted {
    fn distro(&self) -> Distro {
        self.distro.clone()
    }
    fn installed_pack(&self) -> Option<String> {
        None
    }
    fn as_admin(&self, _: &str) -> std::process::Command {
        let mut command = std::process::Command::new("sh");
        command.args(["-c", self.script]);
        command
    }
}

/// A workspace on Ubuntu whose setup runs `script`, with no OpenFOAM.
pub(crate) fn app_with(script: &'static str) -> Workspace {
    let mut app = Workspace::default();
    app.solver_setup.host = Arc::new(Scripted {
        distro: Distro::parse(UBUNTU),
        script,
    });
    app.navigate(Route::Home);
    app
}

fn has(labels: &[String], text: &str) -> bool {
    labels.iter().any(|l| l == text)
}

/// Draws frames until `want` holds for the labels shown.
fn until(
    app: &mut Workspace,
    ctx: &egui::Context,
    what: &str,
    want: impl Fn(&[String]) -> bool,
) -> Vec<String> {
    let started = std::time::Instant::now();
    loop {
        let shown = labels(frame(app, ctx, vec![]));
        if want(&shown) {
            return shown;
        }
        assert!(started.elapsed().as_secs() < 20, "{what}: {shown:?}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

const NOT_FOUND: &str =
    "Fluidcraft needs OpenFOAM to mesh and solve, and didn't find it on this computer.";

#[test]
fn the_first_start_offers_set_up_solver_when_no_openfoam_is_found() {
    let ctx = context();
    let mut app = app_with(INSTALLED);
    // An install named in Preferences that is gone: nothing to solve with.
    app.prefs.openfoam_bashrc = "/nonexistent/OpenFOAM-14/etc/bashrc".into();
    app.look_for_solver_at_start();
    let shown = until(&mut app, &ctx, "the offer", |s| has(s, NOT_FOUND));
    assert!(has(&shown, "Set up solver"), "{shown:?}");
    assert!(has(&shown, "Not now"), "{shown:?}");
    assert!(
        shown.iter().any(|l| l
            .starts_with("Set up solver installs openfoam.org's OpenFOAM 14 (pack 20261008).")
            && l.ends_with("asks for your admin password once.")),
        "{shown:?}"
    );
    assert!(has(
        &shown,
        "You can also do this later in Preferences → OpenFOAM."
    ));
    // Set up solver is the default; Tab stays in the dialog.
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Set up solver")
    );
    let tab = key(egui::Key::Tab, egui::Modifiers::NONE);
    frame(&mut app, &ctx, vec![tab]);
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Not now")
    );
    // Not now: closed, and not offered at the next start.
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    frame(&mut app, &ctx, vec![]);
    assert!(!app.solver_setup.is_open());
    assert!(app.prefs.solver_setup_declined);
    app.solver_found(Solver::Missing, true);
    assert!(!app.solver_setup.is_open());
}

#[test]
fn an_unsupported_openfoam_is_named_in_the_offer() {
    let ctx = context();
    let mut app = app_with(INSTALLED);
    let text = "OpenFOAM 12 is older than this Fluidcraft supports. Install OpenFOAM 14.";
    app.solver_found(Solver::Unsupported(text.into()), true);
    let shown = until(&mut app, &ctx, "the offer", |s| has(s, text));
    assert!(has(&shown, "Set up solver"), "{shown:?}");
}

#[test]
fn a_ready_solver_or_another_system_offers_nothing_at_start() {
    let mut app = app_with(INSTALLED);
    app.solver_found(Solver::Ready, true);
    assert!(!app.solver_setup.is_open());
    // The test default host is no system Set up solver knows.
    let mut app = Workspace::default();
    app.solver_found(Solver::Missing, true);
    assert!(!app.solver_setup.is_open());
}

#[test]
fn an_older_pack_asks_before_upgrading_and_keeps_the_old_one_until_then() {
    let ctx = context();
    let mut app = app_with(INSTALLED);
    let outdated = Solver::Outdated {
        installed: "20260714".into(),
    };
    app.solver_found(outdated.clone(), true);
    let shown = until(&mut app, &ctx, "the upgrade offer", |s| {
        has(
            s,
            "This Fluidcraft is tested with OpenFOAM 14 pack 20261008. You have pack 20260714.",
        )
    });
    assert!(has(&shown, "Upgrading installs the newer pack and asks for your admin password once. Until you upgrade, Fluidcraft keeps using the solver you have."));
    assert!(has(&shown, "Upgrade solver"), "{shown:?}");
    // Not now: the old solver stays selected, and this pin isn't asked
    // about again; a newer pin would be.
    click_named(&mut app, &ctx, SIZES[0], "Not now");
    assert!(!app.solver_setup.is_open());
    assert_eq!(
        app.prefs.solver_upgrade_declined,
        fluidcraft::solver_setup::PACK
    );
    assert!(app.prefs.openfoam_bashrc.is_empty());
    app.solver_found(outdated.clone(), true);
    assert!(!app.solver_setup.is_open());
    app.prefs.solver_upgrade_declined = "20261001".into();
    app.solver_found(outdated, true);
    assert!(app.solver_setup.is_open());
}

#[test]
fn the_setup_shows_its_progress_and_cancel_puts_it_back() {
    let ctx = context();
    let mut app = app_with(DOWNLOADING);
    app.solver_found(Solver::Missing, true);
    frame(&mut app, &ctx, vec![]);
    click_named(&mut app, &ctx, SIZES[0], "Set up solver");
    assert!(app.solver_setup.running());
    let shown = until(&mut app, &ctx, "the download", |s| {
        has(s, "Downloading OpenFOAM 14…")
    });
    assert!(
        has(&shown, "42% · Downloading file 1 of 1 (1min 10s remaining)"),
        "{shown:?}"
    );
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Cancel")
    );
    // Escape doesn't close a running setup.
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    frame(&mut app, &ctx, vec![]);
    assert!(app.solver_setup.running());
    assert!(click_named(&mut app, &ctx, SIZES[0], "Cancel"));
    let shown = until(&mut app, &ctx, "the end", |s| {
        has(s, "Set up solver was cancelled.")
    });
    assert!(has(
        &shown,
        "Nothing was installed, and what the setup changed was put back."
    ));
    assert!(has(&shown, "Try again"), "{shown:?}");
    assert!(has(&shown, "Close"), "{shown:?}");
    assert_eq!(app.solver_setup.outcome(), Some(&Outcome::Cancelled));
}

#[test]
fn the_installing_step_cant_be_cancelled() {
    let ctx = context();
    let mut app = app_with(INSTALLING);
    app.solver_found(Solver::Missing, true);
    frame(&mut app, &ctx, vec![]);
    click_named(&mut app, &ctx, SIZES[0], "Set up solver");
    let shown = until(&mut app, &ctx, "installing", |s| {
        has(
            s,
            "Installing OpenFOAM 14 (this can't be stopped part-way)…",
        )
    });
    assert!(has(
        &shown,
        "The installation can't be stopped part-way. Fluidcraft keeps working meanwhile."
    ));
    assert!(has(&shown, "60% · Preparing to configure openfoam14"));
    let output = frame(&mut app, &ctx, vec![]);
    let tree = output.platform_output.accesskit_update.unwrap();
    let cancel = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Cancel"))
        .map(|(_, n)| n.is_disabled());
    assert_eq!(cancel, Some(true), "Cancel is not disabled");
}

#[test]
fn a_finished_setup_selects_the_new_solver() {
    let ctx = context();
    let mut app = app_with(INSTALLED);
    app.prefs.openfoam_bashrc = "/nonexistent/OpenFOAM-12/etc/bashrc".into();
    app.prefs.solver_setup_declined = true;
    app.solver_found(Solver::Unsupported("old".into()), false);
    app.request_solver_setup(&ctx);
    until(&mut app, &ctx, "the offer", |s| {
        has(
            s,
            "Set up solver installs OpenFOAM, or repairs it if it is already installed.",
        )
    });
    click_named(&mut app, &ctx, SIZES[0], "Set up solver");
    let shown = until(&mut app, &ctx, "the end", |s| {
        has(s, "OpenFOAM 14 is set up. Meshing and solving use it now.")
    });
    assert!(has(&shown, "Close"), "{shown:?}");
    assert_eq!(app.prefs.openfoam_bashrc, fluidcraft::solver_setup::BASHRC);
    assert!(!app.prefs.solver_setup_declined);
    assert_eq!(
        app.status,
        "OpenFOAM 14 is set up. Meshing and solving use it now."
    );
}

#[test]
fn a_package_the_source_doesnt_offer_points_to_openfoam_org_instead_of_try_again() {
    let ctx = context();
    let mut app = app_with(NOT_OFFERED);
    app.request_solver_setup(&ctx);
    frame(&mut app, &ctx, vec![]);
    click_named(&mut app, &ctx, SIZES[0], "Set up solver");
    let shown = until(&mut app, &ctx, "the failure", |s| {
        has(
            s,
            "openfoam.org's package source doesn't offer OpenFOAM 14 for this system.",
        )
    });
    assert!(
        has(&shown, "Details: E: Unable to locate package openfoam14"),
        "{shown:?}"
    );
    assert!(
        has(&shown, "Download OpenFOAM from openfoam.org"),
        "{shown:?}"
    );
    assert!(!has(&shown, "Try again"), "{shown:?}");
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Close")
    );
}

#[test]
fn a_failed_setup_says_which_step_failed_and_offers_try_again() {
    let ctx = context();
    let mut app = app_with(FAILED);
    app.request_solver_setup(&ctx);
    frame(&mut app, &ctx, vec![]);
    click_named(&mut app, &ctx, SIZES[0], "Set up solver");
    let shown = until(&mut app, &ctx, "the failure", |s| {
        has(
            s,
            "Set up solver failed at this step: Reading the package lists.",
        )
    });
    assert!(has(
        &shown,
        "Nothing was installed, and what the setup changed was put back."
    ));
    assert!(
        has(&shown, "Details: E: The repository is not signed."),
        "{shown:?}"
    );
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Try again")
    );
    // The prompt was closed: nothing ran.
    let mut app = app_with("exit 126");
    app.request_solver_setup(&ctx);
    frame(&mut app, &ctx, vec![]);
    click_named(&mut app, &ctx, SIZES[0], "Set up solver");
    until(&mut app, &ctx, "dismissed", |s| {
        has(
            s,
            "The admin password prompt was closed, so nothing changed.",
        )
    });
}

#[test]
fn preferences_has_set_up_solver_on_ubuntu_and_the_download_link_elsewhere() {
    let ctx = context();
    let mut app = app_with(INSTALLED);
    app.open_preferences_at(preferences::PAGE_OPENFOAM);
    let shown = until(&mut app, &ctx, "the page", |s| has(s, "Set up solver…"));
    assert!(
        has(&shown, "Set up solver installs openfoam.org's OpenFOAM 14 (pack 20261008), asking for your admin password once. Run it again to repair the installation."),
        "{shown:?}"
    );
    assert!(!has(&shown, "Download OpenFOAM from openfoam.org"));
    // The dialog opens above Preferences and takes the clicks.
    assert!(click_named(&mut app, &ctx, SIZES[0], "Set up solver…"));
    assert!(app.solver_setup.is_open());
    let shown = until(&mut app, &ctx, "the dialog", |s| has(s, "Set up solver"));
    assert!(has(&shown, "Cancel"), "{shown:?}");
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Set up solver")
    );
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    frame(&mut app, &ctx, vec![]);
    assert!(!app.solver_setup.is_open());
    assert!(app.preferences_open(), "Preferences closed too");
    // An upgrade waiting: the page says so.
    app.solver_setup.solver = Some(Solver::Outdated {
        installed: "20260714".into(),
    });
    let shown = until(&mut app, &ctx, "the upgrade note", |s| {
        s.iter().any(|l| l.starts_with("OpenFOAM 14 pack 20260714"))
    });
    assert!(has(&shown, "OpenFOAM 14 pack 20260714 is installed. This Fluidcraft is tested with pack 20261008: Set up solver upgrades it, asking for your admin password once."), "{shown:?}");

    // Elsewhere: the link, and what to do.
    let mut app = Workspace::default();
    app.open_preferences_at(preferences::PAGE_OPENFOAM);
    let shown = until(&mut app, &ctx, "the page", |s| {
        has(s, "Download OpenFOAM from openfoam.org")
    });
    assert!(has(&shown, "Set up solver works on Ubuntu and Arch Linux. On the test system, install openfoam.org OpenFOAM 14, then choose its folder above."), "{shown:?}");
    assert!(!has(&shown, "Set up solver…"));
}

/// A workspace on Arch whose setup runs `script`.
fn arch_app_with(script: &'static str) -> Workspace {
    let mut app = app_with(script);
    app.solver_setup.host = Arc::new(Scripted {
        distro: Distro::Arch,
        script,
    });
    app
}

#[test]
fn on_arch_the_setup_is_offered_and_the_build_can_be_cancelled() {
    let ctx = context();
    let mut app = arch_app_with(ARCH_BUILDING);
    app.solver_found(Solver::Missing, true);
    let shown = until(&mut app, &ctx, "the offer", |s| has(s, NOT_FOUND));
    assert!(has(&shown, "Set up solver"), "{shown:?}");
    click_named(&mut app, &ctx, SIZES[0], "Set up solver");
    let shown = until(&mut app, &ctx, "building", |s| {
        has(s, "Building the solver package and checking its libraries…")
    });
    assert!(
        has(
            &shown,
            "check-libraries: all 311 programs and libraries find their libraries."
        ),
        "{shown:?}"
    );
    assert!(!has(
        &shown,
        "The installation can't be stopped part-way. Fluidcraft keeps working meanwhile."
    ));
    click_named(&mut app, &ctx, SIZES[0], "Cancel");
    let shown = until(&mut app, &ctx, "cancelled", |s| {
        has(s, "Set up solver was cancelled.")
    });
    assert!(has(&shown, "Try again"), "{shown:?}");
    assert_eq!(app.solver_setup.outcome(), Some(&Outcome::Cancelled));
}

#[test]
fn on_arch_installing_the_libraries_cant_be_cancelled() {
    let ctx = context();
    let mut app = arch_app_with(ARCH_INSTALLING_LIBRARIES);
    app.solver_found(Solver::Missing, true);
    frame(&mut app, &ctx, vec![]);
    click_named(&mut app, &ctx, SIZES[0], "Set up solver");
    let shown = until(&mut app, &ctx, "installing", |s| {
        has(
            s,
            "Installing the libraries OpenFOAM needs (this can't be stopped part-way)…",
        )
    });
    assert!(has(
        &shown,
        "The installation can't be stopped part-way. Fluidcraft keeps working meanwhile."
    ));
    let output = frame(&mut app, &ctx, vec![]);
    let tree = output.platform_output.accesskit_update.unwrap();
    let cancel = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Cancel"))
        .map(|(_, n)| n.is_disabled());
    assert_eq!(cancel, Some(true), "Cancel is not disabled");
}

#[test]
fn on_arch_a_found_source_built_openfoam_offers_nothing() {
    // The AUR's source-built openfoam-org package installs under
    // /opt/OpenFOAM/OpenFOAM-14; found and supported, it is used as it is.
    // Its bashrc carries openfoam.org's banner, which names the website:
    // the distribution is read from that, never from the version number.
    let root = crate::test_dirs::tempdir().unwrap();
    let etc = root.path().join("opt/OpenFOAM/OpenFOAM-14/etc");
    std::fs::create_dir_all(&etc).unwrap();
    std::fs::write(
        etc.join("bashrc"),
        "#  \\    /   O peration     | Website:  https://openfoam.org\nexport WM_PROJECT=OpenFOAM\nexport WM_PROJECT_VERSION=14\n",
    )
    .unwrap();
    let install = fluidcraft::launch::Install::Detected(etc.join("bashrc"));
    let solver = setup::status(&install, || unreachable!("not the solver package"));
    assert_eq!(solver, Solver::Ready);
    let mut app = arch_app_with(ARCH_BUILDING);
    app.solver_found(solver, true);
    assert!(!app.solver_setup.is_open());
}

#[test]
fn preferences_has_set_up_solver_on_arch() {
    let ctx = context();
    let mut app = arch_app_with(ARCH_BUILDING);
    app.open_preferences_at(preferences::PAGE_OPENFOAM);
    let shown = until(&mut app, &ctx, "the page", |s| has(s, "Set up solver…"));
    assert!(
        !has(&shown, "Download OpenFOAM from openfoam.org"),
        "{shown:?}"
    );
}
