//! Mesh sizing (docs/adr/0012, CONTEXT.md **Mesh sizing**): **Autosize**
//! gives every surface of the Fluid region a size from the geometry, a
//! **Size adjustment** scales the size of chosen surfaces, and the sizes
//! become snappyHexMesh refinement levels. The mesher refines in halving
//! steps, so a size is rounded to the nearest step of the background cell
//! size; the approximate cell count uses the rounded sizes.
//!
//! Sizes are lengths in metres (ADR 0007), keyed by surface (region) name.
use crate::internal_flow::{hydraulic_diameter, Boundary, FluidRegion};
use anyhow::{ensure, Result};
use std::collections::BTreeMap;

/// Autosize's cells across the narrowest opening (an inlet's or outlet's
/// hydraulic diameter): 20, the pipe example's base run (0.5 mm in 10 mm).
pub const CELLS_ACROSS_OPENING: f64 = 20.0;
/// Autosize's cells across a body: its thickness (4 × volume / area) over
/// this.
pub const CELLS_ACROSS_MODEL: f64 = 20.0;
/// The finest refinement level a size may ask for: 2⁶ = 64 cells per
/// background cell edge.
pub const MAX_LEVEL: u32 = 6;
/// Size adjustment's range (CONTEXT.md): 0.2 (Fine) to 5 (Coarse);
/// values outside it can be typed, down to [`MIN_ADJUSTMENT`].
pub const ADJUSTMENT_RANGE: (f64, f64) = (0.2, 5.0);
/// The smallest factor accepted: one at 2⁻⁶, the finest level, and above.
pub const MIN_ADJUSTMENT: f64 = 1.0 / 64.0;
/// The largest factor accepted.
pub const MAX_ADJUSTMENT: f64 = 64.0;
/// snappyHexMesh's `nCellsBetweenLevels`: the band of cells at a surface's
/// level, in its own cells, used by the estimate.
pub const CELLS_BETWEEN_LEVELS: f64 = 3.0;

/// The refinement level of a surface of `size` in a background of cells of
/// `background`: the number of halvings that comes nearest, from 0 (the
/// background; a size above it cannot coarsen it) to [`MAX_LEVEL`].
pub fn level(background: f64, size: f64) -> u32 {
    if !(background > 0.0 && size > 0.0) || size >= background {
        return 0;
    }
    ((background / size).log2().round().max(0.0) as u32).min(MAX_LEVEL)
}

/// The size a surface is meshed at: its size rounded to the nearest
/// halving step of the background.
pub fn effective_size(background: f64, size: f64) -> f64 {
    background / f64::from(1u32 << level(background, size))
}

/// Autosize's background budget: a body is never sized finer than the size
/// that fills its bounding box (with the mesher's margin) with this many
/// cells, a quarter of the cell guard ([`crate::internal_flow::MAX_CELLS`]),
/// leaving room for the refinement at its surfaces. The bent pipe example
/// needs about 1.9 million at its own size, so it is not coarsened.
pub const BACKGROUND_CELLS: f64 = crate::internal_flow::MAX_CELLS as f64 / 4.0;

/// The body's own size (ADR 0012: every body and surface is sized from the
/// geometry): its thickness, 4 × volume / surface area (a pipe's bore, a
/// tank's two thirds of its width, twice a slab's thickness), over
/// [`CELLS_ACROSS_MODEL`], but no finer than [`BACKGROUND_CELLS`] fill its
/// box. A surface it can't measure falls back to its smallest extent.
pub fn body_size(surface: &FluidRegion) -> f64 {
    let b = surface.bounds();
    let extents: Vec<f64> = (0..3).map(|i| b.max[i] - b.min[i]).collect();
    let area: f64 = surface.regions.iter().map(|r| r.area()).sum();
    let thickness = 4.0 * surface.signed_volume().abs() / area;
    let mut size = if thickness.is_finite() && thickness > 0.0 {
        thickness / CELLS_ACROSS_MODEL
    } else {
        extents
            .iter()
            .copied()
            .filter(|e| *e > 0.0)
            .fold(f64::INFINITY, f64::min)
            / CELLS_ACROSS_MODEL
    };
    let cells = |size: f64| -> f64 {
        let margin = 2.0 * crate::internal_flow::MARGIN_CELLS;
        extents.iter().map(|e| (e / size + margin).ceil()).product()
    };
    if size.is_finite() && size > 0.0 {
        // Coarsen in small steps until the box holds the budget.
        let mut steps = 0;
        while cells(size) > BACKGROUND_CELLS && steps < 400 {
            size *= 1.05;
            steps += 1;
        }
    }
    size
}

/// Autosize: a size for every surface of `surface` (in metres, after the
/// unit scale) from the geometry. Each opening (any surface that lets
/// fluid in or out or fixes its pressure) gets its own hydraulic diameter
/// over [`CELLS_ACROSS_OPENING`]; every other surface (walls, Slip and
/// Symmetry) the body's own size ([`body_size`]). The background is the
/// largest of them, so a large body with small openings keeps a coarse
/// background and refines at its openings, in halving steps.
pub fn autosize(
    surface: &FluidRegion,
    boundaries: &BTreeMap<String, Boundary>,
) -> BTreeMap<String, f64> {
    let mut sizes = BTreeMap::new();
    for region in &surface.regions {
        // An opening lets fluid in or out or fixes its pressure; a wall or
        // a Slip/Symmetry surface does not (#150).
        let opening =
            (boundaries.get(&region.name)).is_some_and(|b| b.is_flow() || b.is_pressure());
        if opening {
            let d = hydraulic_diameter(region);
            if d.is_finite() && d > 0.0 {
                sizes.insert(region.name.clone(), d / CELLS_ACROSS_OPENING);
            }
        }
    }
    let body = body_size(surface);
    for region in &surface.regions {
        sizes.entry(region.name.clone()).or_insert(body);
    }
    sizes
}

/// The background (level 0) cell size for `sizes`: the largest, so every
/// surface is the background or a halving of it.
pub fn background(sizes: &BTreeMap<String, f64>) -> Option<f64> {
    let largest = sizes.values().copied().fold(0.0, f64::max);
    (largest > 0.0 && largest.is_finite()).then_some(largest)
}

/// Apply a Size adjustment of `factor` to the `chosen` surfaces of `sizes`
/// (below 1 finer, above 1 coarser). The factor is kept as given; the
/// rounding to a halving step happens when the sizes become levels.
pub fn adjust(sizes: &mut BTreeMap<String, f64>, chosen: &[String], factor: f64) -> Result<()> {
    ensure!(
        factor.is_finite() && (MIN_ADJUSTMENT..=MAX_ADJUSTMENT).contains(&factor),
        "A size adjustment must be from {MIN_ADJUSTMENT} to {MAX_ADJUSTMENT}"
    );
    for name in chosen {
        let size = sizes
            .get_mut(name)
            .ok_or_else(|| anyhow::anyhow!("No mesh size for surface `{name}`"))?;
        *size *= factor;
    }
    Ok(())
}

/// Use uniform: the `chosen` surfaces all take the smallest of their sizes.
pub fn use_uniform(sizes: &mut BTreeMap<String, f64>, chosen: &[String]) {
    let smallest = chosen
        .iter()
        .filter_map(|n| sizes.get(n))
        .copied()
        .fold(f64::INFINITY, f64::min);
    if smallest.is_finite() {
        for name in chosen {
            if let Some(size) = sizes.get_mut(name) {
                *size = smallest;
            }
        }
    }
}

/// The sizes after faces are renamed from `before` to `after` (one name
/// per face, as Boundary condition names them, #150). A region that keeps
/// any of its faces keeps its size; a region new to `after` takes the
/// smallest size its faces' regions had in `before`; a region no face has
/// any more loses its size. Unsized (empty) stays unsized.
pub fn carry(
    sizes: &BTreeMap<String, f64>,
    before: &[String],
    after: &[String],
) -> BTreeMap<String, f64> {
    let mut carried = BTreeMap::new();
    if sizes.is_empty() {
        return carried;
    }
    for (index, name) in after.iter().enumerate() {
        if let Some(size) = sizes.get(name).filter(|_| before.contains(name)) {
            carried.insert(name.clone(), *size);
            continue;
        }
        let Some(size) = before.get(index).and_then(|old| sizes.get(old)) else {
            continue;
        };
        carried
            .entry(name.clone())
            .and_modify(|s: &mut f64| *s = s.min(*size))
            .or_insert(*size);
    }
    carried
}

/// Check sizes read from a document or typed: every one positive and
/// finite. (A size finer than [`MAX_LEVEL`] halvings of the largest is
/// meshed at that level.)
pub fn validate(sizes: &BTreeMap<String, f64>) -> Result<()> {
    for (name, size) in sizes {
        ensure!(
            size.is_finite() && *size > 0.0,
            "The mesh size of surface `{name}` must be positive"
        );
    }
    Ok(())
}

/// The approximate number of cells: the region's volume in background
/// cells, plus, for each surface refined below the background, a band of
/// [`CELLS_BETWEEN_LEVELS`] of its cells along it, plus the wall layers
/// (one cell per wall face per layer).
pub fn estimate_cells(
    surface: &FluidRegion,
    boundaries: &BTreeMap<String, Boundary>,
    sizes: &BTreeMap<String, f64>,
    wall_layers: u32,
) -> f64 {
    let Some(background) = background(sizes) else {
        return 0.0;
    };
    let volume = surface.signed_volume().abs();
    let mut cells = volume / background.powi(3);
    for region in &surface.regions {
        let area: f64 = region.area();
        let size = sizes
            .get(&region.name)
            .map_or(background, |s| effective_size(background, *s));
        if size < background {
            let band = CELLS_BETWEEN_LEVELS * size;
            cells += area * band * (1.0 / size.powi(3) - 1.0 / background.powi(3));
        }
        if matches!(boundaries.get(&region.name), Some(Boundary::Wall {})) {
            cells += f64::from(wall_layers) * area / size.powi(2);
        }
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::internal_flow::fixtures::tube;

    /// The pipe example's proportions: a straight tube 10 mm across, 100 mm
    /// long, in metres.
    fn pipe() -> (FluidRegion, BTreeMap<String, Boundary>) {
        let surface = tube(&[[0.0; 3], [0.0, 0.0, 0.1]], 0.005, 48);
        let boundaries = BTreeMap::from([
            ("inlet".into(), Boundary::velocity(0.1)),
            ("outlet".into(), Boundary::pressure(0.0)),
            ("wall".into(), Boundary::Wall {}),
        ]);
        (surface, boundaries)
    }

    /// Renaming faces (Boundary condition, #150) carries their sizes: a
    /// region that keeps some of its faces keeps its size; a new name takes
    /// the smallest size its faces had; a region left with no face loses
    /// its size; unsized stays unsized.
    #[test]
    fn sizes_follow_their_faces_through_a_renaming() {
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let sizes = BTreeMap::from([
            ("inlet".to_string(), 0.001),
            ("outlet".to_string(), 0.002),
            ("wall".to_string(), 0.004),
        ]);
        let before = names(&["outlet", "inlet", "wall", "wall"]);
        // inlet renamed opening; one wall face joins the outlet.
        let after = names(&["outlet", "opening", "outlet", "wall"]);
        let carried = carry(&sizes, &before, &after);
        assert_eq!(
            carried,
            BTreeMap::from([
                ("opening".to_string(), 0.001),
                ("outlet".to_string(), 0.002),
                ("wall".to_string(), 0.004),
            ])
        );
        // The outlet's faces all become walls: the outlet's size goes.
        let walls = names(&["wall", "inlet", "wall", "wall"]);
        assert_eq!(
            carry(&sizes, &before, &walls).keys().collect::<Vec<_>>(),
            ["inlet", "wall"]
        );
        // A new name over faces of two sized regions takes the smaller.
        let merged = names(&["both", "both", "wall", "wall"]);
        assert_eq!(carry(&sizes, &before, &merged)["both"], 0.001);
        // Not sized: nothing to carry.
        assert!(carry(&BTreeMap::new(), &before, &after).is_empty());
    }

    #[test]
    fn a_size_becomes_the_nearest_halving_step() {
        assert_eq!(level(1.0, 1.0), 0);
        assert_eq!(level(1.0, 0.5), 1);
        // log2(1 / 0.7) = 0.51: nearer one halving than none.
        assert_eq!(level(1.0, 0.7), 1);
        // log2(1 / 0.8) = 0.32: nearer none.
        assert_eq!(level(1.0, 0.8), 0);
        assert_eq!(level(1.0, 0.25), 2);
        assert_eq!(level(1.0, 0.3), 2);
        assert_eq!(level(1.0, 1.0 / 64.0), 6);
        assert_eq!(level(1.0, 1e-9), MAX_LEVEL);
        // Coarser than the background stays the background.
        assert_eq!(level(1.0, 3.0), 0);
        assert_eq!(level(1.0, f64::NAN), 0);
        assert_eq!(effective_size(1.0, 0.7), 0.5);
        assert_eq!(effective_size(0.004, 0.001), 0.001);
    }

    #[test]
    fn autosize_gives_the_pipe_twenty_cells_across() {
        let (surface, boundaries) = pipe();
        let sizes = autosize(&surface, &boundaries);
        assert_eq!(
            sizes.keys().collect::<Vec<_>>(),
            ["inlet", "outlet", "wall"]
        );
        // A 48-sided cap's hydraulic diameter is the polygon's, a little
        // under 10 mm.
        for name in ["inlet", "outlet"] {
            let size = sizes[name];
            assert!((size - 0.0005).abs() < 0.0005 * 0.01, "{name}: {size}");
        }
        // The wall is the body's: its thickness 4 V / A (a little under the
        // 10 mm bore for a tube 100 mm long) over 20, the same halving step.
        let wall = sizes["wall"];
        assert!(wall < sizes["inlet"] && wall > 0.00045, "{wall}");
        let background = background(&sizes).unwrap();
        assert_eq!(background, sizes["inlet"].max(sizes["outlet"]));
        assert_eq!(level(background, wall), 0);
    }

    /// A tank 1 m across with 10 mm nozzles: the body (and its walls) is
    /// sized from its own thickness, each nozzle from its own diameter, so
    /// the background is the tank's size, not the nozzles', and the mesh
    /// stays far from the cell guard.
    #[test]
    fn a_large_body_with_small_openings_is_sized_from_its_own_extent() {
        let mut tank = tube(&[[0.0; 3], [0.0, 0.0, 1.0]], 0.5, 48);
        for region in &mut tank.regions {
            region.name = "wall".into();
        }
        let nozzle = tube(&[[0.0, 0.0, -0.01], [0.0, 0.0, 1.01]], 0.005, 48);
        for region in nozzle.regions {
            if region.name != "wall" {
                tank.regions.push(region);
            }
        }
        let boundaries = BTreeMap::from([
            ("inlet".into(), Boundary::velocity(0.1)),
            ("outlet".into(), Boundary::pressure(0.0)),
            ("wall".into(), Boundary::Wall {}),
        ]);
        let sizes = autosize(&tank, &boundaries);
        // Each nozzle: its 10 mm over 20.
        for name in ["inlet", "outlet"] {
            assert!(
                (sizes[name] - 0.0005).abs() < 0.0005 * 0.01,
                "{name}: {}",
                sizes[name]
            );
        }
        // The tank's thickness, 4 V / A = 2/3 m, over 20.
        assert!(
            (sizes["wall"] - 1.0 / 30.0).abs() < 1.0 / 30.0 * 0.02,
            "{}",
            sizes["wall"]
        );
        let background = background(&sizes).unwrap();
        assert_eq!(background, sizes["wall"]);
        // The nozzles are refined from it in halving steps (6: 0.52 mm).
        assert_eq!(level(background, sizes["inlet"]), MAX_LEVEL);
        assert!(crate::internal_flow::Grid::around(&tank.bounds(), background).is_ok());
        let cells = estimate_cells(&tank, &boundaries, &sizes, 3);
        assert!(cells < crate::internal_flow::MAX_CELLS as f64, "{cells}");
    }

    /// A thin slab 1 m by 1 m by 1 mm: its thickness would ask for 0.1 mm
    /// cells; the background is held to its budget of cells in its box.
    #[test]
    fn a_thin_body_is_held_to_its_background_budget() {
        let mut slab = tube(&[[0.0; 3], [0.0, 0.0, 0.001]], 0.5, 48);
        for region in &mut slab.regions {
            region.name = "wall".into();
        }
        let walls = BTreeMap::from([("wall".into(), Boundary::Wall {})]);
        let sizes = autosize(&slab, &walls);
        let size = sizes["wall"];
        // Far coarser than the thickness asks (0.1 mm)…
        assert!(size > 0.001, "{size}");
        // …and just enough to keep the box with its margin to the budget.
        let grid = crate::internal_flow::Grid::around(&slab.bounds(), size).unwrap();
        let cells = |g: &crate::internal_flow::Grid| g.cells.iter().product::<u64>() as f64;
        assert!(cells(&grid) <= BACKGROUND_CELLS, "{grid:?}");
        let finer = crate::internal_flow::Grid::around(&slab.bounds(), size / 1.1).unwrap();
        assert!(cells(&finer) > BACKGROUND_CELLS, "{finer:?}");
    }

    #[test]
    fn a_closed_model_without_openings_is_sized_from_its_extent() {
        let (surface, _) = pipe();
        // Slip/Symmetry is no opening either (#150).
        for other in [Boundary::Wall {}, Boundary::Slip {}] {
            let walls = BTreeMap::from([
                ("inlet".into(), other.clone()),
                ("outlet".into(), Boundary::Wall {}),
                ("wall".into(), Boundary::Wall {}),
            ]);
            let sizes = autosize(&surface, &walls);
            // The body's thickness, 4 V / A, over 20 on every surface.
            let area: f64 = surface.regions.iter().map(|r| r.area()).sum();
            let thickness = 4.0 * surface.signed_volume().abs() / area;
            assert!(thickness > 0.009 && thickness < 0.01, "{thickness}");
            for size in sizes.values() {
                assert!((size - thickness / 20.0).abs() < 1e-12, "{size}");
            }
        }
    }

    #[test]
    fn a_size_adjustment_below_one_refines_the_surface_and_raises_the_estimate() {
        let (surface, boundaries) = pipe();
        let mut sizes = autosize(&surface, &boundaries);
        let before = estimate_cells(&surface, &boundaries, &sizes, 3);
        assert!(before > 1e4 && before < 1e6, "{before}");
        let background_before = background(&sizes).unwrap();
        adjust(&mut sizes, &["wall".into()], 0.5).unwrap();
        // The wall is one halving finer; the background is unchanged.
        assert_eq!(background(&sizes), Some(background_before));
        assert_eq!(level(background_before, sizes["wall"]), 1);
        let after = estimate_cells(&surface, &boundaries, &sizes, 3);
        assert!(after > before * 1.5, "{before} → {after}");
        // 0.8 rounds back to the background's step: no change in the mesh.
        let mut slight = autosize(&surface, &boundaries);
        adjust(&mut slight, &["wall".into()], 0.8).unwrap();
        assert_eq!(level(background(&slight).unwrap(), slight["wall"]), 0);
        // Out of range, or an unknown surface: refused, nothing changed.
        let copy = sizes.clone();
        assert!(adjust(&mut sizes, &["wall".into()], 0.0).is_err());
        assert!(adjust(&mut sizes, &["wall".into()], f64::NAN).is_err());
        assert!(adjust(&mut sizes, &["wall".into()], 100.0).is_err());
        assert!(adjust(&mut sizes, &["nowhere".into()], 0.5).is_err());
        assert_eq!(sizes, copy);
    }

    #[test]
    fn wall_layers_add_to_the_estimate() {
        let (surface, boundaries) = pipe();
        let sizes = autosize(&surface, &boundaries);
        let none = estimate_cells(&surface, &boundaries, &sizes, 0);
        let three = estimate_cells(&surface, &boundaries, &sizes, 3);
        assert!(three > none);
    }

    #[test]
    fn use_uniform_gives_the_chosen_surfaces_their_smallest_size() {
        let mut sizes = BTreeMap::from([
            ("a".to_string(), 1.0),
            ("b".to_string(), 0.25),
            ("c".to_string(), 2.0),
        ]);
        use_uniform(&mut sizes, &["a".into(), "b".into()]);
        assert_eq!(sizes["a"], 0.25);
        assert_eq!(sizes["b"], 0.25);
        assert_eq!(sizes["c"], 2.0);
    }

    #[test]
    fn sizes_must_be_positive() {
        assert!(validate(&BTreeMap::from([("a".to_string(), 0.001)])).is_ok());
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(validate(&BTreeMap::from([("a".to_string(), bad)])).is_err());
        }
    }
}
