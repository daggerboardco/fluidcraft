use super::*;

mod unit {
    use super::*;

    #[test]
    fn round_trip_through_a_config_file() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("fluidcraft").join(FILE_NAME);
        let prefs = Preferences {
            theme: Theme::Dark,
            ui_scale: 1.25,
            reduce_motion: true,
            vsync: false,
            msaa: 4,
            default_ranks: 8,
            default_case_folder: "cases".into(),
            openfoam_bashrc: "/opt/openfoam14/etc/bashrc".into(),
            recovery_interval_secs: 120,
            recent_limit: 3,
            recent: vec!["a".into(), "b".into()],
            graphics_adapter: "Card".into(),
            mouse3d_modifier: Mouse3dModifier::FitOnPress,
            mouse3d_modifier_button: 3,
            startup_length_units: fluidcraft::units::UnitSystem::Foot,
            setup_units: [(
                fluidcraft::units::Quantity::Velocity,
                fluidcraft::units::Unit::MillimetrePerSecond,
            )]
            .into(),
            ..Default::default()
        };
        save(&path, &prefs)?;
        assert_eq!(load(&path), (prefs, None, Store::File(path.clone())));
        Ok(())
    }

    #[test]
    fn missing_file_gives_defaults_without_notice() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("absent").join(FILE_NAME);
        assert_eq!(
            load(&path),
            (Preferences::default(), None, Store::File(path.clone()))
        );
        assert!(!path.exists(), "loading never creates the file");
        Ok(())
    }

    /// #227: a device's calibration is saved with the preferences and read
    /// back, so a recalibrated device keeps its profile across restarts.
    #[test]
    fn a_device_calibration_round_trips_through_the_config_file() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("fluidcraft").join(FILE_NAME);
        let mut prefs = Preferences::default();
        prefs.spnav_calibrations.insert(
            crate::spnav::DEVICE_KEY.into(),
            crate::spnav::test_calibration(10, 5, 100),
        );
        save(&path, &prefs)?;
        assert_eq!(load(&path), (prefs, None, Store::File(path.clone())));
        Ok(())
    }

    /// #227: a preferences file from before calibrations reads unchanged,
    /// with no calibration for any device; a calibration a hand-edited file
    /// made unusable is dropped, and the device reads as it reports.
    #[test]
    fn calibrations_read_from_older_and_hand_edited_files() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join(FILE_NAME);
        std::fs::write(&path, r#"{"version": 3}"#)?;
        let (prefs, notice, _) = load(&path);
        assert_eq!(notice, None, "an older file reads without a notice");
        assert!(prefs.spnav_calibrations.is_empty());

        let mut prefs = Preferences::default();
        let mut unusable = crate::spnav::test_calibration(0, 0, 350);
        unusable.axes[0].full = [0; 2];
        prefs
            .spnav_calibrations
            .insert("hand-edited".into(), unusable);
        save(&path, &prefs)?;
        let (prefs, _, _) = load(&path);
        assert!(
            !prefs.spnav_calibrations.contains_key("hand-edited"),
            "an unusable calibration is dropped"
        );
        Ok(())
    }

    #[test]
    fn corrupt_file_resets_to_defaults_announces_and_keeps_the_file() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join(FILE_NAME);
        std::fs::write(&path, "{ not json")?;
        let (prefs, notice, store) = load(&path);
        assert_eq!(prefs, unknown());
        assert_eq!(store, Store::File(path.clone()), "saving still allowed");
        let notice = notice.expect("a reset is announced");
        assert!(notice.contains("reset to defaults"), "{notice}");
        assert_eq!(
            std::fs::read_to_string(root.path().join("preferences.json.corrupt.1"))?,
            "{ not json"
        );
        // Wrong types are corrupt too; out-of-range values are clamped.
        std::fs::write(&path, r#"{"ui_scale": "big"}"#)?;
        assert!(load(&path).1.is_some());
        std::fs::write(
            &path,
            r#"{"ui_scale": 9, "msaa": 3, "default_ranks": 0, "recovery_interval_secs": 1, "recent_limit": 0, "recent": ["x", "y"]}"#,
        )?;
        let (prefs, notice, _) = load(&path);
        assert_eq!(notice, None);
        assert_eq!(prefs.ui_scale, 2.0);
        assert_eq!(prefs.msaa, 0);
        assert_eq!(prefs.default_ranks, 0, "0 chooses for this computer");
        assert_eq!(prefs.recovery_interval_secs, 10);
        assert_eq!(prefs.recent, vec!["x".to_owned()]);
        Ok(())
    }

    #[test]
    fn startup_announces_a_reset_and_restores_recent_files() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join(FILE_NAME);
        std::fs::write(&path, "garbage")?;
        let (prefs, notice, store) = load(&path);
        let app = Workspace::with_preferences(prefs, store, notice, Default::default());
        assert!(app.status.contains("reset to defaults"), "{}", app.status);

        let mut app = Workspace::with_preferences(
            Preferences::default(),
            Store::File(path.clone()),
            None,
            Default::default(),
        );
        app.prefs.recent_limit = 3;
        for case in ["c1", "c2", "c3", "c4"] {
            app.remember_case(case.into());
        }
        assert_eq!(app.recent, ["c4", "c3", "c2"]);
        // A new session gets the same Open Recent list.
        let (prefs, _, store) = load(&path);
        let next = Workspace::with_preferences(prefs, store, None, Default::default());
        assert_eq!(next.recent, ["c4", "c3", "c2"]);
        Ok(())
    }

    #[test]
    fn invalid_utf8_is_treated_as_corrupt_and_kept_aside() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join(FILE_NAME);
        std::fs::write(&path, [0xff, 0xfe, 0x00])?;
        let (prefs, notice, store) = load(&path);
        assert_eq!(prefs, unknown());
        assert!(notice.is_some_and(|n| n.contains("reset to defaults")));
        assert_eq!(store, Store::File(path.clone()));
        assert_eq!(load(&path).0, unknown(), "saved at once");
        assert_eq!(
            std::fs::read(root.path().join("preferences.json.corrupt.1"))?,
            [0xff, 0xfe, 0x00]
        );
        Ok(())
    }

    #[test]
    fn unreadable_file_stops_saving_for_the_session() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        // A directory where the file should be: reading fails, and not NotFound.
        let path = root.path().join(FILE_NAME);
        std::fs::create_dir(&path)?;
        let (_, notice, store) = load(&path);
        let notice = notice.expect("announced");
        assert!(notice.contains("this session only"), "{notice}");
        assert!(matches!(store, Store::SessionOnly(_)));
        let mut app = Workspace::with_preferences(
            Preferences::default(),
            store,
            Some(notice),
            Default::default(),
        );
        app.prefs.ui_scale = 1.5;
        app.commit_preferences();
        assert!(app.status.contains("this session only"), "{}", app.status);
        assert!(path.is_dir(), "the unreadable path is untouched");
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn permission_denied_stops_saving_for_the_session() -> anyhow::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join(FILE_NAME);
        std::fs::write(&path, "{}")?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000))?;
        if std::fs::read(&path).is_ok() {
            return Ok(()); // running as root: permissions are not enforced
        }
        let (_, notice, store) = load(&path);
        assert!(notice.is_some_and(|n| n.contains("this session only")));
        assert!(matches!(store, Store::SessionOnly(_)));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        assert_eq!(std::fs::read_to_string(&path)?, "{}");
        Ok(())
    }

    #[test]
    fn repeated_corruption_keeps_every_earlier_file() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join(FILE_NAME);
        std::fs::write(&path, "first")?;
        load(&path);
        std::fs::write(&path, "second")?;
        let (_, notice, _) = load(&path);
        assert!(notice.is_some_and(|n| n.contains("preferences.json.corrupt.2")));
        assert_eq!(
            std::fs::read_to_string(root.path().join("preferences.json.corrupt.1"))?,
            "first"
        );
        assert_eq!(
            std::fs::read_to_string(root.path().join("preferences.json.corrupt.2"))?,
            "second"
        );
        Ok(())
    }

    #[test]
    fn no_config_folder_says_session_only_and_memory_mode_says_applied() {
        let mut app = Workspace::with_preferences(
            Preferences::default(),
            Store::SessionOnly(NO_FOLDER.into()),
            None,
            Default::default(),
        );
        app.commit_preferences();
        assert_eq!(app.status, NO_FOLDER);
        let mut app = Workspace::default();
        app.commit_preferences();
        assert_eq!(app.status, "Preferences applied");
    }

    #[test]
    fn config_path_ignores_relative_xdg_and_home() {
        use std::ffi::OsString;
        let p = |x: Option<&str>, h: Option<&str>| {
            path_from(x.map(OsString::from), h.map(OsString::from))
        };
        let want = |base: &str| Some(Path::new(base).join("fluidcraft").join(FILE_NAME));
        assert_eq!(p(Some("/x"), Some("/h")), want("/x"));
        assert_eq!(p(Some("rel"), Some("/h")), want("/h/.config"));
        assert_eq!(p(None, Some("/h")), want("/h/.config"));
        assert_eq!(p(None, Some("rel")), None);
        assert_eq!(p(Some("rel"), Some("")), None);
        assert_eq!(p(None, None), None);
    }

    #[test]
    fn a_hand_edited_modifier_button_is_clamped() {
        let prefs = Preferences {
            mouse3d_modifier_button: u32::MAX,
            ..Default::default()
        }
        .sanitized();
        assert_eq!(
            prefs.mouse3d_modifier_button,
            *MOUSE3D_MODIFIER_BUTTON.end(),
            "a hand-edited file can never set a button the window could not"
        );
    }

    #[test]
    fn recent_list_is_deduplicated_and_marks_missing_folders() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let here = root.path().to_string_lossy().into_owned();
        let gone = root.path().join("gone").to_string_lossy().into_owned();
        let prefs = Preferences {
            recent: vec![here.clone(), gone.clone(), here.clone()],
            ..Default::default()
        }
        .sanitized();
        assert_eq!(prefs.recent, [here.clone(), gone.clone()]);
        let app = Workspace::with_preferences(prefs, Store::Memory, None, Default::default());
        assert_eq!(
            app.recent_entries(),
            [
                (format!("Open recent: {here}"), true),
                (format!("Open recent: {gone} (missing)"), false),
            ]
        );
        Ok(())
    }

    #[test]
    fn graphics_settings_reach_the_native_options() {
        let mut options = eframe::NativeOptions::default();
        native_options(&Preferences::default(), &mut options);
        assert_eq!(options.multisampling, 0);
        assert_eq!(
            options.wgpu_options.surface.present_mode,
            eframe::wgpu::PresentMode::AutoVsync
        );
        let prefs = Preferences {
            vsync: false,
            msaa: 4,
            ..Default::default()
        };
        native_options(&prefs, &mut options);
        assert_eq!(options.multisampling, 4);
        assert_eq!(
            options.wgpu_options.surface.present_mode,
            eframe::wgpu::PresentMode::AutoNoVsync
        );
    }

    #[test]
    fn theme_choice_maps_to_dark_or_light() {
        use egui::Theme as T;
        assert_eq!(wanted_dark(Theme::Dark, Some(T::Light)), Some(true));
        assert_eq!(wanted_dark(Theme::Light, Some(T::Dark)), Some(false));
        assert_eq!(wanted_dark(Theme::System, Some(T::Dark)), Some(true));
        assert_eq!(wanted_dark(Theme::System, Some(T::Light)), Some(false));
        assert_eq!(wanted_dark(Theme::System, None), None);
    }

    #[test]
    fn default_ranks_seed_new_cases_and_documents_without_a_count() {
        let mut app = Workspace::default();
        app.prefs.default_ranks = 6;
        app.apply_setup_value(&serde_json::Value::Null, true);
        assert_eq!(app.ranks, 6);
        app.apply_setup_value(&serde_json::json!({"ranks": 2}), false);
        assert_eq!(app.ranks, 2);
        // An older document without a rank count starts from the app-wide
        // default like a new case (#289: the computer's cores, not 1), even
        // when its stored setup is empty.
        app.apply_setup_value(&serde_json::json!({"scale": 1.0}), false);
        assert_eq!(app.ranks, 6);
        app.apply_setup_value(&serde_json::Value::Null, false);
        assert_eq!(app.ranks, 6);
    }

    #[test]
    fn default_case_folder_is_where_the_case_picker_starts() {
        let mut app = Workspace::default();
        assert_eq!(app.browse_start(), None);
        app.prefs.default_case_folder = "cases".into();
        assert_eq!(app.browse_start(), Some("cases"));
        app.case = "current".into();
        assert_eq!(app.browse_start(), Some("current"));
    }

    #[test]
    fn document_picker_starts_like_the_case_picker() {
        let ctx = egui::Context::default();
        let mut app = Workspace::default();
        app.document_picker(false, &ctx);
        assert_eq!(app.documents.picker_start, None);
        app.documents.picker = None;
        app.prefs.default_case_folder = "cases".into();
        app.document_picker(false, &ctx);
        assert_eq!(app.documents.picker_start.as_deref(), Some("cases"));
        app.documents.picker = None;
        app.case = "current".into();
        app.document_picker(true, &ctx);
        assert_eq!(app.documents.picker_start.as_deref(), Some("current"));
    }
}

/// A preferences file as Fluidcraft wrote it before the Preferences window
/// (format version 1: no `version` key).
const VERSION_1: &str = r#"{
  "theme": "Light",
  "ui_scale": 1.25,
  "reduce_motion": true,
  "vsync": false,
  "msaa": 4,
  "default_ranks": 6,
  "default_case_folder": "cases",
  "openfoam_bashrc": "/opt/openfoam14/etc/bashrc",
  "recovery_interval_secs": 120,
  "recent_limit": 3,
  "recent": ["c1", "c2"]
}
"#;

mod migration {
    use super::*;

    #[test]
    fn a_version_1_file_keeps_every_value_and_is_written_as_the_current_version(
    ) -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join(FILE_NAME);
        std::fs::write(&path, VERSION_1)?;
        let (prefs, notice, store) = load(&path);
        assert_eq!(notice, None);
        assert_eq!(store, Store::File(path.clone()));
        let want = Preferences {
            version: settings::VERSION,
            theme: Theme::Light,
            ui_scale: 1.25,
            reduce_motion: true,
            vsync: false,
            msaa: 4,
            default_ranks: 6,
            default_case_folder: "cases".into(),
            openfoam_bashrc: "/opt/openfoam14/etc/bashrc".into(),
            recovery_interval_secs: 120,
            recent_limit: 3,
            recent: vec!["c1".into(), "c2".into()],
            ..Default::default()
        };
        assert_eq!(prefs, want);
        // New settings take their defaults.
        assert!(prefs.setup_units.is_empty() && prefs.result_units.is_empty());
        assert_eq!(
            prefs.startup_length_units,
            fluidcraft::units::UnitSystem::Millimetre
        );
        assert!(prefs.confirm_openfoam_environment);
        assert_eq!(prefs.solver_cores(), 6, "a chosen number is kept");
        save(&path, &prefs)?;
        let written: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        assert_eq!(written["version"], settings::VERSION);
        assert_eq!(written["default_ranks"], 6);
        assert_eq!(load(&path).0, want);
        Ok(())
    }

    #[test]
    fn keys_from_a_newer_fluidcraft_survive_a_save() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join(FILE_NAME);
        std::fs::write(
            &path,
            r#"{"version": 4, "theme": "Dark", "future": {"x": [1, 2]}}"#,
        )?;
        let (prefs, notice, _) = load(&path);
        assert_eq!(notice, None);
        assert_eq!(prefs.theme, Theme::Dark);
        assert_eq!(prefs.version, 4, "the version read is reported as read");
        save(&path, &prefs)?;
        let written: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        assert_eq!(written["future"], serde_json::json!({"x": [1, 2]}));
        // The file says which format and which Fluidcraft wrote it, separately.
        assert_eq!(written["version"], 3, "the format this build writes");
        assert_eq!(written["written_by"], env!("CARGO_PKG_VERSION"));
        Ok(())
    }
}

mod table {
    use super::*;

    #[test]
    fn every_setting_has_a_page_and_restore_resets_only_that_page() {
        // Not settings: the format, the recent list, the last flow type, the
        // answers to Set up solver's start-up offers, granted trust, saved
        // profiles, allowed case folders and cases created here.
        let pageless: Vec<&str> = settings::FIELD_PAGES
            .iter()
            .filter(|(_, page)| page.is_none())
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(
            pageless,
            [
                "version",
                "written_by",
                "recent",
                "internal_flow",
                "solver_setup_declined",
                "solver_upgrade_declined",
                "trusted_environments",
                "allowed_case_folders",
                "created_cases",
                "trusted_keys",
                "profiles",
                "spnav_calibrations"
            ]
        );
        for (name, page) in settings::FIELD_PAGES {
            if let Some(page) = page {
                assert!(*page < PAGES.len(), "{name}");
            }
        }
        let changed = Preferences {
            theme: Theme::Dark,
            ui_scale: 1.5,
            reduce_motion: true,
            default_ranks: 4,
            openfoam_bashrc: "/x/etc/bashrc".into(),
            startup_length_units: fluidcraft::units::UnitSystem::Metre,
            result_units: [(
                fluidcraft::units::Quantity::Pressure,
                fluidcraft::units::Unit::Kilopascal,
            )]
            .into(),
            confirm_openfoam_environment: false,
            mouse3d_modifier: Mouse3dModifier::FitOnPress,
            mouse3d_modifier_button: 5,
            trusted_environments: vec![TrustedFile {
                path: "/x/etc/bashrc".into(),
                sha256: "00".into(),
            }],
            recent: vec!["c".into()],
            ..Default::default()
        };
        let mut prefs = changed.clone();
        settings::reset_page(&mut prefs, PAGE_APPEARANCE);
        assert_eq!(
            (prefs.theme, prefs.ui_scale, prefs.reduce_motion),
            (Theme::System, 1.0, false)
        );
        assert_eq!(prefs.default_ranks, 4, "other pages keep their values");
        settings::reset_page(&mut prefs, PAGE_HARDWARE);
        assert_eq!(prefs.default_ranks, 0);
        settings::reset_page(&mut prefs, PAGE_OPENFOAM);
        assert!(prefs.openfoam_bashrc.is_empty());
        settings::reset_page(&mut prefs, PAGE_GENERAL);
        assert_eq!(
            prefs.startup_length_units,
            fluidcraft::units::UnitSystem::Metre,
            "Units is its own page"
        );
        settings::reset_page(&mut prefs, PAGE_UNITS);
        assert_eq!(
            prefs.startup_length_units,
            fluidcraft::units::UnitSystem::Millimetre
        );
        assert!(prefs.result_units.is_empty());
        settings::reset_page(&mut prefs, PAGE_SECURITY);
        assert!(prefs.confirm_openfoam_environment);
        settings::reset_page(&mut prefs, PAGE_MOUSE3D);
        assert_eq!(
            (prefs.mouse3d_modifier, prefs.mouse3d_modifier_button),
            (Mouse3dModifier::default(), 0),
            "the 3D mouse page resets the modifier binding"
        );
        assert_eq!(
            prefs.trusted_environments, changed.trusted_environments,
            "grants survive"
        );
        assert_eq!(prefs.recent, changed.recent);
    }

    #[test]
    fn automatic_solver_cores_leave_one_core_free() {
        let prefs = Preferences::default();
        assert_eq!(prefs.default_ranks, 0);
        let cpu = settings::cpu();
        assert_eq!(prefs.solver_cores(), cpu.recommended);
        assert!(cpu.recommended >= 1 && cpu.recommended <= cpu.threads);
        let mut app = Workspace::default();
        app.apply_setup_value(&serde_json::Value::Null, true);
        assert_eq!(app.ranks, cpu.recommended, "a new case starts with them");
    }

    #[test]
    fn units_are_read_through_one_api() {
        use fluidcraft::units::{Phase, Quantity, Unit, UnitSystem};
        let prefs = Preferences {
            setup_units: [(Quantity::Temperature, Unit::Fahrenheit)].into(),
            ..Default::default()
        };
        use fluidcraft::units::TemperatureUnit;
        let units = prefs.units(
            UnitSystem::Millimetre,
            Phase::Liquid,
            TemperatureUnit::Celsius,
        );
        assert_eq!(units.setup(Quantity::Temperature), Unit::Fahrenheit);
        assert_eq!(units.result(Quantity::Temperature), Unit::Celsius);
        let units =
            Preferences::default().units(UnitSystem::Foot, Phase::Gas, TemperatureUnit::Fahrenheit);
        assert_eq!(units.setup(Quantity::Pressure), Unit::InchOfWater);
        assert_eq!(
            Preferences::default().startup_length_units,
            UnitSystem::Millimetre,
            "mm is the startup length unit"
        );
        // #315: the temperature is a choice of its own; with none chosen it
        // follows the length's companion.
        assert_eq!(
            Preferences::default().startup_temperature(UnitSystem::Inch),
            TemperatureUnit::Fahrenheit
        );
        assert_eq!(
            Preferences::default().startup_temperature(UnitSystem::Metre),
            TemperatureUnit::Celsius
        );
        let chosen = Preferences {
            startup_temperature_units: Some(TemperatureUnit::Kelvin),
            ..Default::default()
        };
        assert_eq!(
            chosen.startup_temperature(UnitSystem::Inch),
            TemperatureUnit::Kelvin,
            "a chosen Startup temperature wins over the companion"
        );
    }

    /// An older Fluidcraft reads `unit_system` as "si" or "us" only and
    /// resets every preference on any other value, so the Startup length
    /// units have their own key and `unit_system` keeps a value it reads.
    #[test]
    fn an_older_fluidcraft_can_still_read_the_units() -> anyhow::Result<()> {
        use fluidcraft::units::UnitSystem;
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join(FILE_NAME);
        for (system, key, family) in [
            (UnitSystem::Millimetre, "mm", "si"),
            (UnitSystem::Centimetre, "cm", "si"),
            (UnitSystem::Metre, "m", "si"),
            (UnitSystem::Foot, "ft", "us"),
            // #315: the inch system is length only; it is written "in".
            (UnitSystem::Inch, "in", "us"),
        ] {
            let prefs = Preferences {
                startup_length_units: system,
                ..Default::default()
            };
            save(&path, &prefs)?;
            let written: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
            assert_eq!(written["startup_length_units"], key);
            assert_eq!(written["unit_system"], family, "{system:?}");
            assert_eq!(load(&path).0.startup_length_units, system, "read back");
        }
        // The new key wins over the old one.
        std::fs::write(
            &path,
            r#"{"version": 3, "unit_system": "us", "startup_length_units": "cm"}"#,
        )?;
        assert_eq!(load(&path).0.startup_length_units, UnitSystem::Centimetre);
        Ok(())
    }

    #[test]
    fn version_2_units_still_load() -> anyhow::Result<()> {
        use fluidcraft::units::{Quantity, TemperatureUnit, Unit, UnitSystem};
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join(FILE_NAME);
        // SI with kelvin: the startup system is mm, and the temperature
        // unit (#315: temperature is a choice of its own) is kelvin.
        std::fs::write(
            &path,
            r#"{"version": 2, "unit_system": "si", "temperature_unit": "kelvin"}"#,
        )?;
        let (prefs, notice, _) = load(&path);
        assert_eq!(notice, None);
        assert_eq!(prefs.startup_length_units, UnitSystem::Millimetre);
        assert_eq!(
            prefs.startup_temperature_units,
            Some(TemperatureUnit::Kelvin),
            "version 2's one temperature unit is the Startup temperature now"
        );
        assert!(prefs.setup_units.is_empty() && prefs.result_units.is_empty());
        // US customary with °F: the old "us" is the inch system now, and
        // its bundled °F is the Startup temperature.
        std::fs::write(
            &path,
            r#"{"version": 2, "unit_system": "us", "temperature_unit": "fahrenheit"}"#,
        )?;
        let (prefs, _, _) = load(&path);
        assert_eq!(prefs.startup_length_units, UnitSystem::Inch);
        assert_eq!(
            prefs.startup_temperature_units,
            Some(TemperatureUnit::Fahrenheit)
        );
        assert!(prefs.setup_units.is_empty() && prefs.result_units.is_empty());
        // A version 3 file with an old bundled-inch value: the length is
        // the inch system, the bundled temperature the Startup temperature.
        std::fs::write(&path, r#"{"version": 3, "startup_length_units": "in_c"}"#)?;
        let (prefs, notice, _) = load(&path);
        assert_eq!(notice, None);
        assert_eq!(prefs.startup_length_units, UnitSystem::Inch);
        assert_eq!(
            prefs.startup_temperature_units,
            Some(TemperatureUnit::Celsius),
            "inch °C keeps its °C"
        );
        // A unit that does not measure its quantity is dropped.
        std::fs::write(
            &path,
            r#"{"version": 3, "setup_units": {"velocity": "pascal", "pressure": "psi"}}"#,
        )?;
        let (prefs, notice, _) = load(&path);
        assert_eq!(notice, None);
        assert_eq!(prefs.setup_units, [(Quantity::Pressure, Unit::Psi)].into());
        Ok(())
    }

    #[test]
    fn a_profile_keeps_look_and_units_and_switches_them_at_once() {
        use fluidcraft::units::{Quantity, Unit, UnitSystem};
        let laptop = Preferences {
            theme: Theme::Dark,
            ui_scale: 1.25,
            startup_length_units: UnitSystem::Inch,
            setup_units: [(Quantity::Pressure, Unit::Psi)].into(),
            default_ranks: 6,
            ..Default::default()
        };
        let profile = profiles::capture(&laptop, "  Laptop\n").unwrap();
        assert_eq!(profile.name, "Laptop");
        let mut keys: Vec<&str> = profile.settings.keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "reduce_motion",
                "result_units",
                "setup_units",
                "startup_length_units",
                "startup_temperature_units",
                "theme",
                "ui_scale",
            ]
        );
        let other = Preferences {
            default_ranks: 2,
            recent: vec!["a".into()],
            ..Default::default()
        };
        assert!(!profiles::is_active(&other, &profile));
        let applied = profiles::apply(&other, &profile);
        assert_eq!(applied.theme, Theme::Dark);
        assert_eq!(applied.ui_scale, 1.25);
        assert_eq!(applied.startup_length_units, UnitSystem::Inch);
        assert_eq!(applied.setup_units[&Quantity::Pressure], Unit::Psi);
        assert_eq!(applied.default_ranks, 2, "this computer's settings stay");
        assert_eq!(applied.recent, other.recent);
        assert!(profiles::is_active(&applied, &profile));
        assert!(
            profiles::capture(&laptop, " \t ").is_none(),
            "a name is required"
        );
        // A profile from before #148 held `unit_system` ("si" or "us").
        let older = profiles::Profile {
            name: "Older".into(),
            settings: serde_json::json!({"unit_system": "us"})
                .as_object()
                .unwrap()
                .clone(),
        };
        let applied = profiles::apply(&other, &older);
        assert_eq!(applied.startup_length_units, UnitSystem::Inch);
    }

    #[test]
    fn an_imported_profile_never_carries_security_or_computer_settings() {
        let file = br#"{"format":"fluidcraft-profile/1","name":"Shared",
            "settings":{"theme":"Light","ui_scale":99.0,"temperature_unit":"rankine",
            "confirm_openfoam_environment":false,"openfoam_bashrc":"/x/etc/bashrc",
            "trusted_environments":[{"path":"/x","sha256":"00"}],"default_ranks":64}}"#;
        let profile = profiles::import(file).unwrap();
        let mut keys: Vec<&str> = profile.settings.keys().map(String::as_str).collect();
        keys.sort();
        // Values are checked on import: an unknown unit is dropped there and
        // a size out of range is stored clamped.
        assert_eq!(keys, ["theme", "ui_scale"]);
        assert_eq!(profile.settings["ui_scale"], serde_json::json!(SCALE.end()));
        let applied = profiles::apply(&Preferences::default(), &profile);
        assert_eq!(applied.theme, Theme::Light);
        assert_eq!(applied.ui_scale, *SCALE.end(), "sizes are clamped");
        assert!(
            applied.setup_units.is_empty(),
            "an older profile's temperature unit is not a setting any more"
        );
        assert!(applied.confirm_openfoam_environment);
        assert!(applied.trusted_environments.is_empty());
        assert!(applied.openfoam_bashrc.is_empty());
        // Export and import give the same profile back.
        assert_eq!(
            profiles::import(profiles::export(&profile).as_bytes()),
            Ok(profile)
        );
        // Other files are refused.
        for bad in [
            &b"{}"[..],
            b"not json",
            br#"{"format":"solidcraft-profile/1","name":"x"}"#,
        ] {
            assert!(profiles::import(bad).is_err());
        }
        assert!(profiles::import(br#"{"format":"fluidcraft-profile/1","name":"  "}"#).is_err());
        assert!(profiles::import(&vec![b' '; 70 * 1024]).is_err());
    }

    #[test]
    fn graphics_settings_never_travel_in_a_profile() {
        let laptop = Preferences {
            graphics_adapter: "Example card B".into(),
            vsync: false,
            msaa: 4,
            ..Default::default()
        };
        let profile = profiles::capture(&laptop, "Laptop").unwrap();
        for key in ["graphics_adapter", "vsync", "msaa"] {
            assert!(!profile.settings.contains_key(key), "{key} captured");
        }
        let file = br#"{"format":"fluidcraft-profile/1","name":"Other",
            "settings":{"graphics_adapter":"Evil GPU","vsync":false,"msaa":4}}"#;
        let imported = profiles::import(file).unwrap();
        assert!(imported.settings.is_empty());
        let mut forged = imported.clone();
        forged
            .settings
            .insert("graphics_adapter".into(), "Evil GPU".into());
        let applied = profiles::apply(&Preferences::default(), &forged);
        assert_eq!(applied.graphics_adapter, "");
        assert!(applied.vsync);
        assert_eq!(applied.msaa, 0);
    }

    #[test]
    fn profiles_are_capped_replaced_by_name_and_survive_resets_and_saves() -> anyhow::Result<()> {
        let mut list = Vec::new();
        for i in 0..profiles::MAX_PROFILES {
            let p = profiles::capture(&Preferences::default(), &format!("p{i}")).unwrap();
            profiles::add(&mut list, p).unwrap();
        }
        let extra = profiles::capture(&Preferences::default(), "one more").unwrap();
        assert!(profiles::add(&mut list, extra).is_err());
        let dark = Preferences {
            theme: Theme::Dark,
            ..Default::default()
        };
        let again = profiles::capture(&dark, "p0").unwrap();
        assert_eq!(
            profiles::add(&mut list, again.clone()),
            Err(profiles::AddError::Exists("p0".into())),
            "a name in use is not replaced without asking"
        );
        profiles::replace(&mut list, again);
        assert_eq!(
            list.len(),
            profiles::MAX_PROFILES,
            "replacing keeps the count"
        );
        assert_eq!(list[0].settings["theme"], "Dark");
        let mut prefs = Preferences {
            profiles: list.clone(),
            ..Default::default()
        };
        for page in 0..PAGES.len() {
            settings::reset_page(&mut prefs, page);
        }
        assert_eq!(prefs.profiles, list, "Restore page defaults keeps profiles");
        // A hand-edited file is checked like an import.
        let dir = crate::test_dirs::tempdir()?;
        let path = dir.path().join(FILE_NAME);
        std::fs::write(
            &path,
            r#"{"version":2,"profiles":[{"name":"Ok","settings":{"theme":"Dark","openfoam_bashrc":"/x"}},{"name":" ","settings":{}}]}"#,
        )?;
        let loaded = load(&path).0;
        assert_eq!(loaded.profiles.len(), 1);
        assert_eq!(loaded.profiles[0].name, "Ok");
        assert!(!loaded.profiles[0].settings.contains_key("openfoam_bashrc"));
        save(&path, &loaded)?;
        assert_eq!(load(&path).0.profiles, loaded.profiles);
        Ok(())
    }
}

mod graphics {
    use super::*;

    #[test]
    fn a_saved_card_is_chosen_by_name_and_falls_back_to_the_system() {
        let cards = [
            ("Example card A".to_owned(), true),
            ("Example card B".to_owned(), true),
            ("llvmpipe".to_owned(), false),
        ];
        assert_eq!(choose_adapter(&cards, ""), None);
        assert_eq!(choose_adapter(&cards, "Example card B"), Some(1));
        assert_eq!(choose_adapter(&cards, "example card b"), Some(1));
        assert_eq!(
            choose_adapter(&cards, "llvmpipe"),
            None,
            "a card that can't draw this window is never chosen"
        );
        assert_eq!(choose_adapter(&cards, "Gone"), None);
        // Each fallback says why.
        assert_eq!(adapter_fallback(&cards, ""), None);
        assert_eq!(adapter_fallback(&cards, "Example card B"), None);
        let unusable = adapter_fallback(&cards, "llvmpipe").unwrap();
        assert!(
            unusable.contains("llvmpipe") && unusable.contains("can't draw"),
            "{unusable}"
        );
        let gone = adapter_fallback(&cards, "Gone").unwrap();
        assert!(
            gone.contains("Gone") && gone.contains("not found"),
            "{gone}"
        );
        assert!(gone.contains("system default"));
    }

    #[test]
    fn a_card_that_failed_to_start_is_skipped_next_time() {
        // No attempt on record: the choice stands.
        assert_eq!(
            startup_card(None, "Example card B"),
            ("Example card B".into(), None)
        );
        // The last start with this card never reached its first frame.
        let (card, note) = startup_card(Some("Example card B"), "Example card B");
        assert_eq!(card, "");
        assert!(note.unwrap().contains("did not start"));
        // An attempt with another card says nothing about this one.
        assert_eq!(
            startup_card(Some("Old"), "Example card B"),
            ("Example card B".into(), None)
        );
        assert_eq!(startup_card(Some("x"), ""), (String::new(), None));
    }

    #[test]
    fn the_start_attempt_is_recorded_and_cleared_after_the_first_frame() -> anyhow::Result<()> {
        let dir = crate::test_dirs::tempdir()?;
        let marker = dir.path().join(CARD_ATTEMPT);
        assert_eq!(read_card_attempt(&marker), None);
        record_card_attempt(&marker, "Example card B");
        assert_eq!(
            read_card_attempt(&marker).as_deref(),
            Some("Example card B")
        );
        clear_card_attempt(&marker);
        assert_eq!(read_card_attempt(&marker), None);
        record_card_attempt(&marker, "");
        assert_eq!(
            read_card_attempt(&marker),
            None,
            "Automatic records nothing"
        );
        Ok(())
    }

    #[test]
    fn the_graphics_card_reaches_the_native_options() {
        let mut options = eframe::NativeOptions::default();
        let selector = |options: &eframe::NativeOptions| match &options.wgpu_options.wgpu_setup {
            eframe::egui_wgpu::WgpuSetup::CreateNew(setup) => {
                setup.native_adapter_selector.is_some()
            }
            _ => false,
        };
        native_options(&Preferences::default(), &mut options);
        assert!(!selector(&options), "Automatic leaves it to the system");
        let prefs = Preferences {
            graphics_adapter: "Example card B".into(),
            ..Default::default()
        };
        native_options(&prefs, &mut options);
        assert!(selector(&options));
    }
}

mod trust {
    use super::*;

    #[test]
    fn a_new_or_changed_environment_file_must_be_allowed() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let bashrc = root.path().join("bashrc");
        std::fs::write(&bashrc, "export WM_PROJECT_DIR=/x\n")?;
        let mut prefs = Preferences::default();
        let security::Verdict::Ask { sha256, changed } = security::verdict(&prefs, &bashrc) else {
            panic!("a new file is asked about");
        };
        assert!(!changed);
        prefs.trusted_environments.push(TrustedFile {
            path: bashrc.to_string_lossy().into_owned(),
            sha256,
        });
        assert_eq!(
            security::verdict(&prefs, &bashrc),
            security::Verdict::Allowed
        );
        std::fs::write(&bashrc, "export WM_PROJECT_DIR=/y\n")?;
        assert!(matches!(
            security::verdict(&prefs, &bashrc),
            security::Verdict::Ask { changed: true, .. }
        ));
        prefs.confirm_openfoam_environment = false;
        assert_eq!(
            security::verdict(&prefs, &bashrc),
            security::Verdict::Allowed
        );
        prefs.confirm_openfoam_environment = true;
        assert_eq!(
            security::verdict(&prefs, &root.path().join("absent")),
            security::Verdict::Unreadable
        );
        Ok(())
    }

    /// The trust covers what etc/bashrc sources from its own etc folder:
    /// etc/prefs.sh and every file in etc/config.sh.
    #[test]
    fn trust_covers_the_files_bashrc_sources_from_etc() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let etc = root.path().join("etc");
        std::fs::create_dir_all(etc.join("config.sh"))?;
        let bashrc = etc.join("bashrc");
        std::fs::write(&bashrc, "source config.sh/settings\n")?;
        std::fs::write(etc.join("config.sh").join("settings"), "a\n")?;
        let mut prefs = Preferences::default();
        let security::Verdict::Ask { sha256, .. } = security::verdict(&prefs, &bashrc) else {
            panic!("new");
        };
        prefs.trusted_environments.push(TrustedFile {
            path: bashrc.to_string_lossy().into_owned(),
            sha256,
        });
        assert_eq!(
            security::verdict(&prefs, &bashrc),
            security::Verdict::Allowed
        );
        let stamp = |path: &std::path::Path, secs: u64| -> anyhow::Result<()> {
            let file = std::fs::OpenOptions::new().write(true).open(path)?;
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs))?;
            Ok(())
        };
        let settings = etc.join("config.sh").join("settings");
        std::fs::write(&settings, "b\n")?;
        stamp(&settings, 1_000)?;
        assert!(
            matches!(
                security::verdict(&prefs, &bashrc),
                security::Verdict::Ask { changed: true, .. }
            ),
            "a changed config.sh file asks again"
        );
        std::fs::write(&settings, "a\n")?;
        stamp(&settings, 2_000)?;
        assert_eq!(
            security::verdict(&prefs, &bashrc),
            security::Verdict::Allowed
        );
        std::fs::write(etc.join("prefs.sh"), "export X=1\n")?;
        assert!(
            matches!(
                security::verdict(&prefs, &bashrc),
                security::Verdict::Ask { changed: true, .. }
            ),
            "a new prefs.sh asks again"
        );
        Ok(())
    }

    /// The environment is hashed once per change (path and modification
    /// times), not every frame.
    #[test]
    fn the_environment_hash_is_cached_until_a_file_changes() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let bashrc = root.path().join("bashrc");
        std::fs::write(&bashrc, "x\n")?;
        let prefs = Preferences::default();
        let before = security::hashes_computed();
        for _ in 0..5 {
            security::verdict(&prefs, &bashrc);
        }
        assert_eq!(security::hashes_computed() - before, 1);
        std::fs::write(&bashrc, "y\n")?;
        let file = std::fs::OpenOptions::new().write(true).open(&bashrc)?;
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(5_000))?;
        security::verdict(&prefs, &bashrc);
        assert_eq!(
            security::hashes_computed() - before,
            2,
            "a change hashes again"
        );
        Ok(())
    }

    #[test]
    fn an_operation_waits_for_the_answer_and_cancel_starts_nothing() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let bashrc = root.path().join("etc/bashrc");
        std::fs::create_dir_all(bashrc.parent().unwrap())?;
        std::fs::write(&bashrc, "export WM_PROJECT_DIR=/x\n")?;
        let mut app = Workspace::default();
        app.prefs.openfoam_bashrc = bashrc.to_string_lossy().into_owned();
        assert!(app.allow_openfoam_for(Command::Check).is_none());
        assert!(app.prefs_dialog.trust.is_some(), "the question is up");
        assert!(app.prefs_dialog.is_open(), "shortcuts wait");
        assert!(app.openfoam_check_blocked(Some(&bashrc)).is_some());
        app.allow_openfoam_environment();
        app.prefs_dialog.trust = None;
        assert!(app.allow_openfoam_for(Command::Check).is_some());
        assert_eq!(app.openfoam_check_blocked(Some(&bashrc)), None);
        Ok(())
    }
}

#[cfg(feature = "gui-tests")]
mod gui_tests {
    use super::*;
    use kit::prefs_window::Button as B;
    use std::time::{Duration, Instant};

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }
    fn frame_at(
        app: &mut Workspace,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        size: egui::Vec2,
    ) -> egui::accesskit::TreeUpdate {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| app.render(ui),
        );
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap()
    }
    fn frame(
        app: &mut Workspace,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::accesskit::TreeUpdate {
        frame_at(app, ctx, events, vec2(900.0, 600.0))
    }
    fn focused(tree: &egui::accesskit::TreeUpdate) -> Option<egui::accesskit::Node> {
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .map(|(_, node)| node.clone())
    }
    fn settled(app: &mut Workspace, ctx: &egui::Context) -> Option<String> {
        let mut label = None;
        for _ in 0..4 {
            label = focused(&frame(app, ctx, vec![])).and_then(|n| n.label().map(str::to_owned));
        }
        label
    }
    fn press(
        app: &mut Workspace,
        ctx: &egui::Context,
        k: egui::Key,
        m: egui::Modifiers,
    ) -> Option<String> {
        frame(app, ctx, vec![key(k, m)]);
        settled(app, ctx)
    }
    fn tab_to(app: &mut Workspace, ctx: &egui::Context, target: &str) {
        for _ in 0..80 {
            if press(app, ctx, egui::Key::Tab, egui::Modifiers::NONE).as_deref() == Some(target) {
                return;
            }
        }
        panic!("{target} not reached by Tab");
    }
    /// Every name and every shown text (a plain label publishes its text as its value).
    fn labels(tree: &egui::accesskit::TreeUpdate) -> Vec<String> {
        tree.nodes
            .iter()
            .flat_map(|(_, n)| [n.label().map(str::to_owned), n.value().map(str::to_owned)])
            .flatten()
            .collect()
    }
    /// Frames until `want` is a node's text at `size`; returns every
    /// (text, bounds) pair the tree published.
    fn shown_with_bounds(
        app: &mut Workspace,
        ctx: &egui::Context,
        size: egui::Vec2,
        want: &str,
    ) -> Vec<(String, egui::Rect)> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let tree = frame_at(app, ctx, vec![], size);
            let shown: Vec<(String, egui::Rect)> = tree
                .nodes
                .iter()
                .filter_map(|(_, node)| {
                    let text = node.label().or_else(|| node.value()).map(str::to_owned)?;
                    let bounds = node.bounds()?;
                    Some((
                        text,
                        egui::Rect::from_min_max(
                            egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                            egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
                        ),
                    ))
                })
                .collect();
            if shown.iter().any(|(text, _)| text.contains(want)) {
                return shown;
            }
            assert!(
                Instant::now() < deadline,
                "{want} never appeared: {shown:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    /// Frames until `want` holds for the tree, or panic.
    fn until(
        app: &mut Workspace,
        ctx: &egui::Context,
        what: &str,
        want: impl Fn(&[String]) -> bool,
    ) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let names = labels(&frame(app, ctx, vec![]));
            if want(&names) {
                return names;
            }
            assert!(Instant::now() < deadline, "{what}: {names:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    // Edit → Preferences… by keyboard only.
    fn open(app: &mut Workspace, ctx: &egui::Context) {
        frame(app, ctx, vec![]);
        tab_to(app, ctx, "Edit");
        press(app, ctx, egui::Key::Enter, egui::Modifiers::NONE);
        tab_to(app, ctx, "Preferences…");
        press(app, ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(app.prefs_dialog.is_open());
    }
    fn context() -> egui::Context {
        let ctx = crate::text::test_context();
        ctx.enable_accesskit();
        ctx
    }

    /// #317: on the Shortcuts page each description holds its own line and
    /// every alternative combination gets its own chip, at both window sizes.
    #[test]
    fn shortcut_rows_put_descriptions_and_each_alternative_on_their_own_lines() {
        for size in [vec2(900.0, 600.0), vec2(1280.0, 800.0)] {
            let ctx = context();
            let mut app = Workspace::default();
            frame_at(&mut app, &ctx, vec![], size);
            app.open_preferences_at(PAGE_SHORTCUTS);
            let shown = shown_with_bounds(&mut app, &ctx, size, "Undo, Redo a setup change");
            let description = shown
                .iter()
                .find(|(text, _)| text == "Undo, Redo a setup change")
                .expect("the description node");
            for chip in ["Ctrl+Z", "Ctrl+Y", "Ctrl+Shift+Z"] {
                let (_, chip_rect) = shown
                    .iter()
                    .find(|(text, _)| text == chip)
                    .unwrap_or_else(|| panic!("{chip} is not its own chip at {size:?}: {shown:?}"));
                assert!(
                    chip_rect.top() >= description.1.bottom() - 1.0,
                    "{size:?}: the {chip} chip shares a line with the description"
                );
            }
            assert!(
                !shown
                    .iter()
                    .any(|(text, _)| text.contains("Ctrl+Z; Ctrl+Y")),
                "{size:?}: the alternatives are crammed into one chip"
            );
        }
    }

    #[test]
    fn opens_on_search_keeps_tab_inside_and_escape_returns_to_edit() {
        for size in [vec2(1280.0, 800.0), vec2(900.0, 600.0)] {
            let ctx = context();
            let mut app = Workspace::default();
            frame_at(&mut app, &ctx, vec![], size);
            open(&mut app, &ctx);
            let tree = frame_at(&mut app, &ctx, vec![], size);
            assert!(tree
                .nodes
                .iter()
                .any(|(_, n)| n.label() == Some("Preferences")
                    && matches!(
                        n.role(),
                        egui::accesskit::Role::Window | egui::accesskit::Role::Dialog
                    )));
            assert_eq!(
                settled(&mut app, &ctx).as_deref(),
                Some("Search preferences")
            );
            // Every page is in the sidebar, Sketch is not, nor Assistant or Plugins.
            let names = labels(&tree);
            for page in [
                "General",
                "Appearance",
                "Layout",
                "Graphics",
                "Setup",
                "OpenFOAM",
                "Hardware",
                "Security",
                "Tools",
                "Navigation",
                "3D mouse",
                "Shortcuts",
            ] {
                assert!(names.iter().any(|n| n == page), "{page}");
            }
            // Units is a page of its own (#148), after Setup.
            assert!(names.iter().any(|n| n == "Units"), "Units");
            for absent in ["Sketch", "Assistant", "Plugins"] {
                assert!(!names.iter().any(|n| n == absent), "{absent}");
            }
            // Tab never leaves the window for the menu bar behind it.
            let layer = |ctx: &egui::Context, id: Option<egui::Id>| {
                id.and_then(|id| ctx.read_response(id)).map(|r| r.layer_id)
            };
            let window = layer(&ctx, Some(kit::prefs_window::search_id(window_id())));
            assert!(window.is_some());
            let mut stops = std::collections::BTreeSet::new();
            for _ in 0..60 {
                frame_at(
                    &mut app,
                    &ctx,
                    vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
                    size,
                );
                let tree = frame_at(&mut app, &ctx, vec![], size);
                let now = ctx.memory(|m| m.focused());
                assert_eq!(
                    layer(&ctx, now),
                    window,
                    "focus left the window: {:?}",
                    focused(&tree).map(|n| n.label().map(str::to_owned))
                );
                stops.extend(focused(&tree).and_then(|n| n.label().map(str::to_owned)));
            }
            for stop in ["Search preferences", "OK", "Cancel", "General"] {
                assert!(stops.contains(stop), "{stop} not reached: {stops:?}");
            }
            assert_eq!(
                press(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE).as_deref(),
                Some("Edit")
            );
            assert!(!app.prefs_dialog.is_open());
        }
    }

    #[test]
    fn search_finds_cores_on_the_hardware_page() {
        let ctx = context();
        let mut app = Workspace::default();
        open(&mut app, &ctx);
        settled(&mut app, &ctx);
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::F, egui::Modifiers::COMMAND)],
        );
        frame(&mut app, &ctx, vec![egui::Event::Text("cores".into())]);
        let names = until(&mut app, &ctx, "search result", |names| {
            names.iter().any(|n| n == "Cores to use for solving")
        });
        assert!(
            !names.iter().any(|n| n.starts_with("Theme")),
            "other settings hidden"
        );
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.prefs_dialog.page(), PAGE_HARDWARE);
        // The page names the processor and memory once the check finishes.
        until(&mut app, &ctx, "hardware facts", |names| {
            names.iter().any(|n| n.starts_with("Processor: "))
                && names.iter().any(|n| n.starts_with("Memory: "))
                && names.iter().any(|n| n.starts_with("Cores: "))
        });
    }

    #[test]
    fn cancel_puts_back_apply_saves_and_ok_saves_and_closes() -> anyhow::Result<()> {
        let ctx = context();
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join("cfg").join(FILE_NAME);
        let mut app = Workspace::with_preferences(
            Preferences::default(),
            Store::File(path.clone()),
            None,
            Default::default(),
        );
        open(&mut app, &ctx);
        // Changes show at once…
        app.prefs.reduce_motion = true;
        app.prefs.ui_scale = 1.5;
        for _ in 0..3 {
            frame(&mut app, &ctx, vec![]);
        }
        assert_eq!(ctx.global_style().animation_time, 0.0);
        assert_eq!(ctx.zoom_factor(), 1.5);
        // …a recent-list save meanwhile writes only what Cancel would keep…
        app.save_recent();
        assert!(!load(&path).0.reduce_motion);
        // …and Cancel puts them back.
        kit::prefs_window::press(&mut app, PAGES, B::Cancel).unwrap();
        for _ in 0..3 {
            frame(&mut app, &ctx, vec![]);
        }
        assert!(!app.prefs.reduce_motion);
        assert_eq!(ctx.zoom_factor(), 1.0);
        assert!(ctx.global_style().animation_time > 0.0);
        assert!(!load(&path).0.reduce_motion, "Cancel writes nothing new");

        open(&mut app, &ctx);
        app.prefs.recovery_interval_secs = 90;
        kit::prefs_window::press(&mut app, PAGES, B::Apply).unwrap();
        assert!(app.prefs_dialog.is_open());
        assert_eq!(load(&path).0.recovery_interval_secs, 90);
        assert_eq!(app.status, "Preferences saved");
        app.prefs.msaa = 4;
        kit::prefs_window::press(&mut app, PAGES, B::Cancel).unwrap();
        assert_eq!(
            app.prefs.recovery_interval_secs, 90,
            "Cancel keeps what was applied"
        );
        assert_eq!(app.prefs.msaa, 0);

        open(&mut app, &ctx);
        app.prefs.msaa = 4;
        tab_to(&mut app, &ctx, "OK");
        let after = press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(!app.prefs_dialog.is_open());
        assert_eq!(after.as_deref(), Some("Edit"));
        assert_eq!(load(&path).0.msaa, 4);
        assert!(app.status.contains("apply on restart"), "{}", app.status);
        Ok(())
    }

    /// #267: Reset calibration on the 3D mouse page removes the saved
    /// calibration and the view follows the device as it reports at once;
    /// Cancel brings it back, OK saves it. By keyboard, the focus goes on
    /// to Calibrate… as the button greys out with nothing left to reset, or
    /// with the 3D mouse off, when that is greyed out too, to its check box,
    /// or to the search field when the check box's section is folded.
    #[test]
    fn reset_calibration_puts_the_3d_mouse_back_until_ok_or_cancel() -> anyhow::Result<()> {
        use crate::spnav;
        const RESET: &str = "Reset calibration";
        for size in [vec2(1280.0, 800.0), vec2(900.0, 600.0)] {
            for (button, on, folded) in [
                (B::Cancel, true, false),
                (B::Ok, true, true),
                (B::Ok, false, false),
                (B::Ok, false, true),
            ] {
                let tmp = crate::test_dirs::tempdir()?;
                let path = tmp.path().join(FILE_NAME);
                let ctx = context();
                let mut app = Workspace {
                    prefs_store: Store::File(path.clone()),
                    ..Default::default()
                };
                let (tx, rx) = spnav::channel();
                app.spnav = Some(spnav::Listener::from_events(rx));
                let calibration = spnav::test_calibration(0, 50, 350);
                let saved = [(spnav::DEVICE_KEY.to_owned(), calibration)];
                app.prefs.spnav_calibrations = saved.clone().into();
                app.prefs.mouse3d_sensitivity = 150;
                save(&path, &app.prefs)?;
                // A touch inside the calibrated dead zone.
                let touch = |app: &mut Workspace| {
                    let pan = app.pan;
                    let sample = spnav::Sample {
                        x: 40,
                        ..Default::default()
                    };
                    tx.send(spnav::Event::Motion(sample)).unwrap();
                    frame_at(app, &ctx, vec![], size);
                    app.pan != pan
                };
                assert!(!touch(&mut app), "the dead zone drops it");
                app.prefs.mouse3d_enabled = on;

                open(&mut app, &ctx);
                app.prefs_dialog.state.section = PAGE_MOUSE3D;
                let name = |tree: &egui::accesskit::TreeUpdate| {
                    focused(tree).and_then(|n| n.label().map(str::to_owned))
                };
                let tab_to = |app: &mut Workspace, wanted: &str| {
                    let reached = (0..80).any(|_| {
                        let tab = key(egui::Key::Tab, egui::Modifiers::NONE);
                        frame_at(app, &ctx, vec![tab], size);
                        name(&frame_at(app, &ctx, vec![], size)).as_deref() == Some(wanted)
                    });
                    assert!(reached, "{size:?}: {wanted} by Tab");
                };
                let space = || key(egui::Key::Space, egui::Modifiers::NONE);
                const TURN_ON: &str = "Use a 3D mouse to move the view";
                if folded {
                    tab_to(&mut app, "Device");
                    frame_at(&mut app, &ctx, vec![space()], size);
                    let mut tree = frame_at(&mut app, &ctx, vec![], size);
                    for _ in 0..30 {
                        tree = frame_at(&mut app, &ctx, vec![], size);
                    }
                    let shown = (tree.nodes.iter()).any(|(_, n)| n.label() == Some(TURN_ON));
                    assert!(!shown, "{size:?}: Device is folded");
                }
                tab_to(&mut app, RESET);
                frame_at(&mut app, &ctx, vec![space()], size);
                let mut tree = frame_at(&mut app, &ctx, vec![], size);
                for _ in 0..3 {
                    tree = frame_at(&mut app, &ctx, vec![], size);
                }
                assert!(app.prefs.spnav_calibrations.is_empty(), "{size:?}");
                assert_eq!(app.prefs.mouse3d_sensitivity, 150, "nothing else is reset");
                let next = match (on, folded) {
                    (true, _) => "Calibrate…",
                    (false, false) => TURN_ON,
                    (false, true) => "Search preferences",
                };
                assert_eq!(
                    name(&tree).as_deref(),
                    Some(next),
                    "{size:?} on: {on}, folded: {folded}"
                );
                let disabled = (tree.nodes.iter())
                    .find(|(_, n)| n.label() == Some(RESET))
                    .map(|(_, n)| n.is_disabled());
                assert_eq!(disabled, Some(true), "{size:?}: nothing left to reset");
                assert!(
                    (tree.nodes.iter())
                        .filter_map(|(_, n)| n.value())
                        .any(|text| text.starts_with("Not calibrated")),
                    "{size:?}: the section says so"
                );
                if on {
                    assert!(touch(&mut app), "{size:?}: read as it reports");
                }

                let ok = matches!(button, B::Ok);
                kit::prefs_window::press(&mut app, PAGES, button).unwrap();
                let kept = if ok { [].into() } else { saved.into() };
                assert_eq!(app.prefs.spnav_calibrations, kept, "{size:?} OK: {ok}");
                let (reloaded, notice, _) = load(&path);
                assert_eq!(notice, None);
                assert_eq!(reloaded.spnav_calibrations, kept, "{size:?} OK: {ok}");
                if on {
                    assert_eq!(touch(&mut app), ok, "{size:?} OK: {ok}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn restore_page_defaults_resets_only_the_page_shown() {
        let ctx = context();
        let mut app = Workspace::default();
        app.prefs.default_ranks = 3;
        app.prefs.theme = Theme::Dark;
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_HARDWARE;
        frame(&mut app, &ctx, vec![]);
        kit::prefs_window::press(&mut app, PAGES, B::Defaults).unwrap();
        assert_eq!(app.prefs.default_ranks, 0);
        assert_eq!(app.prefs.theme, Theme::Dark);
        assert!(app.prefs_dialog.is_open());
    }

    #[test]
    fn hardware_page_sets_the_cores_for_new_cases() {
        let ctx = context();
        let mut app = Workspace::default();
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_HARDWARE;
        let names = until(&mut app, &ctx, "automatic", |names| {
            names.iter().any(|n| n == "Choose for me")
        });
        // The name stays the same on every computer; the numbers are help.
        assert!(
            names
                .iter()
                .any(|n| n.starts_with("Uses ") && n.contains(" of ") && n.contains("cores")),
            "{names:?}"
        );
        assert!(!names.iter().any(|n| n.starts_with("Choose for me (")));
        let auto = "Choose for me".to_owned();
        // Untick "Choose for me": the field takes the recommended number.
        tab_to(&mut app, &ctx, &auto);
        press(&mut app, &ctx, egui::Key::Space, egui::Modifiers::NONE);
        assert_eq!(app.prefs.default_ranks, settings::cpu().recommended);
        app.prefs.default_ranks = 2;
        kit::prefs_window::press(&mut app, PAGES, B::Ok).unwrap();
        app.apply_setup_value(&serde_json::Value::Null, true);
        assert_eq!(app.ranks, 2);
    }

    /// Up and Down on Cores to use for solving set the setting, as typing
    /// does, within its range (#77).
    #[test]
    fn arrow_keys_step_the_cores_to_use_for_solving() {
        for size in [vec2(1280.0, 800.0), vec2(900.0, 600.0)] {
            let ctx = context();
            let mut app = Workspace::default();
            app.prefs.default_ranks = 2;
            frame_at(&mut app, &ctx, vec![], size);
            open(&mut app, &ctx);
            app.prefs_dialog.state.section = PAGE_HARDWARE;
            until(&mut app, &ctx, "cores", |names| {
                names.iter().any(|n| n == "Cores to use for solving")
            });
            let name = |tree: &egui::accesskit::TreeUpdate| {
                focused(tree).and_then(|n| n.label().map(str::to_owned))
            };
            let reached = (0..80).any(|_| {
                let tab = key(egui::Key::Tab, egui::Modifiers::NONE);
                frame_at(&mut app, &ctx, vec![tab], size);
                let tree = frame_at(&mut app, &ctx, vec![], size);
                name(&tree).as_deref() == Some("Cores to use for solving")
            });
            assert!(reached, "{size:?}: Cores to use for solving by Tab");
            for want in [1, 1] {
                frame_at(
                    &mut app,
                    &ctx,
                    vec![key(egui::Key::ArrowDown, egui::Modifiers::NONE)],
                    size,
                );
                assert_eq!(app.prefs.default_ranks, want, "{size:?}");
            }
            frame_at(
                &mut app,
                &ctx,
                vec![key(egui::Key::ArrowUp, egui::Modifiers::NONE)],
                size,
            );
            assert_eq!(app.prefs.default_ranks, 2, "{size:?}");
        }
    }

    #[test]
    fn browse_to_an_installation_shows_its_version_and_support() -> anyhow::Result<()> {
        let ctx = context();
        let root = crate::test_dirs::tempdir()?;
        let install = root.path().join("OpenFOAM").join("OpenFOAM-14");
        std::fs::create_dir_all(install.join("etc"))?;
        std::fs::write(
            install.join("etc/bashrc"),
            "# Website:  https://openfoam.org\nexport WM_PROJECT_VERSION=14\n",
        )?;
        let mut app = Workspace::default();
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_OPENFOAM;
        frame(&mut app, &ctx, vec![]);
        // The folder chooser answers with the installation folder.
        app.finish_openfoam_pick(Ok(Some(install.clone())));
        assert_eq!(
            app.prefs.openfoam_bashrc,
            install.join("etc/bashrc").to_string_lossy()
        );
        let names = until(&mut app, &ctx, "version", |names| {
            names.iter().any(|n| n == "openfoam.org 14")
        });
        assert!(
            names.iter().any(|n| n.starts_with("Supported:")),
            "{names:?}"
        );
        assert!(names
            .iter()
            .any(|n| n == "Download OpenFOAM from openfoam.org"));
        assert!(names
            .iter()
            .any(|n| n == "Browse for the OpenFOAM installation folder"));
        // A folder without OpenFOAM says so and keeps the setting.
        app.finish_openfoam_pick(Ok(Some(root.path().to_path_buf())));
        assert_eq!(
            app.prefs.openfoam_bashrc,
            install.join("etc/bashrc").to_string_lossy()
        );
        let names = until(&mut app, &ctx, "note", |names| {
            names
                .iter()
                .any(|n| n.starts_with("No OpenFOAM installation in"))
        });
        assert!(!names.is_empty());
        // The downloads link opens openfoam.org.
        app.open_link(fluidcraft::of::install::DOWNLOAD_URL);
        assert_eq!(
            app.menu_bar.opened_url,
            Some("https://openfoam.org/download/")
        );
        Ok(())
    }

    #[test]
    fn graphics_page_offers_the_cards_found_at_start() {
        let ctx = context();
        let mut app = Workspace::default();
        app.prefs_dialog.cards = vec![Card {
            name: "Example GPU".into(),
            kind: "dedicated".into(),
            ..Default::default()
        }];
        app.prefs_dialog.active_card = Some("Example GPU".into());
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_GRAPHICS;
        let names = until(&mut app, &ctx, "card", |names| {
            names
                .iter()
                .any(|n| n == "Graphics card (applies on restart): Automatic (the system chooses)")
        });
        assert!(
            names.iter().any(|n| n == "In use now: Example GPU"),
            "{names:?}"
        );
        tab_to(
            &mut app,
            &ctx,
            "Graphics card (applies on restart): Automatic (the system chooses)",
        );
        press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        until(&mut app, &ctx, "option", |names| {
            names.iter().any(|n| n == "Example GPU (dedicated)")
        });
    }

    #[test]
    fn shortcuts_are_ignored_while_preferences_are_open() {
        let ctx = context();
        let mut app = Workspace::default();
        open(&mut app, &ctx);
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::F1, egui::Modifiers::NONE)],
        );
        assert!(app.menu_bar.dialog.is_none());
        assert!(app.prefs_dialog.is_open());
    }

    #[test]
    fn the_environment_question_is_named_and_escape_starts_nothing() -> anyhow::Result<()> {
        let ctx = context();
        let root = crate::test_dirs::tempdir()?;
        let bashrc = root.path().join("etc/bashrc");
        std::fs::create_dir_all(bashrc.parent().unwrap())?;
        std::fs::write(&bashrc, "export WM_PROJECT_DIR=/x\n")?;
        let mut app = Workspace::default();
        app.prefs.openfoam_bashrc = bashrc.to_string_lossy().into_owned();
        frame(&mut app, &ctx, vec![]);
        app.start(Command::Check);
        assert!(app.job.is_none(), "nothing runs before the answer");
        let tree = frame(&mut app, &ctx, vec![]);
        assert!(tree
            .nodes
            .iter()
            .any(|(_, n)| n.role() == egui::accesskit::Role::AlertDialog
                && n.label() == Some("Allow the OpenFOAM environment file?")));
        assert_eq!(settled(&mut app, &ctx).as_deref(), Some("Cancel"));
        press(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
        assert!(app.prefs_dialog.trust.is_none());
        assert!(app.job.is_none());
        assert!(app.status.starts_with("Not started"), "{}", app.status);
        // Allow starts the operation and remembers the file.
        app.start(Command::Check);
        frame(&mut app, &ctx, vec![]);
        settled(&mut app, &ctx);
        tab_to(&mut app, &ctx, "Allow and continue");
        press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(app.prefs_dialog.trust.is_none());
        assert_eq!(app.prefs.trusted_environments.len(), 1);
        assert!(
            app.job.is_some() || !app.status.starts_with("Not started"),
            "{}",
            app.status
        );
        Ok(())
    }

    /// Preferences → General: deleting old recovery snapshots is turned off
    /// and on by keyboard, the days with it, and both are saved (#261).
    #[test]
    fn old_recovery_snapshots_are_set_on_the_general_page() -> anyhow::Result<()> {
        const DELETE: &str = "Delete old recovery snapshots automatically";
        const DAYS: &str = "Keep snapshots (days)";
        let ctx = context();
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join(FILE_NAME);
        let mut app = Workspace {
            prefs_store: Store::File(path.clone()),
            ..Default::default()
        };
        assert!(app.prefs.recovery_delete_old);
        assert_eq!(app.prefs.recovery_keep_days, 30);
        app.open_preferences_at(PAGE_GENERAL);
        settled(&mut app, &ctx);
        let off = |app: &mut Workspace| {
            let tree = frame(app, &ctx, vec![]);
            let days = tree.nodes.iter().find(|(_, n)| n.label() == Some(DAYS));
            days.unwrap().1.is_disabled()
        };
        assert!(!off(&mut app));
        tab_to(&mut app, &ctx, DAYS);
        press(&mut app, &ctx, egui::Key::ArrowUp, egui::Modifiers::NONE);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.prefs.recovery_keep_days, 31);
        tab_to(&mut app, &ctx, DELETE);
        press(&mut app, &ctx, egui::Key::Space, egui::Modifiers::NONE);
        assert!(!app.prefs.recovery_delete_old);
        assert!(off(&mut app), "the days say they are off");
        kit::prefs_window::press(&mut app, PAGES, B::Apply).unwrap();
        let saved = load(&path).0;
        assert_eq!(
            (saved.recovery_delete_old, saved.recovery_keep_days),
            (false, 31)
        );
        kit::prefs_window::press(&mut app, PAGES, B::Defaults).unwrap();
        assert!(app.prefs.recovery_delete_old);
        assert_eq!(app.prefs.recovery_keep_days, 30);
        Ok(())
    }

    /// Each of the two settings is kept apart from the other, also by a
    /// window that shows old values or whose last save failed; opening
    /// Preferences shows what the file says now.
    #[test]
    fn changing_the_days_never_turns_deleting_back_on() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join(FILE_NAME);
        save(&path, &Preferences::default())?;
        let window = || {
            let (prefs, notice, store) = load(&path);
            Workspace::with_preferences(prefs, store, notice, Default::default())
        };
        let (mut one, mut two, mut three) = (window(), window(), window());
        // Its Preferences are open before the other window's change.
        two.open_preferences_at(PAGE_GENERAL);
        settled(&mut two, &context());
        one.prefs.recovery_delete_old = false;
        one.save_preferences();
        two.prefs.recovery_keep_days = 60;
        kit::prefs_window::press(&mut two, PAGES, B::Apply).unwrap();
        assert_eq!(load(&path).0.recovery_choice(), (false, 60));
        two.save_recent();
        assert_eq!(load(&path).0.recovery_choice(), (false, 60));
        // A change that could not be saved is saved later, alone.
        let file = std::mem::replace(
            &mut three.prefs_store,
            Store::File(root.path().join("preferences.json/no")),
        );
        three.prefs.recovery_keep_days = 90;
        assert!(matches!(three.save_preferences(), SaveOutcome::Failed(_)));
        three.prefs_store = file;
        three.open_preferences_at(PAGE_GENERAL);
        assert_eq!(three.prefs.recovery_keep_days, 90, "still shown");
        three.save_recent();
        assert_eq!(load(&path).0.recovery_choice(), (false, 90));
        // Opened now, the window shows the file's, and turns it on again.
        let mut four = window();
        one.prefs.recovery_delete_old = true;
        one.save_preferences();
        assert!(!four.prefs.recovery_delete_old);
        four.open_preferences_at(PAGE_GENERAL);
        assert_eq!(four.prefs.recovery_choice(), (true, 90));
        four.prefs.recovery_delete_old = false;
        kit::prefs_window::press(&mut four, PAGES, B::Apply).unwrap();
        assert_eq!(load(&path).0.recovery_choice(), (false, 90));
        Ok(())
    }

    /// A hand-edited number of days is brought into range; 0 deletes
    /// nothing rather than everything.
    #[test]
    fn the_days_recovery_snapshots_are_kept_stay_in_range() {
        for (days, kept) in [
            (0, (false, 30)),
            (1, (true, 1)),
            (3650, (true, 3650)),
            (u64::MAX, (true, 3650)),
        ] {
            let prefs = Preferences {
                recovery_keep_days: days,
                ..Default::default()
            };
            assert_eq!(prefs.sanitized().recovery_choice(), kept);
        }
    }

    /// Whether a start with the preferences at `path` would delete old
    /// recovery snapshots.
    fn deletes(path: &Path) -> bool {
        load(path).0.recovery_delete_old
    }

    /// Preferences that can't be known keep every snapshot, at this start
    /// and at every later one, until the user turns deleting on (#261).
    #[test]
    fn unknown_preferences_keep_recovery_snapshots_until_told_otherwise() -> anyhow::Result<()> {
        for text in [
            "{\"recovery_delete_old\": fal",
            r#"{"theme": "Sepia", "recovery_delete_old": false}"#,
        ] {
            let root = crate::test_dirs::tempdir()?;
            let path = root.path().join(FILE_NAME);
            assert!(deletes(&path), "a first start has the default");
            std::fs::write(&path, text)?;
            let (prefs, notice, store) = load(&path);
            assert!(!prefs.recovery_delete_old, "{text}");
            let notice = notice.unwrap();
            assert!(notice.contains(SNAPSHOTS_KEPT), "{notice}");
            // Saved at once: it holds without the file put aside.
            let aside = |n| path.with_extension(format!("json.corrupt.{n}"));
            assert!(path.exists() && aside(1).exists());
            std::fs::rename(aside(1), aside(2))?;
            for _ in 0..2 {
                assert!(!deletes(&path), "a later start: {text}");
            }
            // And where it could not be saved, the file put aside tells.
            std::fs::remove_file(&path)?;
            for _ in 0..2 {
                assert!(!deletes(&path), "a later start: {text}");
            }
            // Saving something else keeps it off.
            let mut app = Workspace::with_preferences(prefs, store, None, Default::default());
            app.recent = vec!["case".into()];
            app.save_recent();
            assert!(path.exists() && !deletes(&path));
            app.prefs.recovery_delete_old = true;
            app.save_preferences();
            assert!(deletes(&path), "the user turned it on");
        }
        Ok(())
    }

    /// A file that can't be read, or a link to nothing in its place or on
    /// the way, keeps every snapshot and is never replaced.
    #[test]
    fn preferences_out_of_reach_keep_recovery_snapshots() -> anyhow::Result<()> {
        use std::os::unix::fs::symlink;
        let root = crate::test_dirs::tempdir()?;
        let link = root.path().join(FILE_NAME);
        symlink(root.path().join("not mounted/preferences.json"), &link)?;
        let folder = root.path().join("fluidcraft");
        symlink(root.path().join("not mounted"), &folder)?;
        // A folder in the file's place: an error other than "not found".
        let blocked = root.path().join("blocked").join(FILE_NAME);
        std::fs::create_dir_all(&blocked)?;
        for path in [link.clone(), folder.join(FILE_NAME), blocked] {
            let (prefs, notice, store) = load(&path);
            assert!(!prefs.recovery_delete_old, "{}", path.display());
            assert!(notice.unwrap().contains(SNAPSHOTS_KEPT));
            assert!(matches!(store, Store::SessionOnly(_)));
        }
        assert!(link.is_symlink() && folder.is_symlink());
        // Without any place for preferences, they are not known either.
        assert!(!startup_at(None).0.recovery_delete_old);
        // The folder links to where a drive would be, which is empty now.
        let empty = root.path().join("mount point");
        std::fs::create_dir(&empty)?;
        let linked = root.path().join("linked");
        symlink(&empty, &linked)?;
        assert!(!deletes(&linked.join(FILE_NAME)));
        Ok(())
    }

    /// A folder that can't be listed may hold a file put aside.
    #[test]
    fn a_folder_that_cannot_be_listed_keeps_recovery_snapshots() -> anyhow::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let root = crate::test_dirs::tempdir()?;
        let folder = root.path().join("fluidcraft");
        std::fs::create_dir(&folder)?;
        let path = folder.join(FILE_NAME);
        assert!(deletes(&path));
        let mode = |mode| {
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        // Files in it can be opened by name, but not listed.
        mode(0o300);
        // Root lists any folder: nothing to check then.
        let listed = std::fs::read_dir(&folder).is_ok();
        let deleted = deletes(&path);
        mode(0o700);
        assert!(listed || !deleted);
        Ok(())
    }

    /// What a save takes for another window's choice when the file can't
    /// tell: to keep the snapshots.
    #[test]
    fn a_save_takes_a_file_it_cannot_read_as_keeping_snapshots() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join(FILE_NAME);
        assert_eq!(recovery_choice_in(&path), None, "no file was ever there");
        std::os::unix::fs::symlink("nowhere", &path)?;
        assert_eq!(recovery_choice_in(&path), Some((false, 30)));
        std::fs::remove_file(&path)?;
        std::fs::create_dir(&path)?;
        assert_eq!(recovery_choice_in(&path), Some((false, 30)));
        Ok(())
    }

    /// Two windows: what one chose about old snapshots is not undone by the
    /// other saving something else; a choice of its own is saved.
    #[test]
    fn another_window_s_choice_about_recovery_snapshots_is_kept() -> anyhow::Result<()> {
        let root = crate::test_dirs::tempdir()?;
        let path = root.path().join(FILE_NAME);
        // Not the defaults: what each window read is what counts.
        let first = Preferences {
            recovery_keep_days: 60,
            ..Default::default()
        };
        save(&path, &first)?;
        let window = || {
            let (prefs, notice, store) = load(&path);
            Workspace::with_preferences(prefs, store, notice, Default::default())
        };
        let (mut one, mut two) = (window(), window());
        two.prefs.recovery_delete_old = false;
        two.prefs.recovery_keep_days = 90;
        two.save_preferences();
        for _ in 0..2 {
            one.recent.push("case".into());
            one.save_recent();
            assert_eq!(load(&path).0.recovery_choice(), (false, 90));
        }
        // Also from under an open Preferences window, and after its Cancel.
        one.open_preferences_at(PAGE_GENERAL);
        settled(&mut one, &context());
        one.save_recent();
        kit::prefs_window::press(&mut one, PAGES, B::Cancel).unwrap();
        one.save_recent();
        assert_eq!(load(&path).0.recovery_choice(), (false, 90));
        // The file put aside by a third window's start counts as unknown.
        std::fs::write(&path, "{")?;
        assert!(!deletes(&path));
        one.save_recent();
        assert!(!deletes(&path));
        one.prefs.recovery_delete_old = true;
        one.prefs.recovery_keep_days = 7;
        one.save_preferences();
        assert_eq!(load(&path).0.recovery_choice(), (true, 7));
        // The other chooses last: that stands, for what it changed.
        two.prefs.recovery_keep_days = 400;
        two.save_preferences();
        one.save_recent();
        assert_eq!(load(&path).0.recovery_choice(), (true, 400));
        two.open_preferences_at(PAGE_GENERAL);
        two.prefs.recovery_delete_old = false;
        kit::prefs_window::press(&mut two, PAGES, B::Apply).unwrap();
        one.save_recent();
        assert_eq!(load(&path).0.recovery_choice(), (false, 400));
        // A file that went bad meanwhile may have said to keep them.
        std::fs::write(&path, "{")?;
        one.save_recent();
        assert!(!deletes(&path));
        Ok(())
    }

    #[test]
    fn recovery_snapshot_follows_the_interval() -> anyhow::Result<()> {
        for (interval, due) in [(120, false), (30, true)] {
            let ctx = context();
            let root = crate::test_dirs::tempdir()?;
            let mut app = Workspace::default();
            app.prefs.recovery_interval_secs = interval;
            app.sync_document(false)?;
            app.documents.recovery_path = Some(root.path().join("r.flc"));
            let before = Instant::now() - Duration::from_secs(31);
            app.documents.last_recovery = Some(before);
            frame(&mut app, &ctx, vec![]);
            let ran = app.documents.last_recovery != Some(before);
            assert_eq!(ran, due, "interval {interval}s");
        }
        Ok(())
    }
    /// Preferences → Units: a default setup unit shows at once in a field
    /// that has no unit of its own; Cancel puts it back (#148).
    #[test]
    fn a_default_setup_unit_shows_in_the_fields_at_once() {
        use fluidcraft::units::{Quantity, Unit};
        let ctx = context();
        let mut app = Workspace {
            home_page: false,
            stage: crate::PHYSICS,
            materials: fluidcraft::material_library::StudyMaterials::at(293.15),
            ..Default::default()
        };
        // The Materials panel says the Environment in the setup units.
        until(&mut app, &ctx, "setup in °C", |names| {
            names.iter().any(|n| n == "Environment: 101325 Pa, 20 °C.")
        });
        app.open_preferences_at(PAGE_UNITS);
        until(&mut app, &ctx, "the Units page", |names| {
            names.iter().any(|n| n == "Startup length units: mm")
                && names.iter().any(|n| n == "Setup velocity: Default")
                && names.iter().any(|n| n == "Result temperature: Default")
        });
        // By keyboard: the setup default.
        tab_to(&mut app, &ctx, "Setup temperature: Default");
        press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        tab_to(&mut app, &ctx, "°F");
        press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(
            app.prefs.setup_units.get(&Quantity::Temperature),
            Some(&Unit::Fahrenheit)
        );
        assert!(app.prefs.result_units.is_empty(), "results keep theirs");
        until(&mut app, &ctx, "the field follows to °F", |names| {
            names.iter().any(|n| n == "Environment: 101325 Pa, 68 °F.")
        });
        assert_eq!(
            app.materials.environment.temperature_k, 293.15,
            "the case keeps kelvin"
        );
        kit::prefs_window::press(&mut app, PAGES, B::Cancel).unwrap();
        until(&mut app, &ctx, "back to °C", |names| {
            names.iter().any(|n| n == "Environment: 101325 Pa, 20 °C.")
        });
        assert!(app.prefs.setup_units.is_empty());
    }

    #[test]
    fn startup_length_units_are_chosen_by_keyboard_and_reset_to_mm() {
        use fluidcraft::units::UnitSystem;
        let ctx = context();
        let mut app = Workspace::default();
        app.open_preferences_at(PAGE_UNITS);
        settled(&mut app, &ctx);
        tab_to(&mut app, &ctx, "Startup length units: mm");
        press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        tab_to(&mut app, &ctx, "inch");
        press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(app.prefs.startup_length_units, UnitSystem::Inch);
        kit::prefs_window::press(&mut app, PAGES, B::Defaults).unwrap();
        assert_eq!(app.prefs.startup_length_units, UnitSystem::Millimetre);
    }

    #[test]
    fn a_profile_is_saved_and_used_from_the_general_page() {
        let ctx = context();
        let mut app = Workspace::default();
        app.prefs.theme = Theme::Dark;
        app.open_preferences_at(PAGE_GENERAL);
        settled(&mut app, &ctx);
        tab_to(&mut app, &ctx, "New profile name");
        frame(&mut app, &ctx, vec![egui::Event::Text("Night".into())]);
        assert_eq!(app.prefs_dialog.profile_name, "Night");
        tab_to(&mut app, &ctx, "Save as new profile");
        press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(app.prefs.profiles.len(), 1);
        assert_eq!(app.prefs.profiles[0].name, "Night");
        until(&mut app, &ctx, "listed in use", |names| {
            names.iter().any(|n| n == "Night (in use)")
        });
        app.prefs.theme = Theme::Light;
        tab_to(&mut app, &ctx, "Use profile Night");
        press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(app.prefs.theme, Theme::Dark);
        // Cancel puts back what was there before the window opened, and
        // the profile with it.
        kit::prefs_window::press(&mut app, PAGES, B::Cancel).unwrap();
        assert!(app.prefs.profiles.is_empty());
    }

    /// A real Space key also types " ": it must toggle the focused check box,
    /// not go to the search field. Typing in a text field keeps its spaces.
    #[test]
    fn space_toggles_a_check_box_instead_of_searching() {
        let ctx = context();
        let mut app = Workspace::default();
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_HARDWARE;
        let names = until(&mut app, &ctx, "automatic", |names| {
            names.iter().any(|n| n == "Choose for me")
        });
        let auto = names
            .iter()
            .find(|n| n.starts_with("Choose for me"))
            .unwrap()
            .clone();
        tab_to(&mut app, &ctx, &auto);
        frame(
            &mut app,
            &ctx,
            vec![
                key(egui::Key::Space, egui::Modifiers::NONE),
                egui::Event::Text(" ".into()),
            ],
        );
        let after = settled(&mut app, &ctx);
        assert_eq!(app.prefs.default_ranks, settings::cpu().recommended);
        assert!(
            app.prefs_dialog.state.filter.is_empty(),
            "nothing typed into search"
        );
        assert_ne!(after.as_deref(), Some("Search preferences"));
        // A space typed into a text field stays there.
        app.prefs_dialog.state.section = PAGE_GENERAL;
        frame(&mut app, &ctx, vec![]);
        tab_to(&mut app, &ctx, "New profile name");
        frame(&mut app, &ctx, vec![egui::Event::Text("Big".into())]);
        frame(
            &mut app,
            &ctx,
            vec![
                key(egui::Key::Space, egui::Modifiers::NONE),
                egui::Event::Text(" ".into()),
            ],
        );
        frame(&mut app, &ctx, vec![egui::Event::Text("screen".into())]);
        assert_eq!(app.prefs_dialog.profile_name, "Big screen");
    }

    #[test]
    fn enter_on_browse_opens_the_folder_chooser() {
        let ctx = context();
        let mut app = Workspace::default();
        // #171: the chooser is asked, and no window opens.
        let (chooser, asked) = crate::file_chooser::Chooser::recording();
        app.files = chooser;
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_OPENFOAM;
        frame(&mut app, &ctx, vec![]);
        tab_to(
            &mut app,
            &ctx,
            "Browse for the OpenFOAM installation folder",
        );
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        assert!(
            app.prefs_dialog.pick.is_some(),
            "Browse… started the chooser"
        );
        assert!(app.prefs_dialog.is_open());
        for _ in 0..2000 {
            app.poll_openfoam_pick();
            if app.prefs_dialog.pick.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(app.prefs_dialog.pick.is_none(), "the chooser answered");
        assert_eq!(
            app.prefs_dialog.pick_note, None,
            "cancelled changes nothing"
        );
        let asked = asked.lock().unwrap();
        let [ask] = asked.as_slice() else {
            panic!("one question: {asked:?}")
        };
        assert_eq!(ask.kind, crate::file_chooser::Kind::Folder);
        assert_eq!(
            ask.title.as_deref(),
            Some("Choose the OpenFOAM installation folder")
        );
        let start = app
            .selected_install()
            .map(|info| info.root)
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
        assert_eq!(ask.directory, start);
    }

    /// #313: the Setup page's Default case folder has a Browse… button that
    /// opens the platform's folder chooser and fills the field with what it
    /// chose.
    #[test]
    fn browse_on_the_setup_page_chooses_the_default_case_folder() {
        let ctx = context();
        let dir = crate::test_dirs::tempdir().unwrap();
        let chosen = dir.path().join("chosen-folder");
        let mut app = Workspace {
            files: crate::file_chooser::Chooser::choosing(chosen.clone()),
            ..Default::default()
        };
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_SETUP;
        frame(&mut app, &ctx, vec![]);
        tab_to(&mut app, &ctx, "Browse for the default case folder");
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        assert!(
            app.prefs_dialog.case_folder_pick.is_some(),
            "Browse… started the chooser"
        );
        wait_for_case_folder_pick(&mut app);
        assert!(
            app.prefs_dialog.case_folder_pick.is_none(),
            "the chooser answered"
        );
        assert_eq!(
            app.prefs.default_case_folder,
            chosen.to_string_lossy(),
            "the chosen folder filled the field"
        );
        assert_eq!(app.prefs_dialog.case_folder_note, None);
    }

    /// #313: the chooser starts where the setting points, and cancelling
    /// leaves the setting as it was.
    #[test]
    fn the_setup_page_chooser_starts_where_the_setting_points() {
        let ctx = context();
        let (chooser, asked) = crate::file_chooser::Chooser::recording();
        let mut app = Workspace {
            files: chooser,
            ..Default::default()
        };
        app.prefs.default_case_folder = "/start/here".into();
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_SETUP;
        frame(&mut app, &ctx, vec![]);
        tab_to(&mut app, &ctx, "Browse for the default case folder");
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        wait_for_case_folder_pick(&mut app);
        let asked = asked.lock().unwrap();
        let [ask] = asked.as_slice() else {
            panic!("one question: {asked:?}")
        };
        assert_eq!(ask.kind, crate::file_chooser::Kind::Folder);
        assert_eq!(
            ask.directory.as_deref(),
            Some(std::path::Path::new("/start/here"))
        );
        assert_eq!(
            app.prefs.default_case_folder, "/start/here",
            "cancelling changes nothing"
        );
    }

    /// #313: a chooser that cannot open says so and keeps the setting.
    #[test]
    fn a_failed_setup_page_chooser_says_so_and_keeps_the_setting() {
        let ctx = context();
        let mut app = Workspace {
            files: crate::file_chooser::Chooser::answering(|_| Err("no portal".into())),
            ..Default::default()
        };
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_SETUP;
        frame(&mut app, &ctx, vec![]);
        tab_to(&mut app, &ctx, "Browse for the default case folder");
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        wait_for_case_folder_pick(&mut app);
        let note = app
            .prefs_dialog
            .case_folder_note
            .as_deref()
            .unwrap_or_default()
            .to_owned();
        assert!(note.contains("no portal"), "{note}");
        assert_eq!(app.prefs.default_case_folder, "");
    }

    /// #313: waits for the Setup page's folder chooser to answer.
    fn wait_for_case_folder_pick(app: &mut Workspace) {
        for _ in 0..2000 {
            app.poll_case_folder_pick();
            if app.prefs_dialog.case_folder_pick.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the folder chooser did not answer");
    }

    /// #313: a path that is not valid UTF-8 is refused by name, and the
    /// setting stays as it was.
    #[test]
    fn a_non_utf8_setup_page_folder_is_refused() {
        let ctx = context();
        let bad_os =
            <std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(vec![0x66u8, 0xff]);
        let bad = std::path::PathBuf::from(bad_os);
        let mut app = Workspace {
            files: crate::file_chooser::Chooser::answering(move |_| Ok(Some(bad.clone()))),
            ..Default::default()
        };
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_SETUP;
        frame(&mut app, &ctx, vec![]);
        tab_to(&mut app, &ctx, "Browse for the default case folder");
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        wait_for_case_folder_pick(&mut app);
        let note = app
            .prefs_dialog
            .case_folder_note
            .as_deref()
            .unwrap_or_default()
            .to_owned();
        assert!(note.contains("not valid UTF-8"), "{note}");
        assert_eq!(app.prefs.default_case_folder, "");
    }

    /// #313: an answer arriving after the window closed is discarded: Cancel
    /// put the snapshot back, and a late write would persist a pick the
    /// cancelled dialog never confirmed.
    #[test]
    fn a_late_setup_page_pick_after_cancel_changes_nothing() {
        let ctx = context();
        let (gate_send, gate) = std::sync::mpsc::channel::<()>();
        let gate = std::sync::Mutex::new(gate);
        let dir = crate::test_dirs::tempdir().unwrap();
        let chosen = dir.path().join("late-folder");
        let mut app = Workspace {
            files: crate::file_chooser::Chooser::answering(move |_| {
                let _ = gate.lock().unwrap().recv();
                Ok(Some(chosen.clone()))
            }),
            ..Default::default()
        };
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_SETUP;
        frame(&mut app, &ctx, vec![]);
        tab_to(&mut app, &ctx, "Browse for the default case folder");
        frame(
            &mut app,
            &ctx,
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
        );
        // Cancel closes the window; the chooser answers afterwards.
        app.prefs_dialog.state.open = false;
        let _ = gate_send.send(());
        wait_for_case_folder_pick(&mut app);
        assert!(app.prefs_dialog.case_folder_pick.is_none());
        assert_eq!(app.prefs.default_case_folder, "");
        assert_eq!(app.prefs_dialog.case_folder_note, None);
    }

    /// The Security page claims only what this build does.
    #[test]
    fn security_page_says_what_is_checked_and_what_is_planned() {
        let ctx = context();
        let mut app = Workspace::default();
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_SECURITY;
        let names = until(&mut app, &ctx, "security text", |names| {
            names
                .iter()
                .any(|n| n.starts_with("What is checked: etc/bashrc"))
        });
        assert!(names.iter().any(|n| n.starts_with("Planned (#85, #96)")));
        assert!(!names.iter().any(|n| n.starts_with("Always required")));
    }

    /// A check whose thread dies (a panic) stops with "Check again" instead
    /// of starting over every frame.
    #[test]
    fn a_failed_hardware_check_waits_for_check_again() {
        let ctx = context();
        let mut app = Workspace::default();
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_HARDWARE;
        let (sender, receiver) = std::sync::mpsc::channel();
        drop(sender);
        app.prefs_dialog.hardware = Pending::Running(receiver);
        let names = until(&mut app, &ctx, "failure shown", |names| {
            names
                .iter()
                .any(|n| n.starts_with("The hardware check stopped"))
        });
        assert!(names.iter().any(|n| n == "Check again"), "{names:?}");
        for _ in 0..3 {
            frame(&mut app, &ctx, vec![]);
        }
        assert!(
            matches!(app.prefs_dialog.hardware, Pending::Failed(_)),
            "not restarted"
        );
        tab_to(&mut app, &ctx, "Check again");
        press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(
            !matches!(app.prefs_dialog.hardware, Pending::Failed(_)),
            "started again"
        );
    }

    #[test]
    fn saving_a_profile_under_a_name_in_use_asks_first() {
        let ctx = context();
        let mut app = Workspace::default();
        app.open_preferences_at(PAGE_GENERAL);
        settled(&mut app, &ctx);
        let save_as = |app: &mut Workspace, ctx: &egui::Context| {
            tab_to(app, ctx, "New profile name");
            frame(app, ctx, vec![egui::Event::Text("Night".into())]);
            tab_to(app, ctx, "Save as new profile");
            press(app, ctx, egui::Key::Enter, egui::Modifiers::NONE);
        };
        save_as(&mut app, &ctx);
        app.prefs.theme = Theme::Dark;
        save_as(&mut app, &ctx);
        assert_eq!(app.prefs.profiles.len(), 1);
        assert_ne!(
            app.prefs.profiles[0].settings["theme"], "Dark",
            "not replaced yet"
        );
        tab_to(&mut app, &ctx, "Replace profile Night");
        press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(app.prefs.profiles.len(), 1);
        assert_eq!(app.prefs.profiles[0].settings["theme"], "Dark");
    }

    #[test]
    fn installed_versions_say_which_are_verified() {
        use fluidcraft::of::install::{Distribution, InstallInfo};
        let info = |root: &str, distribution, version: &str| InstallInfo {
            root: PathBuf::from(root),
            bashrc: PathBuf::from(root).join("etc/bashrc"),
            distribution,
            version: Some(version.into()),
        };
        let ctx = context();
        let mut app = Workspace::default();
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_OPENFOAM;
        app.prefs_dialog.installs = Pending::Ready(vec![
            info("/opt/openfoam15", Distribution::Foundation, "15"),
            info("/opt/openfoam14", Distribution::Foundation, "14"),
            info("/opt/openfoam12", Distribution::Foundation, "12"),
            info("/opt/OpenFOAM-v2412", Distribution::DotCom, "v2412"),
        ]);
        let names = until(&mut app, &ctx, "installed versions", |names| {
            names.iter().any(|n| n.starts_with("Use openfoam.org 14"))
        });
        for expected in [
            "Use openfoam.org 15 in /opt/openfoam15 (not yet verified with Fluidcraft)",
            "Use openfoam.org 14 in /opt/openfoam14 (verified with Fluidcraft)",
            "Use openfoam.org 12 in /opt/openfoam12 (not supported)",
            "Use openfoam.com v2412 in /opt/OpenFOAM-v2412 (not supported)",
        ] {
            assert!(names.iter().any(|n| n == expected), "{expected}: {names:?}");
        }
    }

    #[test]
    fn the_solve_branch_names_the_openfoam_of_the_last_solve() -> anyhow::Result<()> {
        let case = crate::test_dirs::tempdir()?;
        let mut app = Workspace {
            case: case.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        assert_eq!(app.last_solve_openfoam(), None, "never solved");
        std::fs::write(
            case.path().join(fluidcraft::reports::OPENFOAM_RECORD),
            r#"{"format": 1, "version": "14", "distribution": "openfoam.org"}"#,
        )?;
        assert_eq!(
            app.last_solve_openfoam().as_deref(),
            Some("Last solve ran with openfoam.org OpenFOAM 14")
        );
        app.case.clear();
        assert_eq!(app.last_solve_openfoam(), None, "no case folder");
        Ok(())
    }

    #[test]
    fn the_installation_buttons_have_a_named_row() {
        let ctx = context();
        let mut app = Workspace::default();
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_OPENFOAM;
        until(&mut app, &ctx, "row", |names| {
            names.iter().any(|n| n == "Installation actions")
        });
    }

    /// Tab reaches Cancel, Apply and OK from every page, at both window sizes.
    #[test]
    fn tab_reaches_the_footer_buttons_on_every_page() {
        for size in [vec2(1280.0, 800.0), vec2(900.0, 600.0)] {
            for page in 0..PAGES.len() {
                let ctx = context();
                let mut app = Workspace::default();
                app.open_preferences_at(page);
                let mut seen = std::collections::BTreeSet::new();
                for _ in 0..4 {
                    frame_at(&mut app, &ctx, vec![], size);
                }
                app.prefs.reduce_motion = !app.prefs.reduce_motion; // enables Apply
                frame_at(&mut app, &ctx, vec![], size);
                for _ in 0..400 {
                    frame_at(
                        &mut app,
                        &ctx,
                        vec![key(egui::Key::Tab, egui::Modifiers::NONE)],
                        size,
                    );
                    let tree = frame_at(&mut app, &ctx, vec![], size);
                    if let Some(name) = focused(&tree).and_then(|n| n.label().map(str::to_owned)) {
                        seen.insert(name);
                    }
                    if ["Cancel", "Apply", "OK"].iter().all(|b| seen.contains(*b)) {
                        break;
                    }
                }
                for button in ["Cancel", "Apply", "OK"] {
                    assert!(
                        seen.contains(button),
                        "{button} not reached by Tab on page {page} at {size:?}: {seen:?}"
                    );
                }
                assert!(app.prefs_dialog.is_open());
            }
        }
    }

    /// Mesh the case folder `path`.
    fn mesh(path: &Path) -> Command {
        Command::Mesh {
            path: path.to_path_buf(),
        }
    }

    /// A case folder holding `files`, and its path.
    fn case_with(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
        let case = crate::test_dirs::tempdir().unwrap();
        for (name, text) in files {
            let path = case.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let path = case.path().to_path_buf();
        (case, path)
    }

    /// No OpenFOAM environment question: only the case check is tested.
    fn without_environment_question() -> Workspace {
        let mut app = Workspace::default();
        app.prefs.confirm_openfoam_environment = false;
        app
    }

    #[test]
    fn code_in_a_case_waits_for_the_answer_and_escape_starts_nothing() {
        let ctx = context();
        let (_case, at) = case_with(&[(
            "system/controlDict",
            "application foamRun;\nlibs (\"libmine.so\");\n",
        )]);
        let mut app = without_environment_question();
        frame(&mut app, &ctx, vec![]);
        app.launch_command(mesh(&at));
        assert!(app.case_check_pending(), "the question is up");
        assert!(app.prefs_dialog.is_open(), "shortcuts wait");
        assert!(app.job.is_none(), "nothing runs before the answer");
        until(&mut app, &ctx, "question", |names| {
            names.iter().any(|n| n == "Check this case before it runs")
        });
        let names = until(&mut app, &ctx, "the code and its file", |names| {
            names.iter().any(|n| n
                == "system/controlDict, line 2: libs: loads shared libraries, which run compiled code")
        });
        assert!(
            names.iter().any(|n| n == "libs (\"libmine.so\");"),
            "{names:?}"
        );
        assert!(!names.iter().any(|n| n == "Always allow these folders"));
        assert_eq!(settled(&mut app, &ctx).as_deref(), Some("Cancel"));
        press(&mut app, &ctx, egui::Key::Escape, egui::Modifiers::NONE);
        assert!(!app.case_check_pending());
        assert!(app.job.is_none());
        assert!(app.status.starts_with("Not started"), "{}", app.status);
        // Allow once starts it, and asks again next time.
        app.launch_command(mesh(&at));
        frame(&mut app, &ctx, vec![]);
        settled(&mut app, &ctx);
        tab_to(&mut app, &ctx, "Allow once");
        press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(!app.case_check_pending());
        // It started (here it fails at once: no OpenFOAM in the tests).
        assert!(
            !app.status.starts_with("Not started") && !app.status.starts_with("Waiting"),
            "{}",
            app.status
        );
        assert!(app.allow_case_for(mesh(&at)).is_none(), "once is once");
    }

    #[cfg(unix)]
    #[test]
    fn a_case_folder_that_is_a_link_is_refused_not_run_unchecked() {
        let (case, _) = case_with(&[("0/U", "inlet { type codedFixedValue; }\n")]);
        let links = crate::test_dirs::tempdir().unwrap();
        let link = links.path().join("case");
        std::os::unix::fs::symlink(case.path(), &link).unwrap();
        let mut app = without_environment_question();
        assert!(app.allow_case_for(mesh(&link)).is_none());
        assert!(!app.case_check_pending());
        assert!(app.status.starts_with("Not started:"), "{}", app.status);
        // A missing case is left to the operation, which reports it.
        assert!(app
            .allow_case_for(mesh(&links.path().join("gone")))
            .is_some());
    }

    #[test]
    fn compiled_code_from_an_earlier_run_is_refused_with_what_to_do() {
        let (_case, at) = case_with(&[
            ("0/U", "inlet { type codedFixedValue; code #{ #}; }\n"),
            ("dynamicCode/ramp/libramp.so", "\u{7f}ELF"),
        ]);
        let mut app = without_environment_question();
        assert!(app.allow_case_for(mesh(&at)).is_none());
        assert!(!app.case_check_pending(), "refused, not asked");
        assert_eq!(
            app.status,
            "Not started: dynamicCode holds code compiled by an earlier run, which OpenFOAM would load instead of the source it can show. Delete that folder from the case and try again."
        );
    }

    #[test]
    fn a_clean_case_or_another_operation_is_not_held() {
        let (_case, at) = case_with(&[("system/controlDict", "application foamRun;\n")]);
        let mut app = without_environment_question();
        assert!(app.allow_case_for(mesh(&at)).is_some());
        assert!(app.allow_case_for(Command::Check).is_some());
        assert!(!app.case_check_pending());
    }

    #[test]
    fn always_allow_remembers_the_folder_outside_the_case() {
        let ctx = context();
        let shared = crate::test_dirs::tempdir().unwrap();
        std::fs::write(shared.path().join("settings"), "x 1;\n").unwrap();
        let include = format!("#include \"{}/settings\"\n", shared.path().display());
        let (_case, at) = case_with(&[("system/controlDict", &include)]);
        let mut app = without_environment_question();
        frame(&mut app, &ctx, vec![]);
        assert!(app.allow_case_for(mesh(&at)).is_none());
        let names = until(&mut app, &ctx, "question", |names| {
            names
                .iter()
                .any(|n| n == "These case files read from outside the case folder:")
        });
        assert!(
            names.iter().any(|n| n
                == &format!(
                    "system/controlDict, line 1: {}/settings",
                    shared.path().display()
                )),
            "{names:?}"
        );
        // The dialog names the folder the button adds.
        assert!(
            names
                .iter()
                .any(|n| n == "Always allow these folders adds exactly these folders to Preferences → Security:"),
            "{names:?}"
        );
        assert!(
            names
                .iter()
                .any(|n| n == &shared.path().display().to_string()),
            "{names:?}"
        );
        settled(&mut app, &ctx);
        tab_to(&mut app, &ctx, "Always allow these folders");
        press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(
            app.prefs.allowed_case_folders,
            [shared.path().to_string_lossy().into_owned()]
        );
        assert!(
            app.allow_case_for(mesh(&at)).is_some(),
            "no question for an allowed folder"
        );
    }

    #[test]
    fn only_allowed_folders_refuses_and_says_what_to_do() {
        let (_case, at) = case_with(&[(
            "0/U",
            "inlet { type uniformFixedValue; uniformValue table file \"/data/profile.csv\"; }\n",
        )]);
        let mut app = without_environment_question();
        app.prefs.outside_case_files = fluidcraft::case_scan::OutsidePolicy::AllowedFolders;
        assert!(app.allow_case_for(mesh(&at)).is_none());
        assert!(!app.case_check_pending(), "refused, not asked");
        assert_eq!(
            app.status,
            "Not started: 0/U, line 1 reads /data/profile.csv, which is outside this case folder and outside the allowed folders. Add its folder in Preferences → Security, or copy the file into the case."
        );
        app.prefs.allowed_case_folders = vec!["/data".into()];
        assert!(app.allow_case_for(mesh(&at)).is_some());
        app.prefs.allowed_case_folders.clear();
        app.prefs.outside_case_files = fluidcraft::case_scan::OutsidePolicy::Allow;
        assert!(app.allow_case_for(mesh(&at)).is_some());
    }

    #[test]
    fn code_runs_in_cases_created_here_when_chosen() {
        use fluidcraft::case_scan::CodePolicy;
        let code = [("0/U", "inlet { type codedFixedValue; }\n")];
        let (mine, at) = case_with(&code);
        let (_theirs, elsewhere) = case_with(&code);
        let mut app = without_environment_question();
        app.remember_created_case(&mine.path().to_string_lossy());
        for policy in [CodePolicy::AllowCreated, CodePolicy::Always] {
            app.prefs.run_code_in_cases = policy;
            assert!(app.allow_case_for(mesh(&at)).is_some(), "{policy:?}");
            // A case from elsewhere asks under either setting (unsigned).
            assert!(app.allow_case_for(mesh(&elsewhere)).is_none(), "{policy:?}");
            app.prefs_dialog.case_check = None;
        }
        app.prefs.run_code_in_cases = CodePolicy::Ask;
        assert!(app.allow_case_for(mesh(&at)).is_none());
        // Remembered newest first, once, within the limit.
        for i in 0..1005 {
            app.remember_created_case(&format!("/cases/{i}"));
        }
        app.remember_created_case("/cases/3");
        assert_eq!(app.prefs.created_cases.len(), 1000);
        assert_eq!(app.prefs.created_cases[0], "/cases/3");
        assert_eq!(
            app.prefs
                .created_cases
                .iter()
                .filter(|c| *c == "/cases/3")
                .count(),
            1
        );
    }

    #[test]
    fn the_security_page_offers_both_case_settings() {
        let ctx = context();
        let mut app = Workspace::default();
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_SECURITY;
        let names = until(&mut app, &ctx, "settings", |names| {
            names
                .iter()
                .any(|n| n == "Run code in cases: Ask (show the code and its file)")
        });
        assert!(
            names
                .iter()
                .any(|n| n == "Case files outside this case folder: Ask"),
            "{names:?}"
        );
        assert!(names
            .iter()
            .any(|n| n == "No folders have been allowed yet."));
        app.prefs.allowed_case_folders = vec!["/srv/shared".into()];
        until(&mut app, &ctx, "forget", |names| {
            names.iter().any(|n| n == "Forget /srv/shared")
        });
    }

    #[test]
    fn the_case_settings_are_stored_by_name_and_default_to_ask() {
        use fluidcraft::case_scan::{CodePolicy, OutsidePolicy};
        let prefs = Preferences {
            run_code_in_cases: CodePolicy::AllowCreated,
            outside_case_files: OutsidePolicy::AllowedFolders,
            allowed_case_folders: vec!["/srv/shared".into(), "relative".into()],
            created_cases: vec!["/cases/a".into(), "b".into()],
            ..Default::default()
        };
        let json = serde_json::to_value(&prefs).unwrap();
        assert_eq!(json["run_code_in_cases"], "allow_created");
        assert_eq!(json["outside_case_files"], "allowed_folders");
        let back: Preferences = serde_json::from_value(json).unwrap();
        let back = back.sanitized();
        assert_eq!(
            back.allowed_case_folders,
            ["/srv/shared"],
            "relative folders dropped"
        );
        assert_eq!(back.created_cases, ["/cases/a"]);
        // A file from before these settings asks.
        let old: Preferences = serde_json::from_str("{\"version\": 3}").unwrap();
        assert_eq!(old.run_code_in_cases, CodePolicy::Ask);
        assert_eq!(old.outside_case_files, OutsidePolicy::Ask);
        // Neither is part of a profile.
        for key in [
            "run_code_in_cases",
            "outside_case_files",
            "allowed_case_folders",
        ] {
            assert!(!super::super::profiles::HELD.contains(&key), "{key}");
        }
    }

    /// A case signed with a new key in a throwaway keyring, and that key's
    /// fingerprint. Without GnuPG the test fails; `None` only when
    /// `FLUIDCRAFT_SKIP_GPG_TESTS` is set on purpose.
    fn signed_case(code: &str) -> Option<(tempfile::TempDir, tempfile::TempDir, String)> {
        let Some(program) = ["/usr/bin/gpg", "/usr/local/bin/gpg"]
            .into_iter()
            .find(|p| Path::new(p).is_file())
        else {
            assert!(
                std::env::var_os("FLUIDCRAFT_SKIP_GPG_TESTS").is_some(),
                "GnuPG is needed for the signing tests: install it, or set FLUIDCRAFT_SKIP_GPG_TESTS=1 to skip them on purpose"
            );
            return None;
        };
        let home = crate::test_dirs::tempdir().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(home.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let made = std::process::Command::new(program)
            .arg("--homedir")
            .arg(home.path())
            .args(["--batch", "--passphrase", "", "--quick-gen-key"])
            .args([
                "Case Signer <signer@example.invalid>",
                "ed25519",
                "sign",
                "never",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .ok()?;
        assert!(made.success());
        let gpg = fluidcraft::signing::Gpg::find()
            .expect("GnuPG runs")
            .with_home(home.path());
        let key = gpg.secret_keys().unwrap()[0].fingerprint.clone();
        let (case, _) = case_with(&[("0/U", code)]);
        gpg.sign_case(case.path(), &key).unwrap();
        let _ = std::process::Command::new("gpgconf")
            .arg("--homedir")
            .arg(home.path())
            .args(["--kill", "all"])
            .status();
        Some((case, home, key))
    }

    #[test]
    fn code_in_a_case_signed_by_a_trusted_key_runs_under_always() {
        use fluidcraft::case_scan::CodePolicy;
        let Some((case, _home, key)) = signed_case("inlet { type codedFixedValue; }\n") else {
            return;
        };
        let mut app = without_environment_question();
        app.prefs.run_code_in_cases = CodePolicy::Always;
        // Not trusted yet: asked, and the question says why.
        assert!(app.allow_case_for(mesh(case.path())).is_none());
        let signature = app
            .prefs_dialog
            .case_check
            .as_ref()
            .unwrap()
            .signature
            .clone();
        let signature = signature.unwrap();
        assert!(
            signature.starts_with("This case was signed on 20")
                && signature.ends_with(&format!(
                    "by a key you have not said to trust ({key}). Add it in Preferences → Security only if you know whose it is."
                )),
            "{signature}"
        );
        app.prefs_dialog.case_check = None;
        app.prefs.trusted_keys = vec![key.clone()];
        assert!(
            app.allow_case_for(mesh(case.path())).is_some(),
            "trusted and unchanged"
        );
        // Ask still asks, and says the case is signed.
        app.prefs.run_code_in_cases = CodePolicy::Ask;
        assert!(app.allow_case_for(mesh(case.path())).is_none());
        let signature = app
            .prefs_dialog
            .case_check
            .take()
            .unwrap()
            .signature
            .unwrap();
        assert!(
            signature.ends_with(&format!(
                "by a key you trust ({key}). An older signed copy of a case also verifies: check the date."
            )),
            "{signature}"
        );
        // Changed after signing: asked again.
        app.prefs.run_code_in_cases = CodePolicy::Always;
        std::fs::write(case.path().join("0/U"), "inlet { type codedMixed; }\n").unwrap();
        assert!(app.allow_case_for(mesh(case.path())).is_none());
        assert_eq!(
            app.prefs_dialog
                .case_check
                .take()
                .unwrap()
                .signature
                .as_deref(),
            Some("This case's files changed since it was signed.")
        );
    }

    #[test]
    fn sign_on_save_signs_code_only_after_it_was_allowed() {
        let ctx = context();
        let (_case, at) = case_with(&[("0/U", "inlet { type codedFixedValue; }\n")]);
        let mut app = without_environment_question();
        app.case = at.to_string_lossy().into_owned();
        app.prefs.sign_on_save = true;
        app.prefs.signing_key = "0000000000000000000000000000000000000000".into();
        let signed = |app: &mut Workspace| {
            app.sign_after_save();
            app.prefs_dialog
                .signing
                .take()
                .expect("signing started")
                .recv()
                .unwrap()
        };
        let refused = signed(&mut app).unwrap_err();
        assert!(
            refused.starts_with("it holds code you have not allowed (0/U, line 1)"),
            "{refused}"
        );
        // Allow once in the case question records what was shown.
        frame(&mut app, &ctx, vec![]);
        app.launch_command(mesh(&at));
        assert!(app.case_check_pending());
        frame(&mut app, &ctx, vec![]);
        settled(&mut app, &ctx);
        tab_to(&mut app, &ctx, "Allow once");
        press(&mut app, &ctx, egui::Key::Enter, egui::Modifiers::NONE);
        assert!(!app.case_check_pending());
        let after = signed(&mut app);
        assert!(
            !after
                .as_ref()
                .is_err_and(|e| e.starts_with("it holds code you have not allowed")),
            "{after:?}"
        );
        // Changed since it was allowed: refused again.
        std::fs::write(at.join("0/U"), "inlet { type codedMixed; }\n").unwrap();
        assert!(signed(&mut app)
            .unwrap_err()
            .starts_with("it holds code you have not allowed"));
    }

    #[test]
    fn signing_is_off_until_a_key_and_sign_on_save_are_chosen() {
        let (case, _) = case_with(&[("system/controlDict", "application foamRun;\n")]);
        let mut app = Workspace {
            case: case.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        assert!(!app.prefs.sign_on_save && app.prefs.signing_key.is_empty());
        app.sign_after_save();
        assert!(app.prefs_dialog.signing.is_none(), "off by default");
        app.prefs.sign_on_save = true;
        app.sign_after_save();
        assert!(app.prefs_dialog.signing.is_none(), "no key chosen");
        app.prefs.signing_key = "0000000000000000000000000000000000000000".into();
        app.case.clear();
        app.sign_after_save();
        assert!(app.prefs_dialog.signing.is_none(), "no case folder");
    }

    #[test]
    fn a_trusted_key_is_a_full_fingerprint_typed_or_kept() {
        let mut app = Workspace::default();
        app.prefs_dialog.trust_typed = "A9591F8A065C19A8".into();
        app.trust_typed_key();
        assert!(app.prefs.trusted_keys.is_empty());
        assert!(app.prefs_dialog.trust_note.is_some());
        assert_eq!(
            app.prefs_dialog.trust_typed, "A9591F8A065C19A8",
            "kept to fix"
        );
        app.prefs_dialog.trust_typed = "45b8 5402 dc2e d2fe 6589 4aa6 a959 1f8a 065c 19a8".into();
        app.trust_typed_key();
        app.prefs_dialog.trust_typed = "45B85402DC2ED2FE65894AA6A9591F8A065C19A8".into();
        app.trust_typed_key();
        assert_eq!(
            app.prefs.trusted_keys,
            ["45B85402DC2ED2FE65894AA6A9591F8A065C19A8"]
        );
        assert!(app.prefs_dialog.trust_note.is_none());
        assert!(app.prefs_dialog.trust_typed.is_empty());
        // A hand-edited file keeps only full fingerprints, once each.
        let prefs = Preferences {
            trusted_keys: vec![
                "45b85402dc2ed2fe65894aa6a9591f8a065c19a8".into(),
                "45B85402DC2ED2FE65894AA6A9591F8A065C19A8".into(),
                "short".into(),
            ],
            signing_key: "Ada".into(),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(
            prefs.trusted_keys,
            ["45B85402DC2ED2FE65894AA6A9591F8A065C19A8"]
        );
        assert_eq!(prefs.signing_key, "", "a name is not a key");
    }

    #[test]
    fn the_signing_section_is_named_and_off() {
        let ctx = context();
        let mut app = Workspace::default();
        open(&mut app, &ctx);
        app.prefs_dialog.state.section = PAGE_SECURITY;
        let names = until(&mut app, &ctx, "signing", |names| {
            names.iter().any(|n| n == "Signing key: None")
        });
        assert!(
            names.iter().any(|n| n == "Sign cases when saving"),
            "{names:?}"
        );
        assert!(
            names.iter().any(|n| n == "No keys are trusted yet."),
            "{names:?}"
        );
        assert!(
            names.iter().any(|n| n == "Fingerprint to trust"),
            "{names:?}"
        );
        app.prefs.trusted_keys = vec!["45B85402DC2ED2FE65894AA6A9591F8A065C19A8".into()];
        until(&mut app, &ctx, "forget", |names| {
            names
                .iter()
                .any(|n| n == "Forget key 45B85402DC2ED2FE65894AA6A9591F8A065C19A8")
        });
    }
}
