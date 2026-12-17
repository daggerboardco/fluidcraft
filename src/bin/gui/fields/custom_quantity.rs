//! Custom result quantities (#336): user-defined derived quantities of
//! the study's saved results. The route to define one is the Global
//! tool's strip (and the Results task pane's mirror of it): a dialog
//! takes a name and an expression over the built-in quantities found at
//! the current saved time. A defined quantity joins the scalar result
//! quantity choices, loads like a built-in one — its value is evaluated
//! per cell from the operands, read as the view shows them — and the
//! mode semantics of #326 hold while it is displayed. Definitions are
//! saved with the document's view.

use super::*;

impl View {
    /// Whether `name` is a custom quantity defined for this study (#336).
    pub(super) fn is_custom(&self, name: &str) -> bool {
        self.custom.defined.iter().any(|q| q.name == name)
    }

    /// The custom quantity named `name`, if one is defined (#336).
    pub(super) fn custom_definition(
        &self,
        name: &str,
    ) -> Option<fluidcraft::custom::CustomQuantity> {
        self.custom.defined.iter().find(|q| q.name == name).cloned()
    }

    /// Whether `name` is one of the scalar result quantity choices: a
    /// built-in scalar discovered at the current saved time (#326), or a
    /// custom quantity defined for this study (#336).
    pub(super) fn has_quantity(&self, name: &str) -> bool {
        self.fields.iter().any(|f| f == name) || self.is_custom(name)
    }

    /// The scalar result quantity choices of the combos (#326): the
    /// built-in scalars discovered at the current saved time, then the
    /// custom quantities defined for this study (#336).
    pub(super) fn scalar_choices(&self) -> Vec<String> {
        let mut items = self.fields.clone();
        items.extend(self.custom.defined.iter().map(|q| q.name.clone()));
        items
    }

    /// Open the custom quantity dialog (#336) from the Global tool's
    /// strip or the task pane: the entries start empty.
    pub(super) fn open_custom_dialog(&mut self) {
        self.custom.open = true;
        self.custom.name.clear();
        self.custom.expression.clear();
        self.custom.error = None;
    }

    /// Check a definition (#336): the name is valid and free — not a
    /// built-in quantity's and not another custom quantity's — and the
    /// expression parses and reads only quantities found at the current
    /// saved time. Returns the checked name, trimmed.
    pub(super) fn check_custom(&self, name: &str, expression: &str) -> Result<String, String> {
        let name = fluidcraft::custom::check_name(name)?;
        if self.fields.contains(&name) || self.is_custom(&name) {
            return Err(format!(
                "`{name}` is already a result quantity at time {}",
                self.time
            ));
        }
        let expr = fluidcraft::custom::parse(expression)?;
        for quantity in expr.quantities() {
            if !self.has_saved_quantity(&quantity) {
                return Err(format!(
                    "`{quantity}` is not a saved result quantity at time {}",
                    self.time
                ));
            }
        }
        Ok(name)
    }

    /// Whether the built-in quantity `name` was found at the current
    /// saved time: a scalar, or a vector whose magnitude an expression
    /// reads (#336).
    fn has_saved_quantity(&self, name: &str) -> bool {
        self.fields.iter().any(|f| f == name) || self.vector_fields.iter().any(|f| f == name)
    }

    /// Define the dialog's quantity (#336): check it, add it to the
    /// study's custom quantities, close the dialog, choose the new
    /// quantity in the result quantity combo and load it — as choosing
    /// a built-in quantity does. Returns what the Animation says it was
    /// ended by, if it was running; a rejected definition leaves the
    /// dialog open with the reason.
    pub(super) fn define_custom(&mut self, ctx: &egui::Context, case: &str) -> Option<String> {
        match self.check_custom(&self.custom.name, &self.custom.expression) {
            Ok(name) => {
                let expression = self.custom.expression.trim().to_owned();
                self.custom
                    .defined
                    .push(fluidcraft::custom::CustomQuantity {
                        name: name.clone(),
                        expression,
                    });
                self.custom.open = false;
                self.custom.name.clear();
                self.custom.expression.clear();
                self.custom.error = None;
                // The new quantity is shown on the whole model, like a
                // built-in one (#326): choosing it reloads the results.
                self.field = name;
                self.choose_global_field(ctx, case)
            }
            Err(e) => {
                self.custom.error = Some(e.clone());
                self.say(e);
                None
            }
        }
    }

    /// Remove the custom quantity at `index` (#336). While the removed
    /// quantity was displayed, the default quantity takes its place and
    /// loads, as when a discovered quantity goes away.
    pub(super) fn remove_custom(&mut self, ctx: &egui::Context, case: &str, index: usize) {
        let Some(removed) = self.custom.defined.get(index).map(|q| q.name.clone()) else {
            return;
        };
        self.custom.defined.remove(index);
        self.say(format!("Custom quantity `{removed}` removed"));
        if self.field == removed {
            self.field = ["U", "p"]
                .into_iter()
                .find(|n| self.fields.iter().any(|f| f == n))
                .map(String::from)
                .or_else(|| self.fields.first().cloned())
                .unwrap_or_default();
            if !self.time.is_empty() && self.has_quantity(&self.field) {
                self.load(ctx, case);
            }
        }
    }

    /// Load the custom quantity `custom` off-thread (#336): its operands
    /// are read as the view shows them — a vector as its magnitude, the
    /// solver's kinematic p as static gage pressure (#171) — and the
    /// expression is evaluated per cell over them. The whole model shows
    /// the result like a built-in quantity, and #326's mode semantics
    /// hold while it is.
    pub(super) fn load_custom(
        &mut self,
        ctx: &egui::Context,
        case: &str,
        custom: &fluidcraft::custom::CustomQuantity,
    ) {
        // Another result replaces the Animation's frames.
        self.animation = Default::default();
        // A new result invalidates a user-specified colour range (#309).
        self.clear_user_range();
        self.data = None;
        self.scene = None;
        let progress = Arc::new(Progress::default());
        let (sender, receiver) = mpsc::channel();
        let mesh = self.mesh.clone().filter(|m| {
            m.source
                == std::path::Path::new(case)
                    .canonicalize()
                    .unwrap_or_default()
        });
        let case_path = std::path::PathBuf::from(case);
        let time = self.time.clone();
        let expression = custom.expression.clone();
        let name = custom.name.clone();
        let worker = progress.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let limits = Limits::default();
            let result = (|| {
                let expr = fluidcraft::custom::parse(&expression).map_err(anyhow::Error::msg)?;
                let names = expr.quantities();
                // The whole total first, so the bar never goes back.
                fields::presize_fields(
                    &worker,
                    &case_path,
                    std::slice::from_ref(&time),
                    &names,
                    mesh.is_none(),
                )?;
                let mesh = match mesh {
                    Some(m) => m,
                    None => Arc::new(fields::load_mesh(&case_path, &limits, &worker)?),
                };
                // The operands, read as the view shows them.
                let mut reads = Vec::new();
                for quantity in &names {
                    reads.push(read_result(
                        &case_path, &mesh, &time, quantity, &limits, &worker,
                    )?);
                }
                let operands: BTreeMap<&str, fluidcraft::custom::Operand> = names
                    .iter()
                    .zip(&reads)
                    .map(|(quantity, field)| {
                        (
                            quantity.as_str(),
                            fluidcraft::custom::Operand {
                                dimensions: field.dimensions,
                                values: &field.values,
                            },
                        )
                    })
                    .collect();
                let (values, dimensions) =
                    fluidcraft::custom::evaluate(&expr, &operands, mesh.cells)
                        .map_err(anyhow::Error::msg)?;
                let range = [
                    values.iter().fold(f64::INFINITY, |a, v| a.min(*v)),
                    values.iter().fold(f64::NEG_INFINITY, |a, v| a.max(*v)),
                ];
                let field = Field {
                    source: mesh.source.clone(),
                    time: time.clone(),
                    name,
                    vector: false,
                    dimensions,
                    values,
                    range,
                    density_kg_m3: None,
                    density_error: None,
                };
                Ok((mesh, Arc::new(field)))
            })();
            let _ = sender.send(result);
            ctx.request_repaint();
        });
        self.say(format!("Loading {} at time {}…", custom.name, self.time));
        self.loading = Some(Loading {
            progress,
            receiver,
            what: self.status.clone(),
        });
    }

    /// The custom quantities this study defines, as the document's view
    /// saves them (#336).
    pub(crate) fn custom_value(&self) -> serde_json::Value {
        serde_json::to_value(&self.custom.defined).unwrap_or(serde_json::Value::Null)
    }

    /// Restore the custom quantities the document saved (#336). An entry
    /// this build cannot read — a broken name or expression, a repeated
    /// name — is dropped, as the unread `vector_display` entries are
    /// (#349): the rest come back exactly as they were saved.
    pub(crate) fn restore_custom(&mut self, value: &serde_json::Value) {
        let mut defined = Vec::new();
        if let Some(list) = value.as_array() {
            for item in list {
                let Ok(quantity) =
                    serde_json::from_value::<fluidcraft::custom::CustomQuantity>(item.clone())
                else {
                    continue;
                };
                if fluidcraft::custom::check_name(&quantity.name).is_err()
                    || fluidcraft::custom::parse(&quantity.expression).is_err()
                    || defined
                        .iter()
                        .any(|q: &fluidcraft::custom::CustomQuantity| q.name == quantity.name)
                {
                    continue;
                }
                defined.push(quantity);
            }
        }
        self.custom.defined = defined;
    }

    /// The custom quantity dialog (#336), drawn while it is open from
    /// the Global tool's strip or the task pane: a name and an expression
    /// over the built-in quantities found at the current saved time, the
    /// study's custom quantities with their removals, and the reason a
    /// definition was rejected.
    pub(super) fn custom_window(&mut self, ui: &mut egui::Ui, case: &str) {
        let mut open = self.custom.open;
        let mut close_clicked = false;
        egui::Window::new("Custom result quantity")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .show(ui.ctx(), |ui| {
                ui.set_width(360.0);
                ui.label(format!(
                    "A quantity derived from the saved results at time {}.",
                    if self.time.is_empty() {
                        "?"
                    } else {
                        &self.time
                    }
                ));
                let quantities = {
                    let mut names = self.fields.clone();
                    names.extend(self.vector_fields.iter().cloned());
                    names.sort();
                    names.dedup();
                    names
                };
                if quantities.is_empty() {
                    ui.label("No saved result quantities found; discover saved times first.");
                } else {
                    ui.label(format!(
                        "The expression reads {}: a vector quantity reads as its magnitude.",
                        quantities.join(", ")
                    ));
                }
                let name_label = ui.label("Name");
                let name =
                    ui.add(egui::TextEdit::singleline(&mut self.custom.name).desired_width(200.0));
                let expression_label = ui.label("Expression");
                let expression = ui.add(
                    egui::TextEdit::singleline(&mut self.custom.expression).desired_width(200.0),
                );
                // What is typed applies with Enter or with Add, so Tabbing
                // on reaches Add, as the legend's dialog does (#309).
                let typed = (name.lost_focus() || expression.lost_focus())
                    || ((name.has_focus() || expression.has_focus())
                        && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                name.labelled_by(name_label.id);
                expression.labelled_by(expression_label.id);
                ui.label("Over +, -, *, /, ^ (whole numbers), and parentheses.");
                let loading = self.loading.is_some();
                let mut add = false;
                ui.add_enabled_ui(!loading && !quantities.is_empty(), |ui| {
                    if ui.button("Add").clicked() {
                        add = true;
                    }
                });
                if typed && !loading && !quantities.is_empty() {
                    add = true;
                }
                if add {
                    let note = self.define_custom(ui.ctx(), case);
                    self.say_after(note);
                }
                if let Some(error) = &self.custom.error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
                if !self.custom.defined.is_empty() {
                    ui.separator();
                    ui.label("Custom quantities");
                    for quantity in self.custom.defined.clone() {
                        ui.horizontal(|ui| {
                            ui.label(format!("`{}`", quantity.name));
                            ui.label(format!("= {}", quantity.expression));
                            if ui.small_button("Remove").clicked() {
                                // Indices shift when one goes: remove by
                                // name instead, at its current position.
                                if let Some(at) = self
                                    .custom
                                    .defined
                                    .iter()
                                    .position(|q| q.name == quantity.name)
                                {
                                    self.remove_custom(ui.ctx(), case, at);
                                }
                            }
                        });
                    }
                }
                if ui.button("Close").clicked() {
                    close_clicked = true;
                }
            });
        if close_clicked {
            open = false;
        }
        // Defining may have closed the dialog within the frame; the
        // local `open` predates it, so both closes are honoured.
        self.custom.open = open && self.custom.open;
    }
}

/// #336: the custom result quantities defined for this study, the
/// definition dialog's state, and why the last definition was rejected.
#[derive(Default)]
pub struct CustomQuantities {
    /// The dialog window is open.
    pub open: bool,
    /// The definitions, in the order they were added.
    pub defined: Vec<fluidcraft::custom::CustomQuantity>,
    /// The name as typed.
    pub name: String,
    /// The expression as typed.
    pub expression: String,
    /// Why the last definition was rejected; None when it was not.
    pub error: Option<String>,
}
