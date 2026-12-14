//! The Design study tree (#146, docs/adr/0004): the tree on the left that
//! replaced the Stage list. A Note for the study, then the Design with its
//! Geometry (and its Geometry pieces) and its Scenario with Materials,
//! Boundary conditions, Initial conditions, Mesh, Solve and Results (and its
//! slices). Each branch shows its main settings inline and a tick, or a plain
//! line saying what it needs; the first unfinished one is marked Next
//! (**Next step**, docs/adr/0014). Selecting a branch opens the existing panel
//! for its area in the task pane; later slices replace those panels with
//! right-click actions and short dialogs. Geometry has none (#147): its
//! right-click menu holds its actions.
//!
//! The tree is one Tab stop (roving focus): Tab enters it at the selected
//! row (or the first), and the next Tab leaves it. Up and Down walk its rows,
//! Right opens a branch or geometry piece (or goes to its first row), Left
//! closes it (or goes to its parent), Home and End go to the first and last
//! row, and Enter or Space opens the row (a Boundary condition row: its
//! dialog). A tree too long for the window scrolls; the keys walk every row
//! and reveal one out of view (#182). Shift+F10 or the Menu key on a row
//! with a right-click menu (Geometry and its pieces) opens the same menu:
//! Up and Down walk it, Enter chooses, Escape closes it and focus returns
//! to the row.
use super::*;
use std::collections::BTreeSet;

/// Child row ids start here; branch rows are their index below it.
const CHILD: u64 = 1 << 40;
/// Font size of the inline settings, the needs line and the Next marker.
pub(super) const SMALL_FONT: f32 = 11.0;
/// The tree's accessible name.
pub(super) const TREE_NAME: &str = "Design study tree";

/// One branch of the tree, in tree order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Branch {
    Note,
    Design,
    Geometry,
    Scenario,
    Materials,
    BoundaryConditions,
    InitialConditions,
    Mesh,
    Solve,
    Results,
}

impl Branch {
    pub(super) const ALL: [Branch; 10] = [
        Branch::Note,
        Branch::Design,
        Branch::Geometry,
        Branch::Scenario,
        Branch::Materials,
        Branch::BoundaryConditions,
        Branch::InitialConditions,
        Branch::Mesh,
        Branch::Solve,
        Branch::Results,
    ];
    /// The branches the Next step follows, in study order.
    pub(super) const STEPS: [Branch; 7] = [
        Branch::Geometry,
        Branch::Materials,
        Branch::BoundaryConditions,
        Branch::InitialConditions,
        Branch::Mesh,
        Branch::Solve,
        Branch::Results,
    ];

    /// The branch's name in the tree (Design and Scenario show their own
    /// names instead, see [`Workspace::branch_name`]).
    pub(super) fn title(self) -> &'static str {
        match self {
            Branch::Note => "Note",
            Branch::Design => "Design",
            Branch::Geometry => "Geometry",
            Branch::Scenario => "Scenario",
            Branch::Materials => "Materials",
            Branch::BoundaryConditions => "Boundary conditions",
            Branch::InitialConditions => "Initial conditions",
            Branch::Mesh => "Mesh",
            Branch::Solve => "Solve",
            Branch::Results => "Results",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Branch::Note => "note",
            Branch::Design => "design",
            Branch::Geometry => "geometry",
            Branch::Scenario => "scenario",
            Branch::Materials => "materials",
            Branch::BoundaryConditions => "boundary-conditions",
            Branch::InitialConditions => "initial-conditions",
            Branch::Mesh => "mesh",
            Branch::Solve => "solve",
            Branch::Results => "results",
        }
    }

    pub(super) fn depth(self) -> usize {
        match self {
            Branch::Note | Branch::Design => 0,
            Branch::Geometry | Branch::Scenario => 1,
            _ => 2,
        }
    }

    pub(super) fn parent(self) -> Option<Branch> {
        match self {
            Branch::Note | Branch::Design => None,
            Branch::Geometry | Branch::Scenario => Some(Branch::Design),
            _ => Some(Branch::Scenario),
        }
    }

    /// The task-pane panel the branch opens; None for a branch that has no
    /// panel yet (the task pane says what it holds).
    pub(super) fn panel(self) -> Option<usize> {
        match self {
            Branch::Geometry => Some(GEOMETRY),
            Branch::Materials => Some(PHYSICS),
            Branch::BoundaryConditions => Some(BOUNDARY_CONDITIONS),
            Branch::Mesh => Some(MESH),
            Branch::Solve => Some(SOLVE),
            Branch::Results => Some(RESULTS),
            Branch::Note | Branch::Design | Branch::Scenario | Branch::InitialConditions => None,
        }
    }

    /// The branch whose panel is `stage`.
    pub(super) fn for_stage(stage: usize) -> Branch {
        Branch::ALL
            .into_iter()
            .find(|b| b.panel() == Some(stage))
            .unwrap_or(Branch::Geometry)
    }

    pub(super) fn id(self) -> u64 {
        self as u64
    }
}

/// What a row id stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Branch(Branch),
    /// A row under a branch: a Geometry piece (`stage` Geometry) or a slice
    /// (`stage` Results), by its own id.
    Child {
        stage: usize,
        id: u32,
    },
}

pub(super) fn child_id(stage: usize, id: u32) -> u64 {
    CHILD + ((stage as u64) << 32) + id as u64
}

/// The Design study tree row id of slice `id` under Results.
#[cfg(test)]
pub(super) fn slice_row_id(id: u32) -> u64 {
    child_id(RESULTS, id)
}

pub(super) fn target(id: u64) -> Option<Target> {
    if id < CHILD {
        Branch::ALL.get(id as usize).copied().map(Target::Branch)
    } else {
        let rest = id - CHILD;
        Some(Target::Child {
            stage: (rest >> 32) as usize,
            id: rest as u32,
        })
    }
}

/// A branch's completion, as its row shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    /// A tick.
    Done,
    /// A plain line saying what it needs.
    Needs(String),
    /// Neither: the Note, or a Design or Scenario whose rows say what they need.
    Plain,
}

/// Every branch's completion and the Next step, worked out once a frame.
pub(super) struct Marks {
    marks: [Mark; 10],
    pub(super) next: Option<Branch>,
}

/// A branch row's description: its settings, what it holds (`about`: the
/// model's dimensions and regions for Geometry), its completion and whether
/// it is the Next step.
fn describe(settings: &str, about: &[String], marks: &Marks, branch: Branch) -> String {
    let mut parts = Vec::new();
    if !settings.is_empty() {
        parts.push(settings.to_owned());
    }
    parts.extend(about.iter().cloned());
    match &marks.marks[branch as usize] {
        Mark::Done => parts.push("Done".into()),
        Mark::Needs(why) => parts.push(format!("Needs: {why}")),
        Mark::Plain => {}
    }
    if marks.next == Some(branch) {
        parts.push("Next step".into());
    }
    if branch == Branch::Geometry {
        parts.push("Shift+F10 for Import geometry, Model unit and its other actions".into());
    }
    // A needs line ends in its own full stop: one between parts, not two.
    parts
        .iter()
        .map(|part| part.trim_end_matches('.'))
        .collect::<Vec<_>>()
        .join(". ")
}

/// One row under a branch, with its show/hide eye.
pub(super) struct Child<'a> {
    pub stage: usize,
    /// The child's own id within its branch.
    pub id: u32,
    pub depth: usize,
    /// Some(open) for a row with rows under it (a geometry piece).
    pub fold: Option<bool>,
    pub label: &'a str,
    /// Shown or hidden, for a row with an eye; None for a row without one
    /// (a material and its bodies under Materials).
    pub visible: Option<bool>,
    pub selected: bool,
    /// A short state the row's tooltip says, with a warning mark (for
    /// example a slice that misses the fluid).
    pub warning: Option<&'a str>,
    /// The row's right-click menu.
    pub menu: kit::browser::NodeMenu<'a>,
}

/// The kit row for `child`, with its eye.
pub(super) fn node<'a>(child: &Child<'a>, key: &'a str) -> kit::browser::Node<'a> {
    kit::browser::Node {
        id: child_id(child.stage, child.id),
        key,
        row: kit::Row {
            depth: child.depth,
            label: child.label,
            name: true,
            icon: "",
            eye: child.visible,
            dim: child.visible == Some(false),
            selected: child.selected,
            fold: child.fold,
            tip: child.warning,
            status: child.warning.map(|_| kit::Status::Warning),
            ..Default::default()
        },
        menu: child.menu,
        ..Default::default()
    }
}

/// One row as last drawn, for the arrow keys.
#[derive(Clone, Debug)]
pub(super) struct TreeRow {
    pub id: u64,
    pub widget: egui::Id,
    pub rect: Rect,
    /// Some(open) for a row that opens and closes.
    pub fold: Option<bool>,
    pub parent: Option<u64>,
    /// The row is selected: Tab enters the tree here.
    pub selected: bool,
}

/// The tree's own state between frames.
#[derive(Default)]
pub(super) struct State {
    /// Branches the user closed (all start open).
    pub(super) closed: BTreeSet<Branch>,
    /// A selected branch with no panel of its own (the Note, Design,
    /// Scenario or Initial conditions); None: the current panel's branch.
    pub(super) selected: Option<Branch>,
    /// The rows as last drawn, in order: those on screen.
    pub(super) rows: Vec<TreeRow>,
    /// Every row's id as last laid out, in order, on screen or scrolled
    /// out of it (a long tree scrolls, #182): what the keys walk.
    order: Vec<u64>,
    /// A row the keys moved to while it was scrolled out of the view: it
    /// takes focus once it is drawn.
    pending_focus: Option<u64>,
    /// Each branch row as last drawn.
    pub(super) branch_rows: Vec<(Rect, Branch)>,
    /// Geometry pieces the user closed, by their row key.
    pub(super) closed_pieces: BTreeSet<String>,
    /// The row key of each geometry piece as last drawn, by its index.
    piece_keys: Vec<String>,
    /// A tree row had focus at the start of the last frame.
    had_focus: bool,
    /// Tab or Shift+Tab was pressed in the last frame.
    tabbed: bool,
    /// Each branch's inline settings and the Next step, as the tree last
    /// showed them, for the task pane of a branch with no panel.
    settings: Vec<String>,
    next: Option<Branch>,
    /// The rows under Materials as last drawn.
    pub(super) material_rows: Vec<material_dialogs::MaterialRow>,
    /// The Materials branch's menu, opened with Shift+F10 or the Menu key.
    materials_menu: Option<KeyboardMenu>,
    /// A row's menu opened by Shift+F10 or the Menu key.
    pub(super) key_menu: Option<KeyMenu>,
}

impl State {
    /// A row the keys moved to is still being scrolled into view.
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn focus_pending(&self) -> bool {
        self.pending_focus.is_some()
    }
}

/// A branch's right-click menu opened with the keyboard, below its row.
struct KeyboardMenu {
    /// The row it was opened from: focus returns there when it closes.
    row: egui::Id,
    /// Its first item takes focus in the next frame.
    focus_first: bool,
    /// Its items as last drawn.
    items: Vec<egui::Id>,
}

/// A row's right-click menu opened from the keyboard: the same entries,
/// as a list of menu items under the row.
#[derive(Clone)]
pub(super) struct KeyMenu {
    /// The row's id, which the chosen entry is for.
    pub(super) row: u64,
    /// The row's widget, where focus returns.
    pub(super) widget: egui::Id,
    pub(super) name: String,
    pub(super) at: egui::Pos2,
    pub(super) items: Vec<kit::menu::Item>,
    /// Frames left to put focus on the first entry: a new area is laid out
    /// unseen on its first frame, so focus is asked for until it lands.
    first: u8,
}

/// The accessible name of a row's keyboard menu.
pub(super) fn menu_name(row: &str) -> String {
    format!("{row} actions")
}

/// What one branch row shows, worked out before the rows are drawn.
struct BranchView {
    name: String,
    settings: String,
    mark: Mark,
    next: bool,
    selected: bool,
    fold: Option<bool>,
    description: String,
    /// The settings on a line of their own under the name rather than
    /// beside it: External flow's Boundary conditions, whose inflow must be
    /// on screen at every width (#169).
    settings_below: bool,
}

impl Workspace {
    /// Where `branch`'s row was last drawn.
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn branch_rect(&self, branch: Branch) -> Rect {
        self.study_tree
            .branch_rows
            .iter()
            .find(|(_, b)| *b == branch)
            .map(|(rect, _)| *rect)
            .unwrap_or_else(|| panic!("no {branch:?} row"))
    }

    /// The selected branch: a panel-less one the user chose, or the branch
    /// of the panel the task pane shows.
    pub(super) fn selected_branch(&self) -> Branch {
        match self.study_tree.selected {
            Some(branch) if branch.panel().is_none() => branch,
            _ => Branch::for_stage(self.stage),
        }
    }

    /// Open `branch`: its panel in the task pane, as selecting it in the tree.
    pub(super) fn select_branch(&mut self, branch: Branch) {
        match branch.panel() {
            Some(stage) => self.navigate(Route::Setup(stage)),
            None => {
                if !self.home_page && self.navigation_enabled() {
                    self.study_tree.selected = Some(branch);
                }
            }
        }
    }

    /// Where focus goes when a Geometry dialog closes: the Geometry row.
    pub(super) fn geometry_menu_return(&self) -> Option<egui::Id> {
        self.study_tree
            .rows
            .iter()
            .find(|r| r.id == Branch::Geometry.id())
            .map(|r| r.widget)
    }

    /// The name a branch row shows: the Design's, Geometry's and Scenario's
    /// own names (#214); Geometry shows "Geometry" until it is renamed.
    pub(super) fn branch_name(&self, branch: Branch) -> String {
        let design = self
            .documents
            .study
            .as_ref()
            .and_then(|(study, _)| study.designs.first());
        match branch {
            Branch::Design => design.map_or_else(|| "Design 1".into(), |d| d.name.clone()),
            Branch::Geometry => design
                .and_then(|d| d.geometry_name.clone())
                .unwrap_or_else(|| branch.title().into()),
            Branch::Scenario => design
                .and_then(|d| d.scenarios.first())
                .map_or_else(|| "Scenario 1".into(), |s| s.name.clone()),
            _ => branch.title().into(),
        }
    }

    /// Run a command that renames the Design, its Geometry or a Scenario
    /// (#214): the changed Study is recorded whole, so Undo and Redo restore
    /// the names exactly, and the Study folder's root is kept: a rename
    /// never moves a folder (ADR 0006, #34).
    fn execute_study_rename(&mut self, name: &'static str, study: fluidcraft::study::Study) {
        let root = self
            .documents
            .study
            .as_ref()
            .map(|(_, root)| root.clone())
            .unwrap_or_default();
        self.execute(
            name,
            super::commands::Change::StudyNames(Box::new((study, root))),
        );
    }

    /// Rename the Design row (#214): the Design's own name. Only the display
    /// name changes; the Design's folder never moves (ADR 0006, #34).
    pub(super) fn rename_design(&mut self, text: &str) {
        let Some((study, _)) = self.documents.study.as_ref() else {
            return;
        };
        let Some(design) = study.designs.first() else {
            return;
        };
        let old = design.name.clone();
        let name = text.trim();
        if name.is_empty() {
            self.status = format!("{old} keeps its name: a name cannot be empty.");
            return;
        }
        if let Some(problem) = fluidcraft::study::name_problem(name) {
            self.status = format!("{old} keeps its name: {problem}");
            return;
        }
        if name == old {
            return;
        }
        // Names are unique within the study: no other Design may show it.
        if let Some(other) = study.designs.iter().find(|d| d.name == name) {
            self.status = format!(
                "{old} cannot be named {name}: {} already has that name.",
                other.name
            );
            return;
        }
        let mut changed = study.clone();
        changed.designs[0].name = name.to_owned();
        self.execute_study_rename(super::commands::RENAME_DESIGN, changed);
        self.status = format!("{old} renamed to {name}.");
    }

    /// Rename the Geometry row (#214): the imported model's name. Only the
    /// display name changes; the model file and the folders never move.
    pub(super) fn rename_geometry(&mut self, text: &str) {
        let Some((study, _)) = self.documents.study.as_ref() else {
            return;
        };
        let Some(design) = study.designs.first() else {
            return;
        };
        let old = design
            .geometry_name
            .clone()
            .unwrap_or_else(|| Branch::Geometry.title().to_owned());
        let name = text.trim();
        if name.is_empty() {
            self.status = format!("{old} keeps its name: a name cannot be empty.");
            return;
        }
        if let Some(problem) = fluidcraft::study::name_problem(name) {
            self.status = format!("{old} keeps its name: {problem}");
            return;
        }
        if name == old {
            // The row already shows this name, even as the default "Geometry"
            // with no name given: no change, nothing recorded.
            return;
        }
        let mut changed = study.clone();
        changed.designs[0].geometry_name = Some(name.to_owned());
        self.execute_study_rename(super::commands::RENAME_GEOMETRY, changed);
        self.status = format!("{old} renamed to {name}.");
    }

    /// Rename the Scenario row (#214): the Scenario's own name. Only the
    /// display name changes; the Case folder never moves (ADR 0006, #34).
    pub(super) fn rename_scenario(&mut self, text: &str) {
        let Some((study, _)) = self.documents.study.as_ref() else {
            return;
        };
        let Some(design) = study.designs.first() else {
            return;
        };
        let Some(scenario) = design.scenarios.first() else {
            return;
        };
        let old = scenario.name.clone();
        let name = text.trim();
        if name.is_empty() {
            self.status = format!("{old} keeps its name: a name cannot be empty.");
            return;
        }
        if let Some(problem) = fluidcraft::study::name_problem(name) {
            self.status = format!("{old} keeps its name: {problem}");
            return;
        }
        if name == old {
            return;
        }
        // Names are unique within the Design: no other Scenario may show it.
        if let Some(other) = design.scenarios.iter().find(|s| s.name == name) {
            self.status = format!(
                "{old} cannot be named {name}: {} already has that name.",
                other.name
            );
            return;
        }
        let mut changed = study.clone();
        changed.designs[0].scenarios[0].name = name.to_owned();
        self.execute_study_rename(super::commands::RENAME_SCENARIO, changed);
        self.status = format!("{old} renamed to {name}.");
    }

    /// The branch's main settings, shown in its row.
    pub(super) fn branch_settings(&self, branch: Branch) -> String {
        let internal = self.domain.internal();
        match branch {
            Branch::Note => String::new(),
            Branch::Design if internal => "Internal flow".into(),
            Branch::Design => "External flow".into(),
            Branch::Geometry => {
                let system = self.unit_system.label();
                match std::path::Path::new(&self.geometry).file_name() {
                    Some(file) => format!("{system} · {}", file.to_string_lossy()),
                    None => system.into(),
                }
            }
            Branch::Scenario => "Active".into(),
            Branch::Materials => self.materials_settings(),
            Branch::BoundaryConditions => self.boundary_settings(),
            Branch::InitialConditions => self.initial_settings(),
            Branch::Mesh => self.mesh_settings_text(),
            Branch::Solve => match self.ranks {
                1 => "1 rank".into(),
                n => format!("{n} ranks"),
            },
            Branch::Results => match self.fields.slices.items().len() {
                0 => "No planes".into(),
                1 => "1 plane".into(),
                n => format!("{n} planes"),
            },
        }
    }

    /// What a branch row's description says it holds beyond its settings:
    /// for Geometry, the model's dimensions in the study's length unit and
    /// its boundary regions (what the Geometry task pane showed, #147); for
    /// Boundary conditions, what Solve warns about (a closed box, #150).
    pub(super) fn branch_about(&self, branch: Branch) -> Vec<String> {
        if branch == Branch::Mesh {
            return self.existing_mesh_summary().into_iter().collect();
        }
        if branch == Branch::BoundaryConditions {
            return self
                .boundary_warnings()
                .into_iter()
                .map(String::from)
                .collect();
        }
        if branch != Branch::Geometry || self.geometry.trim().is_empty() {
            return Vec::new();
        }
        let mut about = Vec::new();
        if let Some(dimensions) = self.model_dimensions() {
            about.push(dimensions);
        }
        if self.model_is_kept_copy() {
            about.push(commands::KEPT_COPY_USED.into());
        }
        match &self.regions {
            Some(regions) if !regions.is_empty() => {
                about.push(format!("Boundary regions: {}", regions.join(", ")))
            }
            Some(_) => about.push(self.unnamed_regions_text().into()),
            None => {}
        }
        about
    }

    /// Every branch's completion, worked out once: each panel's own check
    /// (the one Solve's readiness list uses), a tick for Initial conditions
    /// (their defaults are a complete start), and a tick on the Design or
    /// Scenario once every row in it has one; and the Next step.
    ///
    /// Geometry is done once the case exists (creating it is Geometry's
    /// step). Mesh and Solve say what their panels say, as Solve's readiness
    /// list does: with the case created, Mesh needs the mesh generated (or
    /// generated again when out of date) and is Next; Solve is Next once the
    /// mesh is current.
    // When Solve generates the mesh itself (#153), a missing mesh stops
    // being Mesh's step: give Mesh its tick then and let Solve be Next.
    pub(super) fn branch_marks(&self) -> Marks {
        let mut marks = Branch::ALL.map(|branch| match branch {
            Branch::InitialConditions => match self.initial_needs() {
                Some(why) => Mark::Needs(why),
                None => Mark::Done,
            },
            _ => match branch.panel().map(|stage| self.stage_state(stage)) {
                Some(stages::State::Complete) => Mark::Done,
                Some(stages::State::Missing(_)) if branch == Branch::Results => {
                    Mark::Needs(stages::SOLVE_FIRST.into())
                }
                Some(
                    stages::State::Missing(why)
                    | stages::State::Review(why)
                    | stages::State::Rerun(why)
                    | stages::State::Stale(why),
                ) => Mark::Needs(why),
                None => Mark::Plain,
            },
        });
        // Solve says it is to be started, or ticks, only when its readiness
        // list is empty (an out-of-date mesh, say, still holds it back, and
        // results kept from before need the mesh too); a need of no panel's
        // (an operation running) is said as the list says it.
        let solve = &mut marks[Branch::Solve as usize];
        let ready =
            matches!(solve, Mark::Done) || *solve == Mark::Needs(stages::START_SOLVE.into());
        if let Some(need) = self.solve_needs().into_iter().next() {
            match need.stage {
                None => *solve = Mark::Needs(need.text),
                Some(MESH) if ready => *solve = Mark::Needs("Generate the mesh first.".into()),
                Some(stage) if ready => {
                    *solve = Mark::Needs(format!(
                        "Finish {} first.",
                        Branch::for_stage(stage).title()
                    ))
                }
                Some(_) => {}
            }
        }
        // What still blocks creating the case is Geometry's to say: it has no
        // task pane to say it (#147).
        if marks[Branch::Geometry as usize] == Mark::Done && !self.disk.created {
            marks[Branch::Geometry as usize] = Mark::Needs(
                self.creation_blocker()
                    .unwrap_or_else(|| stages::CREATE_CASE.into()),
            );
        }
        let done = |marks: &[Mark; 10], branches: &[Branch]| {
            branches.iter().all(|b| marks[*b as usize] == Mark::Done)
        };
        if done(&marks, &Branch::STEPS[1..]) {
            marks[Branch::Scenario as usize] = Mark::Done;
        }
        if done(&marks, &[Branch::Geometry, Branch::Scenario]) {
            marks[Branch::Design as usize] = Mark::Done;
        }
        let next = Branch::STEPS
            .into_iter()
            .find(|b| matches!(marks[*b as usize], Mark::Needs(_)));
        Marks { marks, next }
    }

    /// One branch's completion (see [`Workspace::branch_marks`]).
    #[cfg(test)]
    pub(super) fn branch_mark(&self, branch: Branch) -> Mark {
        self.branch_marks().marks[branch as usize].clone()
    }

    /// The first unfinished branch, in study order: the Next step.
    #[cfg(test)]
    pub(super) fn next_branch(&self) -> Option<Branch> {
        self.branch_marks().next
    }

    /// What a screen reader says after a branch row's name: its settings,
    /// its completion and whether it is the Next step.
    #[cfg(all(test, feature = "gui-tests"))]
    pub(super) fn branch_description(&self, branch: Branch) -> String {
        describe(
            &self.branch_settings(branch),
            &self.branch_about(branch),
            &self.branch_marks(),
            branch,
        )
    }

    /// The task pane for a branch with no panel of its own yet, with the
    /// settings and Next step the tree worked out this frame.
    pub(super) fn branch_placeholder(&self, ui: &mut egui::Ui, branch: Branch) {
        let settings = match self.study_tree.settings.get(branch as usize) {
            Some(settings) => settings.clone(),
            None => self.branch_settings(branch),
        };
        self.placeholder_text(ui, branch, &settings, self.study_tree.next);
    }

    fn placeholder_text(
        &self,
        ui: &mut egui::Ui,
        branch: Branch,
        settings: &str,
        next: Option<Branch>,
    ) {
        let text = match branch {
            Branch::Note => "A note for the whole study. Writing notes comes in a later version.",
            Branch::Design => {
                "The Design holds the geometry and its scenarios. Choose Geometry to import and check the model."
            }
            Branch::Scenario => {
                "The Scenario holds the materials, boundary conditions, initial conditions, mesh, solve and results. Choose one of its rows."
            }
            _ => "The fluid's starting velocity and pressure, one for every fluid body.",
        };
        ui.label(settings);
        ui.label(text);
        if let Some(next) = next {
            ui.label(format!("Next step: {}", next.title()));
        }
    }

    /// The keys on a focused tree row, before the rows are drawn: Tab in
    /// and out of the tree as one stop, and the arrow keys within it.
    fn study_tree_keys(&mut self, ctx: &egui::Context, after_tree: egui::Id) {
        // A row the keys moved to off screen, now drawn: it takes focus.
        if let Some(id) = self.study_tree.pending_focus {
            match self.study_tree.rows.iter().find(|r| r.id == id) {
                Some(row) => {
                    let widget = row.widget;
                    ctx.memory_mut(|m| m.request_focus(widget));
                    self.study_tree.pending_focus = None;
                }
                None if !self.study_tree.order.contains(&id) => {
                    self.study_tree.pending_focus = None;
                }
                None => {}
            }
        }
        let focused = ctx.memory(|m| m.focused());
        let rows = &self.study_tree.rows;
        let at = focused.and_then(|f| rows.iter().position(|r| r.widget == f));
        // Some(back) for Tab (false) or Shift+Tab (true) this frame.
        let tab = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key: egui::Key::Tab,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.any() || modifiers.shift_only() => Some(modifiers.shift_only()),
                _ => None,
            })
        });
        // Focus that has just come in by Tab or Shift+Tab (on the first or
        // last row) moves to the selected row: the tree is one Tab stop.
        let entered = at.is_some() && !self.study_tree.had_focus && self.study_tree.tabbed;
        self.study_tree.had_focus = at.is_some();
        self.study_tree.tabbed = tab.is_some();
        let Some(at) = at else {
            return;
        };
        if let Some(back) = tab {
            // Leaving the tree: a row still being scrolled into view must
            // not take focus back once it is drawn.
            self.study_tree.pending_focus = None;
            if !back {
                // Forward to the panel's resize handle, the next stop: a
                // long tree scrolls (#182), and the last row drawn may be
                // clipped and move as it scrolls, so egui's order past it
                // can land on another row.
                ctx.memory_mut(|m| {
                    m.request_focus(after_tree);
                    m.move_focus(egui::FocusDirection::None);
                });
                return;
            }
            // Back from the first row, so egui's own Tab order goes on
            // before the tree.
            let widget = rows[0].widget;
            ctx.memory_mut(|m| m.request_focus(widget));
            return;
        }
        if entered {
            match rows.iter().rposition(|r| r.selected) {
                Some(stop) if stop != at => {
                    let (widget, id) = (rows[stop].widget, rows[stop].id);
                    ctx.memory_mut(|m| m.request_focus(widget));
                    self.browser.reveal(id);
                }
                Some(_) => {}
                // The selected row is scrolled out of the view (a short
                // window, or the Output bar taking height, #187): its
                // branch takes focus once it is drawn.
                None => {
                    let id = self.selected_branch().id();
                    if self.study_tree.order.contains(&id) && rows[at].id != id {
                        self.study_tree.pending_focus = Some(id);
                        self.browser.reveal(id);
                    }
                }
            }
            return;
        }
        let take = |key: egui::Key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        let row = rows[at].clone();
        // F2 renames the focused row when it takes a name (#214): the Design,
        // Geometry and Scenario branches, and a geometry piece that can be
        // renamed in place. A row that keeps its fixed name ignores F2.
        let f2_row = match target(row.id) {
            Some(Target::Branch(Branch::Design | Branch::Geometry | Branch::Scenario)) => {
                Some(row.id)
            }
            Some(Target::Child { stage, id }) if stage == GEOMETRY => {
                let renames = self
                    .geometry_pieces()
                    .into_iter()
                    .nth(id as usize)
                    .is_some_and(|piece| geometry_tree::renamable(&piece));
                renames.then_some(row.id)
            }
            _ => None,
        };
        if f2_row.is_some() && take(egui::Key::F2) {
            if let Some(id) = f2_row {
                self.browser.request_rename(id);
                return;
            }
        }
        // Walk every row laid out, not only those on screen: a long tree
        // scrolls (#182), and a row scrolled out of view is revealed first.
        let order = &self.study_tree.order;
        let pos = order.iter().position(|id| *id == row.id);
        let step = |delta: isize| -> Option<u64> {
            let pos = pos? as isize;
            let last = order.len().checked_sub(1)? as isize;
            Some(order[(pos + delta).clamp(0, last) as usize])
        };
        let mut to = None;
        if take(egui::Key::ArrowDown) {
            to = step(1);
        } else if take(egui::Key::ArrowUp) {
            to = step(-1);
        } else if take(egui::Key::Home) {
            to = order.first().copied();
        } else if take(egui::Key::End) {
            to = order.last().copied();
        } else if take(egui::Key::ArrowRight) {
            match row.fold {
                Some(false) => self.fold_row(row.id, true),
                Some(true) => to = step(1),
                None => {}
            }
        } else if take(egui::Key::ArrowLeft) {
            match row.fold {
                Some(true) => self.fold_row(row.id, false),
                _ => to = row.parent,
            }
        }
        if let Some(id) = to {
            match self.study_tree.rows.iter().find(|r| r.id == id) {
                Some(target) => {
                    let widget = target.widget;
                    ctx.memory_mut(|m| m.request_focus(widget));
                }
                None => self.study_tree.pending_focus = Some(id),
            }
            self.browser.reveal(id);
        }
    }

    fn fold_row(&mut self, id: u64, open: bool) {
        match target(id) {
            Some(Target::Branch(branch)) => {
                if open {
                    self.study_tree.closed.remove(&branch);
                } else {
                    self.study_tree.closed.insert(branch);
                }
            }
            Some(Target::Child { stage: PHYSICS, id }) => {
                let key = (self.study_tree.material_rows.iter())
                    .find(|r| r.id == id)
                    .map(|r| r.key.clone());
                if let Some(key) = key {
                    if open {
                        self.study_tree.closed_pieces.remove(&key);
                    } else {
                        self.study_tree.closed_pieces.insert(key);
                    }
                }
            }
            Some(Target::Child {
                stage: GEOMETRY,
                id,
            }) => {
                if let Some(key) = self.study_tree.piece_keys.get(id as usize).cloned() {
                    if open {
                        self.study_tree.closed_pieces.remove(&key);
                    } else {
                        self.study_tree.closed_pieces.insert(key);
                    }
                }
            }
            _ => {}
        }
    }

    /// A row's click, eye, fold or menu entry.
    fn study_tree_event(&mut self, ctx: &egui::Context, event: kit::browser::Event) {
        use geometry_tree::GeometryEvent;
        use kit::browser::Event;
        match event {
            // Enter or a double-click on a condition's row edits it (#182).
            // Enter on the focused row arrives as its click.
            Event::Open(row) | Event::Click(row)
                if matches!(
                    target(row),
                    Some(Target::Child {
                        stage: BOUNDARY_CONDITIONS,
                        ..
                    })
                ) && self.stage == BOUNDARY_CONDITIONS
                    && (matches!(event, Event::Open(_))
                        || ctx.input(|i| i.key_pressed(egui::Key::Enter))) =>
            {
                if let Some(Target::Child { id, .. }) = target(row) {
                    let back = self.row_widget(child_id(BOUNDARY_CONDITIONS, id));
                    self.condition_row_event(id, None, None);
                    self.condition_row_event(id, Some("edit_boundary"), back);
                }
            }
            // Enter or a double-click on the External volume's row opens its
            // settings (#169). Enter on the focused row arrives as its click.
            Event::Open(row) | Event::Click(row)
                if self.is_volume_row(row)
                    && (matches!(event, Event::Open(_))
                        || ctx.input(|i| i.key_pressed(egui::Key::Enter))) =>
            {
                let back = self.row_widget(row);
                self.open_volume_settings(back);
            }
            // Enter or a double-click on Solve opens the Solve dialog (#183).
            Event::Open(row) if target(row) == Some(Target::Branch(Branch::Solve)) => {
                self.select_branch(Branch::Solve);
                if self.selected_branch() == Branch::Solve {
                    let back = self.row_widget(Branch::Solve.id());
                    self.open_solve_dialog(back);
                }
            }
            Event::Click(row) | Event::Open(row) => match target(row) {
                Some(Target::Branch(branch)) => self.select_branch(branch),
                Some(Target::Child { stage, id }) => {
                    self.navigate(Route::Setup(stage));
                    if stage == RESULTS && self.stage == RESULTS {
                        self.fields.select_slice(id);
                    }
                    if stage == GEOMETRY && self.stage == GEOMETRY {
                        self.geometry_row_event(id, GeometryEvent::Select);
                    }
                    if stage == PHYSICS && self.stage == PHYSICS {
                        self.select_material_row(id);
                    }
                    if stage == BOUNDARY_CONDITIONS && self.stage == BOUNDARY_CONDITIONS {
                        self.condition_row_event(id, None, None);
                    }
                }
                None => {}
            },
            Event::Fold { id, open } => self.fold_row(id, open),
            // The panel's name editor kept a new name (#165, #214): Enter
            // accepted it, Escape cancelled (no event). A body's name goes
            // to its geometry row; the Design's, Geometry's and Scenario's
            // to the study's record.
            Event::Rename { id, text } => match target(id) {
                Some(Target::Branch(Branch::Design)) => self.rename_design(&text),
                Some(Target::Branch(Branch::Geometry)) => self.rename_geometry(&text),
                Some(Target::Branch(Branch::Scenario)) => self.rename_scenario(&text),
                Some(Target::Child {
                    stage: GEOMETRY,
                    id: index,
                }) => {
                    self.geometry_row_event(index, GeometryEvent::Rename(text));
                }
                _ => {}
            },
            Event::Eye { id: row, visible } => match target(row) {
                Some(Target::Child { stage: RESULTS, id }) => {
                    self.fields.set_slice_visible(id, visible)
                }
                Some(Target::Child {
                    stage: GEOMETRY,
                    id,
                }) => self.geometry_row_event(id, GeometryEvent::Visible(visible)),
                _ => {}
            },
            Event::Action {
                id: row, action, ..
            } => match target(row) {
                Some(Target::Child {
                    stage: GEOMETRY,
                    id,
                }) => self.geometry_row_event(id, GeometryEvent::Menu { action }),
                Some(Target::Child { stage: PHYSICS, id }) if action == "edit_material" => {
                    self.open_material_row_dialog(id);
                }
                Some(Target::Branch(Branch::Materials)) => self.materials_branch_action(&action),
                Some(Target::Branch(Branch::BoundaryConditions))
                    if action == "boundary_condition" =>
                {
                    let back = self.row_widget(Branch::BoundaryConditions.id());
                    self.open_boundary_dialog(None, back);
                }
                Some(Target::Child {
                    stage: BOUNDARY_CONDITIONS,
                    id,
                }) => {
                    let back = self.row_widget(child_id(BOUNDARY_CONDITIONS, id));
                    self.condition_row_event(id, Some(&action), back);
                }
                Some(Target::Branch(Branch::Mesh)) => {
                    let back = self.row_widget(Branch::Mesh.id());
                    self.mesh_action(&action, back);
                }
                Some(Target::Branch(Branch::InitialConditions))
                    if action == "initial_condition" =>
                {
                    let back = self.row_widget(Branch::InitialConditions.id());
                    self.open_initial_dialog(None, back);
                }
                Some(Target::Branch(Branch::Solve))
                    if action == solve_dialog::SOLVE_DIALOG_ACTION =>
                {
                    let back = self.row_widget(Branch::Solve.id());
                    self.open_solve_dialog(back);
                }
                Some(Target::Branch(Branch::Geometry)) => {
                    if action == "rename" {
                        self.browser.request_rename(Branch::Geometry.id());
                    } else {
                        let back = self.geometry_menu_return();
                        self.geometry_action(ctx, &action, back);
                    }
                }
                // The Design's and Scenario's menus hold Rename (#214).
                Some(Target::Branch(Branch::Design)) if action == "rename" => {
                    self.browser.request_rename(Branch::Design.id());
                }
                Some(Target::Branch(Branch::Scenario)) if action == "rename" => {
                    self.browser.request_rename(Branch::Scenario.id());
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// Whether tree row `row` is the External volume's, under Geometry.
    fn is_volume_row(&self, row: u64) -> bool {
        match target(row) {
            Some(Target::Child {
                stage: GEOMETRY,
                id,
            }) => (self.geometry_pieces().get(id as usize))
                .is_some_and(|p| p.key == fluidcraft::geometry_tree::Key::FlowBox),
            _ => false,
        }
    }

    /// An item of the Materials branch's menu: its dialog, with focus
    /// returning to the branch row.
    fn materials_branch_action(&mut self, action: &str) {
        let back = self.row_widget(Branch::Materials.id());
        match action {
            "edit_material" => self.open_material_dialog(Vec::new(), back),
            "edit_environment" => self.open_environment_dialog(back),
            _ => {}
        }
    }

    /// The Materials branch's menu opened with the keyboard: the same items
    /// as its right-click menu, below the row. Arrow keys move between
    /// them, Enter chooses one; Escape or a click elsewhere closes it, and
    /// focus returns to the row unless it moved to another control.
    fn materials_keyboard_menu(&mut self, ui: &egui::Ui) {
        let Some(mut menu) = self.study_tree.materials_menu.take() else {
            return;
        };
        let Some(rect) = self
            .study_tree
            .rows
            .iter()
            .find(|r| r.widget == menu.row)
            .map(|r| r.rect)
        else {
            return;
        };
        let items = self.materials_menu_items();
        let focus_first = std::mem::take(&mut menu.focus_first);
        let mut open = true;
        let mut chosen = None;
        let mut drawn = Vec::new();
        egui::Popup::new(
            menu.row.with("keyboard_menu"),
            ui.ctx().clone(),
            rect,
            ui.layer_id(),
        )
        .kind(egui::PopupKind::Menu)
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .anchor_widget(menu.row)
        .frame(kit::menu::Menu::frame())
        .open_bool(&mut open)
        .show(|ui| {
            for item in &items {
                let entry = kit::menu::MenuItem::from_item(item, false).show(ui);
                if focus_first && drawn.is_empty() {
                    ui.memory_mut(|m| m.request_focus(entry.id));
                }
                drawn.push(entry.id);
                if entry.clicked() && item.enabled {
                    chosen = Some(item.id.clone());
                    ui.close();
                }
            }
        });
        if open {
            menu.items = drawn;
            self.study_tree.materials_menu = Some(menu);
            return;
        }
        if let Some(action) = chosen {
            self.materials_branch_action(&action);
            return;
        }
        let focused = ui.memory(|m| m.focused());
        if focused.is_none_or(|f| menu.items.contains(&f) || drawn.contains(&f)) {
            ui.memory_mut(|m| m.request_focus(menu.row));
        }
    }

    /// The widget of the tree row `id` as last drawn.
    fn row_widget(&self, id: u64) -> Option<egui::Id> {
        self.study_tree
            .rows
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.widget)
    }

    /// A row under Materials chosen: a body row selects its body, so Edit
    /// material from the panel or the Ribbon acts on it.
    fn select_material_row(&mut self, id: u32) {
        let row = (self.study_tree.material_rows.iter()).find(|r| r.id == id);
        if let Some(row) = row.filter(|r| r.parent.is_some()) {
            let key = row
                .bodies
                .first()
                .and_then(|b| fluidcraft::geometry_tree::Key::parse(b));
            let label = row.label.clone();
            if let Some(key) = key {
                self.geometry_tree.selected = Some(key);
                self.status = format!(
                    "{label} selected. {}",
                    row_description(&self.study_tree.material_rows, id)
                );
            }
        }
    }

    /// Edit material for the bodies of the row `id` under Materials.
    fn open_material_row_dialog(&mut self, id: u32) {
        let bodies = (self.study_tree.material_rows.iter())
            .find(|r| r.id == id)
            .map(|r| r.bodies.clone())
            .unwrap_or_default();
        let back = self.row_widget(child_id(PHYSICS, id));
        self.open_material_dialog(bodies, back);
    }

    /// Open `row`'s menu from the keyboard, under the row, with focus on
    /// its first entry that can be chosen.
    fn open_key_menu(&mut self, row: &TreeRow, name: &str, items: Vec<kit::menu::Item>) {
        self.study_tree.key_menu = Some(KeyMenu {
            row: row.id,
            widget: row.widget,
            name: menu_name(name),
            at: row.rect.left_bottom() + vec2(24.0, 2.0),
            items,
            first: 4,
        });
    }

    /// The keyboard-opened menu, while open: Up and Down (or Tab and
    /// Shift+Tab) walk its entries, Enter or Space chooses one, Escape or a
    /// click elsewhere closes it; focus then goes back to its row, unless
    /// the entry opened a dialog. A dimmed entry is walked too: it is said
    /// to be unavailable with its reason, and choosing it says the reason
    /// and runs nothing (the menu pattern keeps unavailable items in reach).
    fn key_menu_ui(&mut self, ctx: &egui::Context) {
        let Some(mut menu) = self.study_tree.key_menu.take() else {
            return;
        };
        let focused = ctx.memory(|m| m.focused());
        let mut chosen = None;
        let mut refused = None;
        let mut ids: Vec<egui::Id> = Vec::new();
        let area = egui::Area::new(egui::Id::unique(("tree-key-menu", menu.row)))
            .order(egui::Order::Foreground)
            .fixed_pos(menu.at)
            .constrain(true)
            .show(ctx, |ui| {
                ui.ctx().accesskit_node_builder(ui.unique_id(), |n| {
                    n.set_role(egui::accesskit::Role::Menu);
                    n.set_label(menu.name.clone());
                });
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(220.0);
                    for item in &menu.items {
                        if item.is_sep() {
                            ui.separator();
                            continue;
                        }
                        if item.is_heading() {
                            ui.label(egui::RichText::new(&item.label).strong());
                            continue;
                        }
                        // A dimmed entry keeps its focus and keys: it is
                        // drawn weak and said to be disabled.
                        let text = egui::RichText::new(&item.label);
                        let text = if item.enabled {
                            text
                        } else {
                            text.color(ui.visuals().weak_text_color())
                        };
                        let response = ui.add(egui::Button::new(text).frame(false));
                        let (tip, enabled) = (item.tip.clone(), item.enabled);
                        ui.ctx().accesskit_node_builder(response.id, |n| {
                            n.set_role(egui::accesskit::Role::MenuItem);
                            if !enabled {
                                n.set_disabled();
                            }
                            if let Some(tip) = &tip {
                                n.set_description(tip.clone());
                            }
                        });
                        let response = match &item.tip {
                            Some(tip) => response.on_hover_text(tip),
                            None => response,
                        };
                        ids.push(response.id);
                        if response.clicked() {
                            if item.enabled {
                                chosen = Some(item.clone());
                            } else {
                                refused = Some(item.clone());
                            }
                        }
                    }
                });
            });
        // The arrows and Tab walk the menu, not egui's spatial focus.
        for id in &ids {
            ctx.memory_mut(|m| {
                m.set_focus_lock_filter(
                    *id,
                    egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                )
            });
        }
        let inside = focused.and_then(|f| ids.iter().position(|id| *id == f));
        let take = |key: egui::Key, modifiers: egui::Modifiers| {
            inside.is_some() && ctx.input_mut(|i| i.consume_key(modifiers, key))
        };
        let none = egui::Modifiers::NONE;
        let escape = take(egui::Key::Escape, none);
        let n = ids.len();
        let step = if take(egui::Key::ArrowDown, none) || take(egui::Key::Tab, none) {
            Some(1)
        } else if take(egui::Key::ArrowUp, none) || take(egui::Key::Tab, egui::Modifiers::SHIFT) {
            Some(n.saturating_sub(1))
        } else {
            None
        };
        let first = menu.first > 0 && inside.is_none();
        if first {
            menu.first -= 1;
            if let Some(id) = ids.first() {
                ctx.memory_mut(|m| m.request_focus(*id));
            }
            ctx.request_repaint();
        } else {
            menu.first = 0;
            if let (Some(at), Some(step)) = (inside, step) {
                ctx.memory_mut(|m| m.request_focus(ids[(at + step) % n]));
            }
        }
        if let Some(item) = refused {
            let why = item.tip.as_deref().unwrap_or("not now");
            self.announce(&format!("{} is unavailable: {why}", item.label));
        }
        let elsewhere = area.response.clicked_elsewhere();
        // Focus taken away: a click on another control.
        let left = !first && focused.is_some() && inside.is_none() && focused != Some(menu.widget);
        if let Some(item) = chosen {
            ctx.memory_mut(|m| m.request_focus(menu.widget));
            self.study_tree_event(
                ctx,
                kit::browser::Event::Action {
                    id: menu.row,
                    action: item.id,
                    params: item.params,
                },
            );
        } else if escape || n == 0 {
            ctx.memory_mut(|m| m.request_focus(menu.widget));
        } else if !(elsewhere || left) {
            self.study_tree.key_menu = Some(menu);
        }
    }

    /// The tree's panel on the left of the setup pages.
    pub(super) fn study_tree_panel(&mut self, root: &mut egui::Ui) {
        // The tree panel's resize handle: the Tab stop after the tree.
        let after_tree = root
            .scope_id()
            .with_salt(egui::IdSalt::new("browser"))
            .with("__resize");
        self.study_tree_keys(root.ctx(), after_tree);
        let selected = self.selected_branch();
        let marks = self.branch_marks();
        let next = marks.next;
        let slices = self.fields.slice_rows();
        let pieces = self.geometry_pieces();
        let material_rows = self.material_rows();
        // The conditions under Boundary conditions (#150).
        let conditions = self.condition_rows();
        // The External volume's selected face is the selected row (#184).
        let condition_selected: Vec<bool> = (conditions.iter())
            .map(|row| {
                matches!(row.subject, boundary_conditions::Subject::Face(face)
                    if self.selected_face == Some(face)
                        && !self.domain.internal()
                        && self.stage == BOUNDARY_CONDITIONS)
            })
            .collect();
        let open = |tree: &State, branch: Branch| !tree.closed.contains(&branch);
        let views: Vec<BranchView> = Branch::ALL
            .into_iter()
            .map(|branch| {
                let settings = self.branch_settings(branch);
                BranchView {
                    settings_below: branch == Branch::BoundaryConditions
                        && !self.domain.internal()
                        && !matches!(marks.marks[branch as usize], Mark::Needs(_)),
                    name: self.branch_name(branch),
                    description: describe(&settings, &self.branch_about(branch), &marks, branch),
                    settings,
                    mark: marks.marks[branch as usize].clone(),
                    next: next == Some(branch),
                    selected: selected == branch,
                    fold: match branch {
                        Branch::Design | Branch::Scenario => Some(open(&self.study_tree, branch)),
                        Branch::Geometry if !pieces.is_empty() => {
                            Some(open(&self.study_tree, branch))
                        }
                        Branch::Results if !slices.is_empty() => {
                            Some(open(&self.study_tree, branch))
                        }
                        Branch::Materials if !material_rows.is_empty() => {
                            Some(open(&self.study_tree, branch))
                        }
                        Branch::BoundaryConditions if !conditions.is_empty() => {
                            Some(open(&self.study_tree, branch))
                        }
                        _ => None,
                    },
                }
            })
            .collect();
        self.study_tree.settings = views.iter().map(|v| v.settings.clone()).collect();
        self.study_tree.next = next;
        let view = |branch: Branch| &views[branch as usize];
        let shown = |branch: Branch| {
            let mut up = branch.parent();
            while let Some(parent) = up {
                if view(parent).fold == Some(false) {
                    return false;
                }
                up = parent.parent();
            }
            true
        };
        let slice_keys: Vec<String> = slices.iter().map(|s| format!("slice-{}", s.id)).collect();
        let piece_keys: Vec<String> = pieces
            .iter()
            .map(|p| format!("geometry-{}", p.key.text()))
            .collect();
        // A piece with pieces under it opens and closes; each piece's parent
        // is the piece it sits in, if any; a closed piece hides its pieces.
        let piece_fold: Vec<Option<bool>> = pieces
            .iter()
            .enumerate()
            .map(|(i, p)| {
                pieces
                    .get(i + 1)
                    .filter(|n| n.depth > p.depth)
                    .map(|_| !self.study_tree.closed_pieces.contains(&piece_keys[i]))
            })
            .collect();
        let piece_parent: Vec<Option<usize>> = (0..pieces.len())
            .map(|i| (0..i).rev().find(|&j| pieces[j].depth < pieces[i].depth))
            .collect();
        let mut hidden_below = None;
        let piece_shown: Vec<bool> = pieces
            .iter()
            .zip(&piece_fold)
            .map(|(p, fold)| {
                if hidden_below.is_some_and(|depth| p.depth > depth) {
                    return false;
                }
                hidden_below = (*fold == Some(false)).then_some(p.depth);
                true
            })
            .collect();
        self.study_tree.piece_keys = piece_keys.clone();
        let piece_menus: Vec<Vec<kit::menu::Item>> = pieces
            .iter()
            .map(|p| geometry_tree::menu_items(p, self.piece_visible(&p.key)))
            .collect();
        // The Materials branch's menu, and each of its rows': Edit material….
        let materials_menu = self.materials_menu_items();
        let materials_menu_fn = move || materials_menu.clone();
        // The Initial conditions branch's menu: Initial condition….
        let initial_menu = self.initial_menu_items();
        let initial_menu_fn = move || initial_menu.clone();
        // The Solve branch's menu: Solve… (#183).
        let solve_menu = self.solve_menu_items();
        let solve_menu_fn = move || solve_menu.clone();
        let material_row_menu_fn = || {
            vec![kit::menu::Item::action(
                "edit_material",
                material_dialogs::EDIT_MATERIAL_ITEM,
                "",
            )]
        };
        // A material row with bodies opens and closes; a closed one hides
        // its bodies.
        let material_open: Vec<bool> = material_rows
            .iter()
            .map(|r| !self.study_tree.closed_pieces.contains(&r.key))
            .collect();
        let material_shown: Vec<bool> = material_rows
            .iter()
            .map(|r| {
                r.parent.is_none_or(|parent| {
                    material_rows
                        .iter()
                        .position(|g| g.id == parent && g.parent.is_none())
                        .is_some_and(|g| material_open[g])
                })
            })
            .collect();
        self.study_tree.material_rows = material_rows.clone();
        let piece_menu_fns: Vec<Box<dyn Fn() -> Vec<kit::menu::Item>>> = piece_menus
            .into_iter()
            .map(|items| Box::new(move || items.clone()) as Box<dyn Fn() -> _>)
            .collect();
        // The Boundary conditions branch's menu (Boundary condition… for the
        // selected faces), and each condition's (Edit, Remove).
        let boundary_menu = self.boundary_menu_items();
        let boundary_menu_fn = move || boundary_menu.clone();
        // The Mesh branch's menu (#29).
        let mesh_menu = self.mesh_menu_items();
        let mesh_menu_fn = move || mesh_menu.clone();
        let condition_menu_fns: Vec<Box<dyn Fn() -> Vec<kit::menu::Item>>> = conditions
            .iter()
            .map(|row| {
                let items = Self::condition_menu_items(row);
                Box::new(move || items.clone()) as Box<dyn Fn() -> _>
            })
            .collect();
        let condition_keys: Vec<String> = conditions
            .iter()
            .map(|c| format!("condition-{}", c.name))
            .collect();
        // The Geometry branch's right-click menu (geometry_dialogs.rs).
        let geometry_menu = self.geometry_menu_items();
        let geometry_menu_fn = move || geometry_menu.clone();
        // The Design's and Scenario's right-click menus: Rename (#214).
        let rename_menu = vec![kit::menu::Item::action("rename", "Rename", "")];
        let rename_menu_fn = move || rename_menu.clone();
        let piece_descriptions: Vec<String> =
            pieces.iter().map(|p| self.piece_description(p)).collect();
        let piece_visible: Vec<bool> = pieces.iter().map(|p| self.piece_visible(&p.key)).collect();
        // Bodies can be renamed in place (#165): F2, a slower second click,
        // or the menu's Rename open the panel's name editor.
        let piece_renamable: Vec<bool> = pieces.iter().map(geometry_tree::renamable).collect();
        let piece_selected = self.geometry_tree.selected.clone();
        let on_geometry = self.stage == GEOMETRY && self.study_tree.selected.is_none();
        let on_results = self.stage == RESULTS && self.study_tree.selected.is_none();
        let on_materials = self.stage == PHYSICS && self.study_tree.selected.is_none();
        let selected_body =
            (self.geometry_tree.selected.as_ref()).map(fluidcraft::geometry_tree::Key::text);
        let min_width = tree_min_width(root.ctx());
        // Room for the inline settings on a large window; the narrowest tree
        // on a small one, so the 3D view keeps its room.
        // At most a quarter of the window, so a window made smaller gives the
        // room back to the 3D view.
        let window = root.max_rect().width();
        let wide = window >= 1200.0;
        egui::Panel::left("browser")
            .default_size(if wide {
                min_width.max(300.0)
            } else {
                min_width
            })
            .min_size(min_width)
            .max_size((window * 0.25).max(min_width))
            .show(root, |ui| {
                let mut drawn: Vec<(TreeRow, Option<Branch>, String)> = Vec::new();
                let mut order: Vec<u64> = Vec::new();
                let tree_scope = ui.scope_builder(
                    egui::UiBuilder::new()
                        .id_salt("design_study_tree")
                        .accessibility_role(egui::accesskit::Role::Tree),
                    |ui| {
                        ui.ctx()
                            .accesskit_node_builder(ui.unique_id(), |n| n.set_label(TREE_NAME));
                        kit::browser::Browser::new(
                            &mut self.browser,
                            kit::browser::Style::default(),
                            0,
                        )
                        .header(kit::browser::Header {
                            title: "Design study",
                            ..Default::default()
                        })
                        .show(ui, |rows| {
                            for branch in Branch::ALL {
                                if !shown(branch) {
                                    continue;
                                }
                                let v = view(branch);
                                let needs = match &v.mark {
                                    Mark::Needs(why) => Some(why.as_str()),
                                    _ => None,
                                };
                                let mut kit_row = kit::browser::Node {
                                    id: branch.id(),
                                    key: branch.key(),
                                    row: kit::Row {
                                        depth: branch.depth(),
                                        label: &v.name,
                                        icon: "",
                                        selected: v.selected,
                                        fold: v.fold,
                                        // The needs line is painted below the name
                                        // in a colour that reads on the panel.
                                        subtitle: if needs.is_some() || v.settings_below {
                                            "\u{a0}"
                                        } else {
                                            ""
                                        },
                                        tip: needs,
                                        ..Default::default()
                                    },
                                    menu: match branch {
                                        Branch::Geometry => {
                                            kit::browser::NodeMenu::Items(&geometry_menu_fn)
                                        }
                                        Branch::Design | Branch::Scenario => {
                                            kit::browser::NodeMenu::Items(&rename_menu_fn)
                                        }
                                        Branch::Materials => {
                                            kit::browser::NodeMenu::Items(&materials_menu_fn)
                                        }
                                        Branch::InitialConditions => {
                                            kit::browser::NodeMenu::Items(&initial_menu_fn)
                                        }
                                        Branch::Solve => {
                                            kit::browser::NodeMenu::Items(&solve_menu_fn)
                                        }
                                        Branch::BoundaryConditions => {
                                            kit::browser::NodeMenu::Items(&boundary_menu_fn)
                                        }
                                        Branch::Mesh => {
                                            kit::browser::NodeMenu::Items(&mesh_menu_fn)
                                        }
                                        _ => kit::browser::NodeMenu::None,
                                    },
                                    ..Default::default()
                                };
                                // The Design, Geometry and Scenario rows hold
                                // names the user gave (#214): shown as typed,
                                // and renamable in place — F2, a slower second
                                // click, or the menu's Rename open the panel's
                                // name editor.
                                if matches!(
                                    branch,
                                    Branch::Design | Branch::Geometry | Branch::Scenario
                                ) {
                                    kit_row.row.name = true;
                                    kit_row.rename = kit::browser::Rename::Inline;
                                }
                                let out = rows.row(kit_row);
                                paint_branch(rows.ui(), &out, v);
                                order.push(branch.id());
                                if let Some(widget) = out.widget {
                                    drawn.push((
                                        TreeRow {
                                            id: branch.id(),
                                            widget,
                                            rect: out.rect.unwrap_or(Rect::NOTHING),
                                            fold: v.fold,
                                            parent: branch.parent().map(Branch::id),
                                            selected: v.selected,
                                        },
                                        Some(branch),
                                        v.name.clone(),
                                    ));
                                }
                                // Each child row: its output, label, id, fold,
                                // parent row and whether it is selected.
                                type ChildRow =
                                    (kit::browser::RowOut, String, u64, Option<bool>, u64, bool);
                                let children: Vec<ChildRow> = match branch {
                                    Branch::Geometry if v.fold == Some(true) => pieces
                                        .iter()
                                        .enumerate()
                                        .filter(|(index, _)| piece_shown[*index])
                                        .map(|(index, piece)| {
                                            let selected = on_geometry
                                                && piece_selected.as_ref() == Some(&piece.key);
                                            let mut kit_row = node(
                                                &Child {
                                                    stage: GEOMETRY,
                                                    id: index as u32,
                                                    depth: branch.depth()
                                                        + usize::from(piece.depth),
                                                    fold: piece_fold[index],
                                                    label: &piece.label,
                                                    visible: Some(piece_visible[index]),
                                                    selected,
                                                    warning: None,
                                                    menu: kit::browser::NodeMenu::Items(
                                                        &*piece_menu_fns[index],
                                                    ),
                                                },
                                                &piece_keys[index],
                                            );
                                            if piece_renamable[index] {
                                                kit_row.rename = kit::browser::Rename::Inline;
                                            }
                                            let out = rows.row(kit_row);
                                            let parent = piece_parent[index]
                                                .map_or(branch.id(), |j| {
                                                    child_id(GEOMETRY, j as u32)
                                                });
                                            (
                                                out,
                                                piece.label.clone(),
                                                child_id(GEOMETRY, index as u32),
                                                piece_fold[index],
                                                parent,
                                                selected,
                                            )
                                        })
                                        .collect(),
                                    Branch::Materials if v.fold == Some(true) => material_rows
                                        .iter()
                                        .enumerate()
                                        .filter(|(index, _)| material_shown[*index])
                                        .map(|(index, row)| {
                                            let body = row.parent.is_some();
                                            let selected = on_materials
                                                && body
                                                && row.bodies.first() == selected_body.as_ref();
                                            let out = rows.row(node(
                                                &Child {
                                                    stage: PHYSICS,
                                                    id: row.id,
                                                    depth: branch.depth() + row.depth,
                                                    fold: (!body).then_some(material_open[index]),
                                                    label: &row.label,
                                                    visible: None,
                                                    selected,
                                                    warning: None,
                                                    menu: kit::browser::NodeMenu::Items(
                                                        &material_row_menu_fn,
                                                    ),
                                                },
                                                &row.key,
                                            ));
                                            let parent = row
                                                .parent
                                                .map_or(branch.id(), |g| child_id(PHYSICS, g));
                                            (
                                                out,
                                                row.label.clone(),
                                                child_id(PHYSICS, row.id),
                                                (!body).then_some(material_open[index]),
                                                parent,
                                                selected,
                                            )
                                        })
                                        .collect(),
                                    Branch::BoundaryConditions if v.fold == Some(true) => {
                                        conditions
                                            .iter()
                                            .enumerate()
                                            .map(|(index, row)| {
                                                let out = rows.row(node(
                                                    &Child {
                                                        stage: BOUNDARY_CONDITIONS,
                                                        id: index as u32,
                                                        depth: branch.depth() + 1,
                                                        fold: None,
                                                        label: &row.label,
                                                        visible: None,
                                                        selected: condition_selected[index],
                                                        warning: None,
                                                        menu: kit::browser::NodeMenu::Items(
                                                            &*condition_menu_fns[index],
                                                        ),
                                                    },
                                                    &condition_keys[index],
                                                ));
                                                (
                                                    out,
                                                    row.label.clone(),
                                                    child_id(BOUNDARY_CONDITIONS, index as u32),
                                                    None,
                                                    branch.id(),
                                                    condition_selected[index],
                                                )
                                            })
                                            .collect()
                                    }
                                    Branch::Results if v.fold == Some(true) => slices
                                        .iter()
                                        .zip(&slice_keys)
                                        .map(|(slice, key)| {
                                            let selected = on_results && slice.selected;
                                            let out = rows.row(node(
                                                &Child {
                                                    stage: RESULTS,
                                                    id: slice.id,
                                                    depth: branch.depth() + 1,
                                                    fold: None,
                                                    label: &slice.name,
                                                    visible: Some(slice.visible),
                                                    selected,
                                                    warning: slice.misses.then_some(fields::MISSES),
                                                    menu: kit::browser::NodeMenu::None,
                                                },
                                                key,
                                            ));
                                            (
                                                out,
                                                slice.name.clone(),
                                                child_id(RESULTS, slice.id),
                                                None,
                                                branch.id(),
                                                selected,
                                            )
                                        })
                                        .collect(),
                                    _ => Vec::new(),
                                };
                                for (out, label, id, fold, parent, selected) in children {
                                    order.push(id);
                                    if let Some(widget) = out.widget {
                                        drawn.push((
                                            TreeRow {
                                                id,
                                                widget,
                                                rect: out.rect.unwrap_or(Rect::NOTHING),
                                                fold,
                                                parent: Some(parent),
                                                selected,
                                            },
                                            None,
                                            label,
                                        ));
                                    }
                                }
                            }
                        })
                    },
                );
                let output = tree_scope.inner;
                let ctx = ui.ctx().clone();
                // Every row: a tree item named by its text, with its level,
                // open state, selection and description.
                for (row, branch, label) in &drawn {
                    let (selected, description, level) = match branch {
                        Some(branch) => {
                            let v = view(*branch);
                            (v.selected, Some(v.description.clone()), branch.depth() + 1)
                        }
                        None => match target(row.id) {
                            Some(Target::Child {
                                stage: GEOMETRY,
                                id,
                            }) => (
                                on_geometry
                                    && pieces.get(id as usize).map(|p| &p.key)
                                        == piece_selected.as_ref(),
                                piece_descriptions.get(id as usize).cloned(),
                                Branch::Geometry.depth()
                                    + 1
                                    + pieces.get(id as usize).map_or(1, |p| usize::from(p.depth)),
                            ),
                            Some(Target::Child { stage: PHYSICS, id }) => {
                                let row = material_rows.iter().find(|r| r.id == id);
                                (
                                    on_materials
                                        && row.is_some_and(|r| {
                                            r.parent.is_some()
                                                && r.bodies.first() == selected_body.as_ref()
                                        }),
                                    row.map(|r| r.description.clone()),
                                    Branch::Materials.depth() + 1 + row.map_or(1, |r| r.depth),
                                )
                            }
                            Some(Target::Child {
                                stage: BOUNDARY_CONDITIONS,
                                id,
                            }) => (
                                condition_selected.get(id as usize) == Some(&true),
                                conditions.get(id as usize).map(|c| c.description.clone()),
                                Branch::BoundaryConditions.depth() + 2,
                            ),
                            Some(Target::Child { id, .. }) => {
                                let slice = slices.iter().find(|s| s.id == id);
                                (
                                    on_results && slice.is_some_and(|s| s.selected),
                                    slice.map(|s| s.description.clone()),
                                    Branch::Results.depth() + 2,
                                )
                            }
                            _ => (false, None, 1),
                        },
                    };
                    ctx.accesskit_node_builder(row.widget, |n| {
                        n.set_role(egui::accesskit::Role::TreeItem);
                        n.set_label(label.clone());
                        n.set_level(level);
                        n.set_selected(selected);
                        match row.fold {
                            Some(open) => n.set_expanded(open),
                            None => n.clear_expanded(),
                        }
                        match &description {
                            Some(d) => n.set_description(d.clone()),
                            None => n.clear_description(),
                        }
                    });
                    // Arrows walk the tree, not egui's spatial focus.
                    ctx.memory_mut(|m| {
                        m.set_focus_lock_filter(
                            row.widget,
                            egui::EventFilter {
                                horizontal_arrows: true,
                                vertical_arrows: true,
                                ..Default::default()
                            },
                        )
                    });
                }
                self.study_tree.branch_rows = drawn
                    .iter()
                    .filter_map(|(row, branch, _)| branch.map(|b| (row.rect, b)))
                    .collect();
                self.slice_rows = drawn
                    .iter()
                    .filter_map(|(row, _, label)| match target(row.id) {
                        Some(Target::Child { stage: RESULTS, id }) => {
                            Some((row.rect, id, label.clone()))
                        }
                        _ => None,
                    })
                    .collect();
                self.geometry_tree.rows = drawn
                    .iter()
                    .filter_map(|(row, _, label)| match target(row.id) {
                        Some(Target::Child {
                            stage: GEOMETRY,
                            id,
                        }) => Some((row.rect, id, label.clone())),
                        _ => None,
                    })
                    .collect();
                self.study_tree.rows = drawn.into_iter().map(|(row, _, _)| row).collect();
                self.study_tree.order = order;
                // Shift+F10 or the Menu key on a focused geometry row or the
                // Geometry branch: the row's menu, from the keyboard.
                let focused = ctx.memory(|m| m.focused());
                let on_piece = self
                    .study_tree
                    .rows
                    .iter()
                    .find(|r| Some(r.widget) == focused)
                    .and_then(|r| match target(r.id) {
                        Some(Target::Child {
                            stage: GEOMETRY,
                            id,
                        }) => Some(id),
                        _ => None,
                    });
                let on_geometry_row = self
                    .study_tree
                    .rows
                    .iter()
                    .find(|r| Some(r.widget) == focused)
                    .filter(|r| r.id == Branch::Geometry.id())
                    .cloned();
                let menu_key = |ui: &mut egui::Ui| {
                    ui.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, egui::Key::Menu)
                            || i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10)
                    })
                };
                if let Some(row) = on_geometry_row {
                    if menu_key(ui) {
                        let items = self.geometry_menu_items();
                        self.open_key_menu(&row, "Geometry", items);
                    }
                }
                // Shift+F10 or the Menu key on the Design or Scenario row:
                // its menu, from the keyboard (#214).
                let on_named_row = self
                    .study_tree
                    .rows
                    .iter()
                    .find(|r| {
                        Some(r.widget) == focused
                            && matches!(
                                target(r.id),
                                Some(Target::Branch(Branch::Design))
                                    | Some(Target::Branch(Branch::Scenario))
                            )
                    })
                    .cloned();
                if let Some(row) = on_named_row {
                    if menu_key(ui) {
                        let name = match target(row.id) {
                            Some(Target::Branch(branch)) => self.branch_name(branch),
                            _ => String::new(),
                        };
                        let items = vec![kit::menu::Item::action("rename", "Rename", "")];
                        self.open_key_menu(&row, &name, items);
                    }
                }
                // Shift+F10 or the Menu key on the Materials branch: its
                // right-click menu; on a row under it: Edit material for
                // its bodies.
                let on_materials_row = self
                    .study_tree
                    .rows
                    .iter()
                    .find(|r| Some(r.widget) == focused)
                    .and_then(|r| match target(r.id) {
                        Some(Target::Branch(Branch::Materials)) => Some(Err(r.widget)),
                        Some(Target::Child { stage: PHYSICS, id }) => Some(Ok(id)),
                        _ => None,
                    });
                if let Some(row) = on_materials_row {
                    let menu = ui.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, egui::Key::Menu)
                            || i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10)
                    });
                    if menu {
                        match row {
                            Ok(id) => self.open_material_row_dialog(id),
                            Err(widget) => {
                                self.study_tree.materials_menu = Some(KeyboardMenu {
                                    row: widget,
                                    focus_first: true,
                                    items: Vec::new(),
                                });
                            }
                        }
                    }
                }
                self.materials_keyboard_menu(ui);
                // Shift+F10 or the Menu key on Initial conditions: its one
                // menu item, Initial condition… (#151).
                let on_initial = self
                    .study_tree
                    .rows
                    .iter()
                    .find(|r| Some(r.widget) == focused)
                    .filter(|r| r.id == Branch::InitialConditions.id())
                    .map(|r| r.widget);
                if let Some(widget) = on_initial {
                    let menu = ui.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, egui::Key::Menu)
                            || i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10)
                    });
                    if menu {
                        self.open_initial_dialog(None, Some(widget));
                    }
                }
                // Shift+F10, the Menu key or Enter on Solve: its one menu
                // item, Solve… (#183).
                let on_solve = self
                    .study_tree
                    .rows
                    .iter()
                    .find(|r| Some(r.widget) == focused)
                    .filter(|r| r.id == Branch::Solve.id())
                    .map(|r| r.widget);
                if let Some(widget) = on_solve {
                    let enter =
                        ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                    if menu_key(ui) || enter {
                        self.open_solve_dialog(Some(widget));
                    }
                }
                // Shift+F10 or the Menu key on Mesh: its menu (#29).
                let on_mesh = self
                    .study_tree
                    .rows
                    .iter()
                    .find(|r| Some(r.widget) == focused && r.id == Branch::Mesh.id())
                    .cloned();
                if let Some(row) = on_mesh {
                    if menu_key(ui) {
                        let items = self.mesh_menu_items();
                        self.open_key_menu(&row, "Mesh", items);
                    }
                }
                // Shift+F10 or the Menu key on Boundary conditions or a
                // condition under it: its menu, from the keyboard (#150).
                let on_boundary_row = self
                    .study_tree
                    .rows
                    .iter()
                    .find(|r| Some(r.widget) == focused)
                    .filter(|r| {
                        r.id == Branch::BoundaryConditions.id()
                            || matches!(
                                target(r.id),
                                Some(Target::Child {
                                    stage: BOUNDARY_CONDITIONS,
                                    ..
                                })
                            )
                    })
                    .cloned();
                if let Some(row) = on_boundary_row {
                    if menu_key(ui) {
                        match target(row.id) {
                            Some(Target::Child { id, .. }) => {
                                if let Some(condition) = conditions.get(id as usize) {
                                    let items = Self::condition_menu_items(condition);
                                    self.open_key_menu(&row, &condition.name, items);
                                }
                            }
                            _ => {
                                let items = self.boundary_menu_items();
                                self.open_key_menu(&row, "Boundary conditions", items);
                            }
                        }
                    }
                }
                if let Some(index) = on_piece {
                    if menu_key(ui) {
                        let row = self
                            .study_tree
                            .rows
                            .iter()
                            .find(|r| Some(r.widget) == focused)
                            .cloned();
                        let piece = pieces.get(index as usize).cloned();
                        if let (Some(row), Some(piece)) = (row, piece) {
                            self.select_piece(&piece.key);
                            let items =
                                geometry_tree::menu_items(&piece, self.piece_visible(&piece.key));
                            self.open_key_menu(&row, &piece.label, items);
                        }
                    }
                }
                self.key_menu_ui(&ctx);
                for event in output.events {
                    self.study_tree_event(&ctx, event);
                }
            });
    }
}

/// The description of the row `id` under Materials.
fn row_description(rows: &[material_dialogs::MaterialRow], id: u32) -> String {
    rows.iter()
        .find(|r| r.id == id)
        .map(|r| r.description.clone())
        .unwrap_or_default()
}

/// The inline settings, the tick or Next marker and the needs line of one
/// branch row, over the row the kit drew.
fn paint_branch(ui: &egui::Ui, out: &kit::browser::RowOut, v: &BranchView) {
    let (Some(rect), Some(label_rect)) = (out.rect, out.label_rect) else {
        return;
    };
    let t = Tokens::get();
    let visuals = ui.visuals();
    let accent = solidcraft_theme::TabAccent::current(ui.ctx());
    let weak = if v.selected {
        selected_tree_text_color(visuals, accent)
    } else {
        tree_text_color(visuals)
    };
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
    let cy = rect.top() + kit::TREE_ROW_HEIGHT / 2.0;
    let small = egui::FontId::proportional(SMALL_FONT);
    let mut right = rect.right() - 6.0;
    if v.next {
        let galley = painter.layout_no_wrap(
            "Next".into(),
            kit::type_face::semibold(SMALL_FONT),
            accent.ink,
        );
        let chip = Rect::from_min_max(
            pos2(
                right - galley.size().x - 10.0,
                cy - galley.size().y / 2.0 - 2.0,
            ),
            pos2(right, cy + galley.size().y / 2.0 + 2.0),
        );
        painter.rect_stroke(
            chip,
            t.radius_sm,
            egui::Stroke::new(1.0, accent.ink),
            egui::StrokeKind::Inside,
        );
        painter.galley(
            pos2(chip.left() + 5.0, cy - galley.size().y / 2.0),
            galley,
            accent.ink,
        );
        right = chip.left() - 6.0;
    } else if v.mark == Mark::Done {
        // A tick, drawn so it needs no glyph from the font.
        let s = 4.5;
        let c = pos2(right - s - 1.0, cy);
        painter.line(
            vec![
                pos2(c.x - s, c.y),
                pos2(c.x - s * 0.35, c.y + s * 0.7),
                pos2(c.x + s, c.y - s * 0.8),
            ],
            egui::Stroke::new(1.6, weak),
        );
        right = c.x - s - 7.0;
    }
    let name_font = if v.selected {
        kit::type_face::semibold(t.font_label)
    } else {
        egui::FontId::proportional(t.font_label)
    };
    let name_width = painter
        .layout_no_wrap(v.name.clone(), name_font, weak)
        .size()
        .x;
    let room = right - (label_rect.left() + name_width + 8.0);
    if v.settings_below {
        let width = (rect.right() - 6.0 - label_rect.left()).max(0.0);
        let mut job = egui::text::LayoutJob::simple(v.settings.clone(), small.clone(), weak, width);
        job.wrap.max_rows = 1;
        job.wrap.overflow_character = Some('…');
        let galley = painter.layout_job(job);
        painter.galley(
            pos2(label_rect.left(), rect.top() + kit::TREE_ROW_HEIGHT - 3.0),
            galley,
            weak,
        );
    } else if !v.settings.is_empty() && room > 16.0 {
        let mut job = egui::text::LayoutJob::simple(v.settings.clone(), small.clone(), weak, room);
        job.wrap.max_rows = 1;
        job.wrap.overflow_character = Some('…');
        let galley = painter.layout_job(job);
        painter.galley(
            pos2(right - galley.size().x, cy - galley.size().y / 2.0),
            galley,
            weak,
        );
    }
    if let Mark::Needs(why) = &v.mark {
        let width = (rect.right() - 6.0 - label_rect.left()).max(0.0);
        let mut job = egui::text::LayoutJob::simple(why.clone(), small, weak, width);
        job.wrap.max_rows = 1;
        job.wrap.overflow_character = Some('…');
        let galley = painter.layout_job(job);
        painter.galley(
            pos2(label_rect.left(), rect.top() + kit::TREE_ROW_HEIGHT - 3.0),
            galley,
            weak,
        );
    }
}

/// The narrowest tree in which every branch name fits beside a short
/// setting and its marker.
pub(super) fn tree_min_width(ctx: &egui::Context) -> f32 {
    let label = Tokens::get().font_label;
    let width = |text: &str, font: egui::FontId| {
        ctx.fonts_mut(|f| {
            f.layout_no_wrap(text.to_owned(), font, Color32::WHITE)
                .size()
                .x
        })
    };
    // The deepest long name: "Boundary conditions" two levels in.
    let name = width("Boundary conditions", kit::type_face::semibold(label));
    let next = width("Next", kit::type_face::semibold(SMALL_FONT));
    (name + next + 2.0 * 14.0 + 40.0).ceil()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_ids_carry_their_stage_and_never_meet_branch_rows() {
        for stage in [0, 5] {
            for id in [0, 7, u32::MAX] {
                assert_eq!(
                    target(child_id(stage, id)),
                    Some(Target::Child { stage, id })
                );
            }
        }
        for branch in Branch::ALL {
            assert_eq!(target(branch.id()), Some(Target::Branch(branch)));
        }
    }

    /// The Solve row agrees with Solve's readiness list: it says it is to be
    /// started (or ticks, with results) only when the list is empty;
    /// otherwise it says what holds it back: the Mesh the list names, or the
    /// list's own text for a need of no panel's (an operation running).
    fn assert_solve_row_agrees(app: &Workspace, state: &str) {
        let needs = app.solve_needs();
        let row = app.branch_mark(Branch::Solve);
        if needs.is_empty() {
            let expected = if app.disk.results {
                Mark::Done
            } else {
                Mark::Needs(stages::START_SOLVE.into())
            };
            assert_eq!(row, expected, "{state}");
            return;
        }
        assert!(
            matches!(&row, Mark::Needs(why) if why != stages::START_SOLVE),
            "{state}: {row:?}"
        );
        match needs.iter().find(|n| n.stage.is_none()) {
            Some(wait) => assert_eq!(row, Mark::Needs(wait.text.clone()), "{state}"),
            None => assert!(
                needs.iter().any(|n| n.stage == Some(MESH)),
                "{state}: {needs:?}"
            ),
        }
    }

    /// A new, valid study: Geometry is Next until the case exists; then Mesh
    /// is Next with no mesh ("Generate the mesh."), as Solve's readiness list
    /// still asks for it (#153 has Solve mesh first); then Solve is Next with
    /// a current mesh.
    #[test]
    fn geometry_is_next_until_the_case_exists_then_mesh_then_solve() {
        let mut app = Workspace {
            case: "case".into(),
            ..Default::default()
        };
        // The flow box has its fluid: Materials is done.
        app.give_water();
        app.navigate(Route::Setup(GEOMETRY));
        assert_eq!(app.next_branch(), Some(Branch::Geometry));
        assert_eq!(
            app.branch_mark(Branch::Geometry),
            Mark::Needs(stages::CREATE_CASE.into())
        );
        assert_solve_row_agrees(&app, "new study");
        app.disk.created = true;
        assert_eq!(app.branch_mark(Branch::Geometry), Mark::Done);
        assert_eq!(
            app.branch_mark(Branch::Mesh),
            Mark::Needs("Generate the mesh.".into())
        );
        assert_eq!(app.next_branch(), Some(Branch::Mesh));
        assert_solve_row_agrees(&app, "case created, no mesh");
        app.disk.mesh = true;
        assert_eq!(app.branch_mark(Branch::Mesh), Mark::Done);
        assert_eq!(app.next_branch(), Some(Branch::Solve));
        assert_solve_row_agrees(&app, "mesh current");
        // A mesh out of date is Mesh's to make again, and Next again.
        app.marks.mesh_stale = true;
        assert!(matches!(app.branch_mark(Branch::Mesh), Mark::Needs(_)));
        assert_eq!(app.next_branch(), Some(Branch::Mesh));
        assert_solve_row_agrees(&app, "mesh out of date");
        app.marks.mesh_stale = false;
        // While an operation runs, the row says to wait, as the list does.
        app.job = Some(fluidcraft::workspace::Job::start(Command::Check).unwrap());
        assert_solve_row_agrees(&app, "operation running");
        assert_eq!(
            app.branch_mark(Branch::Solve),
            Mark::Needs("Wait for the current operation to finish.".into())
        );
        if let Some(job) = app.job.take() {
            job.cancel();
        }
        app.disk.results = true;
        assert_solve_row_agrees(&app, "results");
        assert_eq!(app.next_branch(), None);
        assert!(app.solve_needs().is_empty());
        // Results kept with no mesh file: Solve has no tick while the list
        // asks for the mesh.
        app.disk.mesh = false;
        assert_solve_row_agrees(&app, "results without a mesh");
        assert_ne!(app.branch_mark(Branch::Solve), Mark::Done);
        assert_eq!(app.next_branch(), Some(Branch::Mesh));
    }

    #[test]
    fn every_panel_has_one_branch_and_the_steps_are_in_study_order() {
        for (stage, name) in STAGES.iter().enumerate() {
            let branch = Branch::for_stage(stage);
            assert_eq!(branch.panel(), Some(stage), "{name}");
            assert_eq!(branch.title(), *name);
        }
        let mut sorted = Branch::STEPS;
        sorted.sort();
        assert_eq!(sorted, Branch::STEPS);
        for branch in Branch::ALL {
            if let Some(parent) = branch.parent() {
                assert_eq!(parent.depth() + 1, branch.depth(), "{branch:?}");
                assert!(parent < branch, "{branch:?} after its parent");
            }
        }
    }

    /// A Workspace with a fresh Study on disk, as a new study has.
    fn study_app(_name: &str) -> (Workspace, tempfile::TempDir) {
        let dir = crate::test_dirs::tempdir().unwrap();
        let mut app = Workspace::default();
        crate::documents::give_study(&mut app, dir.path()).unwrap();
        app.navigate(Route::Setup(GEOMETRY));
        (app, dir)
    }

    /// #214: the Design, Geometry and Scenario rows rename through the Study
    /// record: the name shows on the row, a blank, illegal or duplicated name
    /// is refused keeping the old one, no folder moves (ADR 0006, #34), and
    /// every rename is a named, undoable command (ADR 0015).
    #[test]
    fn the_design_geometry_and_scenario_rows_rename_and_are_undoable() {
        let (mut app, dir) = study_app("Renames");
        assert_eq!(app.branch_name(Branch::Design), "Design 1");
        assert_eq!(app.branch_name(Branch::Geometry), "Geometry");
        assert_eq!(app.branch_name(Branch::Scenario), "Scenario 1");
        let root = app.documents.study.as_ref().unwrap().1.clone();

        // The Design's own name.
        app.rename_design("Pipe study");
        assert_eq!(app.branch_name(Branch::Design), "Pipe study");
        assert!(
            app.status.contains("renamed to Pipe study"),
            "{}",
            app.status
        );
        assert_eq!(
            app.history.undo_name(),
            Some(crate::commands::RENAME_DESIGN)
        );
        app.undo();
        assert_eq!(app.branch_name(Branch::Design), "Design 1");
        app.redo();
        assert_eq!(app.branch_name(Branch::Design), "Pipe study");

        // The Geometry row's name: the imported model's display name.
        app.rename_geometry("Pipe v2");
        assert_eq!(app.branch_name(Branch::Geometry), "Pipe v2");
        assert_eq!(
            app.history.undo_name(),
            Some(crate::commands::RENAME_GEOMETRY)
        );
        app.undo();
        assert_eq!(app.branch_name(Branch::Geometry), "Geometry");
        app.redo();
        assert_eq!(app.branch_name(Branch::Geometry), "Pipe v2");

        // The Scenario's own name.
        app.rename_scenario("Steady");
        assert_eq!(app.branch_name(Branch::Scenario), "Steady");
        assert_eq!(
            app.history.undo_name(),
            Some(crate::commands::RENAME_SCENARIO)
        );
        app.undo();
        assert_eq!(app.branch_name(Branch::Scenario), "Scenario 1");
        app.redo();
        assert_eq!(app.branch_name(Branch::Scenario), "Steady");

        // A rename never moves a folder (ADR 0006, #34): the Study folder
        // and its Case folder are where they were.
        assert_eq!(app.documents.study.as_ref().unwrap().1, root);
        let case = fluidcraft::study::Study {
            ..app.documents.study.as_ref().unwrap().0.clone()
        };
        assert_eq!(
            case.case_folder(&root),
            root.join("Design 1").join("Scenario 1")
        );
        assert!(root.join("Design 1").join("Scenario 1").is_dir());

        let _ = std::fs::remove_dir_all(dir);
    }

    /// #214: a blank, illegal or duplicated name is refused, keeping the old
    /// name, and says why; the same name again is no change at all.
    #[test]
    fn refused_study_renames_keep_the_old_name() {
        let (mut app, dir) = study_app("Refusals");

        // A blank name keeps the old one.
        app.rename_design("   ");
        assert_eq!(app.branch_name(Branch::Design), "Design 1");
        assert!(
            app.status.contains("a name cannot be empty"),
            "{}",
            app.status
        );
        // An illegal name keeps the old one and says why.
        app.rename_design("a/b");
        assert_eq!(app.branch_name(Branch::Design), "Design 1");
        assert!(app.status.contains("cannot contain"), "{}", app.status);
        // The same name is no change: nothing is recorded.
        app.rename_design("Design 1");
        assert!(app.history.undo_name().is_none());
        // The Geometry row's own default is no change either, even though no
        // name was ever given: nothing is recorded.
        app.rename_geometry("Geometry");
        assert!(app.history.undo_name().is_none());
        assert_eq!(app.branch_name(Branch::Geometry), "Geometry");
        // No Study yet: a rename does nothing.
        let mut bare = Workspace::default();
        bare.rename_design("Nowhere");
        assert_eq!(bare.branch_name(Branch::Design), "Design 1");

        let _ = std::fs::remove_dir_all(dir);
    }

    /// #214: a Scenario name is unique within its Design: a name another
    /// Scenario already shows is refused, keeping the old one.
    #[test]
    fn a_duplicated_scenario_name_is_refused() {
        let (mut app, dir) = study_app("Duplicates");
        // A second Scenario named "Steady".
        {
            let (study, _) = app.documents.study.as_mut().unwrap();
            let extra = fluidcraft::study::Scenario {
                name: "Steady".into(),
                folder: "Steady".into(),
            };
            study.designs[0].scenarios.push(extra);
        }
        app.rename_scenario("Steady");
        assert_eq!(app.branch_name(Branch::Scenario), "Scenario 1");
        assert!(
            app.status.contains("already has that name"),
            "{}",
            app.status
        );
        // The Design's names are unique within the Study too.
        {
            let (study, _) = app.documents.study.as_mut().unwrap();
            let extra = fluidcraft::study::Design {
                name: "Other".into(),
                folder: "Other".into(),
                scenarios: vec![],
                geometry_name: None,
            };
            study.designs.push(extra);
        }
        app.rename_design("Other");
        assert_eq!(app.branch_name(Branch::Design), "Design 1");
        assert!(
            app.status.contains("already has that name"),
            "{}",
            app.status
        );

        let _ = std::fs::remove_dir_all(dir);
    }
}

/// #214: F2 on a focused row opens the panel's name editor for the rows
/// that take a name — the Design, Geometry and Scenario branches and a
/// geometry piece — while a fixed category row ignores it. Enter keeps the
/// typed name as a named, undoable command; Escape cancels.
#[cfg(all(test, feature = "gui-tests"))]
mod gui_tests {
    use super::*;
    use crate::stage_layout_tests::{context, frame_at, press, tree_row_to, SIZES};

    /// A Workspace with a fresh Study on disk, as a new study has.
    fn study_app() -> (Workspace, tempfile::TempDir) {
        let dir = crate::test_dirs::tempdir().unwrap();
        let mut app = Workspace::default();
        crate::documents::give_study(&mut app, dir.path()).unwrap();
        app.navigate(Route::Setup(GEOMETRY));
        (app, dir)
    }

    #[test]
    fn f2_renames_the_design_row_in_place() {
        for size in SIZES {
            let (mut app, dir) = study_app();
            let ctx = context();
            frame_at(&mut app, &ctx, size, vec![]);
            assert!(tree_row_to(&mut app, &ctx, size, "Design 1"), "{size:?}");
            press(&mut app, &ctx, size, egui::Key::F2, egui::Modifiers::NONE);
            frame_at(&mut app, &ctx, size, vec![]);
            // The editor opened on the Design row, with its name selected.
            assert_eq!(
                app.browser.renaming(),
                Some(Branch::Design.id()),
                "{size:?}"
            );
            // Type a new name; Enter keeps it.
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![egui::Event::Text("Pipe study".into())],
            );
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Enter,
                egui::Modifiers::NONE,
            );
            frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(app.branch_name(Branch::Design), "Pipe study", "{size:?}");
            assert_eq!(
                app.history.undo_name(),
                Some(crate::commands::RENAME_DESIGN),
                "{size:?}"
            );
            // Escape cancels a second rename: the name stays.
            press(&mut app, &ctx, size, egui::Key::F2, egui::Modifiers::NONE);
            frame_at(&mut app, &ctx, size, vec![]);
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![egui::Event::Text("Elsewhere".into())],
            );
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Escape,
                egui::Modifiers::NONE,
            );
            frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(app.branch_name(Branch::Design), "Pipe study", "{size:?}");
            assert_eq!(app.browser.renaming(), None, "{size:?}");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn f2_renames_the_geometry_and_scenario_rows_in_place() {
        for size in SIZES {
            let (mut app, dir) = study_app();
            let ctx = context();
            frame_at(&mut app, &ctx, size, vec![]);
            // The Geometry row: F2 opens its editor, Enter keeps the name.
            assert!(tree_row_to(&mut app, &ctx, size, "Geometry"), "{size:?}");
            press(&mut app, &ctx, size, egui::Key::F2, egui::Modifiers::NONE);
            frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(
                app.browser.renaming(),
                Some(Branch::Geometry.id()),
                "{size:?}"
            );
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![egui::Event::Text("Pipe v2".into())],
            );
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Enter,
                egui::Modifiers::NONE,
            );
            frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(app.branch_name(Branch::Geometry), "Pipe v2", "{size:?}");
            assert_eq!(
                app.history.undo_name(),
                Some(crate::commands::RENAME_GEOMETRY),
                "{size:?}"
            );
            // The Scenario row the same way.
            assert!(tree_row_to(&mut app, &ctx, size, "Scenario 1"), "{size:?}");
            press(&mut app, &ctx, size, egui::Key::F2, egui::Modifiers::NONE);
            frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(
                app.browser.renaming(),
                Some(Branch::Scenario.id()),
                "{size:?}"
            );
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![egui::Event::Text("Steady".into())],
            );
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Enter,
                egui::Modifiers::NONE,
            );
            frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(app.branch_name(Branch::Scenario), "Steady", "{size:?}");
            assert_eq!(
                app.history.undo_name(),
                Some(crate::commands::RENAME_SCENARIO),
                "{size:?}"
            );
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn f2_ignores_a_fixed_category_row() {
        for size in SIZES {
            let (mut app, dir) = study_app();
            let ctx = context();
            frame_at(&mut app, &ctx, size, vec![]);
            // Mesh keeps its fixed name: F2 opens no editor.
            assert!(tree_row_to(&mut app, &ctx, size, "Mesh"), "{size:?}");
            press(&mut app, &ctx, size, egui::Key::F2, egui::Modifiers::NONE);
            frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(app.browser.renaming(), None, "{size:?}");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// #214: F2 on a geometry piece renames it in place, as its menu's Rename
    /// does: the External volume takes a name through the kit's editor, and
    /// the rename is recorded as its own command.
    #[test]
    fn f2_renames_a_geometry_piece_in_place() {
        for size in SIZES {
            let dir = crate::test_dirs::tempdir().unwrap();
            let (mut app, _root) =
                crate::geometry_import::gui_tests::step_pipe_in(dir.path(), "f2-piece");
            app.converter = None;
            app.domain.enabled = true;
            app.domain.set_internal(false);
            app.navigate(Route::Setup(GEOMETRY));
            let ctx = context();
            frame_at(&mut app, &ctx, size, vec![]);
            let index = app
                .geometry_pieces()
                .iter()
                .position(|p| p.key == fluidcraft::geometry_tree::Key::FlowBox)
                .expect("the External volume piece");
            if !tree_row_to(&mut app, &ctx, size, "External volume") {
                let output = frame_at(&mut app, &ctx, size, vec![]);
                panic!(
                    "{size:?}: rows {:?}",
                    crate::stage_layout_tests::labels(output)
                );
            }
            press(&mut app, &ctx, size, egui::Key::F2, egui::Modifiers::NONE);
            frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(
                app.browser.renaming(),
                Some(child_id(GEOMETRY, index as u32)),
                "{size:?}"
            );
            // Type a new name; Enter keeps it.
            frame_at(
                &mut app,
                &ctx,
                size,
                vec![egui::Event::Text("Coolant box".into())],
            );
            press(
                &mut app,
                &ctx,
                size,
                egui::Key::Enter,
                egui::Modifiers::NONE,
            );
            frame_at(&mut app, &ctx, size, vec![]);
            assert_eq!(
                app.geometry_tree
                    .names
                    .get(&fluidcraft::geometry_tree::Key::FlowBox),
                Some("Coolant box"),
                "{size:?}"
            );
            assert_eq!(
                app.history.undo_name(),
                Some(crate::commands::RENAME_VOLUME),
                "{size:?}"
            );
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}
