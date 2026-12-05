//! The built-in **Templates** (CONTEXT.md, docs/adr/0023): reusable
//! starting setups for a **New case**, one for **Internal flow** and one
//! for **External flow**, without geometry or results.
//!
//! Each is a text file under `templates/`, built into the app. Its `setup`
//! is the setup as File → Save setup as template… saves it in a document,
//! so a built-in template and a saved one start a case the same way, with
//! one shortening: its materials name the Default library material of each
//! body, and the study's Local copies are filled from the library when the
//! template is used ([`BuiltIn::setup`]). Two setup entries are made for
//! templates, because a template has no model yet:
//!
//! - `unplaced_conditions`: named **Boundary conditions** that are not on
//!   any faces yet. A model's face or region of the same name takes the
//!   condition; otherwise the user puts it on faces (or removes it), and
//!   Solve lists it until then.
//! - `flow_box_fits_model`: External flow's box is fitted around the first
//!   model imported, as Fit envelope around preview bounds does.
use crate::material_library::{self, StudyMaterials};
use anyhow::{ensure, Context, Result};
use serde::Deserialize;

/// The setup entry holding named conditions that are not on any faces.
pub const UNPLACED_CONDITIONS: &str = "unplaced_conditions";
/// The setup entry asking for the flow box to be fitted around the model.
pub const FLOW_BOX_FITS_MODEL: &str = "flow_box_fits_model";

/// The template files' format.
const FORMAT: u64 = 1;

/// The setup entries a built-in template may hold: those of a saved setup
/// that do not need a model (docs/adr/0023). The model's scale, its face
/// names and the older forms of the fluid and the temperature are left out.
const SETUP_KEYS: [&str; 9] = [
    "domain_enabled",
    "domain_setup",
    UNPLACED_CONDITIONS,
    FLOW_BOX_FITS_MODEL,
    "materials",
    "initial_conditions",
    "ranks",
    "unit_system",
    "field_units",
];

/// The built-in template files, in the order they are offered.
const FILES: [&str; 2] = [
    include_str!("../templates/internal-flow.json"),
    include_str!("../templates/external-flow.json"),
];

/// The Internal flow template's place in [`built_in`].
pub const INTERNAL_FLOW: usize = 0;
/// The External flow template's place in [`built_in`].
pub const EXTERNAL_FLOW: usize = 1;

/// One built-in template.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuiltIn {
    format: u64,
    /// A stable name for tests and widget ids: "internal-flow".
    pub id: String,
    /// The plain name shown: "Internal flow".
    pub title: String,
    /// One line saying what it starts with.
    pub description: String,
    /// The setup, with materials as body key → Default library reference.
    setup: serde_json::Value,
}

impl BuiltIn {
    /// The setup as a saved document holds it: each assigned material with
    /// its Local copy from the Default library.
    pub fn setup(&self) -> serde_json::Value {
        let mut setup = self.setup.clone();
        let mut materials = StudyMaterials::default();
        if let Some(assignments) = self.setup["materials"]["assignments"].as_object() {
            for (key, reference) in assignments {
                let material = reference
                    .as_str()
                    .and_then(material_library::lookup)
                    .expect("built-in template materials are checked by tests");
                materials.assign(std::slice::from_ref(key), &material);
            }
        }
        setup["materials"] = materials.value();
        setup
    }
    /// Whether it sets Internal flow (otherwise External flow).
    pub fn internal(&self) -> bool {
        self.setup["domain_setup"]["internal"].is_object()
    }
}

fn parse(text: &str) -> Result<BuiltIn> {
    let template: BuiltIn = serde_json::from_str(text).context("reading a built-in template")?;
    ensure!(
        template.format == FORMAT,
        "built-in template {} has format {}",
        template.id,
        template.format
    );
    let setup = (template.setup.as_object())
        .with_context(|| format!("built-in template {} has no setup", template.id))?;
    for key in setup.keys() {
        ensure!(
            SETUP_KEYS.contains(&key.as_str()),
            "built-in template {} has the setup entry {key}, which a template does not hold",
            template.id
        );
    }
    if let Some(unplaced) = setup.get(UNPLACED_CONDITIONS) {
        serde_json::from_value::<
            std::collections::BTreeMap<String, crate::internal_flow::Boundary>,
        >(unplaced.clone())
        .with_context(|| {
            format!(
                "built-in template {} has {UNPLACED_CONDITIONS} that are not boundary conditions",
                template.id
            )
        })?;
    }
    if let Some(fits) = setup.get(FLOW_BOX_FITS_MODEL) {
        ensure!(
            fits.is_boolean(),
            "built-in template {} has {FLOW_BOX_FITS_MODEL} {fits}, not true or false",
            template.id
        );
    }
    if let Some(assignments) = template.setup["materials"]["assignments"].as_object() {
        for reference in assignments.values() {
            let known = reference.as_str().and_then(material_library::lookup);
            ensure!(
                known.is_some(),
                "built-in template {} assigns {reference}, which the Default library does not have",
                template.id
            );
        }
    }
    Ok(template)
}

/// The built-in templates, in the order they are offered.
pub fn built_in() -> &'static [BuiltIn] {
    static TEMPLATES: std::sync::OnceLock<Vec<BuiltIn>> = std::sync::OnceLock::new();
    TEMPLATES.get_or_init(|| {
        FILES
            .iter()
            .map(|text| parse(text).expect("built-in templates are checked by tests"))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::internal_flow::{Boundary, InternalFlow};
    use crate::material_library::{Library, MaterialType};

    /// The materials a template assigns, with their Default library data.
    fn materials(assign: &[(&str, MaterialType, &str)]) -> StudyMaterials {
        let mut out = StudyMaterials::default();
        for (key, kind, id) in assign {
            let reference = material_library::reference(Library::Default, *kind, id);
            let material = material_library::lookup(&reference).expect(&reference);
            out.assign(&[key.to_string()], &material);
        }
        out
    }

    #[test]
    fn there_is_one_internal_and_one_external_flow_template_with_plain_names() {
        let templates = built_in();
        assert_eq!(templates.len(), 2);
        let internal = &templates[INTERNAL_FLOW];
        let external = &templates[EXTERNAL_FLOW];
        assert_eq!(
            (internal.id.as_str(), internal.title.as_str()),
            ("internal-flow", "Internal flow")
        );
        assert_eq!(
            (external.id.as_str(), external.title.as_str()),
            ("external-flow", "External flow")
        );
        assert!(internal.internal() && !external.internal());
        for template in templates {
            let line = &template.description;
            assert!(!line.is_empty() && !line.contains('\n'), "{line}");
            assert!(line.chars().count() <= 100, "one short line: {line}");
        }
    }

    /// Internal flow: water in the model's body (the fluid region).
    /// External flow: air in the flow box, and the first Default solid in
    /// the part, which only bounds the fluid. Each with its Local copy, at
    /// the default Environment, as a saved setup holds them.
    #[test]
    fn templates_assign_default_library_materials_with_their_local_copies() {
        let expected = [
            materials(&[("body", MaterialType::Fluid, "water")]),
            materials(&[
                ("flow_box", MaterialType::Fluid, "dry_air"),
                ("body", MaterialType::Solid, "aluminium-6061-t6"),
            ]),
        ];
        for (template, expected) in built_in().iter().zip(expected) {
            let setup = template.setup();
            assert_eq!(setup["materials"], expected.value(), "{}", template.id);
            let read = StudyMaterials::from_value(&setup["materials"]);
            assert_eq!(read, expected, "{}", template.id);
        }
    }

    #[test]
    fn the_internal_flow_template_has_an_inlet_and_an_outlet_on_no_faces() {
        let setup = &built_in()[INTERNAL_FLOW].setup();
        let flow: InternalFlow =
            serde_json::from_value(setup["domain_setup"]["internal"].clone()).unwrap();
        // The pipe example's base run: 0.5 mm cells, 3 wall layers, laminar.
        assert_eq!(flow.cell_size, 0.0005);
        assert_eq!(flow.wall_layers, 3);
        assert!(flow.momentum.is_laminar());
        assert!(flow.boundaries.is_empty(), "no faces, so no regions");
        let unplaced: std::collections::BTreeMap<String, Boundary> =
            serde_json::from_value(setup[UNPLACED_CONDITIONS].clone()).unwrap();
        assert_eq!(
            unplaced,
            [
                ("inlet".to_string(), Boundary::velocity(0.1)),
                ("outlet".to_string(), Boundary::pressure(0.)),
            ]
            .into()
        );
        assert_eq!(setup["domain_enabled"], true);
    }

    #[test]
    fn the_external_flow_template_fits_its_box_around_the_model() {
        let setup = &built_in()[EXTERNAL_FLOW].setup();
        assert_eq!(setup["domain_enabled"], true);
        assert_eq!(setup[FLOW_BOX_FITS_MODEL], true);
        assert!(setup["domain_setup"]["internal"].is_null());
        assert_eq!(
            setup["domain_setup"]["inlet_velocity"],
            serde_json::json!([0.1, 0.0, 0.0])
        );
        assert_eq!(setup["domain_setup"]["outlet_pressure_pa"], 0.0);
        assert!(setup.get(UNPLACED_CONDITIONS).is_none());
    }

    #[test]
    fn a_template_file_of_another_format_or_without_a_setup_is_refused() {
        let file = |format: u64, setup: &str| {
            format!(
                r#"{{"format":{format},"id":"x","title":"X","description":"x","setup":{setup}}}"#
            )
        };
        assert!(parse(&file(1, "{}")).is_ok());
        assert!(parse(&file(2, "{}")).is_err());
        assert!(parse(&file(1, "null")).is_err());
        assert!(parse(
            r#"{"format":1,"id":"x","title":"X","description":"x","setup":{},"more":1}"#
        )
        .is_err());
        let unknown = r#"{"materials":{"assignments":{"body":"default/fluid/no-such"}}}"#;
        assert!(parse(&file(1, unknown)).is_err());
    }

    /// Why the file with `setup` is refused.
    fn refusal(setup: &str) -> String {
        let file =
            format!(r#"{{"format":1,"id":"x","title":"X","description":"x","setup":{setup}}}"#);
        format!("{:#}", parse(&file).expect_err(setup))
    }

    #[test]
    fn waiting_conditions_that_are_not_boundary_conditions_are_refused() {
        let file = |unplaced: &str| {
            format!(
                r#"{{"format":1,"id":"x","title":"X","description":"x","setup":{{"unplaced_conditions":{unplaced}}}}}"#
            )
        };
        let good = r#"{"inlet":{"type":"velocity_inlet","speed":0.1}}"#;
        assert!(parse(&file(good)).is_ok());
        for bad in [
            r#"{"inlet":{"type":"no_such_type"}}"#,
            r#"{"inlet":{"type":"velocity_inlet","speed":"fast"}}"#,
            r#"["inlet"]"#,
            "true",
        ] {
            let said = refusal(&format!(r#"{{"unplaced_conditions":{bad}}}"#));
            assert!(said.contains("not boundary conditions"), "{bad}: {said}");
        }
    }

    #[test]
    fn a_flow_box_fit_flag_that_is_not_true_or_false_is_refused() {
        for good in ["true", "false"] {
            let file = format!(
                r#"{{"format":1,"id":"x","title":"X","description":"x","setup":{{"flow_box_fits_model":{good}}}}}"#
            );
            assert!(parse(&file).is_ok(), "{good}");
        }
        for bad in ["1", r#""true""#, "null"] {
            let said = refusal(&format!(r#"{{"flow_box_fits_model":{bad}}}"#));
            assert!(said.contains("not true or false"), "{bad}: {said}");
        }
    }

    #[test]
    fn a_setup_entry_a_template_does_not_hold_is_refused() {
        for key in [
            "face_names",
            "scale",
            "fluid",
            "flow_box_fit",
            "no_such_entry",
        ] {
            let said = refusal(&format!(r#"{{"{key}":[]}}"#));
            assert!(said.contains("a template does not hold"), "{key}: {said}");
        }
    }
}
