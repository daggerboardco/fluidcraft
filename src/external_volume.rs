//! The External volume's size around the model (#17, #169): the clearance
//! on each side, the box Fit makes, and what Solve and the mesh setup warn
//! about. Lengths are metres (docs/adr/0007); z is up (gravity is −Z), so
//! the model's height H is its z extent.
//!
//! #17 (owner): the box starts 5 H upstream, above, below and to each side
//! and 15 H beyond the face holding the Pressure outlet (downstream), and
//! Solve warns, without blocking, when a clearance is smaller.
//!
//! The command line's `solve` and `parallel` give the same warning for a
//! case written by `fluidcraft new` ([`case_warnings`], #191).
use crate::domain::{
    cell_count as cells, ExternalFaces, Face, RefinementRegion, Setup, CELL_CAP, MAX_LEVEL,
};
use crate::meshing::BoundingBox;
use crate::units::Unit;
use std::path::Path;

/// Clearance beyond the downstream face, in model heights (#17, owner).
pub const DOWNSTREAM_H: f64 = 15.0;
/// Clearance on every other side, in model heights (#17, owner).
pub const OTHER_H: f64 = 5.0;
/// The cell size is checked against this fraction of the
/// model's smallest extent (#169, owner): a larger cell can't resolve it.
pub const CELL_OF_SMALLEST: f64 = 0.5;
/// The name of the refinement region Fit adds near the model (#192). Fit
/// replaces the region of this name, and no other: a region the user gave
/// keeps its own name.
pub const FIT_REGION: &str = "near_model";
/// Why Fit is refused without a model (#190): it sizes the box from the
/// model.
pub const FIT_NEEDS_MODEL: &str = "Fit to model (`fit` in --domain) needs a model: give it with --geometry, or give the External volume's `envelope_min`, `envelope_max`, `fluid_point` and `cell_size` instead of `fit`";
/// Why Fit is refused for Internal flow (#190).
pub const FIT_INTERNAL_FLOW: &str = "Fit to model (`fit`) sizes External flow's External volume; Internal flow has none, so remove `fit` and give Internal flow its `cell_size`";
/// What Fit sets from the model (#190): the keys of `--domain` that are
/// refused together with `fit`.
pub const FIT_SETS: [&str; 4] = ["envelope_min", "envelope_max", "fluid_point", "cell_size"];

/// How a new case's External volume is sized (#190): as the setup gives
/// it, or by Fit to model once the model's size is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sizing {
    Given,
    FitToModel,
}

/// A case written with Fit to model (#190): the fitted setup it records,
/// and the cell warning ([`cell_warning`]) for it, lengths in metres.
#[derive(Clone, Debug, PartialEq)]
pub struct Fitted {
    pub setup: Setup,
    pub warning: Option<String>,
}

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
/// largest extent ([`fit_cell_size`]). When the cap makes the cells
/// coarser than half the smallest extent, the model gets a refinement
/// region instead ([`near_model`], #192). The region Fit made before is
/// replaced; the user's are kept. With Refine near the model off, Fit
/// neither adds nor changes its region.
pub fn fit(setup: &mut Setup, model: &BoundingBox) {
    let clear = recommended(model, downstream(&setup.faces));
    for face in Face::ALL {
        set_face(setup, face, face_at(model, face, clear[face as usize]));
    }
    setup.fluid_point = std::array::from_fn(|i| model.min[i] - 0.5 * clear[2 * i]);
    keep_fluid_point_valid(setup, Some(model));
    autosize(setup, model);
}

/// Autosize for External flow (#220): the External volume's cell size
/// and the refinement region near the model that Fit gives `setup`'s box
/// ([`fit_cell_size`], [`near_model`]), with the box left where it is:
/// its faces and the fluid point don't move. The region Fit or Autosize
/// made before is replaced; the user's are kept. With Refine near the
/// model off, no region is added or changed.
pub fn autosize(setup: &mut Setup, model: &BoundingBox) {
    setup.cell_size = fit_cell_size(&setup.envelope(), model);
    if setup.refine_near_model {
        refine_near(setup, model);
    }
}

/// Refine near the model on or off (#192). Off keeps Fit's region in the
/// setup, unused ([`Setup::meshed_regions`]). On again puts it back as it
/// was while the External volume's cells are still those it was made
/// with (one cell clear of the model, [`near_model`]); once they are not
/// (Fit has run since, or the cell size was changed), the region and the
/// cells are those Fit gives the current box.
pub fn set_refine_near_model(setup: &mut Setup, model: &BoundingBox, on: bool) {
    setup.refine_near_model = on;
    if !on {
        return;
    }
    let base = setup.cell_size;
    let made_for_these_cells = kept_fit_region(setup).is_some_and(|(region, _)| {
        let margin = model.min[0] - region.bounds().min[0];
        (margin - base).abs() <= 1e-9 * base
    });
    if !made_for_these_cells {
        setup.cell_size = fit_cell_size(&setup.envelope(), model);
        refine_near(setup, model);
    }
}

/// Fit's region near the model for `setup`'s box and cells, in place of
/// the one it made before ([`near_model`]).
fn refine_near(setup: &mut Setup, model: &BoundingBox) {
    setup.refinement_regions.retain(|r| r.name() != FIT_REGION);
    if let Some(near) = near_model(&setup.envelope(), setup.cell_size, model) {
        setup.cell_size = near.background;
        setup.refinement_regions.push(near.region);
    }
}

/// The most cells the mesher makes in all, refinement included: the
/// `maxGlobalCells` written in an External flow case's snappyHexMeshDict
/// ([`crate::meshing::MeshingConfig`]). snappyHexMesh stops marking cells
/// for refinement once the mesh would pass it
/// (`meshRefinement::markInternalRefinement`, OpenFOAM 14), so a region
/// that needs more is cut short.
pub fn mesher_cell_limit() -> f64 {
    crate::meshing::MeshingConfig::default().max_global_cells as f64
}

/// The refinement region Fit adds near the model and the cell size it
/// goes with ([`near_model`]).
#[derive(Clone, Debug, PartialEq)]
pub struct NearModel {
    /// The External volume's cell size.
    pub background: f64,
    pub region: RefinementRegion,
    /// The mesher's cell limit kept the region's cells coarser than half
    /// the model's smallest extent ([`mesher_cell_limit`]).
    pub limited: bool,
}

/// The External volume's cell size and the refinement region around
/// `model` that Fit uses in `envelope` when the cell `capped` (the finest
/// the cell cap allows) is coarser than half the model's smallest extent
/// (#192); `None` when it isn't, or when no level the mesher takes fits.
///
/// The region's cells are half the smallest extent, `limit`, and the
/// External volume's cell is `limit` doubled `L` times, the least `L`
/// that is no finer than `capped`: the mesher refines in halving steps
/// (docs/adr/0012), so the region's level is exactly `L` and its cells
/// exactly `limit`, never up to a step finer (8 times the cells). The cell
/// is at most twice `capped`, so the box stays within the cap. When the
/// box's cells and the region's estimate ([`RefinementRegion::cell_estimate`])
/// would pass the mesher's limit ([`mesher_cell_limit`]), the region takes
/// the finest level that keeps them within it, and says so (`limited`).
///
/// The region is the model's bounds and one External volume cell on every
/// side. snappyHexMesh refines a cell for a region by its centre: OpenFOAM
/// 14's `meshRefinement::markInternalRefinement`
/// (`meshRefinementRefine.C`) tests each cell's centre with
/// `refinementRegions::findHigherLevel`, level by level from the
/// background. A cell touching the model's bounds has its centre within
/// half a cell of them, so a margin of one cell refines every such cell,
/// at every level, down to the region's level, and the transition to
/// coarser cells (`nCellsBetweenLevels`) lies outside, away from the model.
pub fn near_model(envelope: &BoundingBox, capped: f64, model: &BoundingBox) -> Option<NearModel> {
    let limit = CELL_OF_SMALLEST * smallest(model);
    if !(limit.is_finite() && limit > 0.) {
        return None;
    }
    cell_too_coarse(capped, model)?;
    let wanted = (capped / limit).log2().ceil();
    if !(1. ..=f64::from(MAX_LEVEL)).contains(&wanted) {
        return None;
    }
    let wanted = wanted as u32;
    let background = limit * 2f64.powi(wanted as i32);
    let box_cells = cells(envelope, background);
    (1..=wanted).rev().find_map(|level| {
        let region = RefinementRegion::Box {
            name: FIT_REGION.into(),
            min: model.min.map(|v| v - background),
            max: model.max.map(|v| v + background),
            cell_size: background / 2f64.powi(level as i32),
        };
        (box_cells + region.cell_estimate(background) <= mesher_cell_limit()).then_some(NearModel {
            background,
            region,
            limited: level < wanted,
        })
    })
}

/// Whether Fit can resolve `model` in `envelope`: the cells it chooses,
/// with its region near the model if it needs one, are no larger than
/// half the model's smallest extent within the mesher's cell limit.
pub fn resolvable(envelope: &BoundingBox, model: &BoundingBox) -> bool {
    let capped = fit_cell_size(envelope, model);
    cell_too_coarse(capped, model).is_none()
        || near_model(envelope, capped, model).is_some_and(|near| !near.limited)
}

/// What Fit to model says it did (#169, #190), lengths in `unit`: the
/// app's status (the study's unit) and `fluidcraft new` (metres).
pub fn fitted_text(setup: &Setup, unit: Unit) -> String {
    format!(
        "External volume fitted to the model: {DOWNSTREAM_H} H downstream and {OTHER_H} H on every other side; {}",
        cells_text(setup, unit)
    )
}

/// What Autosize says it did in External flow (#220), lengths in `unit`.
pub fn autosized_text(setup: &Setup, unit: Unit) -> String {
    format!("Autosize: {}", cells_text(setup, unit))
}

/// "cells of 32 mm and a refinement region near the model with cells of
/// 2 mm.": the External volume's cells and Fit's region's.
fn cells_text(setup: &Setup, unit: Unit) -> String {
    let mut text = format!("cells of {}", length_text(unit, setup.cell_size));
    if let Some((_, cell)) = fit_region(setup) {
        text += &format!(
            " and a refinement region near the model with cells of {}",
            length_text(unit, cell)
        );
    }
    text + "."
}

/// What the mesh setup, Messages and `fluidcraft new` say when the cells
/// around `model` in `setup` are larger than half its smallest extent
/// (#169, #190): the background cells, unless a refinement region around
/// the model makes them finer ([`cell_near_model`], #192); and, when Fit
/// can't make them fine enough within the mesher's limit
/// ([`resolvable`]), that the model's thickness can't be resolved, naming
/// the thickness, the cell it needs and the finest cell the mesher can
/// make near it (#224). Lengths in `unit`. A warning, never a refusal.
pub fn cell_warning(setup: &Setup, model: &BoundingBox, unit: Unit) -> Option<String> {
    let near = cell_near_model(setup, model);
    let (cell, limit) = cell_too_coarse(near, model)?;
    if !resolvable(&setup.envelope(), model) {
        // #224: say plainly what the thickness is, the finest cell the
        // mesher can make near the model, and what to change, instead of
        // only "can't be resolved". `limit` is half the smallest extent
        // (the cell the thickness needs); `cell` is the finest near-model
        // cell the mesher's limit allows, so `cell > limit` is the gap.
        let thickness = smallest(model);
        return Some(format!(
            "Mesh: the model's thinnest part is {} thick and needs cells of {} or finer to be resolved, but within the mesher's {}-cell limit it can make only cells of {} near it, so the thickness can't be resolved. Make the External volume smaller to give it finer cells.",
            length_text(unit, thickness),
            length_text(unit, limit),
            count_text(mesher_cell_limit()),
            length_text(unit, cell)
        ));
    }
    Some(format!(
        "Mesh: the cell size ({}) is larger than half the model's smallest extent ({}); the mesh may not resolve the model's thinnest part. Use a smaller cell size or a refinement region.",
        length_text(unit, cell),
        length_text(unit, limit)
    ))
}

/// A cell count as said: to the nearest thousand from ten thousand on,
/// with thousands separated by commas ("225,000", "9,876").
pub fn count_text(cells: f64) -> String {
    let rounded = if cells >= 10_000. {
        (cells / 1000.).round() * 1000.
    } else {
        cells.round()
    };
    let digits = format!("{rounded:.0}");
    let mut text = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            text.push(',');
        }
        text.push(c);
    }
    text
}

/// The refinement region Fit made near the model in `setup` that the case
/// is meshed with ([`Setup::meshed_regions`]: none while Refine near the
/// model is off), and the size of its cells. What Fit and the settings say
/// of "the region" comes from here.
pub fn fit_region(setup: &Setup) -> Option<(&RefinementRegion, f64)> {
    let region = (setup.meshed_regions()).find(|r| r.name() == FIT_REGION)?;
    Some((region, region_cell(setup, region)))
}

/// Fit's region near the model in `setup`, used or not (#192: Refine near
/// the model off keeps it, unused), and the size of its cells.
pub fn kept_fit_region(setup: &Setup) -> Option<(&RefinementRegion, f64)> {
    let region = (setup.refinement_regions.iter()).find(|r| r.name() == FIT_REGION)?;
    Some((region, region_cell(setup, region)))
}

/// The size of `region`'s cells in `setup`'s mesh.
fn region_cell(setup: &Setup, region: &RefinementRegion) -> f64 {
    let base = setup.cell_size;
    base / 2f64.powi(region.level(base) as i32)
}

/// The size of the cells around `model` in `setup`'s mesh: the finest
/// level of a refinement region that holds the model and half an External
/// volume cell around it (so the mesher refines every cell touching the
/// model by its centre, [`near_model`]), else the External volume's cell
/// size.
pub fn cell_near_model(setup: &Setup, model: &BoundingBox) -> f64 {
    let base = setup.cell_size;
    let half = 0.5 * base;
    (setup.meshed_regions())
        .filter(|r| {
            let b = r.bounds();
            (0..3).all(|i| b.min[i] <= model.min[i] - half && b.max[i] >= model.max[i] + half)
        })
        .map(|r| base / 2f64.powi(r.level(base) as i32))
        .fold(base, f64::min)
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

impl ShortClearance {
    /// What Solve says of this side (#169), lengths in `unit`: the app's
    /// Messages and the command line's `solve` and `parallel` (#191).
    pub fn warning(&self, unit: Unit) -> String {
        format!(
            "External volume: the {} clearance ({}) is {}, less than the {} recommended ({} H downstream, {} H elsewhere); the box may affect the flow.",
            self.role.name().to_lowercase(),
            self.face.key(),
            length_text(unit, self.clearance),
            length_text(unit, self.recommended),
            DOWNSTREAM_H,
            OTHER_H,
        )
    }
}

/// A length in `unit` with four significant figures, trailing zeros
/// dropped ("600 mm", "2.5 mm"), as the External volume's texts say it.
pub fn length_text(unit: Unit, metres: f64) -> String {
    crate::units::trim_zeros(unit.format(metres, 4))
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

/// The record of the External volume `fluidcraft new` writes in a case
/// made with an explicit setup (`--domain`, or the app's External volume).
pub const CASE_RECORD: &str = "fluidcraft-domain.json";

/// What `solve` and `parallel` warn of before running `case` (#191): each
/// side of its External volume closer to the model than #17 asks, in the
/// app's words, lengths in metres (the command line's unit). Nothing for
/// Internal flow, a case without an explicit External volume (the app
/// doesn't warn of the generated box either), or a case this can't read.
pub fn case_warnings(case: &Path) -> Vec<String> {
    let Some((setup, model)) = read_case(case) else {
        return Vec::new();
    };
    (short_clearances(&setup, &model).iter())
        .map(|short| short.warning(Unit::Metre))
        .collect()
}

/// The External volume and the model's bounds a case holds: the setup
/// record ([`CASE_RECORD`]), which the case's blockMeshDict, `0/U` and
/// `0/p` were written from, and the model's one surface under
/// `constant/geometry`, in metres as `fluidcraft new` wrote them. `None`
/// for Internal flow, or when either is missing, unreadable, or a link.
fn read_case(case: &Path) -> Option<(Setup, BoundingBox)> {
    let mut value: serde_json::Value =
        serde_json::from_slice(&read_regular(&case.join(CASE_RECORD))?).ok()?;
    // Only which face holds a Pressure matters here, not its value, so
    // any density reads an older kinematic outlet pressure.
    crate::pressure::migrate_setup(&mut value, crate::pressure::DEFAULT_PROPERTIES_DENSITY).ok()?;
    let setup: Setup = serde_json::from_value(value).ok()?;
    if setup.internal.is_some() {
        return None;
    }
    Some((setup, model_bounds(case)?))
}

/// The bounds of the model's surface, found as the case's files are
/// written again after a change ([`crate::case_update::external_surface`]:
/// one imported surface; a case with more is refused there, and quietly
/// here). `None` when there is none, or `constant` or `constant/geometry`
/// is a link.
fn model_bounds(case: &Path) -> Option<BoundingBox> {
    for folder in [case.join("constant"), case.join("constant/geometry")] {
        if !std::fs::symlink_metadata(&folder).ok()?.is_dir() {
            return None;
        }
    }
    let (_, path) = crate::case_update::external_surface(case).ok()??;
    // The import's reader: a plain STL, or one with named solids.
    let surface = crate::geometry::parse_surface(&read_regular(&path)?, 1.0).ok()?;
    if surface.mesh.triangles.is_empty() {
        return None;
    }
    let (min, max) = surface.mesh.bounding_box();
    let model = BoundingBox {
        min: min.map(f64::from),
        max: max.map(f64::from),
    };
    (model.min.iter().chain(&model.max))
        .all(|v| v.is_finite())
        .then_some(model)
}

/// The bytes of the case's recorded setup ([`CASE_RECORD`]), or `None`
/// when it is missing, not a regular file, or unreadable (#241's
/// plausibility check reads it the way [`case_warnings`] does).
pub(crate) fn read_case_record(case: &Path) -> Option<Vec<u8>> {
    read_regular(&case.join(CASE_RECORD))
}

/// The bytes of the regular file at `path`, never following a link nor
/// waiting on a pipe ([`crate::fields::open_regular`]); `None` otherwise.
fn read_regular(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    if !std::fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    crate::fields::open_regular(path)
        .ok()?
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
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

    /// The app's Messages and the command line say a short side in the
    /// same words, lengths in the unit given, trailing zeros dropped.
    #[test]
    fn a_short_side_is_said_in_the_apps_words() {
        let short = ShortClearance {
            face: Face::ZMin,
            role: Role::Below,
            clearance: 0.1,
            recommended: 0.6,
        };
        assert_eq!(
            short.warning(Unit::Millimetre),
            "External volume: the below clearance (z-min) is 100 mm, less than the 600 mm recommended (15 H downstream, 5 H elsewhere); the box may affect the flow."
        );
        assert_eq!(length_text(Unit::Metre, 0.0025), "0.0025 m");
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

    /// #192's acceptance: Fit on the plate leaves the background coarse,
    /// within the cell cap, and adds one refinement region around the
    /// plate whose cells are no larger than half its 4 mm thickness.
    #[test]
    fn fit_refines_near_the_plate_when_the_background_is_coarse() {
        let mut setup = Setup::default();
        fit(&mut setup, &plate());
        assert!(setup.cell_size > 0.002, "{}", setup.cell_size);
        assert!(cells(&setup.envelope(), setup.cell_size) <= CELL_CAP);
        assert_eq!(setup.refinement_regions.len(), 1);
        let region = &setup.refinement_regions[0];
        assert_eq!(region.name(), FIT_REGION);
        let near = cell_near_model(&setup, &plate());
        assert!(near <= 0.002 * (1. + 1e-9), "{near}");
        assert_eq!(cell_too_coarse(near, &plate()), None);
        // Whole halving steps of the background: 32 mm halved 4 times.
        assert!(close(setup.cell_size, 0.032), "{}", setup.cell_size);
        assert_eq!(region.level(setup.cell_size), 4);
        assert!(close(region.cell_size(), 0.002));
        // One background cell clear of the plate on every side.
        let bounds = region.bounds();
        for i in 0..3 {
            assert!(close(plate().min[i] - bounds.min[i], 0.032));
            assert!(close(bounds.max[i] - plate().max[i], 0.032));
        }
        setup.validate(Some(plate())).unwrap();
    }

    /// #192, AC3: the background and the region's estimate stay within the
    /// mesher's cell limit. The plate's do at level 4; a 2 × 200 × 300 mm
    /// sheet would need 1 mm cells over a 130 × 328 × 428 mm region (about
    /// 18 million), so Fit takes the finest level within the limit, says
    /// the sheet can't be resolved, and the cells near it stay too coarse.
    #[test]
    fn fit_keeps_the_background_and_the_region_within_the_meshers_limit() {
        let total = |setup: &Setup| {
            cells(&setup.envelope(), setup.cell_size)
                + (setup.refinement_regions.iter())
                    .map(|r| r.cell_estimate(setup.cell_size))
                    .sum::<f64>()
        };
        let mut setup = Setup::default();
        fit(&mut setup, &plate());
        assert!(total(&setup) <= mesher_cell_limit(), "{}", total(&setup));
        assert!(resolvable(&setup.envelope(), &plate()));
        let sheet = BoundingBox {
            min: [0.; 3],
            max: [0.002, 0.2, 0.3],
        };
        let mut setup = Setup::default();
        fit(&mut setup, &sheet);
        assert!(close(setup.cell_size, 0.064), "{}", setup.cell_size);
        assert!(total(&setup) <= mesher_cell_limit(), "{}", total(&setup));
        let (region, cell) = fit_region(&setup).expect("a region within the limit");
        let level = region.level(setup.cell_size);
        assert_eq!(level, 3);
        assert!(close(cell, 0.008), "{cell}");
        // One level finer would pass the limit.
        let finer = RefinementRegion::Box {
            name: FIT_REGION.into(),
            min: region.bounds().min,
            max: region.bounds().max,
            cell_size: cell / 2.,
        };
        assert!(
            cells(&setup.envelope(), setup.cell_size) + finer.cell_estimate(setup.cell_size)
                > mesher_cell_limit()
        );
        assert!(cell_too_coarse(cell_near_model(&setup, &sheet), &sheet).is_some());
        assert!(!resolvable(&setup.envelope(), &sheet));
    }

    /// #192, owner: Refine near the model unchecked keeps Fit's region but
    /// leaves it out of the case, Fit neither adds nor changes it, and the
    /// cells near the plate are the External volume's again. Checked again,
    /// the same region comes back; after a Fit, the region for that box.
    #[test]
    fn refine_near_model_off_keeps_the_region_out_of_the_case() {
        let dicts = |setup: &Setup| {
            crate::of::external_dicts(&plate(), "plate", false, Some(setup))
                .expect("written")
                .1
        };
        let mut setup = Setup::default();
        assert!(setup.refine_near_model);
        fit(&mut setup, &plate());
        let on = setup.clone();
        set_refine_near_model(&mut setup, &plate(), false);
        assert!(!setup.refine_near_model);
        assert_eq!(setup.refinement_regions, on.refinement_regions);
        assert!(!dicts(&setup).contains("region_near_model"));
        assert!(close(cell_near_model(&setup, &plate()), 0.032));
        assert!(cell_too_coarse(cell_near_model(&setup, &plate()), &plate()).is_some());
        // Back on with nothing else changed: the same setup.
        set_refine_near_model(&mut setup, &plate(), true);
        assert_eq!(setup, on);
        assert!(dicts(&setup).contains("region_near_model"));
        // Off, then Fit: the cells as fine as the cap allows, the region
        // as it was; on again: the region for that box.
        set_refine_near_model(&mut setup, &plate(), false);
        setup.envelope_max[0] += 0.3;
        fit(&mut setup, &plate());
        assert_eq!(setup.refinement_regions, on.refinement_regions);
        assert!(close(setup.cell_size, 0.021), "{}", setup.cell_size);
        set_refine_near_model(&mut setup, &plate(), true);
        assert_eq!(setup, on);
    }

    /// The off state is saved only when off; a setup saved without it is on.
    #[test]
    fn refine_near_model_is_saved_only_when_off() {
        let mut setup = Setup::default();
        let json = serde_json::to_value(&setup).unwrap();
        assert!(json.get("refine_near_model").is_none(), "{json}");
        setup.refine_near_model = false;
        let json = serde_json::to_value(&setup).unwrap();
        assert_eq!(json["refine_near_model"], serde_json::json!(false));
        assert_eq!(serde_json::from_value::<Setup>(json).unwrap(), setup);
        let older = serde_json::to_value(Setup::default()).unwrap();
        assert!(
            serde_json::from_value::<Setup>(older)
                .unwrap()
                .refine_near_model
        );
    }

    /// #192 at the case writer: the plate's snappyHexMeshDict refines the
    /// region around it to level 4 (32 mm halved 4 times: 2 mm, half the
    /// plate's thickness), and blockMesh keeps the coarse background.
    #[test]
    fn the_plates_case_refines_the_region_to_half_its_thickness() {
        let mut setup = Setup::default();
        fit(&mut setup, &plate());
        let (block, snappy) = crate::of::external_dicts(&plate(), "plate", false, Some(&setup))
            .expect("the fitted plate is written");
        assert!(block.contains("(75 40 41)"), "{block}");
        let geometry = "    region_near_model\n    {\n        type box;\n        min (-0.032 -0.032 -0.032);\n        max (";
        let at = snappy.find(geometry).expect("the region's box") + geometry.len();
        let max: Vec<f64> = (snappy[at..].split(')').next().unwrap().split(' '))
            .map(|v| v.parse().unwrap())
            .collect();
        assert!(close(max[0], 0.036) && close(max[1], 0.112) && close(max[2], 0.152));
        let level = "        region_near_model\n        {\n            mode inside;\n            level 4;\n        }\n";
        assert!(snappy.contains(level), "{snappy}");
        // The estimate: 68 × 144 × 184 mm at 2 mm.
        let region = &setup.refinement_regions[0];
        assert_eq!(region.cell_estimate(setup.cell_size), 34. * 72. * 92.);
    }

    /// #220: Autosize sizes the External volume's cells from the model, as
    /// Fit does, in the box as the user left it: the faces and the fluid
    /// point stay; the cell size and Fit's region near the model are those
    /// Fit gives that box; a user's region is kept; with Refine near the
    /// model off, no region is added.
    #[test]
    fn autosize_sizes_the_cells_from_the_model_in_the_box_as_it_is() {
        let mut setup = Setup::default();
        fit(&mut setup, &plate());
        // The user widens the box, types a coarse cell and adds a region.
        setup.envelope_max[0] += 0.3;
        setup.cell_size = 0.5;
        let wake = RefinementRegion::Box {
            name: "wake".into(),
            min: [0.1, -0.05, -0.05],
            max: [0.5, 0.13, 0.17],
            cell_size: 0.008,
        };
        setup.refinement_regions.insert(0, wake.clone());
        let user = setup.clone();
        autosize(&mut setup, &plate());
        assert_eq!(setup.envelope(), user.envelope());
        assert_eq!(setup.fluid_point, user.fluid_point);
        // What Fit gives this box, without moving it.
        let mut fitted = user.clone();
        fitted.cell_size = fit_cell_size(&user.envelope(), &plate());
        refine_near(&mut fitted, &plate());
        assert!(
            close(setup.cell_size, fitted.cell_size),
            "{}",
            setup.cell_size
        );
        assert!(setup.cell_size < 0.5);
        assert_eq!(setup.refinement_regions, fitted.refinement_regions);
        assert_eq!(setup.refinement_regions[0], wake);
        assert!(fit_region(&setup).is_some());
        assert_eq!(
            cell_too_coarse(cell_near_model(&setup, &plate()), &plate()),
            None
        );
        setup.validate(Some(plate())).unwrap();
        // Refine near the model off: the cells as fine as the cell cap
        // allows in the widened box (21 mm, as Fit gives it in
        // `refine_near_model_off_keeps_the_region_out_of_the_case`), and
        // no region of Fit's added.
        let mut off = user.clone();
        off.refinement_regions.retain(|r| r.name() != FIT_REGION);
        off.refine_near_model = false;
        autosize(&mut off, &plate());
        assert!(close(off.cell_size, 0.021), "{}", off.cell_size);
        assert_eq!(off.refinement_regions, [wake]);
    }

    /// Each Fit replaces the region the last one made, never a user's; a
    /// model the background resolves gets none.
    #[test]
    fn fit_replaces_its_own_region_and_keeps_the_users() {
        let mut setup = Setup::default();
        fit(&mut setup, &plate());
        let wake = RefinementRegion::Box {
            name: "wake".into(),
            min: [0.1, -0.05, -0.05],
            max: [0.5, 0.13, 0.17],
            cell_size: 0.008,
        };
        setup.refinement_regions.insert(0, wake.clone());
        fit(&mut setup, &plate());
        let names: Vec<_> = setup.refinement_regions.iter().map(|r| r.name()).collect();
        assert_eq!(names, ["wake", FIT_REGION]);
        assert_eq!(setup.refinement_regions[0], wake);
        let cube = BoundingBox {
            min: [0.; 3],
            max: [0.01, 0.01, 0.01],
        };
        fit(&mut setup, &cube);
        assert_eq!(setup.refinement_regions, [wake]);
    }

    /// Only a region holding the model and half a background cell around
    /// it counts as refining near the model.
    #[test]
    fn the_cell_near_the_model_needs_a_region_around_all_of_it() {
        let mut setup = Setup::default();
        fit(&mut setup, &plate());
        let clear_by = |setup: &mut Setup, x: f64| {
            let RefinementRegion::Box { min, .. } = &mut setup.refinement_regions[0];
            min[0] = x;
        };
        // Clear of the plate by just under half a background cell.
        clear_by(&mut setup, -0.016 + 1e-6);
        assert!(close(cell_near_model(&setup, &plate()), 0.032));
        clear_by(&mut setup, -0.016);
        assert!(close(cell_near_model(&setup, &plate()), 0.002));
        setup.refinement_regions.clear();
        assert!(close(cell_near_model(&setup, &plate()), setup.cell_size));
    }

    /// No region for a model with no thickness, nor for one the mesher's
    /// levels can't reach.
    #[test]
    fn no_region_beyond_the_meshers_levels() {
        let sheet = BoundingBox {
            min: [0.; 3],
            max: [0.3, 0.2, 0.],
        };
        let envelope = BoundingBox {
            min: [-1.; 3],
            max: [1.; 3],
        };
        assert!(near_model(&envelope, 0.02, &sheet).is_none());
        let foil = BoundingBox {
            min: [0.; 3],
            max: [1e-12, 0.2, 0.3],
        };
        assert!(near_model(&envelope, 0.02, &foil).is_none());
        assert!(near_model(&envelope, 0.002, &plate()).is_none());
        let around = BoundingBox {
            min: [-0.05; 3],
            max: [0.15; 3],
        };
        let near = near_model(&around, 0.0021, &plate()).unwrap();
        assert!(close(near.background, 0.004));
        assert_eq!(near.region.level(near.background), 1);
        assert!(!near.limited);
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
    /// Fit's status and the cell warning are one text for the app (the
    /// study's unit) and the command line (metres), #190.
    #[test]
    fn fit_says_what_it_did_in_the_unit_given() {
        let mut setup = Setup::default();
        fit(&mut setup, &plate());
        let said = "External volume fitted to the model: 15 H downstream and 5 H on every other side; cells of 32 mm and a refinement region near the model with cells of 2 mm.";
        assert_eq!(fitted_text(&setup, Unit::Millimetre), said);
        assert_eq!(cell_warning(&setup, &plate(), Unit::Millimetre), None);
        setup.refinement_regions.clear();
        assert_eq!(
            fitted_text(&setup, Unit::Metre),
            "External volume fitted to the model: 15 H downstream and 5 H on every other side; cells of 0.032 m."
        );
        assert_eq!(
            cell_warning(&setup, &plate(), Unit::Millimetre).as_deref(),
            Some("Mesh: the cell size (32 mm) is larger than half the model's smallest extent (2 mm); the mesh may not resolve the model's thinnest part. Use a smaller cell size or a refinement region.")
        );
        let sheet = BoundingBox {
            min: [0.; 3],
            max: [0.002, 0.2, 0.3],
        };
        fit(&mut setup, &sheet);
        assert_eq!(
            cell_warning(&setup, &sheet, Unit::Millimetre).as_deref(),
            Some("Mesh: the model's thinnest part is 2 mm thick and needs cells of 1 mm or finer to be resolved, but within the mesher's 500,000-cell limit it can make only cells of 8 mm near it, so the thickness can't be resolved. Make the External volume smaller to give it finer cells.")
        );
        assert_eq!(count_text(9876.), "9,876");
        assert_eq!(count_text(224_640.), "225,000");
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

    /// #224: the cell sizes Fit chooses, as a table. A compact model is
    /// resolved by the background alone; the plate and the sheet get a
    /// refinement region; and the thin plates the issue names can't have
    /// their thickness resolved under the mesher's limit, so Fit says so
    /// plainly (thickness, the cell it needs, the finest cell reachable).
    #[test]
    fn the_chosen_cell_sizes_are_a_table() {
        // name, model, background cell, near-model cell, resolvable,
        // and (for the unresolvable rows) the thickness, the cell it needs
        // and the finest cell reachable, as the warning must name them
        let cube = BoundingBox {
            min: [0.; 3],
            max: [0.01, 0.01, 0.01],
        };
        // The issue's 1000 × 1000 × 5 mm plate, edge-on (thickness in z)
        // and face-on (thickness in x, so the 1 m height drives a 20 m box).
        let plate_edgeon = BoundingBox {
            min: [0.; 3],
            max: [1.0, 1.0, 0.005],
        };
        let plate_faceon = BoundingBox {
            min: [0.; 3],
            max: [0.005, 1.0, 1.0],
        };
        let sheet = BoundingBox {
            min: [0.; 3],
            max: [0.002, 0.2, 0.3],
        };
        let table = [
            ("cube", cube, 0.0018, 0.0018, true, None),
            ("plate", plate(), 0.032, 0.002, true, None),
            (
                "sheet",
                sheet,
                0.064,
                0.008,
                false,
                Some(("2 mm", "1 mm", "8 mm")),
            ),
            (
                "plate-edgeon",
                plate_edgeon,
                0.01,
                0.005,
                false,
                Some(("5 mm", "2.5 mm", "5 mm")),
            ),
            (
                "plate-faceon",
                plate_faceon,
                0.32,
                0.02,
                false,
                Some(("5 mm", "2.5 mm", "20 mm")),
            ),
        ];
        for (name, model, cell, near, want_resolvable, warn) in table {
            let mut setup = Setup::default();
            fit(&mut setup, &model);
            assert!(
                close(setup.cell_size, cell),
                "{name}: cell {}",
                setup.cell_size
            );
            let got_near = cell_near_model(&setup, &model);
            assert!(close(got_near, near), "{name}: near {got_near}");
            assert_eq!(
                resolvable(&setup.envelope(), &model),
                want_resolvable,
                "{name}: resolvable"
            );
            // A model whose thickness can't be resolved is said so plainly,
            // naming the thickness, the cell it needs and the finest cell
            // reachable; a resolved one is not warned of.
            let warning = cell_warning(&setup, &model, Unit::Millimetre);
            assert_eq!(warning.is_some(), !want_resolvable, "{name}: warning");
            if let (Some(said), Some((thickness, needed, finest))) = (warning.as_deref(), warn) {
                assert!(
                    said.contains(&format!("thinnest part is {thickness} thick")),
                    "{name}: {said}"
                );
                assert!(
                    said.contains(&format!("needs cells of {needed} or finer")),
                    "{name}: {said}"
                );
                assert!(
                    said.contains(&format!("only cells of {finest} near it")),
                    "{name}: {said}"
                );
            }
        }
    }
}
