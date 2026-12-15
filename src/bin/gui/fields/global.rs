//! The Global tool (#326, #327): the whole-model result quantity and the
//! saved time, in a strip docked under the Ribbon from the Results tab's
//! Global tool. While it is open the saved results cannot be modified
//! (#326) and the mode is announced; choosing a quantity or a saved time
//! reloads the results for it, ending any running Animation. The task
//! pane holds the same two controls on the same state: a choice made in
//! either place is the other's next frame.

use super::*;

/// The saved-time entry that selects the latest saved time (#327).
const LAST_TIME: &str = "Last";

/// The Global tool's state: whether its strip under the Ribbon is open.
#[derive(Default)]
pub struct Global {
    /// The strip is open.
    pub open: bool,
}

impl View {
    /// Open the Global tool (#326): close the other open results dialogs,
    /// open its strip under the Ribbon, and announce that the saved results
    /// cannot be modified while it is open.
    pub fn open_global(&mut self) {
        // Opening Global closes the other open results dialogs (#326).
        self.legend_options.open = false;
        self.animation.cancel_configuring();
        self.export.close();
        self.global.open = true;
        self.say(GLOBAL_MODE_ON);
    }

    /// Close the Global tool (#326), announcing that the saved results can
    /// be modified again.
    pub fn close_global(&mut self) {
        if self.global.open {
            self.global.open = false;
            self.say(GLOBAL_MODE_OFF);
        }
    }

    /// While the Global tool is open, the saved results cannot be modified
    /// (#326): the Plane tool and the planes' controls are read-only.
    pub fn global_active(&self) -> bool {
        self.global.open
    }

    /// The saved-time choices (#327): a "Last" entry that selects the
    /// latest saved time, then the saved times.
    pub(super) fn time_choices(&self) -> Vec<String> {
        let mut times = vec![LAST_TIME.to_owned()];
        times.extend(self.times.iter().cloned());
        times
    }

    /// The entry of the saved-time combo (#327) that shows the current
    /// time: "Last" when the current time is the latest saved time, else
    /// the time itself.
    pub(super) fn current_time_entry(&self) -> String {
        if !self.times.is_empty() && self.time == *self.times.last().unwrap() {
            LAST_TIME.to_owned()
        } else {
            self.time.clone()
        }
    }

    /// The result quantity chosen (#326): ending any Animation, dropping a
    /// user-specified range (#309), and reloading the results for the new
    /// quantity. Returns what the Animation says it was ended by, if it was
    /// running.
    pub(super) fn choose_global_field(
        &mut self,
        ctx: &egui::Context,
        case: &str,
    ) -> Option<String> {
        let note = self.end_animation_because("another result was chosen");
        // A new result invalidates a user-specified range (#309).
        self.clear_user_range();
        self.data = None;
        self.status.clear();
        if !self.time.is_empty() && !self.field.is_empty() {
            self.load(ctx, case);
        }
        note
    }

    /// The saved time chosen in the Global panel (#327): `entry` is the
    /// combo's current entry, "Last" selecting the latest saved time. It
    /// ends any Animation, drops a user-specified range (#309), rediscovers
    /// the quantities of the new time, and reloads the results. Returns
    /// what the Animation says it was ended by, if it was running.
    pub(super) fn choose_global_time(
        &mut self,
        ctx: &egui::Context,
        case: &str,
        entry: &str,
    ) -> Option<String> {
        let note = self.end_animation_because("another saved time was chosen");
        if entry == LAST_TIME {
            if let Some(last) = self.times.last() {
                self.time = last.clone();
            }
        } else {
            self.time = entry.to_owned();
        }
        // A new time invalidates a user-specified range (#309).
        self.clear_user_range();
        self.data = None;
        self.status.clear();
        self.discover_fields(case);
        if !self.time.is_empty() && self.fields.contains(&self.field) {
            self.load(ctx, case);
        }
        // #334: the vector quantity's arrows are redrawn at the new time.
        if !self.vector_field.is_empty() && self.vector_field != NO_VECTOR {
            self.load_vectors(ctx, case);
        }
        note
    }

    /// #334: the Vector quantity choice: `NO_VECTOR` clears the arrows;
    /// any vector quantity loads its components off-thread and draws the
    /// arrows over the whole model at the current saved time.
    pub(super) fn choose_global_vector(&mut self, ctx: &egui::Context, case: &str) {
        if self.vector_field == NO_VECTOR {
            self.vectors = None;
            self.arrows = Vec::new();
            self.say("Vector arrows cleared");
        } else {
            self.load_vectors(ctx, case);
        }
    }

    /// The Global tool's strip under the Ribbon (#326, #327): the
    /// whole-model result quantity and the saved time, each reloading the
    /// results when chosen. The Ribbon's Global tool closes the strip again;
    /// the task pane holds the same two controls on the same state.
    pub(super) fn global_strip(&mut self, ui: &mut egui::Ui, case: &str, locked: bool) {
        let mut field_note = None;
        let mut time_note = None;
        ui.horizontal_wrapped(|ui| {
            ui.label("Whole-model result selection.");
            // While a read is in flight, or the case is held, the choice
            // is read-only too.
            let readonly = locked || self.loading.is_some() || self.vector_loading.is_some();
            ui.add_enabled_ui(!readonly, |ui| {
                // The scalar result quantity shown on the whole model
                // (#326): choosing one loads and recolours it.
                let items = self.fields.clone();
                if items.is_empty() {
                    ui.label("No result quantities found; discover saved times first.");
                } else if crate::accessibility::combo(
                    ui,
                    "Result quantity",
                    &mut self.field,
                    &items,
                ) {
                    field_note = self.choose_global_field(ui.ctx(), case);
                }
                // The vector result quantity drawn as arrows over the
                // whole model (#334): choosing one loads its components
                // and draws the arrows; "None" clears them. It is added
                // alongside the scalar quantity (#326), not instead of it.
                let mut vitems = vec![NO_VECTOR.to_owned()];
                vitems.extend(self.vector_fields.clone());
                let mut current_vector = self.vector_field.clone();
                if current_vector.is_empty() {
                    current_vector = NO_VECTOR.to_owned();
                }
                if crate::accessibility::combo(
                    ui,
                    "Vector quantity",
                    &mut current_vector,
                    &vitems,
                ) {
                    self.vector_field = current_vector;
                    self.choose_global_vector(ui.ctx(), case);
                }
                // The saved time shown (#327), with a "Last" entry that
                // selects the latest saved time.
                let mut current = self.current_time_entry();
                if crate::accessibility::combo(ui, "Saved time", &mut current, &self.time_choices())
                {
                    time_note = self.choose_global_time(ui.ctx(), case, &current);
                }
            });
        });
        self.say_after(field_note);
        self.say_after(time_note);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "gui-tests")]
    use fluidcraft::test_mesh;

    /// A test Animation source: the 4×1×2 grid with the result "p".
    #[cfg(feature = "gui-tests")]
    fn source(case: &str) -> crate::animation::Source {
        crate::animation::Source {
            case: std::path::PathBuf::from(case),
            mesh: Arc::new(test_mesh::grid([4, 1, 2], [0.0; 3], [2.0, 0.5, 1.0])),
            name: "p".into(),
            label: "p".into(),
        }
    }

    /// #326: opening the Global tool closes the other open results dialogs
    /// and announces the mode; closing it announces the end of the mode.
    #[test]
    fn opening_global_closes_the_other_results_dialogs_and_announces() {
        let mut view = View::default();
        view.legend_options.open = true;
        view.open_global();
        assert!(view.global.open, "the Global tool is open");
        assert!(!view.legend_options.open, "Legend Options was closed");
        assert!(
            view.status.contains("cannot be modified"),
            "the mode is announced: {}",
            view.status
        );
        view.close_global();
        assert!(!view.global.open);
        assert!(
            view.status.contains("can be modified"),
            "the end of the mode is announced: {}",
            view.status
        );
    }

    /// #326: opening the Global tool closes an open Animation dialog.
    #[cfg(feature = "gui-tests")]
    #[test]
    fn opening_global_closes_an_open_animation_dialog() {
        let mut view = View::default();
        view.animation
            .configure(source("case"), vec!["0".to_owned(), "1".to_owned()]);
        assert_eq!(view.animation.state(), crate::animation::State::Configuring);
        view.open_global();
        assert_eq!(view.animation.state(), crate::animation::State::Inactive);
    }

    /// #327: the saved-time combo offers "Last" first and shows "Last" when
    /// the current time is the latest saved time.
    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn the_saved_time_combo_offers_last_and_shows_it_for_the_latest() {
        let mut view = View::default();
        view.times = vec!["0".to_owned(), "0.5".to_owned(), "1".to_owned()];
        assert_eq!(
            view.time_choices(),
            ["Last", "0", "0.5", "1"],
            "Last comes first, then the saved times"
        );
        view.time = "0.5".to_owned();
        assert_eq!(view.current_time_entry(), "0.5");
        view.time = "1".to_owned();
        assert_eq!(view.current_time_entry(), "Last");
        view.time = String::new();
        assert_eq!(view.current_time_entry(), "", "no time chosen yet");
    }

    /// #326, #327: choosing a quantity or a saved time in the Global panel
    /// ends a running Animation and drops a user-specified range (#309).
    #[cfg(feature = "gui-tests")]
    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn choosing_in_global_ends_animation_and_drops_the_user_range() {
        let root = crate::test_dirs::tempdir().unwrap();
        let case = root.path().to_string_lossy().into_owned();
        let ctx = egui::Context::default();
        let mut view = View::default();
        view.times = vec!["0".to_owned(), "1".to_owned()];
        view.fields = vec!["p".to_owned()];
        view.time = "0".to_owned();
        view.field = "p".to_owned();
        // A configured Animation and a user-specified range (#309).
        view.animation
            .configure(source(&case), vec!["0".to_owned(), "1".to_owned()]);
        assert!(view.animation.active(), "the Animation is active");
        view.user_range = Some([0.0, 1.0]);
        let note = view.choose_global_field(&ctx, &case);
        assert!(note.is_some(), "the Animation was ended");
        assert!(!view.animation.active(), "the Animation is not active");
        assert_eq!(view.user_range, None, "the user range was dropped");
        view.animation
            .configure(source(&case), vec!["0".to_owned(), "1".to_owned()]);
        let note = view.choose_global_time(&ctx, &case, "Last");
        assert!(note.is_some(), "the Animation was ended");
        assert!(!view.animation.active());
        assert_eq!(view.time, "1", "Last selects the latest saved time");
        assert_eq!(view.user_range, None, "the user range was dropped");
    }
}
