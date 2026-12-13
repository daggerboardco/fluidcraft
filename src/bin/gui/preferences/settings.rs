//! The stored preferences: one table gives each setting its type, its
//! default, the page whose Restore page defaults resets it, and, for a plain
//! setting, its control. Search and per-page reset follow from the table.
//!
//! The table pattern follows SolidCraft's `preference_settings!`
//! (crates/ui-egui/src/prefs.rs, MIT OR Apache-2.0, The SolidCraft Authors),
//! adapted to Fluidcraft's settings.
use super::*;
use fluidcraft::units::{Quantity, Unit, UnitSystem};
use std::collections::BTreeMap;

/// The preferences file format. 1: before the Preferences window (no
/// `version` key). 2: `version`, units, graphics card, security. 3: the
/// Units page (#148): `startup_length_units`, and `setup_units` and
/// `result_units` in place of `temperature_unit`. Version 2's
/// `unit_system` ("si" or "us") is still written, for an older Fluidcraft
/// reading the file: any other value there would make it reset every
/// preference.
pub(in crate::preferences) const VERSION: u32 = 3;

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
            whole_number(ui, $label, &mut $app.prefs.$field, $range)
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
    /// Delete recovery snapshots older than `recovery_keep_days` at start
    /// (#261, docs/adr/0029).
    recovery_delete_old: bool = true, PAGE_GENERAL
        => check("Delete old recovery snapshots automatically");
    recovery_keep_days: u64 = 30, PAGE_GENERAL
        => number("Keep snapshots (days)", "Recovery snapshots older than this are deleted when Fluidcraft starts. Your saved studies are never deleted.", KEEP_DAYS);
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
    // Units
    /// Startup length units: the **Unit system** a new study starts in.
    /// A file without it takes version 2's `unit_system`: "si" is mm, "us"
    /// is inch. Length only (#315): the temperature is a choice of its
    /// own, below.
    startup_length_units: UnitSystem = UnitSystem::Millimetre, PAGE_UNITS;
    /// Startup temperature units (#315): the temperature a new study's
    /// values start in, chosen apart from the length. None follows the
    /// length: foot and inch take °F, the metric systems °C.
    startup_temperature_units: Option<fluidcraft::units::TemperatureUnit> = None, PAGE_UNITS;
    /// Default setup units: the unit an input quantity starts in. A
    /// quantity not listed is "Default": it follows the study's system.
    setup_units: BTreeMap<Quantity, Unit> = BTreeMap::new(), PAGE_UNITS;
    /// Scalar results default units: the unit a result is first shown in.
    result_units: BTreeMap<Quantity, Unit> = BTreeMap::new(), PAGE_UNITS;
    // OpenFOAM
    /// OpenFOAM's `etc/bashrc`, sourced for meshing and solving; empty uses
    /// an already-loaded OpenFOAM or a common install location.
    openfoam_bashrc: String = String::new(), PAGE_OPENFOAM;
    /// "Not now" on the start-up offer of Set up solver: it isn't offered
    /// at start again. Not a setting: no page resets it.
    solver_setup_declined: bool = false;
    /// The solver pack whose upgrade the user put off; asked again only
    /// for a newer pin. Not a setting: no page resets it.
    solver_upgrade_declined: String = String::new();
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
    /// Run code in cases (#118): Ask, Allow for cases I created, Always.
    run_code_in_cases: fluidcraft::case_scan::CodePolicy =
        fluidcraft::case_scan::CodePolicy::Ask, PAGE_SECURITY;
    /// Case files outside this case folder (#119): Ask, Only allowed folders, Allow.
    outside_case_files: fluidcraft::case_scan::OutsidePolicy =
        fluidcraft::case_scan::OutsidePolicy::Ask, PAGE_SECURITY;
    /// Folders case files may read from without asking (Always allow).
    /// Survives Restore page defaults, as a grant should.
    allowed_case_folders: Vec<String> = Vec::new();
    /// Case folders New case created on this computer, newest first (Allow
    /// for cases I created). Not a setting: no page resets it.
    created_cases: Vec<String> = Vec::new();
    /// The fingerprint of the key GnuPG signs saved cases with (#120);
    /// empty: none.
    signing_key: String = String::new(), PAGE_SECURITY;
    sign_on_save: bool = false, PAGE_SECURITY => check("Sign cases when saving");
    /// Fingerprints whose signatures count (#120). Survives Restore page
    /// defaults, as a grant should.
    trusted_keys: Vec<String> = Vec::new();
    /// Saved profiles (General → Profiles). Survives Restore page defaults.
    profiles: Vec<super::profiles::Profile> = Vec::new();
    // 3D mouse (#210)
    /// Move the view with a 3D mouse through spacenavd's socket (#226).
    mouse3d_enabled: bool = true, PAGE_MOUSE3D
        => check("Use a 3D mouse to move the view");
    /// How strongly the 3D mouse moves the view, in percent of the base
    /// mapping.
    mouse3d_sensitivity: u32 = 100, PAGE_MOUSE3D
        => number("Sensitivity (percent)", "How strongly the 3D mouse moves the view.", MOUSE3D_SENSITIVITY);
    /// Each device's 3D mouse calibration (#227): its dead zones, rest
    /// positions and axis mapping, keyed by device, saved so a
    /// recalibrated device keeps its profile across restarts. The wizard
    /// (#228) writes them; until a device has one, its samples pass through
    /// as they report. Not a setting: Restore page defaults keeps it, and Reset
    /// calibration (#267) removes it.
    spnav_calibrations: BTreeMap<String, solidcraft_space_mouse::Calibration> = BTreeMap::new();
    /// The 3D mouse button that acts as the modifier (#229), numbered
    /// from 0 as spacenavd numbers them.
    mouse3d_modifier_button: u32 = 0, PAGE_MOUSE3D
        => number("Modifier button (number)", "The 3D mouse button that acts as the modifier, numbered from 0 as spacenavd numbers them.", MOUSE3D_MODIFIER_BUTTON);
    /// What the modifier button does while held (#229).
    mouse3d_modifier: Mouse3dModifier = Mouse3dModifier::default(), PAGE_MOUSE3D;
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
        // Kept for no days at all can only be meant as "don't keep count":
        // never as deleting everything.
        if self.recovery_keep_days == 0 {
            self.recovery_delete_old = false;
            self.recovery_keep_days = Self::default().recovery_keep_days;
        }
        self.recovery_keep_days =
            (self.recovery_keep_days).clamp(*KEEP_DAYS.start(), *KEEP_DAYS.end());
        self.recent_limit = self.recent_limit.clamp(*RECENT.start(), *RECENT.end());
        self.mouse3d_sensitivity = self
            .mouse3d_sensitivity
            .clamp(*MOUSE3D_SENSITIVITY.start(), *MOUSE3D_SENSITIVITY.end());
        self.mouse3d_modifier_button = self.mouse3d_modifier_button.clamp(
            *MOUSE3D_MODIFIER_BUTTON.start(),
            *MOUSE3D_MODIFIER_BUTTON.end(),
        );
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
        // Only absolute folders allow anything; a hand-edited relative one
        // would mean a different folder for every case.
        self.allowed_case_folders
            .retain(|folder| Path::new(folder).is_absolute());
        self.created_cases
            .retain(|case| Path::new(case).is_absolute());
        self.created_cases.truncate(super::case_check::MAX_CREATED);
        // Full fingerprints only, once each.
        let mut keys: Vec<String> = Vec::new();
        for key in self
            .trusted_keys
            .iter()
            .filter_map(|k| fluidcraft::signing::fingerprint(k))
        {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        self.trusted_keys = keys;
        self.signing_key = fluidcraft::signing::fingerprint(&self.signing_key).unwrap_or_default();
        // A unit that does not measure its quantity (a hand-edited file)
        // is dropped: the quantity follows the study's system.
        self.setup_units
            .retain(|quantity, unit| unit.measures(*quantity));
        self.result_units
            .retain(|quantity, unit| unit.measures(*quantity));
        // A calibration a hand-edited file made unusable is dropped: the
        // device then reads as it reports, as before its calibration (#227).
        self.spnav_calibrations
            .retain(|_, calibration| calibration.is_usable());
        self
    }
    /// Whether old recovery snapshots are deleted, and after how many days.
    pub(crate) fn recovery_choice(&self) -> (bool, u64) {
        (self.recovery_delete_old, self.recovery_keep_days)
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
    /// The units of a study in `system` whose fluid is of `phase` and whose
    /// temperature is `temperature` (#315: the temperature is a choice of
    /// its own), with the defaults chosen in Preferences → Units. Values are
    /// stored and computed in SI; convert only what is shown or typed.
    pub(crate) fn units(
        &self,
        system: UnitSystem,
        phase: fluidcraft::units::Phase,
        temperature: fluidcraft::units::TemperatureUnit,
    ) -> fluidcraft::units::Units {
        fluidcraft::units::Units {
            system,
            phase,
            temperature,
            setup_defaults: self.setup_units.clone(),
            result_defaults: self.result_units.clone(),
        }
    }
    /// The temperature a new study in `system` starts in (#315): the
    /// Startup temperature when chosen, else the length's historical
    /// companion — foot and inch °F, the metric systems °C.
    pub(crate) fn startup_temperature(
        &self,
        system: UnitSystem,
    ) -> fluidcraft::units::TemperatureUnit {
        self.startup_temperature_units.unwrap_or(match system {
            UnitSystem::Foot | UnitSystem::Inch => fluidcraft::units::TemperatureUnit::Fahrenheit,
            _ => fluidcraft::units::TemperatureUnit::Celsius,
        })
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
        // The one read every solve-rank rule shares (#289): the Automatic
        // rule here and the command line's solve default cannot drift apart.
        let (cores, threads) = fluidcraft::hardware::system_core_counts();
        Cpu {
            recommended: fluidcraft::hardware::recommended_cores(cores, threads),
            threads,
        }
    })
}

/// The key of the Startup length units.
pub(in crate::preferences) const STARTUP_LENGTH_UNITS: &str = "startup_length_units";
/// Version 2's key for the unit family, "si" or "us".
pub(in crate::preferences) const LEGACY_UNIT_SYSTEM: &str = "unit_system";

/// What version 2 calls `system` in its `unit_system` key: "us" for the
/// foot and inch systems, "si" for the others.
pub(in crate::preferences) fn legacy_unit_system(system: UnitSystem) -> &'static str {
    match system {
        UnitSystem::Foot | UnitSystem::Inch => "us",
        UnitSystem::Millimetre | UnitSystem::Centimetre | UnitSystem::Metre => "si",
    }
}

/// Read a preferences file of any version. Version 1 has the same keys with
/// the same meaning; every value it holds is kept. Keys from a newer version
/// are kept as they are.
pub(in crate::preferences) fn migrate(bytes: &[u8]) -> serde_json::Result<Preferences> {
    let value: serde_json::Value = serde_json::from_slice(bytes)?;
    let has_startup = value.get(STARTUP_LENGTH_UNITS).is_some();
    // The raw startup value, before the file is parsed into it (#315).
    let raw_startup = value
        .get(STARTUP_LENGTH_UNITS)
        .or_else(|| value.get(LEGACY_UNIT_SYSTEM))
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    let mut prefs: Preferences = serde_json::from_value(value)?;
    // Only the file needs to say who wrote it; saving writes it afresh.
    prefs.written_by.clear();
    // Version 2's unit family is written afresh from the startup units.
    let legacy = prefs.other.remove(LEGACY_UNIT_SYSTEM);
    if let (false, Some(legacy)) = (has_startup, legacy) {
        if let Ok(system) = serde_json::from_value::<UnitSystem>(legacy) {
            prefs.startup_length_units = system;
        }
    }
    // #315: the old "in_f"/"in_c"/"us" length values bundled a temperature
    // with the length; the value is now the inch system alone. The bundled
    // temperature becomes the Startup temperature, unless the file already
    // chose one.
    if prefs.startup_temperature_units.is_none() {
        prefs.startup_temperature_units = match raw_startup.as_deref() {
            Some("in_c") => Some(fluidcraft::units::TemperatureUnit::Celsius),
            Some("in_f") | Some("us") => Some(fluidcraft::units::TemperatureUnit::Fahrenheit),
            _ => None,
        };
    }
    if prefs.version < 3 {
        // Version 2 had one temperature unit for setup and results alike.
        // It is the Startup temperature now (#315), chosen apart from the
        // length; the key itself stays, for an older Fluidcraft reading the
        // file.
        if prefs.startup_temperature_units.is_none() {
            let old = prefs.other.get("temperature_unit").and_then(|v| {
                serde_json::from_value::<fluidcraft::units::TemperatureUnit>(v.clone()).ok()
            });
            prefs.startup_temperature_units = old;
        }
    }
    Ok(prefs.sanitized())
}
