//! Meshing dictionary generation for OpenFOAM cases.
//!
//! Generates `blockMeshDict` and `snappyHexMeshDict` from a geometry bounding
//! box and an imported STL surface. The defaults reproduce the snappyHexMesh
//! configuration proven to mesh a solidcraft-exported washer STL end-to-end in
//! the Fluidcraft integration spike (OpenFOAM 14).
//!
//! These are pure string generators — no OpenFOAM binary required — so they are
//! unit-testable without a solver installed.

/// Axis-aligned bounding box of a triangulated surface, in solver units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundingBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl BoundingBox {
    /// Center point of the box.
    pub fn center(&self) -> [f64; 3] {
        [
            (self.min[0] + self.max[0]) / 2.0,
            (self.min[1] + self.max[1]) / 2.0,
            (self.min[2] + self.max[2]) / 2.0,
        ]
    }

    /// Largest edge length of the box.
    pub fn max_extent(&self) -> f64 {
        (self.max[0] - self.min[0])
            .max(self.max[1] - self.min[1])
            .max(self.max[2] - self.min[2])
    }
}

/// The External volume of an External flow case with neither a model nor
/// a set size: the one-metre cube of the baseline `blockMeshDict`
/// (`of.rs`).
pub const BASELINE_BOX: BoundingBox = BoundingBox {
    min: [0.; 3],
    max: [1.; 3],
};

/// The clearance of the generated box around a model with these bounds:
/// half its largest size.
pub fn generated_margin(model: &BoundingBox) -> f64 {
    0.5 * model.max_extent()
}

/// The External volume an external-flow case generates around a model with
/// these bounds when its size is not set: half the model's largest size
/// clear on every side, so snapping and boundary layers have room to
/// develop. The 3D view draws this box too (#184).
pub fn generated_box(model: &BoundingBox) -> BoundingBox {
    let margin = generated_margin(model);
    BoundingBox {
        min: model.min.map(|v| v - margin),
        max: model.max.map(|v| v + margin),
    }
}

/// Parameters controlling mesh generation.
#[derive(Debug, Clone)]
pub struct MeshingConfig {
    /// Bounding box of the imported geometry (must fit inside the blockMesh box).
    pub geometry: BoundingBox,
    /// Extra margin added around the geometry when sizing the blockMesh box.
    pub box_margin: f64,
    /// Target edge length of the blockMesh background mesh. snappyHexMesh needs a
    /// fine enough base to resolve the imported surface; too coarse a base (e.g.
    /// 1 cell) leaves the surface unresolved and drops its wall patch.
    pub base_cell_size: f64,
    /// Refinement level applied to cells intersecting the surface.
    pub surface_level: [u32; 2],
    /// Refinement level for cells inside the solid region.
    pub inside_level: u32,
    /// Global cell cap.
    pub max_global_cells: usize,
    /// Local cell cap before load balancing.
    pub max_local_cells: usize,
    /// Whether to add prism (boundary-layer) inflation layers.
    pub add_layers: bool,
    /// Outermost layer thickness relative to the undistorted outside-cell size.
    pub layer_final_thickness: f64,
    /// Boundary-layer count.
    pub layer_count: usize,
    /// Boundary-layer expansion ratio.
    pub layer_expansion_ratio: f64,
}

impl Default for MeshingConfig {
    fn default() -> Self {
        Self {
            geometry: BoundingBox {
                min: [0.0, 0.0, 0.0],
                max: [1.0, 1.0, 1.0],
            },
            box_margin: 0.0,
            base_cell_size: 0.004,
            surface_level: [2, 3],
            inside_level: 0,
            max_global_cells: 500_000,
            max_local_cells: 100_000,
            add_layers: false,
            layer_final_thickness: 0.5,
            layer_count: 5,
            layer_expansion_ratio: 1.2,
        }
    }
}

/// Generate a `blockMeshDict` hex box that encloses `bbox` with `margin` added
/// on every side. The box has one patch per face of the External volume
/// (`xMin` … `zMax`, [`crate::domain::BOX_PATCHES`]), each written in
/// `U`/`p` with its face's condition.
pub fn generate_block_mesh_dict(bbox: &BoundingBox, margin: f64, base_cell_size: f64) -> String {
    let min = [
        bbox.min[0] - margin,
        bbox.min[1] - margin,
        bbox.min[2] - margin,
    ];
    let max = [
        bbox.max[0] + margin,
        bbox.max[1] + margin,
        bbox.max[2] + margin,
    ];

    // Size the background mesh from a target cell size so snappyHexMesh has a
    // fine enough base to resolve the imported surface. At least 3 cells per
    // direction keeps the hex topology valid.
    let extent = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
    let divisions = |e: f64| ((e / base_cell_size).round() as i32).max(3);
    let (nx, ny, nz) = (
        divisions(extent[0]),
        divisions(extent[1]),
        divisions(extent[2]),
    );

    // 8 corner vertices in the standard OpenFOAM hex ordering, so the boundary
    // patch faces below line up with the baseline BCs:
    //   0: min,min,min   1: max,min,min   2: max,max,min   3: min,max,min
    //   4: min,min,max   5: max,min,max   6: max,max,max   7: min,max,max
    let corners: [[f64; 3]; 8] = [
        [min[0], min[1], min[2]],
        [max[0], min[1], min[2]],
        [max[0], max[1], min[2]],
        [min[0], max[1], min[2]],
        [min[0], min[1], max[2]],
        [max[0], min[1], max[2]],
        [max[0], max[1], max[2]],
        [min[0], max[1], max[2]],
    ];
    let fmt = |p: [f64; 3]| format!("{:.9e} {:.9e} {:.9e}", p[0], p[1], p[2]);

    let mut s = String::new();
    s.push_str(&foam_file_header("blockMeshDict"));
    s.push('\n');

    s.push_str("vertices\n(\n");
    for c in corners {
        s.push_str(&format!("    ({})\n", fmt(c)));
    }
    s.push_str(");\n\n");

    s.push_str("blocks\n(\n");
    s.push_str(&format!(
        "    hex (0 1 2 3 4 5 6 7) ({nx} {ny} {nz}) simpleGrading (1 1 1)\n"
    ));
    s.push_str(");\n\n");

    s.push_str("edges\n(\n);\n\n");

    s.push_str("boundary\n(\n");
    // One patch per face of the External volume (#182), named as
    // `crate::domain::Face::patch`: x-min (0 4 7 3), x-max (1 2 6 5),
    // y-min (0 1 5 4), y-max (3 7 6 2), z-min (0 3 2 1), z-max (4 5 6 7).
    for (face, quad) in crate::domain::Face::ALL.into_iter().zip([
        "0 4 7 3", "1 2 6 5", "0 1 5 4", "3 7 6 2", "0 3 2 1", "4 5 6 7",
    ]) {
        s.push_str(&format!(
            "    {}\n    {{\n        type patch;\n        faces (({quad}));\n    }}\n",
            face.patch()
        ));
    }
    s.push_str(");\n\n");

    s.push_str("mergePatchPairs\n(\n);\n");
    s
}

/// Generate a `snappyHexMeshDict` referencing the given STL surface.
///
/// `surface_name` and `surface_file` must match the entry written into the case
/// `constant/geometry/` directory. The generated dict includes every keyword
/// the integration spike proved necessary (an inside point, refinement
/// surfaces/regions, and a complete `meshQualityControls` block).
pub fn generate_snappy_hex_mesh_dict(
    config: &MeshingConfig,
    surface_name: &str,
    surface_file: &str,
) -> String {
    generate_snappy_hex_mesh_dict_at(
        config,
        surface_name,
        surface_file,
        config.geometry.min.map(|v| v - config.box_margin * 0.5),
    )
}

/// Generate with a validated explicit retained-fluid point.
pub fn generate_snappy_hex_mesh_dict_at(
    config: &MeshingConfig,
    surface_name: &str,
    surface_file: &str,
    center: [f64; 3],
) -> String {
    // insidePoint selects the retained FLUID region, not the solid interior.
    // A point strictly in the padding outside every geometry bound is exterior
    // even for concave solids; the surface centroid is not such a guarantee.

    let mut s = String::new();
    s.push_str(&foam_file_header("snappyHexMeshDict"));
    s.push('\n');

    s.push_str("castellatedMesh on;\n");
    s.push_str("snap            on;\n");
    s.push_str(&format!(
        "addLayers       {};\n\n",
        bool_word(config.add_layers)
    ));
    if config.add_layers {
        // Ask the mesher for the layer fields the M1–M3 check reads (#153):
        // a write-level flag, not a meshing control.
        s.push_str("writeFlags (layerFields);\n\n");
    }

    // Geometry section: the imported triSurface plus an inside refinement region.
    s.push_str("geometry\n{\n");
    s.push_str(&format!(
        "    {surface_name}\n    {{\n        type triSurface;\n        file \"{surface_file}\";\n    }}\n\n"
    ));
    if config.inside_level > 0 {
        s.push_str(&format!(
            "    {surface_name}_inside\n    {{\n        type surfaces;\n        surfaces (\"{surface_file}\");\n        mode inside;\n        level {level};\n    }}\n\n",
            level = config.inside_level
        ));
    }
    s.push_str("};\n\n");

    // Castellated mesh controls.
    s.push_str("castellatedMeshControls\n{\n");
    s.push_str(&format!("    maxLocalCells {};\n", config.max_local_cells));
    s.push_str(&format!(
        "    maxGlobalCells {};\n",
        config.max_global_cells
    ));
    s.push_str("    minRefinementCells 10;\n");
    s.push_str("    nCellsBetweenLevels 3;\n");
    s.push_str(&format!(
        "    insidePoint ({:.9e} {:.9e} {:.9e});\n",
        center[0], center[1], center[2]
    ));
    s.push_str("    allowFreeStandingZoneFaces true;\n");
    s.push_str("    resolveFeatureAngle 180;\n\n");

    s.push_str("    refinementSurfaces\n    {\n");
    s.push_str(&format!(
        "        {surface_name}\n        {{\n            level ({l} {h});\n            patchInfo\n            {{\n                type wall;\n            }}\n        }}\n    }}\n\n",
        l = config.surface_level[0],
        h = config.surface_level[1]
    ));

    s.push_str("    refinementRegions\n    {\n");
    if config.inside_level > 0 {
        s.push_str(&format!(
            "        {surface_name}_inside\n        {{\n            mode inside;\n            level {level};\n        }}\n\n",
            level = config.inside_level
        ));
    }
    s.push_str("    };\n};\n\n");

    // Snapping controls.
    s.push_str("snapControls\n{\n");
    s.push_str("    nSmoothPatch 3;\n");
    s.push_str("    tolerance 2.0;\n");
    s.push_str("    nSolveIter 30;\n");
    s.push_str("    nRelaxIter 5;\n");
    s.push_str("    nFeatureSnapIter 15;\n");
    s.push_str("    implicitFeatureSnap false;\n");
    s.push_str("    explicitFeatureSnap true;\n");
    s.push_str("    multiRegionFeatureSnap false;\n");
    s.push_str("};\n\n");

    // Layer controls.
    s.push_str("addLayersControls\n{\n");
    s.push_str("    relativeSizes true;\n");
    // When boundary layers are enabled, emit a `layers` subdict with a
    // per-patch `nSurfaceLayers` for every wall (audit 2026-11-05). snappyHexMesh
    // calls subDict("layers") unconditionally, so this must exist or it throws.
    if config.add_layers {
        s.push_str("    layers\n    {\n");
        // The model and the box's four sides, as before #182 (the faces
        // other than x-min and x-max), whatever their conditions: the mesh
        // does not change with a Boundary condition.
        for patch in ["yMin", "yMax", "zMin", "zMax", surface_name] {
            s.push_str(&format!(
                "        {patch}\n        {{\n            nSurfaceLayers {count};\n        }}\n",
                count = config.layer_count
            ));
        }
        s.push_str("    }\n\n");
    }
    s.push_str(&format!(
        "    expansionRatio {:.6};\n",
        config.layer_expansion_ratio
    ));
    s.push_str(&format!(
        "    finalLayerThickness {:.6};\n",
        config.layer_final_thickness
    ));
    s.push_str("    minThickness 1e-3;\n");
    s.push_str("    nGrow 0;\n");
    s.push_str("    featureAngle 100;\n");
    s.push_str("    nRelaxIter 3;\n");
    s.push_str("    nSmoothSurfaceNormals 1;\n");
    s.push_str("    nSmoothNormals 3;\n");
    s.push_str("    nSmoothThickness 2;\n");
    s.push_str("    maxFaceThicknessRatio 0.5;\n");
    s.push_str("    maxThicknessToMedialRatio 0.3;\n");
    s.push_str("    minMedialAxisAngle 90;\n");
    s.push_str("    nBufferCellsNoExtrude 0;\n");
    s.push_str("    nLayerIter 50;\n");
    s.push_str("};\n\n");

    // Mesh quality controls (complete set proven in the spike).
    s.push_str("meshQualityControls\n{\n");
    s.push_str("    maxNonOrtho 65;\n");
    s.push_str("    maxFaceSkew 20;\n");
    s.push_str("    maxExtensionAngle 40;\n");
    s.push_str("    minQuality 0.3;\n");
    s.push_str("    minVol 1e-13;\n");
    s.push_str("    minTetQuality 1e-14;\n");
    s.push_str("    maxConcave 120;\n");
    s.push_str("    maxInternalSkewness 4;\n");
    s.push_str("    maxBoundarySkewness 20;\n");
    s.push_str("    minFaceWeight 0.1;\n");
    s.push_str("    minVolRatio 0.1;\n");
    s.push_str("    minTwist 0.05;\n");
    s.push_str("    minDeterminant 0.05;\n");
    s.push_str("    errorReduction 0.5;\n");
    s.push_str("    nSmoothScale 3;\n");
    s.push_str("};\n\n");

    s.push_str("mergeTolerance 1e-6;\n");
    s
}

fn bool_word(b: bool) -> &'static str {
    if b {
        "on"
    } else {
        "off"
    }
}

fn foam_file_header(object: &str) -> String {
    format!(
        "/* Fluidcraft {object} */\nFoamFile {{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    location    \"system\";\n    object      {object};\n}}\n"
    )
}

#[cfg(test)]
mod tests {
    /// The generated box (#184: the 3D view draws the box the case gets)
    /// clears the model by half its largest size on every side.
    #[test]
    fn the_generated_box_clears_the_model_by_half_its_largest_size() {
        let model = super::BoundingBox {
            min: [0., -1., 2.],
            max: [4., 1., 3.],
        };
        assert_eq!(
            super::generated_box(&model),
            super::BoundingBox {
                min: [-2., -3., 0.],
                max: [6., 3., 5.],
            }
        );
    }
    use super::*;

    fn washer_bbox() -> BoundingBox {
        BoundingBox {
            min: [-0.02, -0.02, 0.0],
            max: [0.02, 0.02, 0.003],
        }
    }

    #[test]
    fn imported_solid_retains_exterior_padding_not_centroid() {
        let config = MeshingConfig {
            geometry: washer_bbox(),
            box_margin: 0.01,
            ..Default::default()
        };
        let dict = generate_snappy_hex_mesh_dict(&config, "part", "part.stl");
        assert!(dict.contains("insidePoint (-2.500000000e-2 -2.500000000e-2 -5.000000000e-3)"));
        assert!(!dict.contains("insidePoint (0.000000000e0 0.000000000e0 1.500000000e-3)"));
    }

    #[test]
    fn block_mesh_dict_has_a_patch_per_face() {
        let dict = generate_block_mesh_dict(&washer_bbox(), 0.01, 0.01);
        for patch in crate::domain::BOX_PATCHES {
            assert_eq!(
                dict.matches(&format!("    {patch}\n")).count(),
                1,
                "patch {patch}"
            );
        }
        assert_eq!(dict.matches("type patch;").count(), 6);
        // Brace balance.
        assert_eq!(
            dict.matches('{').count(),
            dict.matches('}').count(),
            "unbalanced braces"
        );
    }

    #[test]
    fn block_mesh_box_encloses_geometry() {
        let dict = generate_block_mesh_dict(&washer_bbox(), 0.01, 0.01);
        // Box should extend past the geometry min/max by the margin (0.01),
        // rendered in 9-decimal scientific notation.
        assert!(
            dict.contains("-3.000000000e-2"),
            "box should extend below -0.02"
        );
        assert!(
            dict.contains("3.000000000e-2"),
            "box should extend above 0.02"
        );
    }

    #[test]
    fn snappy_dict_references_surface_and_has_required_keys() {
        let config = MeshingConfig {
            geometry: washer_bbox(),
            box_margin: 0.01,
            ..Default::default()
        };
        let dict = generate_snappy_hex_mesh_dict(&config, "washer", "washer.stl");

        assert!(dict.contains("type triSurface;"));
        assert!(dict.contains("\"washer.stl\""));
        assert!(dict.contains("refinementSurfaces"));
        assert!(dict.contains("patchInfo"));
        assert!(dict.contains("insidePoint"));
        // outsidePoint was removed: the generator no longer drives cell removal
        // via an outside point; only the inside point seeds refinement.
        assert!(!dict.contains("outsidePoint"));
        assert!(dict.contains("allowFreeStandingZoneFaces"));
        assert!(dict.contains("resolveFeatureAngle 180"));
        // Full meshQualityControls proven set.
        for key in [
            "minVol",
            "minTetQuality",
            "maxConcave",
            "maxInternalSkewness",
            "maxBoundarySkewness",
            "minFaceWeight",
            "minVolRatio",
            "minTwist",
            "minDeterminant",
            "errorReduction",
            "nSmoothScale",
        ] {
            assert!(dict.contains(key), "missing meshQualityControls key {key}");
        }
        assert_eq!(
            dict.matches('{').count(),
            dict.matches('}').count(),
            "unbalanced braces"
        );
    }

    #[test]
    fn snappy_dict_adds_inside_region_when_level_positive() {
        let mut config = MeshingConfig {
            geometry: washer_bbox(),
            box_margin: 0.01,
            inside_level: 2,
            ..Default::default()
        };
        config.add_layers = true;
        let dict = generate_snappy_hex_mesh_dict(&config, "washer", "washer.stl");
        assert!(dict.contains("on;"), "addLayers on expected");
        assert!(dict.contains("washer_inside"));
        assert!(dict.contains("mode inside;"));
        // A `layers` subdict with per-patch nSurfaceLayers must exist when
        // addLayers is on, else snappyHexMesh's subDict("layers") throws.
        assert!(dict.contains("layers"), "layers subdict expected");
        assert!(dict.contains("nSurfaceLayers"), "nSurfaceLayers expected");
        assert_eq!(
            dict.matches('{').count(),
            dict.matches('}').count(),
            "unbalanced braces"
        );
    }

    #[test]
    fn layer_controls_include_foundation14_required_smoothing() {
        let config = MeshingConfig {
            add_layers: true,
            ..Default::default()
        };
        let dict = generate_snappy_hex_mesh_dict(&config, "part", "part.stl");
        for entry in [
            "nSmoothSurfaceNormals 1;",
            "nSmoothNormals 3;",
            "nSmoothThickness 2;",
            "minMedialAxisAngle 90;",
            "nRelaxIter 3;",
            "maxThicknessToMedialRatio 0.3;",
            "nSurfaceLayers 5;",
        ] {
            assert!(dict.contains(entry), "missing required layer entry {entry}");
        }
        assert!(!dict.contains("minMedianAxisAngle"));
    }

    #[test]
    fn layer_controls_preserve_custom_settings_and_wall_selection() {
        let config = MeshingConfig {
            add_layers: true,
            layer_count: 3,
            layer_expansion_ratio: 1.15,
            layer_final_thickness: 0.4,
            ..Default::default()
        };
        let dict = generate_snappy_hex_mesh_dict(&config, "part", "part.stl");
        for patch in ["yMin", "yMax", "zMin", "zMax", "part"] {
            assert!(dict.contains(&format!(
                "{patch}\n        {{\n            nSurfaceLayers 3;"
            )));
        }
        assert_eq!(dict.matches("nSurfaceLayers").count(), 5);
        assert!(dict.contains("expansionRatio 1.150000;"));
        assert!(dict.contains("finalLayerThickness 0.400000;"));
    }

    #[test]
    fn snappy_dict_emits_no_layers_subdict_when_disabled() {
        let config = MeshingConfig {
            geometry: washer_bbox(),
            box_margin: 0.01,
            ..Default::default()
        };
        assert!(!config.add_layers);
        let dict = generate_snappy_hex_mesh_dict(&config, "washer", "washer.stl");
        assert!(dict.contains("addLayers       off;"));
        // No per-patch layer definitions when layers are off.
        assert!(!dict.contains("nSurfaceLayers"));
        assert_eq!(
            dict.matches('{').count(),
            dict.matches('}').count(),
            "unbalanced braces"
        );
    }
}
