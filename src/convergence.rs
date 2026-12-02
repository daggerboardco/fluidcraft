//! The convergence plot's data (#155): the initial residual of each solved
//! quantity per iteration, whether the run converged or stopped moving, and
//! the table as CSV.
//!
//! A steady solve is called converged here only when every residual fell
//! below the tolerance. When the residuals stay level for the last part of a
//! run, above it, the run is called stalled, never converged: nothing is
//! moving, but the answer is not settled. Flows at the inlets and outlets
//! (monitors) are not available yet, so they are not part of the verdict.

/// Below this every initial residual must fall to call a run converged.
pub const TOLERANCE: f64 = 1e-4;
/// Fewest iterations a verdict looks at.
const MIN_WINDOW: usize = 20;
/// Residuals that change by less than this factor over the window are level.
const LEVEL: f64 = 1.25;

/// One quantity's residuals: (iteration, value).
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub field: String,
    pub points: Vec<(usize, f64)>,
}

/// The residual history of a run, one series per quantity, in the order the
/// solver first reported them.
pub fn series(history: &[(usize, String, f64)]) -> Vec<Series> {
    let mut out: Vec<Series> = Vec::new();
    for (iteration, field, value) in history {
        match out.iter_mut().find(|s| s.field == *field) {
            Some(series) => series.points.push((*iteration, *value)),
            None => out.push(Series {
                field: field.clone(),
                points: vec![(*iteration, *value)],
            }),
        }
    }
    out
}

/// What the residuals say about a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Too few iterations to tell.
    TooShort,
    /// Every residual is below [`TOLERANCE`].
    Converged,
    /// Residuals above the tolerance stayed level over the last part of the
    /// run: nothing is moving, but it has not converged.
    Stalled,
    /// Still falling (or rising): neither converged nor level.
    Moving,
}

/// The verdict on `series` (all quantities).
pub fn verdict(series: &[Series]) -> Verdict {
    let iterations = series
        .iter()
        .filter_map(|s| s.points.last().map(|p| p.0))
        .max()
        .unwrap_or(0);
    if series.is_empty() || iterations == 0 {
        return Verdict::TooShort;
    }
    if series
        .iter()
        .all(|s| s.points.last().is_some_and(|p| p.1 < TOLERANCE))
    {
        return Verdict::Converged;
    }
    let window = MIN_WINDOW.max(iterations / 5);
    if iterations < 2 * MIN_WINDOW {
        return Verdict::TooShort;
    }
    let from = iterations.saturating_sub(window);
    let level = series.iter().all(|s| {
        let recent: Vec<f64> = s
            .points
            .iter()
            .filter(|p| p.0 > from)
            .map(|p| p.1)
            .collect();
        let (low, high) = recent.iter().fold((f64::INFINITY, 0.0f64), |(lo, hi), v| {
            (lo.min(*v), hi.max(*v))
        });
        // A quantity already converged doesn't keep the run moving.
        recent.is_empty() || high < TOLERANCE || (low > 0.0 && high / low < LEVEL)
    });
    if level {
        Verdict::Stalled
    } else {
        Verdict::Moving
    }
}

/// The table between iterations `start` and `end` (inclusive) as CSV:
/// `iteration,<field>,…`, one row per iteration, blank where a quantity
/// has no value in that iteration.
pub fn csv(series: &[Series], start: usize, end: usize) -> String {
    let mut iterations: Vec<usize> = series
        .iter()
        .flat_map(|s| s.points.iter().map(|p| p.0))
        .filter(|i| (start..=end).contains(i))
        .collect();
    iterations.sort_unstable();
    iterations.dedup();
    let mut out = String::from("iteration");
    for s in series {
        out.push(',');
        out.push_str(&csv_field(&s.field));
    }
    out.push('\n');
    for iteration in iterations {
        out.push_str(&iteration.to_string());
        for s in series {
            out.push(',');
            if let Some(p) = s.points.iter().find(|p| p.0 == iteration) {
                out.push_str(&format!("{:e}", p.1));
            }
        }
        out.push('\n');
    }
    out
}

/// A CSV field: quoted when it holds a comma, quote or line break.
fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quantity and its residual at each iteration.
    type Field<'a> = (&'a str, fn(usize) -> f64);

    fn run(fields: &[Field<'_>], iterations: usize) -> Vec<Series> {
        let mut history = Vec::new();
        for i in 1..=iterations {
            for (field, value) in fields {
                history.push((i, (*field).to_owned(), value(i)));
            }
        }
        series(&history)
    }

    #[test]
    fn residuals_are_grouped_per_quantity_in_first_seen_order() {
        let history = vec![
            (1, "Ux".to_owned(), 1.0),
            (1, "p".to_owned(), 0.5),
            (2, "Ux".to_owned(), 0.1),
            (2, "k".to_owned(), 0.2),
        ];
        let s = series(&history);
        let names: Vec<&str> = s.iter().map(|s| s.field.as_str()).collect();
        assert_eq!(names, ["Ux", "p", "k"]);
        assert_eq!(s[0].points, [(1, 1.0), (2, 0.1)]);
    }

    #[test]
    fn converged_only_when_every_residual_is_below_the_tolerance() {
        let falling = run(
            &[
                ("Ux", |i| 10f64.powf(-(i as f64) / 10.0)),
                ("p", |i| 10f64.powf(-(i as f64) / 12.0)),
            ],
            60,
        );
        assert_eq!(verdict(&falling), Verdict::Converged);
        let one_left = run(
            &[("Ux", |i| 10f64.powf(-(i as f64) / 10.0)), ("p", |_| 1e-3)],
            60,
        );
        assert_ne!(verdict(&one_left), Verdict::Converged, "p is still above");
    }

    #[test]
    fn a_run_where_nothing_moves_is_stalled_not_converged() {
        // Level at 1e-2 with a little noise for the whole run.
        let flat = run(
            &[
                ("Ux", |i| 1e-2 * (1.0 + 0.05 * ((i % 3) as f64))),
                ("p", |_| 3e-3),
            ],
            200,
        );
        assert_eq!(verdict(&flat), Verdict::Stalled);
        // Still falling by decades: moving.
        let falling = run(
            &[("Ux", |i| 10f64.powf(-(i as f64) / 60.0)), ("p", |_| 3e-3)],
            200,
        );
        assert_eq!(verdict(&falling), Verdict::Moving);
        // Too short to say.
        assert_eq!(verdict(&run(&[("Ux", |_| 1e-2)], 10)), Verdict::TooShort);
        assert_eq!(verdict(&[]), Verdict::TooShort);
    }

    #[test]
    fn the_table_saves_as_csv_between_two_iterations() {
        let history = vec![
            (1, "Ux".to_owned(), 1.0),
            (1, "p".to_owned(), 0.5),
            (2, "Ux".to_owned(), 0.25),
            (3, "Ux".to_owned(), 0.125),
            (3, "p".to_owned(), 0.0625),
        ];
        let s = series(&history);
        assert_eq!(
            csv(&s, 1, 3),
            "iteration,Ux,p\n1,1e0,5e-1\n2,2.5e-1,\n3,1.25e-1,6.25e-2\n"
        );
        assert_eq!(csv(&s, 2, 2), "iteration,Ux,p\n2,2.5e-1,\n");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
    }
}
