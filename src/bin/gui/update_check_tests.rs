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
    app.update_check.install =
        Install::AppImage("/home/user/Applications/Fluidcraft.AppImage".into());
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
    // Later has focus; Tab stays in the dialog and reaches the link.
    assert_eq!(
        focus_label(frame(&mut app, &ctx, vec![])).as_deref(),
        Some("Later")
    );
    let tab = key(egui::Key::Tab, egui::Modifiers::NONE);
    for _ in 0..4 {
        frame(&mut app, &ctx, vec![tab.clone()]);
        let focused = focus_label(frame(&mut app, &ctx, vec![]));
        assert!(
            matches!(focused.as_deref(), Some("Later" | "All release notes")),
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
    assert!(
        has(&shown, "Couldn't reach GitHub to check for updates."),
        "{shown:?}"
    );
    assert!(
        has(&shown, "No release has been published yet."),
        "{shown:?}"
    );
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
        has(&shown, "Couldn't reach GitHub to check for updates."),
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
