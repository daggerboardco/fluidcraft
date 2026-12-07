//! The External volume's size around the model (#17, #169): the clearance
//! on each side, the box Fit makes, and what Solve and the mesh setup warn
//! about. Lengths are metres (docs/adr/0007); z is up (gravity is −Z), so
//! the model's height H is its z extent.
//!
//! #17 (owner): the box starts 5 H upstream, above, below and to each side
//! and 15 H beyond the face holding the Pressure outlet (downstream), and
//! Solve warns, without blocking, when a clearance is smaller.
use crate::domain::{cell_count as cells, ExternalFaces, Face, Setup, CELL_CAP};
use crate::meshing::BoundingBox;

/// Clearance beyond the downstream face, in model heights (#17, owner).
pub const DOWNSTREAM_H: f64 = 15.0;
/// Clearance on every other side, in model heights (#17, owner).
pub const OTHER_H: f64 = 5.0;
/// The cell size is checked against this fraction of the
/// model's smallest extent (#169, owner): a larger cell can't resolve it.
pub const CELL_OF_SMALLEST: f64 = 0.5;

/// Each face's role around the model, named after where the flow goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Upstream,
    Downstream,
    Side,
    Above,
    Below,
}

impl Role {
    /// The role's name in the External volume's settings.
    pub fn name(self) -> &'static str {
        match self {
            Role::Upstream => "Upstream",
            Role::Downstream => "Downstream",
            Role::Side => "Side",
            Role::Above => "Above",
            Role::Below => "Below",
        }
    }
}

/// The face opposite `face`.
pub fn opposite(face: Face) -> Face {
    Face::ALL[face.axis() * 2 + usize::from(face.is_min())]
}

/// The face beyond which the flow leaves: the first face holding a
/// Pressure condition, x-max when none does.
pub fn downstream(faces: &ExternalFaces) -> Face {
    (faces.iter())
        .find(|(_, b)| b.is_pressure())
        .map_or(Face::XMax, |(face, _)| face)
}

/// `face`'s role when the flow leaves through `downstream`: the opposite
/// face is upstream, z-max above and z-min below (unless they are the
/// downstream axis), the rest the sides.
pub fn role(face: Face, downstream: Face) -> Role {
    if face == downstream {
        Role::Downstream
    } else if face == opposite(downstream) {
        Role::Upstream
    } else if face == Face::ZMax {
        Role::Above
    } else if face == Face::ZMin {
        Role::Below
    } else {
        Role::Side
    }
}

/// The model's height H: its z extent, or its largest extent for a model
/// with no height (a flat sheet in the x-y plane).
pub fn height(model: &BoundingBox) -> f64 {
    let z = model.max[2] - model.min[2];
    if z > 0. {
        z
    } else {
        model.max_extent()
    }
}

/// The model's smallest extent.
pub fn smallest(model: &BoundingBox) -> f64 {
    (0..3)
        .map(|i| model.max[i] - model.min[i])
        .fold(f64::INFINITY, f64::min)
}

/// The clearance #17 asks for beyond each face, in [`Face::ALL`]'s order.
pub fn recommended(model: &BoundingBox, downstream: Face) -> [f64; 6] {
    let h = height(model);
    Face::ALL.map(|face| {
        if face == downstream {
            DOWNSTREAM_H * h
        } else {
            OTHER_H * h
        }
    })
}

/// The clearance between the model and each face of `envelope`, in
/// [`Face::ALL`]'s order (negative where the model sticks out).
pub fn clearances(envelope: &BoundingBox, model: &BoundingBox) -> [f64; 6] {
    Face::ALL.map(|face| clearance(envelope, model, face))
}

/// The clearance between the model and face `face` of `envelope`.
pub fn clearance(envelope: &BoundingBox, model: &BoundingBox, face: Face) -> f64 {
    (face.coordinate(envelope) - face.coordinate(model)) * face.sign()
}

/// Where face `face` of the box lies for `clearance` from the model: its
/// coordinate on its axis.
pub fn face_at(model: &BoundingBox, face: Face, clearance: f64) -> f64 {
    face.coordinate(model) + clearance * face.sign()
}

/// Put face `face` of `setup`'s box at `coordinate` on its axis.
pub fn set_face(setup: &mut Setup, face: Face, coordinate: f64) {
    let mut envelope = setup.envelope();
    face.set_coordinate(&mut envelope, coordinate);
    setup.envelope_min = envelope.min;
    setup.envelope_max = envelope.max;
}

/// Fit `setup`'s box around `model` with #17's clearances, the faces'
/// downstream face 15 H clear and every other 5 H; the retained fluid
/// point upstream of the model's corner, halfway to the box; and a cell
/// size of half the model's smallest extent, but no finer than the
/// mesh's cell cap ([`CELL_CAP`]) allows nor coarser than a tenth of its
/// largest extent ([`fit_cell_size`]).
pub fn fit(setup: &mut Setup, model: &BoundingBox) {
    let clear = recommended(model, downstream(&setup.faces));
    for face in Face::ALL {
        set_face(setup, face, face_at(model, face, clear[face as usize]));
    }
    setup.fluid_point = std::array::from_fn(|i| model.min[i] - 0.5 * clear[2 * i]);
    keep_fluid_point_valid(setup, Some(model));
    setup.cell_size = fit_cell_size(&setup.envelope(), model);
}

/// Whether `point` can be the mesher's seed point (the retained exterior
/// fluid point, #198) in `envelope` around `model`: strictly inside the
/// box, and outside the model's bounds on at least one axis. The rule
/// [`Setup::validate_box`] checks.
pub fn fluid_point_fits(
    point: [f64; 3],
    envelope: &BoundingBox,
    model: Option<&BoundingBox>,
) -> bool {
    let inside = (0..3).all(|i| point[i] > envelope.min[i] && point[i] < envelope.max[i]);
    let clear_of_model =
        model.is_none_or(|m| (0..3).any(|i| point[i] < m.min[i] || point[i] > m.max[i]));
    inside && clear_of_model
}

/// Where the mesher's seed point goes in `envelope` around `model` (#198):
/// midway across the widest gap between the model's bounds and a face of
/// the box (the first such face in [`Face::ALL`]'s order on a tie), level
/// with the model's centre on the other two axes (the box's centre on an
/// axis where the model's centre is outside the box). A gap counts only
/// where the model's face is inside the box on its axis. With no model, or
/// no gap at all (the model fills the box, or lies past its faces, which
/// validation refuses), the box's centre. The point is strictly inside the
/// box whenever the box has a positive size, and outside the model's
/// bounds whenever a gap exists.
pub fn place_fluid_point(envelope: &BoundingBox, model: Option<&BoundingBox>) -> [f64; 3] {
    let centre = envelope.center();
    let Some(model) = model.filter(|m| {
        (0..3).all(|i| m.min[i].is_finite() && m.max[i].is_finite() && m.min[i] <= m.max[i])
    }) else {
        return centre;
    };
    let gaps = clearances(envelope, model);
    let widest = Face::ALL
        .into_iter()
        // A gap only where the model's face is inside the box on its axis:
        // a model past the far face leaves no gap there to be midway in.
        .filter(|f| {
            let near = f.coordinate(model);
            let axis = f.axis();
            gaps[*f as usize] > 0. && near > envelope.min[axis] && near < envelope.max[axis]
        })
        .fold(None, |best: Option<Face>, f| match best {
            Some(b) if gaps[b as usize] >= gaps[f as usize] => Some(b),
            _ => Some(f),
        });
    let Some(face) = widest else {
        return centre;
    };
    let mid_model = model.center();
    std::array::from_fn(|i| {
        if i == face.axis() {
            let near = face.coordinate(model);
            near + 0.5 * (face.coordinate(envelope) - near)
        } else if mid_model[i] > envelope.min[i] && mid_model[i] < envelope.max[i] {
            mid_model[i]
        } else {
            centre[i]
        }
    })
}

/// Keep `setup`'s mesher seed point valid after its box or its model
/// changed (#198): a point that still fits ([`fluid_point_fits`]) is kept,
/// so the case files of a document whose point is valid stay as they were;
/// one that no longer fits is placed again ([`place_fluid_point`]). A box
/// with no positive size on some axis, or with values that are not finite,
/// leaves the point alone: validation names the box's problem first, and
/// the change that mends the box places the point. Internal flow has no
/// External volume and is left alone. True when the point moved.
pub fn keep_fluid_point_valid(setup: &mut Setup, model: Option<&BoundingBox>) -> bool {
    let envelope = setup.envelope();
    let usable = (0..3).all(|i| {
        envelope.min[i].is_finite()
            && envelope.max[i].is_finite()
            && envelope.min[i] < envelope.max[i]
    });
    if setup.internal.is_some() || !usable || fluid_point_fits(setup.fluid_point, &envelope, model)
    {
        return false;
    }
    let placed = place_fluid_point(&envelope, model);
    let moved = placed != setup.fluid_point;
    setup.fluid_point = placed;
    moved
}

/// The cell size Fit chooses for `envelope` around `model`:
/// half the model's smallest extent ([`CELL_OF_SMALLEST`]) and no more
/// than a tenth of its largest (the size Fit chose before #169), made
/// coarser where the mesh would pass its cell cap, then rounded
/// up to two significant figures. When the cap makes it coarser than half
/// the smallest extent, [`cell_too_coarse`] says so.
pub fn fit_cell_size(envelope: &BoundingBox, model: &BoundingBox) -> f64 {
    let wanted = (CELL_OF_SMALLEST * smallest(model)).min(model.max_extent() / 10.);
    let mut cell = round_up(wanted);
    // Each step is a few per cent coarser, so this ends well within 200.
    for _ in 0..200 {
        if cells(envelope, cell) <= CELL_CAP {
            break;
        }
        cell = round_up(cell * 1.05);
    }
    cell
}

/// `value` rounded up to two significant figures.
fn round_up(value: f64) -> f64 {
    if !(value.is_finite() && value > 0.) {
        return value;
    }
    let step = 10f64.powf(value.log10().floor() - 1.);
    let rounded = (value / step - 1e-9).ceil() * step;
    // Undo the step's binary error: 0.0012 stays 0.0012, not 0.00120000001.
    format!("{rounded:.2e}").parse().unwrap_or(rounded)
}

/// A side of the box closer to the model than #17 asks for (#169: Solve
/// warns, without blocking).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShortClearance {
    pub face: Face,
    pub role: Role,
    pub clearance: f64,
    pub recommended: f64,
}

/// The sides of `setup`'s box closer to `model` than #17 asks for. A
/// clearance within a millionth of the recommended one is not short (a
/// typed value in another unit).
pub fn short_clearances(setup: &Setup, model: &BoundingBox) -> Vec<ShortClearance> {
    let down = downstream(&setup.faces);
    let wanted = recommended(model, down);
    let have = clearances(&setup.envelope(), model);
    Face::ALL
        .into_iter()
        .filter(|f| have[*f as usize] < wanted[*f as usize] * (1. - 1e-6))
        .map(|face| ShortClearance {
            face,
            role: role(face, down),
            clearance: have[face as usize],
            recommended: wanted[face as usize],
        })
        .collect()
}

/// The cell size and half the model's smallest extent, when
/// the cell is the larger (#169: the mesh can't resolve the model's
/// thinnest part; a warning, not a refusal).
pub fn cell_too_coarse(cell_size: f64, model: &BoundingBox) -> Option<(f64, f64)> {
    let limit = CELL_OF_SMALLEST * smallest(model);
    (cell_size > limit * (1. + 1e-9)).then_some((cell_size, limit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::internal_flow::Boundary;

    fn plate() -> BoundingBox {
        // 4 × 80 × 120 mm (x × y × z), its corner at the origin.
        BoundingBox {
            min: [0.; 3],
            max: [0.004, 0.08, 0.12],
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 + 1e-9 * b.abs()
    }

    /// #169's acceptance: a 4 × 80 × 120 mm plate gets #17's clearances,
    /// 5 H (600 mm) upstream, to the sides, above and below and 15 H
    /// (1800 mm) downstream, H being its 120 mm height.
    #[test]
    fn fit_gives_the_plate_seventeens_clearances() {
        let mut setup = Setup::default();
        fit(&mut setup, &plate());
        let got = clearances(&setup.envelope(), &plate());
        let want = [0.6, 1.8, 0.6, 0.6, 0.6, 0.6];
        for face in Face::ALL {
            assert!(
                close(got[face as usize], want[face as usize]),
                "{}: {} m",
                face.key(),
                got[face as usize]
            );
        }
        assert!(close(setup.envelope_min[0], -0.6) && close(setup.envelope_max[0], 1.804));
        assert!(short_clearances(&setup, &plate()).is_empty());
        // The box Fit makes can be meshed: the fluid point is outside the
        // model and inside the box, and the cells within the cap.
        setup.validate(Some(plate())).unwrap();
    }

    /// The downstream face follows the Pressure condition: on y-min it is
    /// 15 H clear, and x-max 5 H like the rest.
    #[test]
    fn the_downstream_face_is_the_one_holding_the_pressure() {
        let mut setup = Setup::default();
        let outlet = setup.faces.get(Face::XMax).clone();
        setup.faces.set(Face::XMax, Boundary::Slip {});
        setup.faces.set(Face::YMin, outlet);
        assert_eq!(downstream(&setup.faces), Face::YMin);
        fit(&mut setup, &plate());
        let got = clearances(&setup.envelope(), &plate());
        assert!(close(got[Face::YMin as usize], 1.8));
        assert!(close(got[Face::XMax as usize], 0.6));
        // No pressure anywhere: x-max.
        setup.faces.set(Face::YMin, Boundary::Slip {});
        assert_eq!(downstream(&setup.faces), Face::XMax);
    }

    #[test]
    fn each_face_has_its_role() {
        use Role::*;
        let roles = Face::ALL.map(|f| role(f, Face::XMax));
        assert_eq!(roles, [Upstream, Downstream, Side, Side, Below, Above]);
        let roles = Face::ALL.map(|f| role(f, Face::ZMin));
        assert_eq!(roles, [Side, Side, Side, Side, Downstream, Upstream]);
        let roles = Face::ALL.map(|f| role(f, Face::YMin));
        assert_eq!(roles, [Side, Side, Downstream, Upstream, Below, Above]);
    }

    #[test]
    fn height_is_the_z_extent_or_the_largest_for_a_flat_model() {
        assert!(close(height(&plate()), 0.12));
        let flat = BoundingBox {
            min: [0.; 3],
            max: [0.3, 0.2, 0.],
        };
        assert!(close(height(&flat), 0.3));
    }

    /// Solve warns of each side closer than #17 asks, with its role.
    #[test]
    fn a_short_side_is_reported_with_its_role() {
        let mut setup = Setup::default();
        fit(&mut setup, &plate());
        set_face(&mut setup, Face::XMax, face_at(&plate(), Face::XMax, 0.9));
        set_face(&mut setup, Face::ZMin, face_at(&plate(), Face::ZMin, 0.1));
        let short = short_clearances(&setup, &plate());
        assert_eq!(
            short.iter().map(|s| (s.face, s.role)).collect::<Vec<_>>(),
            vec![(Face::XMax, Role::Downstream), (Face::ZMin, Role::Below)]
        );
        assert!(close(short[0].clearance, 0.9) && close(short[0].recommended, 1.8));
    }

    /// The cell size is checked against half the model's smallest extent;
    /// for the plate Fit can't go that fine within the cell cap, so it is
    /// coarser and says so through the check.
    #[test]
    fn the_cell_size_is_checked_against_half_the_smallest_extent() {
        assert_eq!(cell_too_coarse(0.002, &plate()), None);
        let (cell, limit) = cell_too_coarse(0.012, &plate()).unwrap();
        assert!(close(cell, 0.012) && close(limit, 0.002));
        let mut setup = Setup::default();
        fit(&mut setup, &plate());
        assert!(cells(&setup.envelope(), setup.cell_size) <= CELL_CAP);
        assert!(cell_too_coarse(setup.cell_size, &plate()).is_some());
        // A compact model: as fine as the cap allows, which resolves it.
        let cube = BoundingBox {
            min: [0.; 3],
            max: [0.01, 0.01, 0.01],
        };
        fit(&mut setup, &cube);
        assert!(cells(&setup.envelope(), setup.cell_size) <= CELL_CAP);
        assert!(cells(&setup.envelope(), setup.cell_size * 0.9) > CELL_CAP);
        assert_eq!(cell_too_coarse(setup.cell_size, &cube), None);
        setup.validate(Some(cube)).unwrap();
    }

    /// #198: the placement rule, for a model near each face of a box
    /// (−1 to 1 m on every axis), with tiny gaps, with no gap and with no
    /// model: midway across the widest gap, level with the model's centre;
    /// the box's centre with no model or no gap.
    #[test]
    fn the_seed_point_goes_midway_across_the_widest_gap() {
        let envelope = BoundingBox {
            min: [-1.; 3],
            max: [1.; 3],
        };
        let cube = |min: [f64; 3], max: [f64; 3]| BoundingBox { min, max };
        // (case, model, expected point; None: it must not fit)
        let cases: [(&str, Option<BoundingBox>, [f64; 3], bool); 12] = [
            ("no model", None, [0.; 3], true),
            // A 0.2 m cube against each face: the widest gap is opposite it.
            (
                "near x-min",
                Some(cube([-0.95, -0.1, -0.1], [-0.75, 0.1, 0.1])),
                [0.125, 0., 0.],
                true,
            ),
            (
                "near x-max",
                Some(cube([0.75, -0.1, -0.1], [0.95, 0.1, 0.1])),
                [-0.125, 0., 0.],
                true,
            ),
            (
                "near y-min",
                Some(cube([-0.1, -0.95, -0.1], [0.1, -0.75, 0.1])),
                [0., 0.125, 0.],
                true,
            ),
            (
                "near y-max",
                Some(cube([-0.1, 0.75, -0.1], [0.1, 0.95, 0.1])),
                [0., -0.125, 0.],
                true,
            ),
            (
                "near z-min",
                Some(cube([-0.1, -0.1, -0.95], [0.1, 0.1, -0.75])),
                [0., 0., 0.125],
                true,
            ),
            (
                "near z-max",
                Some(cube([-0.1, -0.1, 0.75], [0.1, 0.1, 0.95])),
                [0., 0., -0.125],
                true,
            ),
            // Centred: every gap 0.9 m, the first face (x-min) wins.
            (
                "centred",
                Some(cube([-0.1; 3], [0.1; 3])),
                [-0.55, 0., 0.],
                true,
            ),
            // Gaps of a micrometre and less: still strictly between.
            (
                "tiny gaps",
                Some(cube(
                    [-1. + 1e-9, -1. + 1e-9, -1. + 1e-9],
                    [1. - 1e-6, 1. - 1e-9, 1. - 1e-9],
                )),
                [1. - 0.5e-6, 0., 0.],
                true,
            ),
            // The model fills the box: no gap, the centre, which can't fit.
            ("no gap", Some(cube([-1.; 3], [1.; 3])), [0.; 3], false),
            // The model past the box's x-max face: no gap on x (x-min's
            // "gap" would put the point outside the box); the widest is
            // y-min's, with the box's centre on x.
            (
                "past the far face",
                Some(cube([5., -0.1, -0.1], [6., 0.1, 0.1])),
                [0., -0.55, 0.],
                true,
            ),
            // The model sticks out on x, its centre off the box there: the
            // box's centre on x; the widest gap is above it.
            (
                "sticking out",
                Some(cube([0.8, -0.1, -0.99], [1.4, 0.1, -0.95])),
                [0., 0., 0.025],
                true,
            ),
        ];
        for (case, model, want, fits) in cases {
            let got = place_fluid_point(&envelope, model.as_ref());
            for i in 0..3 {
                assert!(close(got[i], want[i]), "{case}: {got:?}, want {want:?}");
            }
            assert_eq!(
                fluid_point_fits(got, &envelope, model.as_ref()),
                fits,
                "{case}: {got:?}"
            );
        }
    }

    /// #198: a point that still fits is kept (the case files stay as they
    /// were); one outside the box or inside the model's bounds is placed
    /// again; a box with no size, or Internal flow, is left alone.
    #[test]
    fn a_seed_point_is_kept_while_it_fits_and_placed_again_when_not() {
        let mut setup = Setup::default();
        fit(&mut setup, &plate());
        let fitted = setup.fluid_point;
        assert!(
            fitted.iter().all(|v| close(*v, -0.3)),
            "Fit's own point: {fitted:?}"
        );
        // Kept while it fits.
        assert!(!keep_fluid_point_valid(&mut setup, Some(&plate())));
        assert_eq!(setup.fluid_point, fitted);
        // Below = 290 mm: the floor is above the point, which moves.
        set_face(&mut setup, Face::ZMin, face_at(&plate(), Face::ZMin, 0.29));
        assert!(setup.validate(Some(plate())).is_err());
        assert!(keep_fluid_point_valid(&mut setup, Some(&plate())));
        setup.validate(Some(plate())).unwrap();
        // Inside the model's bounds: placed again.
        setup.fluid_point = [0.002, 0.04, 0.06];
        assert!(keep_fluid_point_valid(&mut setup, Some(&plate())));
        setup.validate(Some(plate())).unwrap();
        // Without the model's size, only the box counts.
        setup.fluid_point = [0.002, 0.04, 0.06];
        assert!(!keep_fluid_point_valid(&mut setup, None));
        // A box with no size on x: left alone.
        let mut flat = setup.clone();
        flat.envelope_max[0] = flat.envelope_min[0];
        flat.fluid_point = [9.; 3];
        assert!(!keep_fluid_point_valid(&mut flat, Some(&plate())));
        assert_eq!(flat.fluid_point, [9.; 3]);
        // Internal flow has no External volume.
        let mut internal = setup.clone();
        internal.internal = Some(Default::default());
        internal.fluid_point = [9.; 3];
        assert!(!keep_fluid_point_valid(&mut internal, Some(&plate())));
        assert_eq!(internal.fluid_point, [9.; 3]);
    }

    /// #198's regression, in the core: after Fit, each clearance in turn
    /// cut to 40 % of Fit's (below the half where Fit put the point), the
    /// setup stays valid once the point is kept valid.
    #[test]
    fn shrinking_any_clearance_after_fit_keeps_the_setup_valid() {
        for face in Face::ALL {
            let mut setup = Setup::default();
            fit(&mut setup, &plate());
            let fitted = clearance(&setup.envelope(), &plate(), face);
            set_face(&mut setup, face, face_at(&plate(), face, 0.4 * fitted));
            keep_fluid_point_valid(&mut setup, Some(&plate()));
            setup
                .validate(Some(plate()))
                .unwrap_or_else(|e| panic!("{}: {e}", face.key()));
        }
    }

    #[test]
    fn round_up_keeps_two_significant_figures() {
        for (value, want) in [
            (0.0012, 0.0012),
            (0.00121, 0.0013),
            (19.99, 20.),
            (0.5, 0.5),
        ] {
            assert!(close(round_up(value), want), "{value}: {}", round_up(value));
        }
    }
}
