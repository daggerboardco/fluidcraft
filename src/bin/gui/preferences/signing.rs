//! Preferences → Security, **Signing** (#120): the key Fluidcraft asks
//! GnuPG to sign saved cases with, whether to sign on save, and the keys
//! whose signatures count. All off by default. The signing itself is
//! [`fluidcraft::signing`]; secret keys never leave GnuPG.
use super::*;
use fluidcraft::signing::{self, Gpg, SecretKey};

/// What the secret-key lookup found.
pub(super) type Keys = Result<Vec<SecretKey>, String>;

/// The secret keys GnuPG can sign with, or why there are none. Tests never
/// read the user's keyring.
#[cfg(test)]
fn secret_keys() -> Keys {
    Ok(Vec::new())
}

/// The secret keys GnuPG can sign with, or why there are none.
#[cfg(not(test))]
fn secret_keys() -> Keys {
    let gpg = Gpg::find()
        .ok_or_else(|| "GnuPG was not found. Install GnuPG to sign cases.".to_owned())?;
    gpg.secret_keys()
}

impl Workspace {
    /// After a document Save: sign the case folder in the background when
    /// Sign cases when saving is on.
    pub(crate) fn sign_after_save(&mut self) {
        let key = self.prefs.signing_key.clone();
        if !self.prefs.sign_on_save || key.is_empty() || self.case.is_empty() {
            return;
        }
        let case = PathBuf::from(&self.case);
        if !std::fs::symlink_metadata(&case).is_ok_and(|m| m.is_dir()) {
            return;
        }
        // Code in the case is signed only when the user allowed it in the
        // case question first: a signature never vouches for code nobody
        // looked at.
        let installed = self
            .openfoam_root()
            .map(|root| super::case_check::installed_libraries(&root))
            .unwrap_or_default();
        let approved = self
            .prefs_dialog
            .reviewed
            .get(&fluidcraft::case_scan::normalize(&case))
            .cloned()
            .unwrap_or_default();
        let (sender, receiver) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("case-signing".into())
            .spawn(fluidcraft::run_log::inherit(move || {
                let result =
                    signing::signable(&case, &installed, &approved).and_then(
                        |()| match Gpg::find() {
                            Some(gpg) => gpg.sign_case(&case, &key),
                            None => Err("GnuPG was not found".into()),
                        },
                    );
                let _ = sender.send(result);
            }));
        match spawned {
            Ok(_) => {
                self.prefs_dialog.signing = Some(receiver);
                self.status = "Saved; signing the case…".into();
            }
            Err(error) => self.status = format!("Saved, but the case was not signed: {error}"),
        }
    }

    /// Take up the signing result when it arrives.
    pub(in crate::preferences) fn poll_signing(&mut self, ctx: &egui::Context) {
        let Some(receiver) = &self.prefs_dialog.signing else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
                return;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("signing stopped".into()),
        };
        self.prefs_dialog.signing = None;
        self.status = match result {
            Ok(fingerprint) => format!("Saved and signed the case with key {fingerprint}"),
            Err(why) => format!("Saved, but the case was not signed: {why}"),
        };
    }

    /// Whether the case is signed by a key the user trusts, and the
    /// sentence for the question. Runs GnuPG: only called when the answer
    /// matters (code found in a case with a signature).
    pub(super) fn case_signature(&self, case: &Path) -> Option<signing::CaseSignature> {
        if !case.join(signing::MANIFEST).exists() && !case.join(signing::SIGNATURE).exists() {
            return None;
        }
        let gpg = Gpg::find()?;
        Some(gpg.verify_case(case, &self.prefs.trusted_keys))
    }

    /// Trust a fingerprint typed on the Signing section.
    pub(super) fn trust_typed_key(&mut self) {
        let typed = std::mem::take(&mut self.prefs_dialog.trust_typed);
        match signing::fingerprint(&typed) {
            Some(fingerprint) => {
                if !self.prefs.trusted_keys.contains(&fingerprint) {
                    self.prefs.trusted_keys.push(fingerprint);
                }
                self.prefs_dialog.trust_note = None;
            }
            None => {
                self.prefs_dialog.trust_typed = typed;
                self.prefs_dialog.trust_note = Some(
                    "Type the key's full fingerprint: 40 hexadecimal digits (spaces are fine). A short key id or a name is not enough.".into(),
                );
            }
        }
    }
}

/// The Signing section of the Security page.
pub(super) fn section(ui: &mut egui::Ui, app: &mut Workspace) {
    let ctx = ui.ctx().clone();
    app.prefs_dialog
        .secret_keys
        .start(&ctx, "gpg-secret-keys", secret_keys);
    kit::settings_section(ui, "signing", "Signing", |ui| {
        setting::sign_on_save(app, ui);
        note(
            ui,
            "On Save, GnuPG signs a list of every file in the case folder with the key below, once any code in it was allowed in the case question. Fluidcraft never sees the secret key; GnuPG may ask for its passphrase or PIN.",
        );
        let found = app.prefs_dialog.secret_keys.poll().cloned();
        let failure = app.prefs_dialog.secret_keys.failure().map(str::to_owned);
        let mut labels = vec!["None".to_owned()];
        let mut keys: Vec<String> = vec![String::new()];
        match (&found, failure) {
            (Some(Ok(found)), _) => {
                for key in found {
                    labels.push(format!("{} ({})", key.user_id, key.fingerprint));
                    keys.push(key.fingerprint.clone());
                }
            }
            (Some(Err(why)), _) => note(ui, why),
            (None, Some(why)) => note(ui, &format!("The key list could not be read: {why}")),
            (None, None) => note(ui, "Looking for signing keys…"),
        }
        // A chosen key GnuPG doesn't list (yet) stays chosen and named.
        if !keys.contains(&app.prefs.signing_key) {
            labels.push(format!("{} (not found)", app.prefs.signing_key));
            keys.push(app.prefs.signing_key.clone());
        }
        let mut selected = keys
            .iter()
            .position(|k| *k == app.prefs.signing_key)
            .unwrap_or(0);
        let label_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        pages::choice(
            ui,
            "Signing key",
            "prefs_signing_key",
            &mut selected,
            &label_refs,
        );
        app.prefs.signing_key = keys[selected.min(keys.len() - 1)].clone();
        if kit::button(ui, "Refresh", kit::Button::Normal).clicked() {
            app.prefs_dialog.secret_keys = Pending::Idle;
        }
        note(
            ui,
            "Trusted keys: a signed case counts as signed only when its key is one of these. The name on a key is not proof; check the fingerprint with its owner. With Run code in cases set to Always, code in a case signed by a trusted key runs without asking.",
        );
        if app.prefs.trusted_keys.is_empty() {
            note(ui, "No keys are trusted yet.");
        }
        let mut forget = None;
        for (index, key) in app.prefs.trusted_keys.iter().enumerate() {
            kit::row(ui, "Trusted key", |ui| {
                ui.horizontal(|ui| {
                    ui.monospace(key);
                    let button = kit::button(ui, "Forget", kit::Button::Normal);
                    named(ui, &button, &format!("Forget key {key}"));
                    if button.clicked() {
                        forget = Some(index);
                    }
                })
            });
        }
        if let Some(index) = forget {
            app.prefs.trusted_keys.remove(index);
        }
        kit::row(ui, "Trust a key", |ui| {
            ui.horizontal(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut app.prefs_dialog.trust_typed)
                        .hint_text("Fingerprint")
                        .desired_width(320.0),
                );
                named(ui, &field, "Fingerprint to trust");
                let add = kit::button(ui, "Trust", kit::Button::Normal);
                named(ui, &add, "Trust this fingerprint");
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if add.clicked() || enter {
                    app.trust_typed_key();
                }
            })
            .response
        });
        if let Some(note_text) = &app.prefs_dialog.trust_note {
            kit::text(ui, note_text, kit::Text::Error("trust_key"));
        }
    });
}
