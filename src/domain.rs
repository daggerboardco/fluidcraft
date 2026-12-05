//! Supported single-phase box / external-solid setup, shared by native and CLI.
use crate::meshing::BoundingBox;
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    pub envelope_min: [f64; 3],
    pub envelope_max: [f64; 3],
    /// Retained exterior fluid point in metres, not a solid-interior selector.
    pub fluid_point: [f64; 3],
    pub cell_size: f64,
    pub inlet_velocity: [f64; 3],
    /// The outlet's static gage pressure in Pa, relative to the Scenario's
    /// Environment pressure. `0/p` gets it as p/ρ ([`crate::pressure`]);
    /// older saved forms held that kinematic value as `outlet_pressure`.
    #[serde(default)]
    pub outlet_pressure_pa: f64,
    /// Internal flow (docs/adr/0002): mesh the inside of a named-region Fluid
    /// region STL instead of a box. The box fields above are then unused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub internal: Option<crate::internal_flow::InternalFlow>,
}
impl Default for Setup {
    fn default() -> Self {
        Self {
            envelope_min: [0.; 3],
            envelope_max: [1.; 3],
            fluid_point: [0.05; 3],
            cell_size: 0.1,
            inlet_velocity: [0.1, 0., 0.],
            outlet_pressure_pa: 0.,
            internal: None,
        }
    }
}
impl Setup {
    /// This setup with every length multiplied by `factor`: Change length
    /// units → resize keeps the numbers in the new unit, so the model and
    /// every length set for it grow or shrink together. Velocities and
    /// pressures are not lengths and are kept.
    pub fn scaled(&self, factor: f64) -> Self {
        let mut setup = self.clone();
        for (_, value) in setup.box_lengths_mut() {
            *value *= factor;
        }
        setup.internal = self.internal.as_ref().map(|flow| flow.scaled(factor));
        setup
    }
    /// Every length of the box setup, by name; the internal flow's are
    /// [`crate::internal_flow::InternalFlow::lengths_mut`].
    pub fn box_lengths_mut(&mut self) -> Vec<(&'static str, &mut f64)> {
        const NAMES: [[&str; 3]; 3] = [
            ["envelope_min.x", "envelope_min.y", "envelope_min.z"],
            ["envelope_max.x", "envelope_max.y", "envelope_max.z"],
            ["fluid_point.x", "fluid_point.y", "fluid_point.z"],
        ];
        let points = [
            &mut self.envelope_min,
            &mut self.envelope_max,
            &mut self.fluid_point,
        ];
        let mut lengths: Vec<_> = (NAMES.iter().zip(points))
            .flat_map(|(names, point)| names.iter().copied().zip(point.iter_mut()))
            .collect();
        lengths.push(("cell_size", &mut self.cell_size));
        lengths
    }
    pub fn envelope(&self) -> BoundingBox {
        BoundingBox {
            min: self.envelope_min,
            max: self.envelope_max,
        }
    }
    pub fn validate(&self, solid: Option<BoundingBox>) -> Result<()> {
        if let Some(internal) = &self.internal {
            // The fluid region's own regions are checked when its STL is read.
            return internal.validate();
        }
        ensure!(
            self.envelope_min
                .iter()
                .chain(&self.envelope_max)
                .chain(&self.fluid_point)
                .chain(&self.inlet_velocity)
                .all(|v| v.is_finite())
                && self.cell_size.is_finite()
                && self.outlet_pressure_pa.is_finite(),
            "All domain and boundary values must be finite"
        );
        ensure!(self.cell_size > 0., "Background cell size must be positive");
        ensure!(
            self.inlet_velocity[0] > 0.,
            "Inlet x velocity must be positive for the supported inlet/outlet roles"
        );
        let mut cells = 1.0;
        for i in 0..3 {
            let extent = self.envelope_max[i] - self.envelope_min[i];
            ensure!(
                extent.is_finite() && extent > 0.,
                "Envelope minimum must be below maximum on every axis"
            );
            ensure!(
                self.fluid_point[i] > self.envelope_min[i]
                    && self.fluid_point[i] < self.envelope_max[i],
                "Fluid point must be strictly inside the envelope"
            );
            cells *= (extent / self.cell_size).round().max(3.);
        }
        ensure!(
            cells.is_finite() && cells <= 500_000.,
            "Background mesh exceeds the supported 500000-cell cap"
        );
        if let Some(s) = solid {
            ensure!(
                (0..3).all(|i| s.min[i].is_finite()
                    && s.max[i].is_finite()
                    && s.min[i] < s.max[i]
                    && s.min[i] > self.envelope_min[i]
                    && s.max[i] < self.envelope_max[i]),
                "Imported solid bounds must fit strictly inside the envelope"
            );
            ensure!((0..3).any(|i| self.fluid_point[i] < s.min[i] || self.fluid_point[i] > s.max[i]), "External fluid point must be outside the solid bounding box; internal-volume extraction is unsupported");
        }
        Ok(())
    }
    pub fn box_snappy(&self, template: &str) -> String {
        let vector = |v: [f64; 3]| format!("({} {} {})", v[0], v[1], v[2]);
        template
            .replace(
                "min (0 0 0);",
                &format!("min {};", vector(self.envelope_min)),
            )
            .replace(
                "max (1 1 1);",
                &format!("max {};", vector(self.envelope_max)),
            )
            .replace(
                "insidePoint (0.5 0.5 0.5);",
                &format!("insidePoint {};", vector(self.fluid_point)),
            )
    }
    pub fn block_mesh(&self) -> String {
        crate::meshing::generate_block_mesh_dict(&self.envelope(), 0., self.cell_size)
    }
    /// `0/U` and `0/p`; the outlet pressure is written as p/ρ with the
    /// fluid's density `density_kg_m3` ([`crate::pressure::written`]).
    pub fn fields(
        &self,
        surface: Option<&str>,
        density_kg_m3: Option<f64>,
    ) -> Result<(String, String)> {
        let outlet = crate::pressure::written(self.outlet_pressure_pa, density_kg_m3)?;
        let v = self.inlet_velocity;
        let vector = format!("({} {} {})", v[0], v[1], v[2]);
        let mut u = format!(
            "FoamFile {{ version 2.0; format ascii; class volVectorField; object U; }}
dimensions [0 1 -1 0 0 0 0];
internalField uniform {vector};
boundaryField
{{
inlet {{ type fixedValue; value uniform {vector}; }}
outlet {{ type zeroGradient; }}
"
        );
        let mut p = format!(
            "FoamFile {{ version 2.0; format ascii; class volScalarField; object p; }}
dimensions [0 2 -2 0 0 0 0];
internalField uniform {};
boundaryField
{{
inlet {{ type zeroGradient; }}
outlet {{ type fixedValue; value uniform {}; }}
",
            outlet, outlet
        );
        for patch in [
            Some("lowerWall"),
            Some("upperWall"),
            Some("sideWalls"),
            surface,
        ]
        .into_iter()
        .flatten()
        {
            u.push_str(&format!(
                "{patch} {{ type noSlip; }}
"
            ));
            p.push_str(&format!(
                "{patch} {{ type zeroGradient; }}
"
            ));
        }
        u.push_str(
            "}
",
        );
        p.push_str(
            "}
",
        );
        Ok((u, p))
    }
}
/// Private temporary conversion workspace, removed after owned converter cleanup.
pub(crate) struct Staging {
    pub path: std::path::PathBuf,
    retain: std::sync::atomic::AtomicBool,
}
impl Staging {
    pub fn preserve(&self) {
        self.retain
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn new() -> Result<Self> {
        use std::os::unix::fs::DirBuilderExt;
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        for _ in 0..100 {
            let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            // The app's own working folder, not a test folder (see clippy.toml).
            #[allow(clippy::disallowed_methods)]
            let path =
                std::env::temp_dir().join(format!("fluidcraft-domain-{}-{id}", std::process::id()));
            match std::fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => {
                    return Ok(Self {
                        path,
                        retain: std::sync::atomic::AtomicBool::new(false),
                    })
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        anyhow::bail!("Unable to allocate private conversion staging")
    }
}
impl Drop for Staging {
    fn drop(&mut self) {
        if !self.retain.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resizing_scales_every_length_and_nothing_else() {
        let mut setup = Setup {
            internal: Some(crate::internal_flow::InternalFlow {
                momentum: crate::internal_flow::Momentum::KOmegaSst {
                    turbulence_intensity: 0.05,
                    mixing_length: Some(0.002),
                },
                ..Default::default()
            }),
            ..Default::default()
        };
        setup.internal.as_mut().unwrap().cell_size = 0.004;
        let resized = setup.scaled(25.4);
        assert_eq!(resized.envelope_max, [25.4; 3]);
        assert_eq!(resized.fluid_point, [0.05 * 25.4; 3]);
        assert_eq!(resized.cell_size, 0.1 * 25.4);
        assert_eq!(resized.inlet_velocity, setup.inlet_velocity, "not a length");
        assert_eq!(resized.outlet_pressure_pa, setup.outlet_pressure_pa);
        let flow = resized.internal.unwrap();
        assert_eq!(flow.cell_size, 0.004 * 25.4);
        assert_eq!(
            flow.momentum,
            crate::internal_flow::Momentum::KOmegaSst {
                turbulence_intensity: 0.05,
                mixing_length: Some(0.002 * 25.4)
            }
        );
        assert_eq!(setup.scaled(1.0), setup);
    }
    #[test]
    fn staging_cleanup_respects_uncertain_owner() {
        let temp = Staging::new().unwrap();
        let path = temp.path.clone();
        drop(temp);
        assert!(!path.exists());
        let temp = Staging::new().unwrap();
        let path = temp.path.clone();
        temp.preserve();
        drop(temp);
        assert!(path.exists());
        std::fs::remove_dir_all(path).unwrap();
    }
    #[tokio::test]
    async fn translated_box_uses_selected_region() {
        let temp = Staging::new().unwrap();
        let case = temp.path.join("case");
        let setup = Setup {
            envelope_min: [2.; 3],
            envelope_max: [3.; 3],
            fluid_point: [2.05; 3],
            ..Default::default()
        };
        crate::of::create_case_with_setup(
            &case,
            false,
            None,
            Some(&setup),
            &crate::initial::FieldInputs::default(),
        )
        .await
        .unwrap();
        let text = std::fs::read_to_string(case.join("system/snappyHexMeshDict")).unwrap();
        assert!(text.contains("min (2 2 2);"));
        assert!(text.contains("max (3 3 3);"));
        assert!(text.contains("insidePoint (2.05 2.05 2.05);"));
        assert!(!text.contains("insidePoint (0.5 0.5 0.5)"));
    }
    #[tokio::test]
    async fn rejected_import_leaves_destination_retryable() {
        use std::os::unix::fs::PermissionsExt;
        let temp = Staging::new().unwrap();
        let converter = temp.path.join("converter");
        std::fs::write(
            &converter,
            "#!/bin/sh
while [ $# -gt 0 ]; do if [ \"$1\" = --out ]; then shift; out=$1; fi; shift; done
cat > \"$out\" <<'STL'
solid part
facet normal 0 0 1
outer loop
vertex 0.2 0.2 0.2
vertex 0.8 0.2 0.2
vertex 0.2 0.8 0.8
endloop
endfacet
endsolid part
STL
",
        )
        .unwrap();
        std::fs::set_permissions(&converter, std::fs::Permissions::from_mode(0o700)).unwrap();
        let input = temp.path.join("part.step");
        std::fs::write(&input, "fixture").unwrap();
        let profile = crate::of::GeometryProfile {
            input,
            scale: 1.,
            solidcraft: Some(converter),
            add_layers: false,
        };
        let case = temp.path.join("case");
        let mut setup = Setup {
            fluid_point: [0.5; 3],
            ..Default::default()
        };
        assert!(crate::of::create_case_with_setup(
            &case,
            false,
            Some(profile.clone()),
            Some(&setup),
            &crate::initial::FieldInputs::default()
        )
        .await
        .is_err());
        assert!(!case.exists());
        setup.fluid_point = [0.05; 3];
        crate::of::create_case_with_setup(
            &case,
            false,
            Some(profile),
            Some(&setup),
            &crate::initial::FieldInputs::default(),
        )
        .await
        .unwrap();
        assert!(case.join("constant/geometry/part.stl").exists());
        assert!(case.join("fluidcraft-domain.json").exists());
    }
    #[tokio::test]
    async fn explicit_case_files_and_rejection() {
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let root = test_dir.path().join("domain-generation");
        let setup = Setup {
            envelope_max: [2., 1., 1.],
            inlet_velocity: [0.25, 0.01, 0.],
            // 2000 Pa gage in a fluid of 1000 kg/m³: 2 m²/s² in 0/p.
            outlet_pressure_pa: 2000.,
            ..Default::default()
        };
        crate::of::create_case_with_setup(
            &root,
            false,
            None,
            Some(&setup),
            &crate::initial::FieldInputs::with_density(1000.),
        )
        .await
        .unwrap();
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        assert!(read("system/blockMeshDict").contains("(20 10 10)"));
        // The inlet gets the velocity; the fluid starts at rest (the
        // default initial condition), so the internal field is zero.
        let line = |file: &str, start: &str| {
            read(file)
                .lines()
                .find(|l| l.starts_with(start))
                .unwrap_or_else(|| panic!("{file}: no {start} line"))
                .to_owned()
        };
        assert_eq!(
            line("0/U", "internalField"),
            "internalField uniform (0 0 0);"
        );
        assert_eq!(
            line("0/U", "inlet"),
            "inlet { type fixedValue; value uniform (0.25 0.01 0); }"
        );
        assert_eq!(line("0/p", "internalField"), "internalField uniform 0;");
        assert!(read("0/p").contains("value uniform 2;"));
        assert_eq!(
            serde_json::from_str::<Setup>(&read("fluidcraft-domain.json")).unwrap(),
            setup
        );
        for patch in ["inlet", "outlet", "lowerWall", "upperWall", "sideWalls"] {
            assert!(read("0/U").contains(patch));
            assert!(read("0/p").contains(patch));
        }
        let before = read("0/U");
        assert!(crate::of::create_case(&root, true).await.is_err());
        assert!(crate::of::create_case_with_setup(
            &root,
            true,
            None,
            Some(&setup),
            &crate::initial::FieldInputs::default()
        )
        .await
        .is_err());
        assert_eq!(before, read("0/U"));
        let mut invalid = setup.clone();
        invalid.cell_size = f64::NAN;
        assert!(crate::of::create_case_with_setup(
            &root,
            true,
            None,
            Some(&invalid),
            &crate::initial::FieldInputs::default()
        )
        .await
        .is_err());
        assert_eq!(before, read("0/U"));
        let config = crate::meshing::MeshingConfig::default();
        let dict = crate::meshing::generate_snappy_hex_mesh_dict_at(
            &config,
            "part",
            "part.stl",
            setup.fluid_point,
        );
        assert!(dict.contains("insidePoint (5.000000000e-2 5.000000000e-2 5.000000000e-2)"));
        let (u, p) = setup.fields(Some("part"), Some(1000.)).unwrap();
        // Without a fluid, a pressure other than 0 Pa is not written.
        let error = setup.fields(None, None).unwrap_err().to_string();
        assert!(error.contains("Assign a fluid"), "{error}");
        assert!(u.contains("part { type noSlip; }"));
        assert!(p.contains("part { type zeroGradient; }"));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn rejects_invalid_numbers_and_regions() {
        let valid = Setup::default();
        valid.validate(None).unwrap();
        for bad in [f64::NAN, f64::INFINITY, 0., -1.] {
            let mut s = valid.clone();
            s.cell_size = bad;
            assert!(s.validate(None).is_err());
        }
        let mut s = valid.clone();
        s.envelope_max[0] = 0.;
        assert!(s.validate(None).is_err());
        s = valid.clone();
        s.fluid_point[0] = 0.;
        assert!(s.validate(None).is_err());
        s = valid.clone();
        s.inlet_velocity[0] = -0.1;
        assert!(s.validate(None).is_err());
        s = valid.clone();
        s.cell_size = 1e-20;
        assert!(s.validate(None).is_err());
        let solid = BoundingBox {
            min: [0.2; 3],
            max: [0.8; 3],
        };
        valid.validate(Some(solid)).unwrap();
        s = valid.clone();
        s.fluid_point = [0.5; 3];
        assert!(s.validate(Some(solid)).is_err());
        assert!(valid
            .validate(Some(BoundingBox {
                min: [0.; 3],
                max: [0.8; 3]
            }))
            .is_err());
    }
}
