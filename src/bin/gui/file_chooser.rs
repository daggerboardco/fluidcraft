//! The platform's file and folder choosers, behind one answer that tests
//! give in its place (#171): every Browse…, Open, Save and Import asks
//! [`Chooser::ask`] what it wants (an [`Ask`]), and the answer comes back
//! from a worker. In the app the native chooser answers, parented to the
//! app's window; in tests it is cancelled unless a test gives its own
//! answer, and a test that reaches the native chooser fails.
use eframe::egui;
use std::path::PathBuf;
use std::sync::mpsc;

/// What the chooser chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// An existing folder.
    Folder,
    /// An existing file.
    Open,
    /// Where to write a file.
    Save,
}

/// What a chooser is asked: its kind, title, start folder, suggested file
/// name and file type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Ask {
    pub(super) kind: Kind,
    pub(super) title: Option<String>,
    pub(super) directory: Option<PathBuf>,
    pub(super) file_name: Option<String>,
    /// The file type's name and its extensions.
    pub(super) filter: Option<(String, Vec<String>)>,
}

impl Ask {
    pub(super) fn new(kind: Kind) -> Self {
        Self {
            kind,
            title: None,
            directory: None,
            file_name: None,
            filter: None,
        }
    }
    pub(super) fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
    /// Start in `directory`, when there is one.
    pub(super) fn directory(mut self, directory: Option<impl Into<PathBuf>>) -> Self {
        self.directory = directory.map(Into::into);
        self
    }
    pub(super) fn file_name(mut self, name: impl Into<String>) -> Self {
        self.file_name = Some(name.into());
        self
    }
    pub(super) fn filter(mut self, name: &str, extensions: &[&str]) -> Self {
        let extensions = extensions.iter().map(|e| (*e).to_owned()).collect();
        self.filter = Some((name.to_owned(), extensions));
        self
    }
}

/// The chosen path, None when cancelled, or why the chooser could not open.
pub(super) type Answer = Result<Option<PathBuf>, String>;

/// Who answers an [`Ask`].
#[derive(Clone)]
pub(super) enum Chooser {
    /// The platform's chooser; the dialog carries the app's window as its
    /// parent.
    Native(rfd::AsyncFileDialog),
    /// Tests: an answer given in place of the native chooser.
    #[cfg(test)]
    Given(std::sync::Arc<dyn Fn(&Ask) -> Answer + Send + Sync>),
}

impl Default for Chooser {
    /// The native chooser; tests never open a native window: cancelled.
    fn default() -> Self {
        #[cfg(test)]
        {
            Self::answering(|_| Ok(None))
        }
        #[cfg(not(test))]
        {
            Self::Native(rfd::AsyncFileDialog::new())
        }
    }
}

impl Chooser {
    /// Asks on a worker named `worker`; `reply` turns the answer into what
    /// the receiver gets (a chooser that panics answers an error), and the
    /// UI repaints. A worker that can't start answers its error at once.
    pub(super) fn ask<T: Send + 'static>(
        &self,
        ask: Ask,
        worker: &str,
        ctx: &egui::Context,
        reply: impl FnOnce(Answer) -> T + Send + 'static,
    ) -> mpsc::Receiver<T> {
        self.guard();
        let (sender, receiver) = mpsc::channel();
        let chooser = self.clone();
        let ctx = ctx.clone();
        // The reply is taken by the worker, or here when it can't start.
        let reply = std::sync::Arc::new(std::sync::Mutex::new(Some(reply)));
        let take =
            |reply: &std::sync::Mutex<Option<_>>| reply.lock().ok().and_then(|mut r| r.take());
        let (on_worker, to_worker) = (reply.clone(), sender.clone());
        let spawned = std::thread::Builder::new()
            .name(worker.into())
            .spawn(move || {
                let answer = chooser.answer(&ask);
                if let Some(reply) = take(&on_worker) {
                    let _ = to_worker.send(reply(answer));
                }
                ctx.request_repaint();
            });
        if let Err(error) = spawned {
            if let Some(reply) = take(&reply) {
                let _ = sender.send(reply(Err(error.to_string())));
            }
        }
        receiver
    }

    /// The answer, waited for (on a worker: the native chooser blocks).
    fn answer(&self, ask: &Ask) -> Answer {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match self {
            Self::Native(dialog) => native(dialog.clone(), ask),
            #[cfg(test)]
            Self::Given(answer) => answer(ask),
        }))
        .unwrap_or_else(|_| Err("native chooser failed".into()))
    }

    /// Tests: a test that reaches the native chooser fails here, on its own
    /// thread, before any window opens.
    fn guard(&self) {
        #[cfg(test)]
        if let Self::Native(_) = self {
            panic!(
                "a test reached the platform's file chooser, which would open a \
                 window on the desktop: give the Workspace a test chooser \
                 (file_chooser::Chooser::answering) instead"
            );
        }
    }

    /// Tests: a chooser that answers with `answer`.
    #[cfg(test)]
    pub(super) fn answering(answer: impl Fn(&Ask) -> Answer + Send + Sync + 'static) -> Self {
        Self::Given(std::sync::Arc::new(answer))
    }

    /// Tests: a chooser that answers `path`.
    #[cfg(test)]
    pub(super) fn choosing(path: PathBuf) -> Self {
        Self::answering(move |_| Ok(Some(path.clone())))
    }

    /// Tests: a cancelled chooser that keeps what it was asked.
    #[cfg(test)]
    pub(super) fn recording() -> (Self, std::sync::Arc<std::sync::Mutex<Vec<Ask>>>) {
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let kept = asked.clone();
        let chooser = Self::answering(move |ask| {
            kept.lock().unwrap().push(ask.clone());
            Ok(None)
        });
        (chooser, asked)
    }
}

/// The native chooser, given the app's dialog (its parent window).
fn native(mut dialog: rfd::AsyncFileDialog, ask: &Ask) -> Answer {
    if let Some(title) = &ask.title {
        dialog = dialog.set_title(title);
    }
    if let Some((name, extensions)) = &ask.filter {
        dialog = dialog.add_filter(name, extensions);
    }
    if let Some(directory) = &ask.directory {
        dialog = dialog.set_directory(directory);
    }
    if let Some(name) = &ask.file_name {
        dialog = dialog.set_file_name(name);
    }
    // AsyncFileDialog dispatches to the platform's appropriate native thread.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let chosen = runtime.block_on(async move {
        match ask.kind {
            Kind::Folder => dialog.pick_folder().await,
            Kind::Open => dialog.pick_file().await,
            Kind::Save => dialog.save_file().await,
        }
    });
    Ok(chosen.map(|file| file.path().to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #171: a test that reaches the native chooser fails, on the test's
    /// own thread, before a window opens.
    #[test]
    #[should_panic(expected = "a test reached the platform's file chooser")]
    fn a_test_reaching_the_native_chooser_fails() {
        let chooser = Chooser::Native(rfd::AsyncFileDialog::new());
        let _ = chooser.ask(
            Ask::new(Kind::Folder),
            "test-picker",
            &egui::Context::default(),
            |answer| answer,
        );
    }

    /// Tests' own choosers answer on the worker, and the default one is
    /// cancelled; a chooser that panics answers an error.
    #[test]
    fn a_given_chooser_answers_on_its_worker() {
        let ctx = egui::Context::default();
        let ask = || Ask::new(Kind::Open).title("Open");
        let wait = |rx: mpsc::Receiver<Answer>| {
            rx.recv_timeout(std::time::Duration::from_secs(10))
                .expect("an answer")
        };
        let cancelled = Chooser::default().ask(ask(), "test-picker", &ctx, |a| a);
        assert_eq!(wait(cancelled), Ok(None));
        let chosen = Chooser::choosing("model.stl".into()).ask(ask(), "test-picker", &ctx, |a| a);
        assert_eq!(wait(chosen), Ok(Some("model.stl".into())));
        let crashed = Chooser::answering(|_| panic!("chooser crashed"));
        let crashed = crashed.ask(ask(), "test-picker", &ctx, |a| a);
        assert_eq!(wait(crashed), Err("native chooser failed".into()));
        let (recording, asked) = Chooser::recording();
        let _ = wait(recording.ask(ask(), "test-picker", &ctx, |a| a));
        assert_eq!(asked.lock().unwrap().as_slice(), &[ask()]);
        let here = std::thread::current().id();
        let on_worker = Chooser::answering(move |_| {
            let worker = std::thread::current();
            assert_ne!(worker.id(), here, "answered on the asking thread");
            Ok(worker.name().map(PathBuf::from))
        });
        let named = on_worker.ask(ask(), "test-picker", &ctx, |a| a);
        assert_eq!(wait(named), Ok(Some("test-picker".into())));
    }

    /// Open document and Save setup as template say why the chooser could
    /// not open, as the other choosers do.
    #[test]
    fn open_document_and_save_template_say_when_the_chooser_fails() {
        let ctx = egui::Context::default();
        let mut app = crate::Workspace::default();
        for (failure, said) in [
            (
                Err("no portal".to_owned()),
                "File chooser unavailable: no portal.",
            ),
            (Ok(()), "File chooser unavailable: native chooser failed."),
        ] {
            app.files = Chooser::answering(move |_| match &failure {
                Err(error) => Err(error.clone()),
                Ok(()) => panic!("chooser crashed"),
            });
            app.documents.error.clear();
            app.document_picker(false, &ctx);
            for _ in 0..2000 {
                if app.documents.picker.is_none() {
                    break;
                }
                ctx.run_ui(Default::default(), |ui| app.document_frame(ui.ctx()))
                    .textures_delta
                    .clear();
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert_eq!(app.documents.error, said);
            app.save_template(&ctx);
            for _ in 0..2000 {
                if !app.simulations.template_picker_open() {
                    break;
                }
                ctx.run_ui(Default::default(), |ui| app.history_windows(ui.ctx()))
                    .textures_delta
                    .clear();
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert_eq!(app.simulations.error(), said);
        }
    }
}
