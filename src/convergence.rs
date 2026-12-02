//! The convergence plot's data (#155): the initial residual of each solved
//! quantity per iteration, whether the run converged, and the table as CSV.
//!
//! Fluidcraft sets no convergence threshold of its own. A run is called
//! converged only by the case's own criterion: the `residualControl` in
//! `system/fvSolution`, which OpenFOAM itself stops on. A case without one
//! gets no verdict: the residuals are shown and the user judges them.
//! Flows at the inlets and outlets (monitors) are not available yet, so
//! they are not part of the verdict.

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

/// A case's convergence criterion: its `residualControl` entries, each a
/// field name or a quoted pattern and the residual it must fall below.
#[derive(Clone, Debug, PartialEq)]
pub struct Criteria {
    /// (key, (tolerance, quoted: a pattern)).
    entries: Vec<(String, (f64, bool))>,
}

impl Criteria {
    /// The tolerance for a solved quantity: its own entry, or its field's
    /// (`Ux` is a component of `U`); the last matching entry wins, as in an
    /// OpenFOAM dictionary.
    pub fn tolerance(&self, field: &str) -> Option<f64> {
        let base = field
            .strip_suffix(['x', 'y', 'z'])
            .filter(|b| !b.is_empty());
        // As OpenFOAM looks keys up: a plain key first, then the patterns,
        // the last one written first.
        let find = |name: &str| {
            self.entries
                .iter()
                .find(|(key, quoted)| !quoted.1 && key == name)
                .or_else(|| {
                    self.entries
                        .iter()
                        .rev()
                        .find(|(key, quoted)| quoted.1 && pattern_matches(key, name))
                })
                .map(|(_, (t, _))| *t)
        };
        find(field).or_else(|| base.and_then(find))
    }

    /// The keys and tolerances, as read.
    pub fn entries(&self) -> Vec<(&str, f64)> {
        self.entries
            .iter()
            .map(|(k, (t, _))| (k.as_str(), *t))
            .collect()
    }
}

/// The `residualControl` of an `fvSolution` text (`SIMPLE` writes
/// `field value;`, `PIMPLE` `field { tolerance value; … }`). `None` when the
/// case sets none.
pub fn residual_control(text: &str) -> Option<Criteria> {
    let tokens = tokens(text);
    let start = tokens
        .windows(2)
        .position(|w| w[0] == "residualControl" && w[1] == "{")?
        + 2;
    let mut entries = Vec::new();
    let mut i = start;
    while i < tokens.len() && tokens[i] != "}" {
        let quoted = tokens[i].starts_with('"');
        let key = tokens[i].trim_matches('"').to_owned();
        match tokens.get(i + 1).map(String::as_str) {
            Some("{") => {
                let mut depth = 1;
                let mut j = i + 2;
                let mut tolerance = None;
                while j < tokens.len() && depth > 0 {
                    match tokens[j].as_str() {
                        "{" => depth += 1,
                        "}" => depth -= 1,
                        "tolerance" if depth == 1 => {
                            tolerance = tokens.get(j + 1).and_then(|t| t.parse::<f64>().ok())
                        }
                        _ => {}
                    }
                    j += 1;
                }
                if let Some(t) = tolerance {
                    entries.push((key, (t, quoted)));
                }
                i = j;
            }
            Some(value) => {
                if let Ok(t) = value.parse::<f64>() {
                    entries.push((key, (t, quoted)));
                }
                // To the end of the entry.
                while i < tokens.len() && tokens[i] != ";" && tokens[i] != "}" {
                    i += 1;
                }
                if tokens.get(i).is_some_and(|t| t == ";") {
                    i += 1;
                }
            }
            None => break,
        }
    }
    (!entries.is_empty()).then_some(Criteria { entries })
}

/// The words of a dictionary text: comments removed, `{`, `}` and `;` on
/// their own, quoted strings kept whole (with their quotes).
fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut chars = text.chars().peekable();
    let flush = |word: &mut String, out: &mut Vec<String>| {
        if !word.is_empty() {
            out.push(std::mem::take(word));
        }
    };
    while let Some(c) = chars.next() {
        match c {
            '/' if chars.peek() == Some(&'/') => {
                flush(&mut word, &mut out);
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                flush(&mut word, &mut out);
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            '"' => {
                flush(&mut word, &mut out);
                let mut quoted = String::from('"');
                let mut escaped = false;
                for c in chars.by_ref() {
                    quoted.push(c);
                    if c == '\\' {
                        escaped = !escaped;
                    } else if c == '"' && !escaped {
                        break;
                    } else {
                        escaped = false;
                    }
                }
                out.push(quoted);
            }
            '{' | '}' | ';' => {
                flush(&mut word, &mut out);
                out.push(c.to_string());
            }
            c if c.is_whitespace() => flush(&mut word, &mut out),
            c => word.push(c),
        }
    }
    flush(&mut word, &mut out);
    out
}

/// Whether OpenFOAM's keyword `pattern` (a name, or a regular expression
/// when it was quoted) matches all of `name`. The expressions cases use are
/// read: literals, `.`, `*`, `+`, `?`, `( | )` and `[…]`.
pub fn pattern_matches(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    match parse_alternatives(&pattern, &mut 0) {
        Some(alternatives) => matches_alt(&alternatives, &name, 0)
            .into_iter()
            .any(|end| end == name.len()),
        None => pattern == name,
    }
}

#[derive(Debug)]
enum Atom {
    Char(char),
    Any,
    Class(Vec<(char, char)>, bool),
    Group(Vec<Vec<(Atom, char)>>),
}

/// Alternatives up to `)` or the end; each a sequence of (atom, repeat).
fn parse_alternatives(p: &[char], at: &mut usize) -> Option<Vec<Vec<(Atom, char)>>> {
    let mut alternatives = vec![Vec::new()];
    while *at < p.len() {
        let c = p[*at];
        *at += 1;
        let atom = match c {
            ')' => {
                *at -= 1;
                break;
            }
            '|' => {
                alternatives.push(Vec::new());
                continue;
            }
            '(' => {
                let inner = parse_alternatives(p, at)?;
                if p.get(*at) != Some(&')') {
                    return None;
                }
                *at += 1;
                Atom::Group(inner)
            }
            '.' => Atom::Any,
            '[' => {
                let negated = p.get(*at) == Some(&'^');
                if negated {
                    *at += 1;
                }
                let mut ranges = Vec::new();
                while *at < p.len() && p[*at] != ']' {
                    let low = p[*at];
                    if p.get(*at + 1) == Some(&'-') && p.get(*at + 2).is_some_and(|c| *c != ']') {
                        ranges.push((low, p[*at + 2]));
                        *at += 3;
                    } else {
                        ranges.push((low, low));
                        *at += 1;
                    }
                }
                if *at >= p.len() {
                    return None;
                }
                *at += 1;
                Atom::Class(ranges, negated)
            }
            '\\' => {
                let next = *p.get(*at)?;
                *at += 1;
                Atom::Char(next)
            }
            c => Atom::Char(c),
        };
        let repeat = match p.get(*at) {
            Some(r @ ('*' | '+' | '?')) => {
                *at += 1;
                *r
            }
            _ => ' ',
        };
        alternatives.last_mut()?.push((atom, repeat));
    }
    Some(alternatives)
}

/// Every position the alternatives can end at, starting at `from`.
fn matches_alt(alternatives: &[Vec<(Atom, char)>], name: &[char], from: usize) -> Vec<usize> {
    let mut ends = Vec::new();
    for sequence in alternatives {
        for end in matches_seq(sequence, name, from) {
            if !ends.contains(&end) {
                ends.push(end);
            }
        }
    }
    ends
}

fn matches_seq(sequence: &[(Atom, char)], name: &[char], from: usize) -> Vec<usize> {
    let Some(((atom, repeat), rest)) = sequence.split_first() else {
        return vec![from];
    };
    let once = |at: usize| -> Vec<usize> {
        match atom {
            Atom::Char(c) => (name.get(at) == Some(c))
                .then_some(at + 1)
                .into_iter()
                .collect(),
            Atom::Any => (at < name.len()).then_some(at + 1).into_iter().collect(),
            Atom::Class(ranges, negated) => name
                .get(at)
                .filter(|c| ranges.iter().any(|(lo, hi)| (lo..=hi).contains(c)) != *negated)
                .map(|_| at + 1)
                .into_iter()
                .collect(),
            Atom::Group(inner) => matches_alt(inner, name, at),
        }
    };
    // Where this atom, repeated as written, can end.
    let mut reached = Vec::new();
    if matches!(repeat, '*' | '?') {
        reached.push(from);
    }
    let mut frontier = vec![from];
    for _ in 0..=name.len() {
        let mut next = Vec::new();
        for at in frontier {
            for end in once(at) {
                if !reached.contains(&end) {
                    reached.push(end);
                    next.push(end);
                }
            }
        }
        if !matches!(repeat, '*' | '+') || next.is_empty() {
            break;
        }
        frontier = next;
    }
    let mut ends = Vec::new();
    for at in reached {
        for end in matches_seq(rest, name, at) {
            if !ends.contains(&end) {
                ends.push(end);
            }
        }
    }
    ends
}

/// What the residuals say about a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The case sets no criterion for any solved quantity: no verdict.
    NoCriterion,
    /// Every quantity the case's criterion covers is below its tolerance.
    Converged,
    /// At least one is not.
    NotConverged,
}

/// The verdict on `series` (all quantities) by the case's `criteria`.
pub fn verdict(series: &[Series], criteria: Option<&Criteria>) -> Verdict {
    let Some(criteria) = criteria else {
        return Verdict::NoCriterion;
    };
    let mut covered = 0;
    for s in series {
        let (Some(tolerance), Some(last)) = (criteria.tolerance(&s.field), s.points.last()) else {
            continue;
        };
        covered += 1;
        if last.1 >= tolerance {
            return Verdict::NotConverged;
        }
    }
    if covered == 0 {
        Verdict::NoCriterion
    } else {
        Verdict::Converged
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

    const SIMPLE: &str = "/* fvSolution */\nsolvers { p { tolerance 1e-9; } }\nSIMPLE\n{\n    nNonOrthogonalCorrectors 0;\n    // residualControl { p 1; }\n    residualControl\n    {\n        p               1e-3;\n        U               1e-4;\n        \"(k|omega)\"     1e-5;\n    }\n}\n";

    #[test]
    fn the_case_s_residual_control_is_read() {
        let criteria = residual_control(SIMPLE).unwrap();
        assert_eq!(criteria.tolerance("p"), Some(1e-3));
        // A vector's components count under its name.
        assert_eq!(criteria.tolerance("Uy"), Some(1e-4));
        // Quoted keys are patterns.
        assert_eq!(criteria.tolerance("omega"), Some(1e-5));
        assert_eq!(criteria.tolerance("epsilon"), None);
        // PIMPLE writes a tolerance per field.
        let pimple = "PIMPLE { residualControl { p { tolerance 2e-4; relTol 0; } \".*\" { tolerance 1e-3; } } }";
        let criteria = residual_control(pimple).unwrap();
        assert_eq!(criteria.tolerance("p"), Some(2e-4));
        assert_eq!(criteria.tolerance("Ux"), Some(1e-3));
        // None set: no criterion.
        assert!(residual_control("SIMPLE { nNonOrthogonalCorrectors 0; }").is_none());
        assert!(residual_control("SIMPLE { residualControl { } }").is_none());
        assert!(pattern_matches("(k|omega|epsilon)", "omega"));
        assert!(!pattern_matches("(k|omega)", "kk"));
        assert!(pattern_matches("U.*", "Uz") && pattern_matches("[pk]", "k"));
    }

    #[test]
    fn converged_only_by_the_case_s_own_criteria() {
        let criteria = residual_control(SIMPLE).unwrap();
        let met = run(
            &[
                ("Ux", |i| 10f64.powf(-(i as f64) / 10.0)),
                ("p", |i| 10f64.powf(-(i as f64) / 12.0)),
                ("T", |_| 0.5),
            ],
            60,
        );
        // T has no criterion, so it does not hold the run back.
        assert_eq!(verdict(&met, Some(&criteria)), Verdict::Converged);
        let one_left = run(
            &[("Ux", |i| 10f64.powf(-(i as f64) / 10.0)), ("p", |_| 2e-3)],
            60,
        );
        assert_eq!(verdict(&one_left, Some(&criteria)), Verdict::NotConverged);
        // No criterion in the case: residuals, but no verdict at all, however
        // small they are.
        assert_eq!(verdict(&met, None), Verdict::NoCriterion);
        // A criterion that names none of the solved quantities can't say.
        let other = residual_control("SIMPLE { residualControl { h 1e-3; } }").unwrap();
        assert_eq!(verdict(&met, Some(&other)), Verdict::NoCriterion);
        assert_eq!(verdict(&[], Some(&criteria)), Verdict::NoCriterion);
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
