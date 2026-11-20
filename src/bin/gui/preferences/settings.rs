//! The stored preferences: one table gives each setting its type, its
//! default, the page whose Restore page defaults resets it, and, for a plain
//! setting, its control. Search and per-page reset follow from the table.
//!
//! The table pattern follows SolidCraft's `preference_settings!`
//! (crates/ui-egui/src/prefs.rs, MIT OR Apache-2.0, The SolidCraft Authors),
//! adapted to Fluidcraft's settings.
use super::*;
use fluidcraft::units::{TemperatureUnit, UnitSystem};

/// The preferences file format. 1: before the Preferences window (no
/// `version` key). 2: `version`, units, graphics card, security.
pub(in crate::preferences) const VERSION: u32 = 2;

/// An OpenFOAM environment file the user allowed to run, as it was then.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TrustedFile {
    pub(crate) path: String,
    /// SHA-256 of the environment (etc/bashrc, etc/prefs.sh and
    /// etc/config.sh: names and contents), lower-case hex.
    pub(crate) sha256: String,
}

macro_rules! preference_settings {
    ($( $(#[$doc:meta])* $field:ident: $ty:ty = $default:expr $(, $page:expr)? $(=> $control:ident($($args:tt)*))? ;)*) => {
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub(crate) struct Preferences {
            $($(#[$doc])* pub(crate) $field: $ty,)*
            /// Keys this version does not know (a newer Fluidcraft's), kept
            /// so saving never drops them.
            #[serde(flatten)]
            pub(crate) other: std::collections::BTreeMap<String, serde_json::Value>,
        }

        impl Default for Preferences {
            fn default() -> Self {
                Self { $($field: $default,)* other: Default::default() }
            }
        }

        /// Every stored field and the page whose Restore page defaults resets it.
        #[cfg(test)]
        pub(in crate::preferences) const FIELD_PAGES: &[(&str, Option<usize>)] =
            &[$((stringify!($field), preference_settings!(@page $($page)?)),)*];

        /// Restore page defaults: the fields the table gives `page`.
        pub(in crate::preferences) fn reset_page(p: &mut Preferences, page: usize) {
            let d = Preferences::default();
            $($(if page == $page { p.$field = d.$field; })?)*
        }

        /// The plain controls the table describes, one per setting.
        pub(in crate::preferences) mod setting {
            use super::*;
            $($(pub(in crate::preferences) fn $field(app: &mut Workspace, ui: &mut egui::Ui) -> egui::Response {
                preference_settings!(@control app, ui, $field, $control($($args)*))
            })?)*
        }
    };
    (@page) => { None };
    (@page $page:expr) => { Some($page) };
    (@control $app:ident, $ui:ident, $field:ident, check($label:literal)) => {
        kit::checkbox($ui, $label, &mut $app.prefs.$field)
    };
    (@control $app:ident, $ui:ident, $field:ident, number($label:literal, $help:literal, $range:expr)) => {
        kit::settings_row_help($ui, $label, $help, |ui| {
            let response = kit::settings_whole_number(ui, &mut $app.prefs.$field, $range);
            named(ui, &response, $label);
            response
        })
    };
}

preference_settings! {
    /// The file format; see [`VERSION`].
    version: u32 = VERSION;
    /// The Fluidcraft release that last wrote the file ("0.1.0"); set by
    /// [`save`](crate::preferences::save), separately from the format.
    written_by: String = String::new();
    // General
    default_case_folder: String = String::new(), PAGE_GENERAL;
    recovery_interval_secs: u64 = 30, PAGE_GENERAL
        => number("Recovery snapshot interval (seconds)", "How often Fluidcraft keeps a copy of your work to recover after a crash.", INTERVAL);
    recent_limit: usize = 12, PAGE_GENERAL
        => number("Number of recent files", "How many cases File → Open Recent lists.", RECENT);
    /// Open Recent, newest first. Not a setting: no page resets it.
    recent: Vec<String> = Vec::new();
    /// The flow type the last new case used: the New case dialog's default.
    /// Not a setting: no page resets it.
    internal_flow: bool = false;
    // Appearance
    theme: Theme = Theme::System, PAGE_APPEARANCE;
    ui_scale: f32 = 1.0, PAGE_APPEARANCE;
    reduce_motion: bool = false, PAGE_APPEARANCE
        => check("Reduce motion (no animations or smooth scrolling)");
    // Graphics: read when the window opens.
    vsync: bool = true, PAGE_GRAPHICS => check("Vertical sync (applies on restart)");
    /// MSAA sample count (0 or 4; wgpu guarantees 4).
    msaa: u16 = 0, PAGE_GRAPHICS;
    /// The graphics card's name as the driver lists it; empty lets the
    /// system choose. Applies on the next start.
    graphics_adapter: String = String::new(), PAGE_GRAPHICS;
    // General → Units
    /// The family of units shown; choosing one sets each quantity's unit.
    unit_system: UnitSystem = UnitSystem::Si, PAGE_GENERAL;
    /// The unit temperatures are shown and typed in. One field: the Setup
    /// stage edits it too, and both places show each change at once.
    temperature_unit: TemperatureUnit = TemperatureUnit::Celsius, PAGE_GENERAL;
    // OpenFOAM
    /// OpenFOAM's `etc/bashrc`, sourced for meshing and solving; empty uses
    /// an already-loaded OpenFOAM or a common install location.
    openfoam_bashrc: String = String::new(), PAGE_OPENFOAM;
    // Hardware
    /// Cores a new case solves on; 0 chooses for this computer. Each case
    /// keeps its own value. (Stored under its version 1 name.)
    default_ranks: usize = 0, PAGE_HARDWARE;
    // Security
    confirm_openfoam_environment: bool = true, PAGE_SECURITY
        => check("Ask before running a new or changed OpenFOAM environment file");
    /// The environment files allowed so far. Survives Restore page defaults,
    /// as a grant should; turning the question off does not clear it.
    trusted_environments: Vec<TrustedFile> = Vec::new();
    /// Saved profiles (General → Profiles). Survives Restore page defaults.
    profiles: Vec<super::profiles::Profile> = Vec::new();
}

impl Preferences {
    /// Clamp every value into its supported range, so a hand-edited file can
    /// never set something the window could not.
    pub(crate) fn sanitized(mut self) -> Self {
        self.ui_scale = if self.ui_scale.is_finite() {
            self.ui_scale.clamp(*SCALE.start(), *SCALE.end())
        } else {
            1.0
        };
        self.msaa = if self.msaa >= 4 { 4 } else { 0 };
        self.openfoam_bashrc = self.openfoam_bashrc.trim().to_string();
        self.graphics_adapter = self.graphics_adapter.trim().to_string();
        self.default_ranks = self.default_ranks.min(*RANKS.end());
        self.recovery_interval_secs = self
            .recovery_interval_secs
            .clamp(*INTERVAL.start(), *INTERVAL.end());
        self.recent_limit = self.recent_limit.clamp(*RECENT.start(), *RECENT.end());
        let mut seen = std::collections::HashSet::new();
        self.recent.retain(|entry| seen.insert(entry.clone()));
        self.recent.truncate(self.recent_limit);
        self.profiles.retain_mut(|profile| {
            profile
                .settings
                .retain(|key, _| super::profiles::HELD.contains(&key.as_str()));
            match super::profiles::clean_name(&profile.name) {
                Some(name) => {
                    profile.name = name;
                    true
                }
                None => false,
            }
        });
        self.profiles.truncate(super::profiles::MAX_PROFILES);
        self
    }
    pub(crate) fn recovery_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.recovery_interval_secs)
    }
    /// The cores a new case solves on: the chosen number, or for Automatic
    /// every physical core of this computer but one.
    pub(crate) fn solver_cores(&self) -> usize {
        match self.default_ranks {
            0 => cpu().recommended,
            n => n,
        }
    }
    /// The display units (Preferences → General → Units). Values are stored
    /// and computed in SI; convert only what is shown or typed.
    pub(crate) fn units(&self) -> fluidcraft::units::Units {
        fluidcraft::units::Units {
            system: self.unit_system,
            temperature: self.temperature_unit,
        }
    }
}

/// This computer's cores, read once: (recommended, most).
pub(in crate::preferences) struct Cpu {
    pub(in crate::preferences) recommended: usize,
    pub(in crate::preferences) threads: usize,
}

pub(in crate::preferences) fn cpu() -> &'static Cpu {
    static CPU: std::sync::OnceLock<Cpu> = std::sync::OnceLock::new();
    CPU.get_or_init(|| {
        let (_, cores, processors) = std::fs::read_to_string("/proc/cpuinfo")
            .map(|text| fluidcraft::hardware::parse_cpuinfo(&text))
            .unwrap_or((None, None, 0));
        let threads = std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(processors.max(1));
        let cores = cores.map(|cores| cores.min(threads));
        Cpu {
            recommended: fluidcraft::hardware::recommended_cores(cores, threads),
            threads,
        }
    })
}

/// Read a preferences file of any version. Version 1 has the same keys with
/// the same meaning; every value it holds is kept. Keys from a newer version
/// are kept as they are.
pub(in crate::preferences) fn migrate(bytes: &[u8]) -> serde_json::Result<Preferences> {
    let mut prefs: Preferences = serde_json::from_slice(bytes)?;
    // Only the file needs to say who wrote it; saving writes it afresh.
    prefs.written_by.clear();
    Ok(prefs.sanitized())
}
