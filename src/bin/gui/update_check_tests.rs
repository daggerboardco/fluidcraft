//! Help → Check for updates…: the dialog's states (ADR 0021) against a
//! loopback server and a throwaway key, read from the accessibility tree.
use super::*;
use crate::stage_layout_tests::{context, focus_label, frame, key, labels};
use aws_lc_rs::encoding::AsDer;
use aws_lc_rs::signature::{KeyPair, PqdsaKeyPair, ML_DSA_87_SIGNING};
use fluidcraft::example_pack::test_server::{serve, Gate, Reply};
use fluidcraft::update::{Install, PublicKey, Source};
use std::sync::Arc;

pub(crate) struct Signer(PqdsaKeyPair);

impl Signer {
    pub(crate) fn new() -> Self {
        Self(PqdsaKeyPair::generate(&ML_DSA_87_SIGNING).unwrap())
    }
    pub(crate) fn public(&self) -> PublicKey {
        PublicKey::from_der(self.0.public_key().as_der().unwrap().as_ref())
    }
    pub(crate) fn sign(&self, message: &[u8]) -> Vec<u8> {
        let mut signature = vec![0; ML_DSA_87_SIGNING.signature_len()];
        let len = self.0.sign(message, &mut signature).unwrap();
        signature.truncate(len);
        signature
    }
}

pub(crate) const NOTES: &str = "### Added\n\n- Help → Check for updates… says whether a newer version exists.\n\n### Fixed\n\n- Solve keeps its ranks after a restart.";

pub(crate) fn manifest(version: &str) -> Vec<u8> {
    serde_json::to_vec_pretty(&serde_json::json!({
        "format": 1,
        "version": version,
        "date": "2027-01-15",
        "notes": NOTES,
        "downloads": [{
            "name": format!("Fluidcraft-{version}-x86_64.AppImage"),
            "url": format!("https://github.com/daggerboardco/fluidcraft/releases/download/v{version}/Fluidcraft-{version}-x86_64.AppImage"),
            "sha256": "ab".repeat(32),
            "size": 142_300_000
        }]
    }))
    .unwrap()
}

pub(crate) fn ok(body: Vec<u8>) -> Reply {
    Reply {
        status: 200,
        body: Arc::new(body),
        ..Default::default()
    }
}

/// A server publishing `version`'s manifest signed by `signer`.
pub(crate) fn published(signer: &Signer, version: &str) -> String {
    let text = manifest(version);
    let signature = signer.sign(&text);
    serve(vec![
        ("/latest.json".into(), ok(text)),
        ("/latest.json.sig".into(), ok(signature)),
    ])
}

/// A workspace running 0.2.0 as an AppImage, checking at `base`.
pub(crate) fn app_at(base: &str, key: PublicKey) -> Workspace {
    let mut app = Workspace::default();
    app.update_check.source = Source::at(base, Some(key));
    app.update_check.running = "0.2.0".into();
    app.update_check.install = Install::AppImage("/opt/apps/Fluidcraft.AppImage".into());
    app
}

/// Opens the dialog and draws frames until the check has an answer.
fn checked(app: &mut Workspace, ctx: &egui::Context) -> Vec<String> {
    app.run_menu_command(menu_bar::MenuCommand::CheckForUpdates, ctx);
    let started = std::time::Instant::now();
    while app.update_check.checking() {
        assert!(started.elapsed().as_secs() < 20, "the check never finished");
        frame(app, ctx, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    frame(app, ctx, vec![]);
    labels(frame(app, ctx, vec![]))
}

fn has(labels: &[String], text: &str) -> bool {
    labels.iter().any(|l| l == text)
}

#[test]
fn checking_shows_cancel_and_cancel_stops_the_check_and_closes() {
    let gate = Gate::default();
    let base = serve(vec![(
        "/latest.json".into(),
        Reply {
            gate: Some(gate.clone()),
            ..ok(manifest("0.3.0"))
        },
    )]);
    let ctx = context();
    let mut app = app_at(&base, Signer::new().public());
    app.run_menu_command(menu_bar::MenuCommand::CheckForUpdates, &ctx);
    frame(&mut app, &ctx, vec![]);
    let output = frame(&mut app, &ctx, vec![]);
    assert_eq!(focus_label(output).as_deref(), Some("Cancel"));
    let shown = labels(frame(&mut app, &ctx, vec![]));
    assert!(has(&shown, "Check for updates"), "{shown:?}");
    assert!(has(&shown, "Checking for updates…"), "{shown:?}");
    assert!(app.update_check.checking());
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    frame(&mut app, &ctx, vec![]);
    assert!(!app.update_check.is_open());
    assert!(!app.update_check.checking(), "Cancel stops the check");
    let shown = labels(frame(&mut app, &ctx, vec![]));
    assert!(!has(&shown, "Checking for updates…"));
    gate.open();
}

#[test]
fn the_newest_version_says_up_to_date() {
    let signer = Signer::new();
    let ctx = context();
    let mut app = app_at(&published(&signer, "0.2.0"), signer.public());
    let shown = checked(&mut app, &ctx);
    assert!(
        has(&shown, "Fluidcraft 0.2.0 is the newest version."),
        "{shown:?}"
    );
    assert!(has(&shown, "Close"));
    assert!(!has(&shown, "What's new in 0.2.0"));
}

#[test]
fn an_older_or_pre_release_manifest_offers_nothing() {
    let signer = Signer::new();
    for version in ["0.1.0", "0.3.0-rc.1"] {
        let ctx = context();
        let mut app = app_at(&published(&signer, version), signer.public());
        let shown = checked(&mut app, &ctx);
        assert!(
            has(&shown, "Fluidcraft 0.2.0 is the newest version."),
            "{version}: {shown:?}"
        );
    }
}

#[test]
fn a_newer_version_shows_whats_new_the_download_size_and_all_release_notes() {
    let signer = Signer::new();
    let ctx = context();
    let mut app = app_at(&published(&signer, "0.3.0"), signer.public());
    let shown = checked(&mut app, &ctx);
    assert!(
        has(&shown, "Fluidcraft 0.3.0 is available. You have 0.2.0."),
        "{shown:?}"
    );
    assert!(has(&shown, "What's new in 0.3.0"), "{shown:?}");
    assert!(
        has(
            &shown,
            "Added\n\n• Help → Check for updates… says whether a newer version exists.\n\nFixed\n\n• Solve keeps its ranks after a restart."
        ),
        "the notes as plain text: {shown:?}"
    );
    assert!(has(&shown, "Download size: 142.3 MB"), "{shown:?}");
    assert!(has(&shown, "All release notes"), "{shown:?}");
    assert!(has(&shown, "Later"), "{shown:?}");
    // Download and install has focus; Tab stays in the dialog and reaches
    // the link.
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Download and install")
    );
    let tab = key(egui::Key::Tab, egui::Modifiers::NONE);
    for _ in 0..4 {
        frame(&mut app, &ctx, vec![tab.clone()]);
        let focused = focus_label(frame(&mut app, &ctx, vec![]));
        assert!(
            matches!(
                focused.as_deref(),
                Some("Download and install" | "Later" | "All release notes")
            ),
            "Tab left the dialog: {focused:?}"
        );
        if focused.as_deref() == Some("All release notes") {
            break;
        }
    }
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    assert_eq!(
        app.menu_bar.opened_url,
        Some(fluidcraft::update::RELEASES_URL)
    );
}

#[test]
fn a_package_managed_or_fixed_install_says_how_to_update() {
    let signer = Signer::new();
    let base = published(&signer, "0.3.0");
    let ctx = context();
    let mut app = app_at(&base, signer.public());
    app.update_check.install = Install::PackageManaged;
    let shown = checked(&mut app, &ctx);
    assert!(
        has(&shown, "Fluidcraft was installed with pacman. Update the fluidcraft-bin package with your AUR helper, then restart Fluidcraft."),
        "{shown:?}"
    );
    let ctx = context();
    let mut app = app_at(&base, signer.public());
    app.update_check.install = Install::CantReplace;
    let shown = checked(&mut app, &ctx);
    assert!(
        has(&shown, "This copy of Fluidcraft can't update itself."),
        "{shown:?}"
    );
    assert!(has(&shown, "Open the release page"), "{shown:?}");
}

#[test]
fn no_published_release_cant_check_and_try_again_checks_again() {
    let ctx = context();
    let mut app = app_at(&serve(vec![]), Signer::new().public());
    let shown = checked(&mut app, &ctx);
    // The server answered: it has no release yet. That is all the dialog
    // says, not that the server couldn't be reached.
    assert_eq!(
        shown
            .iter()
            .filter(|s| s.contains("No release has been published yet."))
            .count(),
        1,
        "{shown:?}"
    );
    assert!(
        !shown.iter().any(|s| s.contains("Couldn't reach")),
        "{shown:?}"
    );
    assert!(!shown.iter().any(|s| s.contains("GitHub")), "{shown:?}");
    assert!(
        has(&shown, "Try again") && has(&shown, "Close"),
        "{shown:?}"
    );
    let output = frame(&mut app, &ctx, vec![]);
    assert_eq!(focus_label(output).as_deref(), Some("Try again"));
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    assert!(app.update_check.checking(), "Try again starts a new check");
}

#[test]
fn offline_cant_check_with_the_reason() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let ctx = context();
    let mut app = app_at(&format!("http://127.0.0.1:{port}"), Signer::new().public());
    let shown = checked(&mut app, &ctx);
    assert!(
        has(
            &shown,
            "Couldn't reach the release server to check for updates."
        ),
        "{shown:?}"
    );
    assert!(
        has(
            &shown,
            "Couldn't connect to the server; the computer may be offline."
        ),
        "{shown:?}"
    );
}

#[test]
fn a_bad_signature_offers_report_an_issue_and_close_but_no_try_again() {
    let signer = Signer::new();
    let ctx = context();
    // Signed by another key than the one the app trusts.
    let mut app = app_at(&published(&Signer::new(), "0.3.0"), signer.public());
    let shown = checked(&mut app, &ctx);
    assert!(
        has(&shown, "The update information didn't pass its signature check, so nothing was downloaded and nothing changed."),
        "{shown:?}"
    );
    // Plain words; the signature's details go to the log, not the dialog.
    assert!(
        has(&shown, "The release files may have been changed after they were signed, or damaged on the way. Report it, so it can be looked into; this copy of Fluidcraft keeps working."),
        "{shown:?}"
    );
    assert!(
        !shown
            .iter()
            .any(|s| s.contains("bytes") || s.contains("ML-DSA")),
        "{shown:?}"
    );
    assert!(
        has(&shown, "Report an issue") && has(&shown, "Close"),
        "{shown:?}"
    );
    assert!(!has(&shown, "Try again"), "{shown:?}");
    assert!(
        !has(&shown, "What's new in 0.3.0"),
        "nothing from the manifest is shown"
    );
    let output = frame(&mut app, &ctx, vec![]);
    assert_eq!(focus_label(output).as_deref(), Some("Close"));
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Tab, egui::Modifiers::SHIFT)],
    );
    let output = frame(&mut app, &ctx, vec![]);
    assert_eq!(focus_label(output).as_deref(), Some("Report an issue"));
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    assert_eq!(app.menu_bar.opened_url, Some(menu_bar::REPORT_URL));
}

#[test]
fn escape_closes_the_dialog_in_every_answer() {
    let signer = Signer::new();
    let ctx = context();
    let mut app = app_at(&published(&signer, "0.3.0"), signer.public());
    checked(&mut app, &ctx);
    assert!(app.update_check.is_open());
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    frame(&mut app, &ctx, vec![]);
    assert!(!app.update_check.is_open());
}

#[test]
fn notes_drop_markdown_heading_marks_and_show_bullets() {
    assert_eq!(
        super::plain_notes("### Added\n\n- One.\n  - Two `code`.\n* Three\nPlain #3 - text"),
        "Added\n\n• One.\n  • Two `code`.\n• Three\nPlain #3 - text"
    );
}

#[test]
fn closing_the_dialog_returns_focus_to_help() {
    let signer = Signer::new();
    let ctx = context();
    let mut app = app_at(&published(&signer, "0.2.0"), signer.public());
    frame(&mut app, &ctx, vec![]);
    checked(&mut app, &ctx);
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Close")
    );
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    let mut focused = None;
    for _ in 0..6 {
        focused = focus_label(frame(&mut app, &ctx, vec![]));
    }
    assert!(!app.update_check.is_open());
    assert_eq!(focused.as_deref(), Some("Help"));
}

// ------------------------------------------------- download and install

/// A server publishing 0.3.0 with `sent` as its AppImage; the signed
/// manifest names the SHA-256 of `signed`. The body waits at `gate`.
pub(crate) fn release_at(
    signer: &Signer,
    sent: Vec<u8>,
    signed: &[u8],
    gate: Option<Gate>,
) -> String {
    paced_release_at(
        signer,
        sent,
        signed,
        gate,
        std::time::Duration::from_millis(2),
    )
}

/// As [`release_at`], sending 4 kB every `pace`.
pub(crate) fn paced_release_at(
    signer: &Signer,
    sent: Vec<u8>,
    signed: &[u8],
    gate: Option<Gate>,
    pace: std::time::Duration,
) -> String {
    let name = "Fluidcraft-0.3.0-x86_64.AppImage";
    let path = format!("/download/v0.3.0/{name}");
    let (_, sha256) = fluidcraft::example_pack::digest(&mut &signed[..]).unwrap();
    // One server for the AppImage, whose address the manifest names, and
    // one for the manifest.
    let image_reply = Reply {
        gate,
        pace,
        ..ok(sent)
    };
    let image_base = serve(vec![(path.clone(), image_reply)]);
    let text = serde_json::to_vec_pretty(&serde_json::json!({
        "format": 1,
        "version": "0.3.0",
        "date": "2027-01-15",
        "notes": NOTES,
        "downloads": [{
            "name": name,
            "url": format!("{image_base}{path}"),
            "sha256": sha256,
            "size": signed.len(),
        }]
    }))
    .unwrap();
    let signature = signer.sign(&text);
    serve(vec![
        ("/latest.json".into(), ok(text)),
        ("/latest.json.sig".into(), ok(signature)),
    ])
}

/// An AppImage install of 0.2.0 in its own folder, checking at `base`.
pub(crate) fn installed_app(
    base: &str,
    key: PublicKey,
) -> (Workspace, tempfile::TempDir, std::path::PathBuf) {
    let folder = crate::test_dirs::tempdir().unwrap();
    let image = folder.path().join("Fluidcraft.AppImage");
    std::fs::write(&image, b"the running 0.2.0").unwrap();
    let mut app = app_at(base, key);
    app.update_check.install = Install::AppImage(image.clone());
    (app, folder, image)
}

fn folder_entries(image: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(image.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Draws frames until the download has ended.
fn downloaded(app: &mut Workspace, ctx: &egui::Context) -> Vec<String> {
    let started = std::time::Instant::now();
    while app.update_check.downloading() {
        assert!(started.elapsed().as_secs() < 30, "the download never ended");
        frame(app, ctx, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    frame(app, ctx, vec![]);
    labels(frame(app, ctx, vec![]))
}

pub(crate) fn enter() -> egui::Event {
    key(egui::Key::Enter, egui::Modifiers::NONE)
}

/// The accessibility value of the node labelled `label`.
fn value_of(output: egui::FullOutput, label: &str) -> Option<String> {
    let tree = output.platform_output.accesskit_update.unwrap();
    tree.nodes
        .iter()
        .find(|(_, n)| n.label() == Some(label))
        .and_then(|(_, n)| n.value().map(str::to_owned))
}

const INSTALLED: &str =
    "Fluidcraft 0.3.0 is installed. It starts the next time you open Fluidcraft.";

#[test]
fn download_and_install_shows_progress_then_installs_and_offers_a_restart() {
    let signer = Signer::new();
    let body = vec![42u8; 300 * 4096];
    let gate = Gate::default();
    let base = release_at(&signer, body.clone(), &body, Some(gate.clone()));
    let ctx = context();
    let (mut app, _folder, image) = installed_app(&base, signer.public());
    let shown = checked(&mut app, &ctx);
    assert!(
        has(&shown, "Download and install") && has(&shown, "Later"),
        "{shown:?}"
    );
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Download and install"),
        "Download and install is the default"
    );
    frame(&mut app, &ctx, vec![enter()]);
    assert!(app.update_check.downloading());
    frame(&mut app, &ctx, vec![]);
    let output = frame(&mut app, &ctx, vec![]);
    assert_eq!(
        value_of(output, "Download progress").as_deref(),
        Some("0.0 MB of 1.2 MB")
    );
    let shown = labels(frame(&mut app, &ctx, vec![]));
    assert!(has(&shown, "Downloading Fluidcraft 0.3.0…"), "{shown:?}");
    assert!(has(&shown, "Cancel"), "{shown:?}");
    // The app keeps working: the download window isn't modal.
    assert_eq!(ctx.memory(|m| m.top_modal_layer()), None);
    gate.open();
    let shown = downloaded(&mut app, &ctx);
    assert!(has(&shown, INSTALLED), "{shown:?}");
    assert!(
        has(&shown, "Restart now") && has(&shown, "Later"),
        "{shown:?}"
    );
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Restart now")
    );
    assert_eq!(std::fs::read(&image).unwrap(), body);
    assert_eq!(folder_entries(&image), ["Fluidcraft.AppImage"]);
}

#[test]
fn cancel_mid_download_changes_nothing_and_shows_the_update_again() {
    let signer = Signer::new();
    let body = vec![42u8; 300 * 4096];
    let gate = Gate::default();
    let base = release_at(&signer, body.clone(), &body, Some(gate.clone()));
    let ctx = context();
    let (mut app, _folder, image) = installed_app(&base, signer.public());
    checked(&mut app, &ctx);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![enter()]);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Cancel")
    );
    frame(&mut app, &ctx, vec![enter()]);
    let shown = downloaded(&mut app, &ctx);
    gate.open();
    assert!(
        has(&shown, "Fluidcraft 0.3.0 is available. You have 0.2.0."),
        "{shown:?}"
    );
    assert_eq!(std::fs::read(&image).unwrap(), b"the running 0.2.0");
    assert_eq!(folder_entries(&image), ["Fluidcraft.AppImage"]);
}

#[test]
fn a_checksum_mismatch_says_nothing_changed_and_offers_report_an_issue() {
    let signer = Signer::new();
    let base = release_at(&signer, b"tampered".to_vec(), b"the signed", None);
    let ctx = context();
    let (mut app, _folder, image) = installed_app(&base, signer.public());
    checked(&mut app, &ctx);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![enter()]);
    let shown = downloaded(&mut app, &ctx);
    assert!(
        has(
            &shown,
            "The download didn't match the signed checksum, so it was deleted. Nothing changed."
        ),
        "{shown:?}"
    );
    assert!(
        has(&shown, "Report an issue") && has(&shown, "Close"),
        "{shown:?}"
    );
    assert!(!has(&shown, "Restart now"));
    assert_eq!(std::fs::read(&image).unwrap(), b"the running 0.2.0");
    assert_eq!(folder_entries(&image), ["Fluidcraft.AppImage"]);
}

#[test]
fn a_failed_download_says_why_and_try_again_downloads_again() {
    let signer = Signer::new();
    let body = b"the new 0.3.0".to_vec();
    let base = release_at(&signer, body.clone(), &body, None);
    let ctx = context();
    let (mut app, folder, image) = installed_app(&base, signer.public());
    checked(&mut app, &ctx);
    // The folder became read-only after the check.
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![enter()]);
    let shown = downloaded(&mut app, &ctx);
    std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    assert!(
        has(
            &shown,
            "The update couldn't be downloaded and installed. Nothing changed."
        ),
        "{shown:?}"
    );
    assert!(
        shown
            .iter()
            .any(|l| l.starts_with("Couldn't write in the AppImage's folder")),
        "{shown:?}"
    );
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Try again")
    );
    frame(&mut app, &ctx, vec![enter()]);
    let shown = downloaded(&mut app, &ctx);
    assert!(has(&shown, INSTALLED), "{shown:?}");
    assert_eq!(std::fs::read(&image).unwrap(), body);
}

/// Downloads and installs 0.3.0; the dialog then offers the restart.
pub(crate) fn installed_update(
    ctx: &egui::Context,
) -> (Workspace, tempfile::TempDir, std::path::PathBuf) {
    let signer = Signer::new();
    let body = b"the new 0.3.0".to_vec();
    let base = release_at(&signer, body.clone(), &body, None);
    let (mut app, folder, image) = installed_app(&base, signer.public());
    checked(&mut app, ctx);
    frame(&mut app, ctx, vec![]);
    frame(&mut app, ctx, vec![enter()]);
    let shown = downloaded(&mut app, ctx);
    assert!(has(&shown, INSTALLED), "{shown:?}");
    (app, folder, image)
}

#[test]
fn restart_now_waits_while_a_run_is_in_progress_and_the_run_is_left_alone() {
    let ctx = context();
    let signer = Signer::new();
    let body = b"the new 0.3.0".to_vec();
    let base = release_at(&signer, body.clone(), &body, None);
    let (mut app, _folder, _image) = installed_app(&base, signer.public());
    // A run is going while the update downloads and installs.
    app.job = Some(fluidcraft::workspace::Job::until_cancelled().unwrap());
    checked(&mut app, &ctx);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![enter()]);
    let shown = downloaded(&mut app, &ctx);
    assert!(has(&shown, INSTALLED), "{shown:?}");
    assert!(
        has(&shown, "Wait for the run to finish or stop it first."),
        "{shown:?}"
    );
    assert!(app.job.is_some(), "the run is still going");
    // Restart now is there but disabled; Later has focus.
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Later")
    );
    let tree = frame(&mut app, &ctx, vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let restart = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Restart now"))
        .map(|(_, n)| n.is_disabled());
    assert_eq!(restart, Some(true));
    assert!(app.update_check.relaunch.lock().unwrap().is_none());
    // Once the run ends, Restart now is available.
    if let Some(job) = app.job.take() {
        job.cancel();
    }
    frame(&mut app, &ctx, vec![]);
    let shown = labels(frame(&mut app, &ctx, vec![]));
    assert!(!has(&shown, "Wait for the run to finish or stop it first."));
}

/// The window reports a close request back to the app (as after Quit).
fn window_close(app: &mut Workspace, ctx: &egui::Context) -> Vec<egui::ViewportCommand> {
    let mut input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 800.0))),
        ..Default::default()
    };
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .events
        .push(egui::ViewportEvent::Close);
    let mut output = ctx.run_ui(input, |ui| app.render(ui));
    output.textures_delta.clear();
    output.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .clone()
}

#[test]
fn restart_now_closes_the_app_and_then_starts_the_new_appimage() {
    let ctx = context();
    let (mut app, _folder, image) = installed_update(&ctx);
    frame(&mut app, &ctx, vec![]);
    let output = frame(&mut app, &ctx, vec![enter()]);
    // The normal close path, as Quit takes it.
    assert!(output.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .contains(&egui::ViewportCommand::Close));
    let commands = window_close(&mut app, &ctx);
    assert!(!commands.contains(&egui::ViewportCommand::CancelClose));
    assert_eq!(*app.update_check.relaunch.lock().unwrap(), Some(image));
}

#[test]
fn cancelling_the_unsaved_changes_prompt_cancels_the_restart() {
    let ctx = context();
    let (mut app, _folder, image) = installed_update(&ctx);
    app.sync_document(false).unwrap();
    assert!(app.documents.document.as_ref().unwrap().dirty());
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![enter()]);
    let commands = window_close(&mut app, &ctx);
    assert!(commands.contains(&egui::ViewportCommand::CancelClose));
    assert!(app.documents.action_pending(), "the unsaved-changes prompt");
    let shown = labels(frame(&mut app, &ctx, vec![]));
    assert!(has(&shown, "Save changes before continuing?"), "{shown:?}");
    assert!(!has(&shown, INSTALLED), "the offer waits behind the prompt");
    // Cancel (focused first) cancels the close and the restart.
    frame(&mut app, &ctx, vec![enter()]);
    frame(&mut app, &ctx, vec![]);
    assert!(!app.documents.action_pending());
    assert!(app.update_check.relaunch.lock().unwrap().is_none());
    let shown = labels(frame(&mut app, &ctx, vec![]));
    assert!(has(&shown, INSTALLED), "the offer is back: {shown:?}");
    // Discard lets the close go on, and the restart with it.
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Restart now")
    );
    frame(&mut app, &ctx, vec![enter()]);
    window_close(&mut app, &ctx);
    assert!(app.documents.action_pending());
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Tab, egui::Modifiers::SHIFT)],
    );
    frame(&mut app, &ctx, vec![]);
    let output = frame(&mut app, &ctx, vec![enter()]);
    assert!(output.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .contains(&egui::ViewportCommand::Close));
    assert_eq!(*app.update_check.relaunch.lock().unwrap(), Some(image));
}

#[test]
fn a_package_managed_install_copies_the_package_name_and_never_downloads() {
    let signer = Signer::new();
    let ctx = context();
    let mut app = app_at(&published(&signer, "0.3.0"), signer.public());
    app.update_check.install = Install::PackageManaged;
    let shown = checked(&mut app, &ctx);
    assert!(!has(&shown, "Download and install"), "{shown:?}");
    assert!(
        has(&shown, "Copy package name") && has(&shown, "Close"),
        "{shown:?}"
    );
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Copy package name")
    );
    let output = frame(&mut app, &ctx, vec![enter()]);
    assert!(
        output
            .platform_output
            .commands
            .contains(&egui::OutputCommand::CopyText("fluidcraft-bin".into())),
        "{:?}",
        output.platform_output.commands
    );
    let shown = labels(frame(&mut app, &ctx, vec![]));
    assert!(has(&shown, "Copied fluidcraft-bin."), "{shown:?}");
}

#[test]
fn an_appimage_in_a_folder_that_is_not_writable_links_to_the_release_page() {
    use std::os::unix::fs::PermissionsExt;
    let signer = Signer::new();
    let ctx = context();
    let mut app = app_at(&published(&signer, "0.3.0"), signer.public());
    let folder = crate::test_dirs::tempdir().unwrap();
    let image = folder.path().join("Fluidcraft.AppImage");
    std::fs::write(&image, b"the running 0.2.0").unwrap();
    std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
    app.update_check.install = Install::from_paths(
        Some(&image),
        std::path::Path::new("/tmp/.mount_x/usr/bin/fluidcraft-gui"),
    );
    std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let shown = checked(&mut app, &ctx);
    assert!(
        has(&shown, "This copy of Fluidcraft can't update itself."),
        "{shown:?}"
    );
    assert!(!has(&shown, "Download and install"), "{shown:?}");
    assert!(has(&shown, "Open the release page"), "{shown:?}");
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Close")
    );
    frame(
        &mut app,
        &ctx,
        vec![key(egui::Key::Tab, egui::Modifiers::SHIFT)],
    );
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![enter()]);
    assert_eq!(
        app.menu_bar.opened_url,
        Some(fluidcraft::update::RELEASE_PAGE_URL)
    );
}
