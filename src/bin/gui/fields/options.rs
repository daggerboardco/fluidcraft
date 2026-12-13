//! The legend's Options dialog (#309): a user-specified colour range for
//! the loaded result. Its inputs are typed in the legend's display units;
//! the range is kept in SI values, so changing the legend's unit keeps the
//! same physical range. #328 (levels and colouring) and #329 (label
//! format) extend this dialog.

/// The dialog's state: whether it is open, the "User specified range"
/// group, and why the last input was rejected.
#[derive(Default)]
pub(super) struct Options {
    /// The dialog window is open.
    pub(super) open: bool,
    /// The "User specified range" checkbox.
    pub(super) enabled: bool,
    /// The minimum, as typed, in the legend's display units.
    pub(super) min_text: String,
    /// The maximum, as typed, in the legend's display units.
    pub(super) max_text: String,
    /// Why the last input was rejected; None when it was not.
    pub(super) error: Option<String>,
}
