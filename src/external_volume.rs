//! The External volume's size around the model (#17, #169): the clearance
//! on each side, the box Fit makes, and what Solve and the mesh setup warn
//! about. Lengths are metres (docs/adr/0007); z is up (gravity is −Z), so
//! the model's height H is its z extent.
//!
//! #17 (owner): the box starts 5 H upstream, above, below and to each side
//! and 15 H beyond the face holding the Pressure outlet (downstream), and
//! Solve warns, without blocking, when a clearance is smaller.
use crate::domain::{ExternalFaces, Face, Setup};
use crate::meshing::BoundingBox;

/// Clearance beyond the downstream face, in model heights (#17, owner).
pub const DOWNSTREAM_H: f64 = 15.0;
/// Clearance on every other side, in model heights (#17, owner).
pub const OTHER_H: f64 = 5.0;
/// The background cell size is checked against this fraction of the
/// model's smallest extent (#169, owner): a larger cell can't resolve it.
pub const CELL_OF_SMALLEST: f64 = 0.5;
/// Most cells in the background mesh ([`Setup::validate_box`]'s cap).
const CELL_CAP: f64 = 500_000.;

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

/// Whether `face` is a box's minimum face on its axis (x-min, y-min, z-min).
pub fn is_min(face: Face) -> bool {
    (face as usize).is_multiple_of(2)
}

/// The face opposite `face`.
pub fn opposite(face: Face) -> Face {
    Face::ALL[face as usize ^ 1]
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
    let axis = face as usize / 2;
    if is_min(face) {
        model.min[axis] - envelope.min[axis]
    } else {
        envelope.max[axis] - model.max[axis]
    }
}

/// Where face `face` of the box lies for `clearance` from the model: its
/// coordinate on its axis.
pub fn face_at(model: &BoundingBox, face: Face, clearance: f64) -> f64 {
    let axis = face as usize / 2;
    if is_min(face) {
        model.min[axis] - clearance
    } else {
        model.max[axis] + clearance
    }
}

/// Put face `face` of `setup`'s box at `coordinate` on its axis.
pub fn set_face(setup: &mut Setup, face: Face, coordinate: f64) {
    let axis = face as usize / 2;
    if is_min(face) {
        setup.envelope_min[axis] = coordinate;
    } else {
        setup.envelope_max[axis] = coordinate;
    }
}

/// Fit `setup`'s box around `model` with #17's clearances, the faces'
/// downstream face 15 H clear and every other 5 H; the retained fluid
/// point upstream of the model's corner, halfway to the box; and a cell
/// size of half the model's smallest extent, but no finer than the
/// background mesh's cell cap allows nor coarser than a tenth of its
/// largest extent ([`fit_cell_size`]).
pub fn fit(setup: &mut Setup, model: &BoundingBox) {
    let clear = recommended(model, downstream(&setup.faces));
    for face in Face::ALL {
        set_face(setup, face, face_at(model, face, clear[face as usize]));
    }
    setup.fluid_point = std::array::from_fn(|i| model.min[i] - 0.5 * clear[2 * i]);
    setup.cell_size = fit_cell_size(&setup.envelope(), model);
}

/// The background cell size Fit chooses for `envelope` around `model`:
/// half the model's smallest extent ([`CELL_OF_SMALLEST`]) and no more
/// than a tenth of its largest (the size Fit chose before #169), made
/// coarser where the background mesh would pass its cell cap, then rounded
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

/// How many background cells `envelope` has at `cell` (as
/// [`Setup::validate_box`] counts them).
fn cells(envelope: &BoundingBox, cell: f64) -> f64 {
    (0..3)
        .map(|i| ((envelope.max[i] - envelope.min[i]) / cell).round().max(3.))
        .product()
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

/// The background cell size and half the model's smallest extent, when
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
