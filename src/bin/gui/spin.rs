//! The keys of a spin button: a number field (egui's `DragValue`) with
//! keyboard focus (#77). Up and Down step it by its step, Page Up and Page
//! Down by ten steps, and the screen reader's Increment and Decrement by one
//! step; the value stays within the field's range.
//!
//! egui steps a focused `DragValue` on Up and Down itself, but by its drag
//! speed, rounded to the digits it shows: a whole-number field made with
//! `DragValue::new` drags at 0.25 per point and shows no decimals, so a step
//! rounds back to the same number and Up and Down do nothing. Nor does it
//! keep a step inside the range, and it has no Page keys. So each number
//! field takes its keys here, before it is drawn: the field then never sees
//! them, nor does anything after it (the 3D view, the Design study tree).
//! The step is a change of the value, which the field's owner records as it
//! records a typed one.
use super::egui;
use std::ops::RangeInclusive;

/// Steps in one Page Up or Page Down.
pub(super) const PAGE: i32 = 10;

/// The steps asked of the number field `id` this frame, taken from the
/// input: Up and Down (±1) and Page Up and Page Down (±[`PAGE`]) while it
/// has keyboard focus, and the screen reader's Increment and Decrement
/// (±1), which name the field.
pub(super) fn take_steps(ui: &egui::Ui, id: egui::Id) -> i32 {
    if !ui.is_enabled() {
        return 0;
    }
    let focused = ui.memory(|m| m.has_focus(id));
    ui.input_mut(|input| {
        let mut steps = 0;
        if focused {
            for (key, step) in [
                (egui::Key::ArrowUp, 1),
                (egui::Key::ArrowDown, -1),
                (egui::Key::PageUp, PAGE),
                (egui::Key::PageDown, -PAGE),
            ] {
                let count = input.count_and_consume_key(egui::Modifiers::NONE, key);
                steps += step * count as i32;
            }
        }
        input.consume_accesskit_action_requests(id, |request| match request.action {
            egui::accesskit::Action::Increment => {
                steps += 1;
                true
            }
            egui::accesskit::Action::Decrement => {
                steps -= 1;
                true
            }
            _ => false,
        });
        steps
    })
}

/// [`take_steps`] for a number field drawn where its id is not known
/// before it is drawn (inside the kit's settings rows): the id it had last
/// frame, which [`drawn`] kept under `key`.
pub(super) fn take_steps_for(ui: &egui::Ui, key: egui::Id) -> i32 {
    match ui.data(|d| d.get_temp::<egui::Id>(key)) {
        Some(id) => take_steps(ui, id),
        None => 0,
    }
}

/// Keep the id of the number field `key` names, for [`take_steps_for`] in
/// the next frame.
pub(super) fn drawn(ui: &egui::Ui, key: egui::Id, id: egui::Id) {
    ui.data_mut(|d| d.insert_temp(key, id));
}

/// `value` moved `steps` steps of `step`, rounded to `decimals` places and
/// kept within `range`. A step that would not move it the key's way (at an
/// end, or from a value already past one) leaves it exactly as it was.
pub(super) fn stepped(
    value: f64,
    steps: i32,
    step: f64,
    decimals: usize,
    range: Option<&RangeInclusive<f64>>,
) -> f64 {
    let mut next = egui::emath::round_to_decimals(value + f64::from(steps) * step, decimals);
    if let Some(range) = range {
        next = next.clamp(*range.start(), *range.end());
    }
    let moves = if steps > 0 {
        next > value
    } else {
        next < value
    };
    if moves && next.is_finite() {
        next
    } else {
        value
    }
}

/// The decimals that show `step` (0 for a whole step).
pub(super) fn decimals(step: f64) -> usize {
    if step > 0.0 && step < 1.0 {
        (-step.log10() - 1e-9).ceil() as usize
    } else {
        0
    }
}

/// A plain number field over `value`, with the keys of this module: steps
/// of `step` (a whole number keeps whole steps) within `range`.
pub(super) fn number<T: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut T,
    range: Option<RangeInclusive<T>>,
    step: f64,
) -> egui::Response {
    number_with_suffix(ui, value, range, step, "")
}

/// [`number`] showing `suffix` after the value (a unit, " W/(m·K)").
pub(super) fn number_with_suffix<T: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut T,
    range: Option<RangeInclusive<T>>,
    step: f64,
    suffix: &str,
) -> egui::Response {
    let id = ui.next_auto_id();
    let steps = take_steps(ui, id);
    let range_f64 = range
        .as_ref()
        .map(|r| r.start().to_f64()..=r.end().to_f64());
    let step = if T::INTEGRAL {
        step.max(1.0).round()
    } else {
        step
    };
    if steps != 0 {
        let now = value.to_f64();
        let next = stepped(now, steps, step, decimals(step), range_f64.as_ref());
        if next != now {
            *value = T::from_f64(next);
        }
    }
    // A whole number keeps egui's own drag speed.
    let mut drag = egui::DragValue::new(value).suffix(suffix);
    if !T::INTEGRAL {
        drag = drag.speed(step);
    }
    if let Some(range) = range {
        drag = drag.range(range).clamp_existing_to_range(false);
    }
    ui.add(drag)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_moves_by_the_step_and_stops_at_the_ends() {
        let range = 1.0..=50.0;
        assert_eq!(stepped(12.0, 1, 1.0, 0, Some(&range)), 13.0);
        assert_eq!(stepped(12.0, -PAGE, 1.0, 0, Some(&range)), 2.0);
        assert_eq!(stepped(45.0, PAGE, 1.0, 0, Some(&range)), 50.0);
        assert_eq!(stepped(50.0, 1, 1.0, 0, Some(&range)), 50.0);
        assert_eq!(stepped(1.0, -1, 1.0, 0, Some(&range)), 1.0);
        // Rounded to the step's digits, not left at 20.099999….
        assert_eq!(stepped(20.0, 1, 0.1, 1, None), 20.1);
        assert_eq!(stepped(0.1, 1, 0.01, 2, None), 0.11);
    }

    #[test]
    fn a_value_past_an_end_is_never_pulled_the_other_way() {
        let range = 0.0..=10.0;
        // A saved 12 above the range: Up leaves it, Down brings it in.
        assert_eq!(stepped(12.0, 1, 1.0, 0, Some(&range)), 12.0);
        assert_eq!(stepped(12.0, -1, 1.0, 0, Some(&range)), 10.0);
        assert_eq!(stepped(-3.0, -1, 1.0, 0, Some(&range)), -3.0);
    }

    #[test]
    fn decimals_show_the_step() {
        assert_eq!(decimals(1.0), 0);
        assert_eq!(decimals(10.0), 0);
        assert_eq!(decimals(0.1), 1);
        assert_eq!(decimals(0.01), 2);
        assert_eq!(decimals(0.001), 3);
    }
}
