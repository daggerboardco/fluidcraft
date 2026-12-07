//! Drag handles in a 3D view, shared by the External volume's faces (#169)
//! and the Planes in Results (#195): the handle's look and hit area, a drag
//! along a world direction as drawn on screen, snapping to round values in
//! the study's length unit, and dimension labels placed clear of the view's
//! edges, the compass, the legend and the handles.
use eframe::egui::{self, vec2, Color32, Rect};

/// How near a handle the pointer must be to grab it, in points.
pub(super) const HANDLE_REACH: f32 = 10.0;
/// A handle's radius, in points.
const HANDLE_RADIUS: f32 = 6.0;
/// The shortest a world direction may be drawn, in points, for a drag along
/// it: shorter, it points at the view.
const LEAST_ON_SCREEN: f32 = 4.0;

/// The round step a dragged value snaps to, in the study's length unit: a
/// power of ten about a fiftieth of `size` (the dragged object's diagonal),
/// in that unit.
pub(super) fn snap_step(size_in_unit: f64) -> f64 {
    10f64.powf((size_in_unit / 50.).max(f64::MIN_POSITIVE).log10().floor())
}

/// `value` rounded to the nearest multiple of `step`.
pub(super) fn snapped(value: f64, step: f64) -> f64 {
    (value / step).round() * step
}

/// `value` snapped to `step` and kept within `lo..=hi`, all in one unit: the
/// nearest multiple of `step` in the range, or the range's nearest end when
/// no multiple of `step` falls in it.
pub(super) fn snapped_within(value: f64, step: f64, (lo, hi): (f64, f64)) -> f64 {
    let (first, last) = ((lo / step).ceil() * step, (hi / step).floor() * step);
    if first > last {
        return value.clamp(lo, hi);
    }
    snapped(value, step).clamp(first, last)
}

/// A drag along one world direction, as drawn on screen: where the pointer
/// was when it started, and how far one metre along the direction moves on
/// screen.
#[derive(Clone, Copy, Debug)]
pub(super) struct AxisDrag {
    /// The pointer at the start.
    from: egui::Pos2,
    /// The direction on screen: unit direction and points per metre.
    direction: egui::Vec2,
    per_metre: f32,
}

impl AxisDrag {
    /// A drag grabbed at `from`, along a direction that `reach` metres of
    /// draws as `along` on screen. None when the direction points at the
    /// view, where it can't be dragged along.
    pub(super) fn new(from: egui::Pos2, along: egui::Vec2, reach: f64) -> Option<Self> {
        (along.length() >= LEAST_ON_SCREEN && reach > 0.).then(|| Self {
            from,
            direction: along.normalized(),
            per_metre: along.length() / reach as f32,
        })
    }

    /// How far, in metres along the direction, the pointer at `now` has
    /// moved since the start.
    pub(super) fn moved(&self, now: egui::Pos2) -> f64 {
        f64::from((now - self.from).dot(self.direction) / self.per_metre)
    }
}

/// The handle of `handles` nearest `at` within reach.
pub(super) fn nearest<K: Copy>(handles: &[(K, egui::Pos2)], at: egui::Pos2) -> Option<K> {
    (handles.iter())
        .filter(|(_, p)| p.distance(at) <= HANDLE_REACH)
        .min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)))
        .map(|(key, _)| *key)
}

/// A handle's hit area, which labels keep clear of.
pub(super) fn hit_area(at: egui::Pos2) -> Rect {
    Rect::from_center_size(at, vec2(2.0, 2.0) * HANDLE_REACH)
}

/// A handle at `at`: filled in the selection colour, white while it is
/// dragged or hovered.
pub(super) fn paint_handle(painter: &egui::Painter, at: egui::Pos2, active: bool) {
    let fill = if active {
        Color32::WHITE
    } else {
        super::face_picking::SELECTED
    };
    painter.circle(
        at,
        HANDLE_RADIUS,
        fill,
        egui::Stroke::new(1.5, Color32::from_gray(40)),
    );
}

/// A double arrow through `at` along `along` on screen (a handle's normal),
/// `length` points each way; nothing when `along` points at the view.
pub(super) fn paint_arrow(
    painter: &egui::Painter,
    at: egui::Pos2,
    along: egui::Vec2,
    length: f32,
    active: bool,
) {
    if along.length() < LEAST_ON_SCREEN {
        return;
    }
    let colour = if active {
        Color32::WHITE
    } else {
        super::face_picking::SELECTED
    };
    let stroke = egui::Stroke::new(2.0, colour);
    let unit = along.normalized();
    let side = vec2(-unit.y, unit.x);
    for sign in [1.0, -1.0] {
        let tip = at + unit * length * sign;
        let base = at + unit * (HANDLE_RADIUS + 2.0) * sign;
        painter.line_segment([base, tip], stroke);
        let back = tip - unit * 7.0 * sign;
        painter.add(egui::Shape::convex_polygon(
            vec![tip, back + side * 4.5, back - side * 4.5],
            colour,
            egui::Stroke::NONE,
        ));
    }
}

/// A dimension: a line on screen and its label, placed beyond the line's
/// second end. A line whose ends meet is a label on that point.
pub(super) struct Dimension {
    pub(super) line: [egui::Pos2; 2],
    pub(super) text: String,
}

const LABEL_SIZE: f32 = 12.0;

/// Where each label of `items` goes: beyond its line's end, clear of the
/// edges of `view`, the compass, `avoid` (handles' hit areas, the legend)
/// and the others. With `forced`, a label with no clear place near its end
/// goes to the nearest clear place, else inside the view; without, the
/// layout fails (None).
pub(super) fn place_labels(
    painter: &egui::Painter,
    view: Rect,
    avoid: &[Rect],
    items: &[Dimension],
    forced: bool,
) -> Option<Vec<Rect>> {
    let font = egui::FontId::proportional(LABEL_SIZE);
    let mut taken = avoid.to_vec();
    let mut placed = Vec::new();
    for Dimension { line, text } in items {
        let size = painter
            .layout_no_wrap(text.clone(), font.clone(), Color32::WHITE)
            .size();
        let out = (line[1] - line[0]).normalized();
        let anchor = line[1] + out * 10.0;
        let centred =
            anchor - size / 2.0 + out * (size.x * out.x.abs() + size.y * out.y.abs()) / 2.0;
        let candidates = (0..10).flat_map(|step| {
            let shift = step as f32 * (size.y + 4.0);
            [
                centred + vec2(0.0, -shift),
                centred + vec2(0.0, shift),
                centred + vec2(-shift, 0.0),
                centred + vec2(shift, 0.0),
            ]
        });
        let fits = |at: &egui::Pos2| {
            let rect = Rect::from_min_size(*at, size).expand(3.0);
            view.shrink(2.0).contains_rect(rect)
                && super::clear_of_compass(view, rect)
                && !taken.iter().any(|t: &Rect| t.intersects(rect))
        };
        let near = |at: &egui::Pos2| forced || at.distance(centred) <= 2.0 * size.y + 8.0;
        let at = match candidates.filter(near).find(fits) {
            Some(at) => at,
            // The nearest clear place anywhere in the view, else inside it.
            None if forced => {
                let inside = view.shrink(5.0);
                let grid = (0..=((inside.height() / 6.0) as usize)).flat_map(|row| {
                    (0..=((inside.width() / 6.0) as usize))
                        .map(move |col| inside.min + vec2(col as f32 * 6.0, row as f32 * 6.0))
                });
                grid.filter(fits)
                    .min_by(|a, b| a.distance(centred).total_cmp(&b.distance(centred)))
                    .unwrap_or_else(|| {
                        egui::pos2(
                            centred
                                .x
                                .clamp(inside.left(), (inside.right() - size.x).max(inside.left())),
                            centred
                                .y
                                .clamp(inside.top(), (inside.bottom() - size.y).max(inside.top())),
                        )
                    })
            }
            None => return None,
        };
        let rect = Rect::from_min_size(at, size).expand(3.0);
        taken.push(rect);
        placed.push(rect);
    }
    Some(placed)
}

/// Paints `items` with their labels at `rects` (from [`place_labels`]): the
/// line with a dot at each end, a leader to a label placed away from its
/// end, and the label on a dark plate.
pub(super) fn paint_labels(painter: &egui::Painter, items: &[Dimension], rects: Vec<Rect>) {
    let font = egui::FontId::proportional(LABEL_SIZE);
    for (Dimension { line, text }, back) in items.iter().zip(rects) {
        let stroke = egui::Stroke::new(1.3, Color32::WHITE);
        painter.line_segment(*line, stroke);
        for end in line {
            painter.circle_filled(*end, 2.5, Color32::WHITE);
        }
        let nearest = back.clamp(line[1]);
        if nearest.distance(line[1]) > 4.0 {
            painter.line_segment(
                [line[1], nearest],
                egui::Stroke::new(1.0, Color32::from_white_alpha(150)),
            );
        }
        painter.rect_filled(back, 3, Color32::from_black_alpha(190));
        let galley = painter.layout_no_wrap(text.clone(), font.clone(), Color32::WHITE);
        painter.galley(back.shrink(3.0).min, galley, Color32::WHITE);
    }
}

/// `value` in a unit as text with as many decimals as `step` (a power of
/// ten) has: "500", "12.5", "0.03".
pub(super) fn round_text(value: f64, step: f64) -> String {
    let decimals = (-step.log10().round()).max(0.) as usize;
    let text = format!("{value:.decimals$}");
    // No "-0".
    if text
        .trim_start_matches('-')
        .chars()
        .all(|c| c == '0' || c == '.')
    {
        text.trim_start_matches('-').to_owned()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_step_is_a_power_of_ten_about_a_fiftieth_of_the_size() {
        for (size, step) in [
            (1000., 10.),
            (4999., 10.),
            (5000., 100.),
            (40., 0.1),
            (0.3, 0.001),
        ] {
            assert!(
                (snap_step(size) - step).abs() < step * 1e-9,
                "{size}: {}",
                snap_step(size)
            );
        }
    }

    #[test]
    fn a_value_snaps_to_a_round_value_within_its_range() {
        // (value, step, range, expected)
        for (value, step, range, expected) in [
            (12.4, 1., (0., 40.), 12.),
            (12.6, 1., (0., 40.), 13.),
            (-3., 1., (0., 40.), 0.),
            (41., 1., (0., 40.), 40.),
            // The range's ends are not round: the nearest round value in it.
            (0.2, 1., (0.4, 3.7), 1.),
            (3.9, 1., (0.4, 3.7), 3.),
            (-5., 10., (-4.2, 30.), 0.),
            // No round value in the range: its nearest end.
            (5., 10., (1., 3.), 3.),
            (0., 10., (1., 3.), 1.),
        ] {
            let got = snapped_within(value, step, range);
            assert!(
                (got - expected).abs() < 1e-9,
                "{value} {step} {range:?}: {got}"
            );
        }
    }

    #[test]
    fn a_drag_moves_by_the_pointer_along_the_direction_on_screen() {
        // 0.1 m draws as 30 points to the right and 40 down: 500 points per
        // metre along (0.6, 0.8).
        let drag = AxisDrag::new(egui::pos2(100., 100.), vec2(30., 40.), 0.1).unwrap();
        assert!((drag.moved(egui::pos2(130., 140.)) - 0.1).abs() < 1e-6);
        assert!((drag.moved(egui::pos2(70., 60.)) + 0.1).abs() < 1e-6);
        // Across the direction, nothing.
        assert!(drag.moved(egui::pos2(140., 70.)).abs() < 1e-6);
        // A direction that points at the view can't be dragged along.
        assert!(AxisDrag::new(egui::pos2(0., 0.), vec2(2., 2.), 0.1).is_none());
        assert!(AxisDrag::new(egui::pos2(0., 0.), vec2(30., 0.), 0.).is_none());
    }

    #[test]
    fn the_nearest_handle_in_reach_is_grabbed() {
        let handles = [(1, egui::pos2(0., 0.)), (2, egui::pos2(15., 0.))];
        assert_eq!(nearest(&handles, egui::pos2(6., 0.)), Some(1));
        assert_eq!(nearest(&handles, egui::pos2(9., 0.)), Some(2));
        assert_eq!(nearest(&handles, egui::pos2(0., 11.)), None);
    }

    #[test]
    fn a_round_value_shows_the_decimals_of_its_step() {
        for (value, step, text) in [
            (500., 10., "500"),
            (12.5, 0.1, "12.5"),
            (0.03, 0.01, "0.03"),
            (-0.0, 1., "0"),
            (-2., 1., "-2"),
            (1200., 100., "1200"),
        ] {
            assert_eq!(round_text(value, step), text);
        }
    }
}
