//! The External volume's faces take Boundary conditions (#182,
//! docs/adr/0010): each face's condition, the case files written for it,
//! what Solve needs, and the setups saved before.
use super::*;
use crate::internal_flow::Profile;

/// Written with a fluid of 1000 kg/m³ (2000 Pa is 2 m²/s² in `0/p`).
fn inputs() -> crate::initial::FieldInputs {
    crate::initial::FieldInputs::with_density(1000.)
}

/// The entry of `patch` in a written field file, with single spaces.
fn entry(field: &str, patch: &str) -> String {
    field
        .lines()
        .find(|l| l.starts_with(&format!("{patch} {{")))
        .unwrap_or_else(|| panic!("no {patch} in {field}"))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Faces with Slip/Symmetry everywhere but `set`.
fn faces(set: &[(Face, Boundary)]) -> ExternalFaces {
    let mut faces = ExternalFaces::default();
    for face in Face::ALL {
        faces.set(face, Boundary::Slip {});
    }
    for (face, boundary) in set {
        faces.set(*face, boundary.clone());
    }
    faces
}

#[test]
fn each_face_has_its_key_patch_and_outward_normal() {
    let table = [
        (Face::XMin, "x-min", "xMin", [-1., 0., 0.]),
        (Face::XMax, "x-max", "xMax", [1., 0., 0.]),
        (Face::YMin, "y-min", "yMin", [0., -1., 0.]),
        (Face::YMax, "y-max", "yMax", [0., 1., 0.]),
        (Face::ZMin, "z-min", "zMin", [0., 0., -1.]),
        (Face::ZMax, "z-max", "zMax", [0., 0., 1.]),
    ];
    for (face, key, patch, outward) in table {
        assert_eq!(face.key(), key);
        assert_eq!(face.patch(), patch);
        assert_eq!(face.outward(), outward, "{key}");
        assert_eq!(Face::from_key(key), Some(face));
    }
    assert_eq!(Face::ALL.map(Face::patch), BOX_PATCHES);
    assert_eq!(Face::from_key("front"), None);
}

/// A new External flow study: a Velocity inlet on x-min, a Pressure
/// outlet on x-max, Slip/Symmetry on the other four (#182).
#[test]
fn a_new_study_starts_with_inlet_x_min_outlet_x_max_and_slip_elsewhere() {
    let faces = ExternalFaces::default();
    assert_eq!(faces.get(Face::XMin), &Boundary::velocity(0.1));
    assert_eq!(faces.get(Face::XMax), &Boundary::pressure(0.));
    for face in [Face::YMin, Face::YMax, Face::ZMin, Face::ZMax] {
        assert_eq!(faces.get(face), &Boundary::Slip {}, "{face:?}");
    }
    assert_eq!(Setup::default().faces, faces);
    faces.validate().unwrap();
}

/// Every face takes each condition type, and the case writer writes it in
/// `0/U` and `0/p` as Internal flow writes the same type on a surface:
/// velocities into the fluid along the face's inward normal, flow rates
/// by `flowRateInletVelocity`, pressures fixed or total, slip and no-slip.
#[test]
fn every_face_takes_each_condition_as_internal_flow_writes_it() {
    let reversed = Boundary::VelocityInlet {
        speed: 2.,
        profile: Profile::Constant,
        reverse: true,
    };
    let developed = Boundary::VelocityInlet {
        speed: 2.,
        profile: Profile::FullyDeveloped,
        reverse: false,
    };
    let volume = Boundary::VolumeFlowRate {
        volume_flow_m3_s: 1e-3,
        profile: Profile::Constant,
        reverse: false,
    };
    let mass = Boundary::MassFlowRate {
        mass_flow_kg_s: 2.,
        reverse: false,
    };
    let total = Boundary::PressureOutlet {
        pressure_pa: 2000.,
        absolute: false,
        total: true,
    };
    for face in Face::ALL {
        let patch = face.patch();
        let inward = face.outward().map(|v| if v == 0. { 0. } else { -2. * v });
        let vector = format!("({} {} {})", inward[0], inward[1], inward[2]);
        let back = format!(
            "({} {} {})",
            -inward[0] + 0.,
            -inward[1] + 0.,
            -inward[2] + 0.
        );
        let table: [(Boundary, String, &str); 9] = [
            (
                Boundary::velocity(2.),
                format!("type fixedValue; value uniform {vector};"),
                "type zeroGradient;",
            ),
            (
                reversed.clone(),
                format!("type fixedValue; value uniform {back};"),
                "type zeroGradient;",
            ),
            (
                developed.clone(),
                "type flowRateInletVelocity; meanVelocity 2; profile laminarBL; value uniform (0 0 0);".into(),
                "type zeroGradient;",
            ),
            (
                volume.clone(),
                "type flowRateInletVelocity; volumetricFlowRate 1e-3; value uniform (0 0 0);".into(),
                "type zeroGradient;",
            ),
            (
                mass.clone(),
                "type flowRateInletVelocity; volumetricFlowRate 2e-3; value uniform (0 0 0);".into(),
                "type zeroGradient;",
            ),
            (
                Boundary::pressure(2000.),
                "type pressureInletOutletVelocity; value uniform (0 0 0);".into(),
                "type fixedValue; value uniform 2;",
            ),
            (
                total.clone(),
                "type pressureInletOutletVelocity; value uniform (0 0 0);".into(),
                "type totalPressure; p0 uniform 2; value uniform 2;",
            ),
            (Boundary::Slip {}, "type slip;".into(), "type zeroGradient;"),
            (Boundary::Wall {}, "type noSlip;".into(), "type zeroGradient;"),
        ];
        for (boundary, u_expected, p_expected) in table {
            let [u, p, _, _] = faces(&[(face, boundary.clone())])
                .fields(None, &inputs())
                .unwrap();
            assert_eq!(
                entry(&u, patch),
                format!("{patch} {{ {u_expected} }}"),
                "{boundary:?}"
            );
            assert_eq!(
                entry(&p, patch),
                format!("{patch} {{ {p_expected} }}"),
                "{boundary:?}"
            );
            // The same text as Internal flow's writer gives a flat surface
            // with this outward normal.
            let (u_internal, p_internal) = crate::internal_flow::boundary_entries(
                patch,
                &boundary,
                1.,
                face.outward(),
                "laminarBL",
                &inputs(),
            )
            .unwrap();
            assert!(
                u.contains(&u_internal) && p.contains(&p_internal),
                "{boundary:?}"
            );
        }
    }
}

/// `0/nut` and `0/nuTilda` (laminar External flow, read by no solver):
/// zero gradient everywhere, and a fixed `nuTilda` on walls and where flow
/// comes in, as the box's inlet and walls had before.
#[test]
fn turbulence_fields_follow_each_faces_condition() {
    let table = [
        (
            Boundary::velocity(1.),
            "type fixedValue; value uniform 1e-05;",
        ),
        (Boundary::Wall {}, "type fixedValue; value uniform 1e-05;"),
        (Boundary::pressure(0.), "type zeroGradient;"),
        (Boundary::Slip {}, "type zeroGradient;"),
        (
            Boundary::VelocityInlet {
                speed: 1.,
                profile: Profile::Constant,
                reverse: true,
            },
            "type zeroGradient;",
        ),
    ];
    for (boundary, nu_tilda_expected) in table {
        let [_, _, nut, nu_tilda] = faces(&[(Face::YMax, boundary.clone())])
            .fields(None, &inputs())
            .unwrap();
        assert_eq!(entry(&nut, "yMax"), "yMax { type zeroGradient; }");
        assert_eq!(
            entry(&nu_tilda, "yMax"),
            format!("yMax {{ {nu_tilda_expected} }}"),
            "{boundary:?}"
        );
    }
}

/// Each field names the six faces and the model's surface once, with its
/// braces balanced.
#[test]
fn every_field_has_each_face_and_the_model_once() {
    let fields = ExternalFaces::default()
        .fields(Some("part"), &inputs())
        .unwrap();
    for field in &fields {
        assert_eq!(field.matches('{').count(), field.matches('}').count());
        for patch in BOX_PATCHES.into_iter().chain(["part"]) {
            assert_eq!(
                field.matches(&format!("\n{patch} {{")).count(),
                1,
                "{patch}: {field}"
            );
        }
    }
}

/// A Wall on z-min alone gives a ground plane: the other faces keep their
/// conditions.
#[test]
fn a_wall_on_z_min_alone_gives_a_ground_plane() {
    let mut ground = ExternalFaces::default();
    ground.set(Face::ZMin, Boundary::Wall {});
    ground.validate().unwrap();
    let [u, ..] = ground.fields(None, &inputs()).unwrap();
    let table = [
        ("xMin", "type fixedValue; value uniform (0.1 0 0);"),
        (
            "xMax",
            "type pressureInletOutletVelocity; value uniform (0 0 0);",
        ),
        ("yMin", "type slip;"),
        ("yMax", "type slip;"),
        ("zMin", "type noSlip;"),
        ("zMax", "type slip;"),
    ];
    for (patch, expected) in table {
        assert_eq!(entry(&u, patch), format!("{patch} {{ {expected} }}"));
    }
}

/// The inlet and the outlet can be on any faces: a Velocity on y-max
/// blowing down and a Pressure on y-min, the x faces Slip/Symmetry.
#[test]
fn an_inlet_and_an_outlet_can_be_on_any_faces() {
    let moved = faces(&[
        (Face::YMax, Boundary::velocity(3.)),
        (Face::YMin, Boundary::pressure(0.)),
    ]);
    moved.validate().unwrap();
    let [u, p, ..] = moved.fields(None, &inputs()).unwrap();
    assert_eq!(
        entry(&u, "yMax"),
        "yMax { type fixedValue; value uniform (0 -3 0); }"
    );
    assert_eq!(
        entry(&p, "yMin"),
        "yMin { type fixedValue; value uniform 0; }"
    );
    assert_eq!(entry(&u, "xMin"), "xMin { type slip; }");
    assert_eq!(entry(&u, "xMax"), "xMax { type slip; }");
}

/// Faces given a condition each.
type Conditions<'a> = &'a [(Face, Boundary)];

/// Solve is blocked until the faces have flow coming in and a pressure
/// condition, with what is missing named (docs/adr/0010).
#[test]
fn solve_needs_an_inflow_and_a_pressure_condition() {
    let leaving = Boundary::VelocityInlet {
        speed: 1.,
        profile: Profile::Constant,
        reverse: true,
    };
    let table: [(Conditions, Option<&str>); 7] = [
        (&[], Some(NO_INFLOW_OR_PRESSURE)),
        (
            &[(Face::XMin, Boundary::Wall {})],
            Some(NO_INFLOW_OR_PRESSURE),
        ),
        (&[(Face::XMin, Boundary::velocity(1.))], Some(NO_PRESSURE)),
        (&[(Face::XMax, Boundary::pressure(0.))], Some(NO_INFLOW)),
        // Flow leaving is no inflow.
        (
            &[(Face::XMin, leaving), (Face::XMax, Boundary::pressure(0.))],
            Some(NO_INFLOW),
        ),
        (
            &[
                (
                    Face::ZMax,
                    Boundary::MassFlowRate {
                        mass_flow_kg_s: 1.,
                        reverse: false,
                    },
                ),
                (Face::ZMin, Boundary::pressure(0.)),
            ],
            None,
        ),
        (
            &[
                (Face::XMin, Boundary::velocity(1.)),
                (Face::XMax, Boundary::pressure(0.)),
            ],
            None,
        ),
    ];
    for (set, missing) in table {
        let faces = faces(set);
        assert_eq!(faces.missing(), missing, "{set:?}");
        match missing {
            Some(why) => assert_eq!(faces.validate().unwrap_err().to_string(), why),
            None => faces.validate().unwrap(),
        }
    }
    for why in [NO_INFLOW_OR_PRESSURE, NO_INFLOW, NO_PRESSURE] {
        assert!(why.starts_with("Boundary conditions: "), "{why}");
    }
    // A case is written with faces that miss either: only Solve needs them.
    for (set, _) in table {
        let setup = Setup {
            faces: faces(set),
            ..Default::default()
        };
        setup.validate(None).unwrap();
        setup.faces.validate_values().unwrap();
    }
    // A face's own value is checked by its name too, also for writing.
    let bad = Setup {
        faces: faces(&[(Face::YMin, Boundary::velocity(0.))]),
        ..Default::default()
    };
    assert!(bad
        .validate(None)
        .unwrap_err()
        .to_string()
        .contains("`y-min`"));
    let error = faces(&[(Face::YMin, Boundary::velocity(0.))])
        .validate()
        .unwrap_err()
        .to_string();
    assert!(error.contains("`y-min`"), "{error}");
}

/// The box part of a setup, as JSON, with `extra` keys.
fn setup_json(extra: serde_json::Value) -> serde_json::Value {
    let mut value = serde_json::json!({
        "envelope_min": [0, 0, 0],
        "envelope_max": [1, 1, 1],
        "fluid_point": [0.05, 0.05, 0.05],
        "cell_size": 0.1
    });
    for (key, field) in extra.as_object().unwrap() {
        value[key] = field.clone();
    }
    value
}

/// Setups saved before #182 open with their inlet and outlet as saved and
/// Slip/Symmetry on the other faces (docs/adr/0026); #159's `outer_faces`
/// is read in where present; `faces` takes over the faces it names. Both
/// readers agree: a setup's ([`Setup`]) and a document's
/// ([`ExternalFaces::read`]).
#[test]
fn older_setups_open_with_their_conditions() {
    let wall = Boundary::Wall {};
    let table: [(serde_json::Value, Conditions); 6] = [
        (serde_json::json!({}), &[]),
        (
            serde_json::json!({"inlet_velocity": [0.25, 0.01, 0], "outlet_pressure_pa": 5}),
            &[
                (Face::XMin, Boundary::velocity(0.25)),
                (Face::XMax, Boundary::pressure(5.)),
            ],
        ),
        (
            serde_json::json!({"inlet_velocity": [0.25, 0, 0], "outer_faces": {"lower": "wall"}}),
            &[
                (Face::XMin, Boundary::velocity(0.25)),
                (Face::YMin, wall.clone()),
            ],
        ),
        (
            serde_json::json!({"outer_faces": {"upper": "wall", "sides": "slip"}}),
            &[(Face::YMax, wall.clone())],
        ),
        (
            serde_json::json!({"outer_faces": {"sides": "wall"}}),
            &[(Face::ZMin, wall.clone()), (Face::ZMax, wall.clone())],
        ),
        (
            serde_json::json!({"inlet_velocity": [0.3, 0, 0], "faces": {"z-min": {"type": "wall"}}}),
            &[
                (Face::XMin, Boundary::velocity(0.3)),
                (Face::ZMin, wall.clone()),
            ],
        ),
    ];
    for (extra, changed) in table {
        let mut expected = ExternalFaces::default();
        for (face, boundary) in changed {
            expected.set(*face, boundary.clone());
        }
        let value = setup_json(extra.clone());
        let setup: Setup = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(setup.faces, expected, "{extra}");
        let read = ExternalFaces::read(value.as_object().unwrap()).unwrap();
        assert_eq!(read, expected, "{extra}");
    }
}

/// A setup is saved with all six faces in `faces` and none of the older
/// keys, and reads back the same; Internal flow, with no External volume,
/// saves no faces.
#[test]
fn a_setup_saves_its_faces_and_reads_them_back() {
    let mut setup = Setup::default();
    setup.faces.set(Face::ZMin, Boundary::Wall {});
    setup.faces.set(Face::YMax, Boundary::pressure(3.));
    let value = serde_json::to_value(&setup).unwrap();
    let faces = value["faces"].as_object().unwrap();
    assert_eq!(
        faces.keys().map(String::as_str).collect::<Vec<_>>(),
        ["x-max", "x-min", "y-max", "y-min", "z-max", "z-min"]
    );
    assert_eq!(faces["z-min"], serde_json::json!({"type": "wall"}));
    for older in ["inlet_velocity", "outlet_pressure_pa", "outer_faces"] {
        assert_eq!(value.get(older), None, "{older}");
    }
    assert_eq!(serde_json::from_value::<Setup>(value).unwrap(), setup);
    let internal = Setup {
        internal: Some(crate::internal_flow::InternalFlow::default()),
        ..setup
    };
    let value = serde_json::to_value(&internal).unwrap();
    assert_eq!(value.get("faces"), None, "{value}");
}

/// A setup given by hand is refused, with the face or key named, for an
/// unknown face, a face named twice, an unknown type or key, a face given
/// both ways, and faces on Internal flow; nothing is written then.
#[test]
fn faces_are_refused_by_name() {
    let internal = serde_json::json!({"cell_size": 0.001, "wall_layers": 0, "boundaries": {"inlet": {"type": "velocity_inlet", "speed": 0.1}, "outlet": {"type": "pressure_outlet", "pressure_pa": 0}}});
    let table = [
        (
            serde_json::json!({"faces": {"front": {"type": "wall"}}}),
            "unknown face `front`",
        ),
        (
            serde_json::json!({"faces": {"z-min": {"type": "door"}}}),
            "Faces `z-min`: unknown variant `door`",
        ),
        (
            serde_json::json!({"faces": {"y-min": {"type": "wall", "speed": 1}}}),
            "Faces `y-min`: unknown field `speed`",
        ),
        (
            serde_json::json!({"faces": {"y-min": "wall"}}),
            "Faces `y-min`",
        ),
        (
            serde_json::json!({"faces": {"z-min": {"type": "wall"}}, "outer_faces": {"lower": "wall"}}),
            "`outer_faces` is the older form",
        ),
        (
            serde_json::json!({"faces": {"x-min": {"type": "wall"}}, "inlet_velocity": [1, 0, 0]}),
            "x-min is given in `faces` and by the older `inlet_velocity`",
        ),
        (
            serde_json::json!({"faces": {"x-max": {"type": "slip"}}, "outlet_pressure_pa": 0}),
            "x-max is given in `faces` and by the older `outlet_pressure_pa`",
        ),
        (
            serde_json::json!({"internal": internal.clone(), "faces": {"z-min": {"type": "wall"}}}),
            INTERNAL_FLOW_FACES,
        ),
        (
            serde_json::json!({"internal": internal.clone(), "outer_faces": {"lower": "slip"}}),
            INTERNAL_FLOW_OUTER_FACES,
        ),
        (serde_json::json!({"facess": {}}), "unknown field `facess`"),
    ];
    for (extra, says) in table {
        let error = serde_json::from_value::<Setup>(setup_json(extra.clone()))
            .unwrap_err()
            .to_string();
        assert!(error.contains(says), "{extra}: {error}");
    }
    // A face named twice is refused, whatever reads it.
    let twice = r#"{"z-min":{"type":"wall"},"z-min":{"type":"slip"}}"#;
    let error = serde_json::from_str::<FacesGiven>(twice)
        .unwrap_err()
        .to_string();
    assert!(error.contains("`z-min` is given twice"), "{error}");
    // Internal flow without faces, or with an empty `outer_faces`, is taken.
    for extra in [
        serde_json::json!({"internal": internal.clone()}),
        serde_json::json!({"internal": internal, "outer_faces": {}}),
    ] {
        serde_json::from_value::<Setup>(setup_json(extra)).unwrap();
    }
}

/// A document that holds `faces` and older keys beside it (an older build
/// keeps `faces` and may write the older keys) opens: `faces` wins.
#[test]
fn a_document_with_faces_and_older_keys_opens_with_its_faces() {
    let value = setup_json(serde_json::json!({
        "inlet_velocity": [9, 0, 0],
        "outer_faces": {"lower": "wall"},
        "faces": {"x-min": {"type": "velocity_inlet", "speed": 0.5}, "y-min": {"type": "slip"}}
    }));
    let faces = ExternalFaces::read(value.as_object().unwrap()).unwrap();
    assert_eq!(faces.get(Face::XMin), &Boundary::velocity(0.5));
    assert_eq!(faces.get(Face::YMin), &Boundary::Slip {});
}

/// The older side groups are still read once each, by name (#159).
#[test]
fn older_outer_faces_are_read_by_group_once_each() {
    let read = |text: &str| serde_json::from_str::<OuterFaces>(text);
    assert_eq!(
        read(r#"{"upper":"wall","sides":"slip"}"#).unwrap(),
        OuterFaces {
            upper: Some(Side::Wall),
            sides: Some(Side::Slip),
            ..Default::default()
        }
    );
    for (text, says) in [
        (
            r#"{"lower":"wall","lower":"slip"}"#,
            "Outer faces: `lower` is given twice",
        ),
        (
            r#"{"front":"wall"}"#,
            "Outer faces: unknown side group `front`",
        ),
        (
            r#"{"sides":"open"}"#,
            "Outer faces `sides`: unknown variant `open`",
        ),
    ] {
        let error = read(text).unwrap_err().to_string();
        assert!(error.contains(says), "{text}: {error}");
    }
}

/// The External volume's faces as the 3D view draws and picks them (#184):
/// one face per [`Face`], in [`Face::ALL`]'s order, each covering its whole
/// side of the box and nothing else.
#[test]
fn the_external_volume_faces_cover_each_side_of_the_box() {
    let bounds = BoundingBox {
        min: [-1., -2., -3.],
        max: [4., 1., 2.],
    };
    let faces = external_volume_faces(&bounds);
    assert_eq!(faces.len(), 6);
    for (face, group) in Face::ALL.into_iter().zip(&faces) {
        let axis = face as usize / 2;
        let plane = if face.outward()[axis] < 0. {
            bounds.min[axis]
        } else {
            bounds.max[axis]
        };
        let mut area = 0.;
        for t in &group.triangles {
            for v in t {
                assert_eq!(v[axis], plane, "{face:?} lies on its side");
                for (i, c) in v.iter().enumerate() {
                    assert!((bounds.min[i]..=bounds.max[i]).contains(c), "{face:?}");
                }
            }
            let (a, b): ([f64; 3], [f64; 3]) = (
                std::array::from_fn(|i| t[1][i] - t[0][i]),
                std::array::from_fn(|i| t[2][i] - t[0][i]),
            );
            let n = [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ];
            area += (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.;
        }
        let side: f64 = (0..3)
            .filter(|i| *i != axis)
            .map(|i| bounds.max[i] - bounds.min[i])
            .product();
        assert!((area - side).abs() < 1e-9, "{face:?}: {area} of {side}");
    }
}
