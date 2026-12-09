//! Wall-layer diagnostics and the M1–M3 acceptance measures (#152, #153).
//!
//! After a mesh run, the mesher's layer fields (`writeFlags (layerFields)`
//! in `system/snappyHexMeshDict`) hold, per wall-patch face: the number of
//! layers added (`nSurfaceLayers`), the layer stack's thickness (`thickness`)
//! and its fraction of the requested one (`thicknessFraction`). This module
//! reads them from a meshed case and checks the three measures of the
//! verification contract (docs/verification.md, "Mesh acceptance: wall
//! layers"), approved by the owner:
//!
//! - M1 covered area: the share of the wall's area with at least one layer;
//! - M2 full-layer area: the share with every requested layer;
//! - M3 thickness: the median, over covered faces, of the actual / requested
//!   stack height.
//!
//! The thresholds live in docs/verification.md and nowhere else (ADR 0025).
//! `scripts/measure_layers.py` and `scripts/layer_criteria.py` are the same
//! measures for hand runs; `tests/wall_layers_openfoam.rs` enforces them on
//! the example cases with real meshes. A wall that misses a measure is not
//! refused: the app warns in Messages (#153) and Solve stays available.
//!
//! The parsers mirror the scripts: ASCII `constant/polyMesh` and the layer
//! fields in time `0`; comments stripped (quote-aware); polygon areas from
//! the face points; the median is the lower middle of the sorted values, as
//! in the scripts. Unexpected layer counts, non-finite or negative values
//! and missing patches are errors, never silent passes.

use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// M1: covered area — the share of a wall's area with at least one layer.
pub const COVERED_AREA_MIN: f64 = 0.95;
/// M2: full-layer area — the share with every requested layer.
pub const FULL_AREA_MIN: f64 = 0.80;
/// M3: thickness — the median, over covered faces, of the actual / requested
/// stack height.
pub const THICKNESS_MEDIAN_MIN: f64 = 0.75;

/// The fields the mesher writes with `writeFlags (layerFields)` (#153).
pub const LAYER_FIELD_NAMES: [&str; 3] = ["nSurfaceLayers", "thickness", "thicknessFraction"];

/// The patches `system/snappyHexMeshDict` asks wall layers on, with the
/// number of layers each requests. Empty when wall layers are off: those
/// patches take no layers and are not walls to check.
pub fn requested_layers(case: &Path) -> Result<Vec<(String, usize)>> {
    let text = strip_comments(&read(case.join("system/snappyHexMeshDict"))?);
    let Some(controls) = block_after(&text, "addLayersControls") else {
        return Ok(Vec::new());
    };
    let Some(layers) = block_after(controls, "layers") else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(open) = layers[pos..].find('{') {
        let name = layers[pos..pos + open].trim();
        let Some(close) = matching_close(layers, pos + open) else {
            break;
        };
        if is_identifier(name) {
            if let Some(count) = entry_value(&layers[pos + open + 1..close], "nSurfaceLayers") {
                out.push((name.to_owned(), count));
            }
        }
        pos = close + 1;
    }
    Ok(out)
}

/// One wall patch's measured layer statistics, as [`verdicts`] checks them.
#[derive(Clone, Debug, PartialEq)]
pub struct PatchReport {
    /// Faces in the patch.
    pub faces: usize,
    /// The patch's total polygon area.
    pub area: f64,
    /// The area with at least one layer (M1's numerator).
    pub covered_area: f64,
    /// The area by layer count: `area_by_count[&n]` is the area of the
    /// faces with exactly `n` layers (M2 reads the requested count).
    pub area_by_count: BTreeMap<usize, f64>,
    /// `thicknessFraction` per covered face, in face order (M3's input).
    pub thickness_fractions: Vec<f64>,
}

/// Measure the wall patches in `walls` (name → requested layer count) of
/// the meshed case in `case`: the layer fields in time `0`, the mesh in
/// `constant/polyMesh`. Patches outside `walls` are not walls and are
/// skipped, as in `scripts/layer_criteria.py`.
pub fn measure(
    case: &Path,
    walls: &BTreeMap<String, usize>,
) -> Result<BTreeMap<String, PatchReport>> {
    let mesh = case.join("constant/polyMesh");
    let patches = parse_patches(&strip_comments(&read(mesh.join("boundary"))?))?;
    let points = parse_points(&strip_comments(&read(mesh.join("points"))?))?;
    let faces = parse_faces(&strip_comments(&read(mesh.join("faces"))?))?;
    let mut field_texts = Vec::new();
    for name in LAYER_FIELD_NAMES {
        field_texts.push(strip_comments(&read(case.join("0").join(name))?));
    }
    let mut out = BTreeMap::new();
    for (patch, n_faces, start) in patches {
        let Some(&requested) = walls.get(&patch) else {
            continue;
        };
        if n_faces == 0 {
            bail!("patch {patch} is empty");
        }
        let mut values = Vec::new();
        for (field, text) in LAYER_FIELD_NAMES.iter().zip(&field_texts) {
            values.push(
                patch_values(text, &patch, n_faces)
                    .with_context(|| format!("field {field} of patch {patch}"))?,
            );
        }
        let (n_values, thickness, fractions) =
            (values[0].clone(), values[1].clone(), values[2].clone());
        let Some(faces_slice) = faces.get(start..start + n_faces) else {
            bail!("patch {patch}: the faces file ends before its nFaces");
        };
        let mut area = 0.;
        let mut covered_area = 0.;
        let mut area_by_count: BTreeMap<usize, f64> = BTreeMap::new();
        let mut thickness_fractions = Vec::new();
        for (i, face) in faces_slice.iter().enumerate() {
            let n = n_values[i];
            if !n.is_finite() || n < 0. || n != n.trunc() || n > requested as f64 {
                bail!("patch {patch} face {i}: unexpected layer count {n}");
            }
            for v in [thickness[i], fractions[i]] {
                if !v.is_finite() || v < 0. {
                    bail!("patch {patch} face {i}: invalid layer value {v}");
                }
            }
            let a = polygon_area(face, &points)
                .with_context(|| format!("patch {patch} face {}", start + i))?;
            let n = n as usize;
            *area_by_count.entry(n).or_default() += a;
            area += a;
            if n > 0 {
                covered_area += a;
                thickness_fractions.push(fractions[i]);
            }
        }
        if !area.is_finite() || area <= 0. {
            bail!("patch {patch}: invalid total area {area}");
        }
        out.insert(
            patch,
            PatchReport {
                faces: n_faces,
                area,
                covered_area,
                area_by_count,
                thickness_fractions,
            },
        );
    }
    Ok(out)
}

/// One wall patch against M1–M3: it passed, or the measures it missed and
/// their values against the minima.
#[derive(Clone, Debug, PartialEq)]
pub struct PatchVerdict {
    pub patch: String,
    pub passed: bool,
    pub reasons: Vec<String>,
}

/// Check every wall patch of the meshed case in `case` against M1–M3.
/// Empty when wall layers are off. A wall named in the mesh dictionary but
/// missing from the measurement fails, as in `scripts/layer_criteria.py`.
pub fn verdicts(case: &Path) -> Result<Vec<PatchVerdict>> {
    let requested = requested_layers(case)?;
    if requested.is_empty() {
        return Ok(Vec::new());
    }
    let walls: BTreeMap<String, usize> = requested.into_iter().collect();
    let measured = measure(case, &walls)?;
    let mut out = Vec::new();
    for (patch, count) in &walls {
        let Some(report) = measured.get(patch) else {
            out.push(PatchVerdict {
                patch: patch.clone(),
                passed: false,
                reasons: vec!["not in the measurement".into()],
            });
            continue;
        };
        let mut reasons = Vec::new();
        let covered = report.covered_area / report.area;
        if covered < COVERED_AREA_MIN {
            reasons.push(format!(
                "cover {:.1} % of the wall's area (aim: {:.0} %)",
                covered * 100.,
                COVERED_AREA_MIN * 100.
            ));
        }
        let full = report.area_by_count.get(count).copied().unwrap_or(0.) / report.area;
        if full < FULL_AREA_MIN {
            reasons.push(format!(
                "reach full depth on {:.1} % of the wall (aim: {:.0} %)",
                full * 100.,
                FULL_AREA_MIN * 100.
            ));
        }
        match median(&report.thickness_fractions) {
            Some(m) if m < THICKNESS_MEDIAN_MIN => reasons.push(format!(
                "reach {:.2} of the requested thickness (aim: {:.2})",
                m, THICKNESS_MEDIAN_MIN
            )),
            None => reasons.push(format!(
                "have no covered face to measure thickness on (aim: {:.2})",
                THICKNESS_MEDIAN_MIN
            )),
            _ => {}
        }
        out.push(PatchVerdict {
            patch: patch.clone(),
            passed: reasons.is_empty(),
            reasons,
        });
    }
    Ok(out)
}

/// One plain-words warning per wall patch that misses M1–M3 (#153), naming
/// the measure and the value against its minimum. Empty when every wall
/// passes or wall layers are off.
pub fn warnings(case: &Path) -> Result<Vec<String>> {
    Ok(verdicts(case)?
        .into_iter()
        .filter(|v| !v.passed)
        .map(|v| format!("Wall layers on {}: {}.", v.patch, v.reasons.join("; ")))
        .collect())
}

/// The lower middle of the sorted values, as `scripts/measure_layers.py`
/// computes its median; `None` for no values.
fn median(data: &[f64]) -> Option<f64> {
    if data.is_empty() {
        return None;
    }
    let mut sorted = data.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    Some(sorted[(sorted.len() - 1) / 2])
}

fn read(path: PathBuf) -> Result<String> {
    std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))
}

/// Strip `//` and C-style comments, keeping quoted strings verbatim.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            '/' => match chars.peek() {
                Some('/') => {
                    while let Some(&n) = chars.peek() {
                        chars.next();
                        if n == '\n' {
                            out.push('\n');
                            break;
                        }
                    }
                }
                Some('*') => {
                    chars.next();
                    let mut prev = '\0';
                    for c2 in chars.by_ref() {
                        if prev == '*' && c2 == '/' {
                            break;
                        }
                        prev = c2;
                    }
                    out.push(' ');
                }
                _ => out.push(c),
            },
            _ => out.push(c),
        }
    }
    out
}

/// The text of the first `{ ... }` block after the whole word `key`
/// (braces balanced), as in the scripts.
fn block_after<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let start = find_word(text, key)? + key.len();
    let rest = &text[start..];
    let open = rest.find('{')?;
    let close = matching_close(rest, open)?;
    Some(&rest[open + 1..close])
}

/// The index of the `}` matching the `{` at `open`; `None` when the braces
/// never balance.
fn matching_close(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = open;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// The first whole-word occurrence of `key`: not part of a longer word.
fn find_word(text: &str, key: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(i) = text[from..].find(key) {
        let at = from + i;
        let before_ok = at == 0
            || !text[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
        let after = at + key.len();
        let after_ok = !text[after..].starts_with(|c: char| c.is_alphanumeric() || c == '_');
        if before_ok && after_ok {
            return Some(at);
        }
        from = at + 1;
    }
    None
}

fn is_identifier(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

/// The integer value of `key <n>;` inside a dictionary entry body.
fn entry_value(body: &str, key: &str) -> Option<usize> {
    let i = find_word(body, key)? + key.len();
    body[i..]
        .trim_start()
        .split(';')
        .next()
        .and_then(|t| t.trim().parse().ok())
}

/// The per-face values of one patch in a field file: `value uniform <v>;`
/// repeated, or `value nonuniform List<scalar> <n> ( ... );`. Mirrors
/// `scripts/measure_layers.py`'s `values`.
fn patch_values(text: &str, patch: &str, count: usize) -> Result<Vec<f64>> {
    let body =
        block_after(text, patch).with_context(|| format!("the field has no `{patch}` entry"))?;
    let data = if let Some(i) = find_word(body, "uniform") {
        let rest = body[i + "uniform".len()..]
            .trim_start()
            .split(';')
            .next()
            .with_context(|| "a uniform value without its ;")?
            .trim();
        let v: f64 = rest
            .parse()
            .with_context(|| format!("the uniform value {rest:?}"))?;
        vec![v; count]
    } else {
        let i = find_word(body, "nonuniform")
            .with_context(|| "neither a uniform nor a nonuniform value")?;
        let rest = &body[i..];
        let list = rest
            .find("List<scalar>")
            .with_context(|| "a nonuniform value that is not List<scalar>")?
            + "List<scalar>".len();
        let open = rest[list..]
            .find('(')
            .with_context(|| "a nonuniform value without its list")?
            + list;
        let declared: usize = rest[list..open]
            .trim()
            .parse()
            .with_context(|| "a nonuniform list without its count")?;
        if declared != count {
            bail!("the list declares {declared} values, the patch has {count} faces");
        }
        let close = rest[open..]
            .find(')')
            .with_context(|| "a list without its )")?
            + open;
        let mut data = Vec::with_capacity(count);
        for tok in rest[open + 1..close].split_whitespace() {
            data.push(
                tok.parse::<f64>()
                    .with_context(|| format!("the list value {tok:?}"))?,
            );
        }
        if data.len() != count {
            bail!(
                "the list holds {} values, the patch has {count} faces",
                data.len()
            );
        }
        data
    };
    if data.len() != count || data.iter().any(|v| !v.is_finite() || *v < 0.) {
        bail!("invalid boundary values");
    }
    Ok(data)
}

/// The mesh patches: (name, nFaces, startFace), in file order. Entries
/// without both numbers (the file's own header) are skipped, as in the
/// scripts.
fn parse_patches(boundary: &str) -> Result<Vec<(String, usize, usize)>> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(open) = boundary[pos..].find('{') {
        // The list's own opening parenthesis, or the face count before it
        // ("11("), can sit before the first entry's name: the name is the
        // last word before the brace, as in the scripts.
        let name = boundary[pos..pos + open]
            .split_whitespace()
            .next_back()
            .unwrap_or_default();
        let Some(close) = matching_close(boundary, pos + open) else {
            break;
        };
        if is_identifier(name) {
            let body = &boundary[pos + open + 1..close];
            if let (Some(n), Some(start)) =
                (entry_value(body, "nFaces"), entry_value(body, "startFace"))
            {
                out.push((name.to_owned(), n, start));
            }
        }
        pos = close + 1;
    }
    if out.is_empty() {
        bail!("no mesh patches");
    }
    Ok(out)
}

/// The mesh points: every `(x y z)` group in the file, in order. A group
/// that is not three numbers (the file's own list parentheses) is skipped
/// and rescanned from inside, as in the scripts.
fn parse_points(points: &str) -> Result<Vec<[f64; 3]>> {
    let mut out = Vec::new();
    let bytes = points.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'(' {
            i += 1;
            continue;
        }
        let Some(close) = points[i..].find(')') else {
            break;
        };
        let group = &points[i + 1..i + close];
        let nums: Vec<f64> = group
            .split_whitespace()
            .filter(|t| {
                t.chars()
                    .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'))
            })
            .filter_map(|t| t.parse().ok())
            .collect();
        if nums.len() == 3
            && group.split_whitespace().count() == 3
            && nums.iter().all(|v| v.is_finite())
        {
            out.push([nums[0], nums[1], nums[2]]);
            i = i + close + 1;
        } else {
            // Structural parenthesis: rescan from just after it.
            i += 1;
        }
    }
    if out.is_empty() {
        bail!("no mesh points");
    }
    Ok(out)
}

/// The mesh faces: every `N(a b c ...)` group in the file, in order. The
/// count must sit directly before its `(`, as in the scripts.
fn parse_faces(faces: &str) -> Result<Vec<Vec<u32>>> {
    let mut out = Vec::new();
    let bytes = faces.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        if j >= bytes.len() || bytes[j] != b'(' {
            i = j;
            continue;
        }
        let Some(close) = faces[j..].find(')') else {
            break;
        };
        let declared: usize = faces[i..j]
            .parse()
            .with_context(|| "a face count that is not a number")?;
        let indices: Vec<u32> = faces[j + 1..j + close]
            .split_whitespace()
            .filter_map(|t| t.parse().ok())
            .collect();
        if indices.len() != declared || indices.len() < 3 {
            bail!("invalid face");
        }
        out.push(indices);
        i = j + close + 1;
    }
    if out.is_empty() {
        bail!("no mesh faces");
    }
    Ok(out)
}

/// The polygon area of a face from its point labels: half the magnitude of
/// the cross-product sum, as in `scripts/measure_layers.py`.
fn polygon_area(face: &[u32], points: &[[f64; 3]]) -> Result<f64> {
    let mut vector = [0.; 3];
    for w in 0..face.len() {
        let a = points
            .get(face[w] as usize)
            .with_context(|| format!("point {} is outside the points file", face[w]))?;
        let b = points
            .get(face[(w + 1) % face.len()] as usize)
            .with_context(|| {
                format!(
                    "point {} is outside the points file",
                    face[(w + 1) % face.len()]
                )
            })?;
        vector[0] += a[1] * b[2] - a[2] * b[1];
        vector[1] += a[2] * b[0] - a[0] * b[2];
        vector[2] += a[0] * b[1] - a[1] * b[0];
    }
    let area = (vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]).sqrt() / 2.;
    if !area.is_finite() || area <= 0. {
        bail!("invalid face area {area}");
    }
    Ok(area)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unit square in the z = 0 plane, as one quad face.
    fn square_area() -> f64 {
        let points = vec![[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]];
        polygon_area(&[0, 1, 2, 3], &points).unwrap()
    }

    #[test]
    fn the_polygon_area_is_half_the_cross_product_sum() {
        assert!((square_area() - 1.).abs() < 1e-12);
    }

    #[test]
    fn comments_are_stripped_and_strings_kept() {
        // A // inside a quoted string is not a comment; a line comment runs
        // to its newline; a /* */ block leaves one space.
        let text = "a \"c // d\" // e\nf";
        assert_eq!(strip_comments(text), "a \"c // d\" \nf");
    }

    #[test]
    fn the_median_is_the_lower_middle_of_the_sorted_values() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[3.]), Some(3.));
        // As in the scripts: (len - 1) / 2, so even counts take the lower.
        assert_eq!(median(&[1., 2., 3., 4.]), Some(2.));
        assert_eq!(median(&[4., 1., 3., 2.]), Some(2.));
    }

    #[test]
    fn a_word_is_not_found_inside_a_longer_one() {
        assert_eq!(find_word("nSurfaceLayers 3;", "layers"), None);
        assert_eq!(find_word("layers { }", "layers"), Some(0));
        assert_eq!(find_word("wallExtra { } wall { }", "wall"), Some(14));
    }

    /// A field file as the mesher writes it: one nonuniform patch and one
    /// uniform patch.
    fn field_file() -> String {
        let mut s = String::from(
            "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class volScalarField;\n    object nSurfaceLayers;\n}\n\ndimensions [0 0 0 0 0 0 0];\n\ninternalField uniform 0;\n\nboundaryField\n{\n",
        );
        s.push_str("    wall\n    {\n        format ascii;\n        value nonuniform List<scalar>\n        4\n        (\n        3\n        2\n        0\n        3\n        );\n    }\n");
        s.push_str("    inlet\n    {\n        format ascii;\n        value uniform 0;\n    }\n}\n");
        s
    }

    #[test]
    fn patch_values_read_both_value_forms() {
        let text = field_file();
        assert_eq!(
            patch_values(&text, "wall", 4).unwrap(),
            vec![3., 2., 0., 3.]
        );
        assert_eq!(patch_values(&text, "inlet", 1).unwrap(), vec![0.]);
        // A wrong count fails, as in the scripts.
        assert!(patch_values(&text, "wall", 3).is_err());
        assert!(patch_values(&text, "missing", 1).is_err());
    }

    #[test]
    fn requested_layers_read_the_mesh_dictionary() {
        let dir = crate::test_dirs::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("system")).unwrap();
        std::fs::write(
            dir.path().join("system/snappyHexMeshDict"),
            "addLayersControls\n{\n    layers\n    {\n        wall\n        {\n            nSurfaceLayers 3;\n        }\n        washer\n        {\n            nSurfaceLayers 2;\n        }\n    }\n}\n",
        )
        .unwrap();
        assert_eq!(
            requested_layers(dir.path()).unwrap(),
            vec![("wall".to_owned(), 3), ("washer".to_owned(), 2)]
        );
        // Layers off: no entries, so no walls to check.
        std::fs::write(
            dir.path().join("system/snappyHexMeshDict"),
            "addLayersControls\n{\n    layers\n    {\n    }\n}\n",
        )
        .unwrap();
        assert!(requested_layers(dir.path()).unwrap().is_empty());
        // No layer controls at all.
        std::fs::write(dir.path().join("system/snappyHexMeshDict"), "snap on;\n").unwrap();
        assert!(requested_layers(dir.path()).unwrap().is_empty());
    }

    /// A tiny meshed case in a temporary folder: one `wall` patch of four
    /// unit squares and one `inlet` patch, with the layer fields written as
    /// the mesher writes them. `requested` is what the mesh dictionary asks
    /// for; `counts` and `fractions` are per wall face.
    fn tiny_case(dir: &Path, requested: usize, counts: &[usize], fractions: &[f64]) {
        std::fs::create_dir_all(dir.join("constant/polyMesh")).unwrap();
        std::fs::create_dir_all(dir.join("system")).unwrap();
        std::fs::create_dir_all(dir.join("0")).unwrap();
        // Four unit squares tiling x = 0..4, y = 0..1 at z = 0.
        let mut points = String::from("FoamFile\n{\n    class vecGenerator;\n}\n\n");
        for i in 0..=4 {
            points.push_str(&format!("({i}.0 0.0 0.0)\n({i}.0 1.0 0.0)\n"));
        }
        let mut faces = String::from("FoamFile\n{\n    class faceList;\n}\n\n");
        for i in 0..4 {
            faces.push_str(&format!(
                "4({} {} {} {});\n",
                2 * i,
                2 * i + 2,
                2 * i + 3,
                2 * i + 1
            ));
        }
        // The inlet face: one more unit square, x = 4..5.
        points.push_str("(5.0 0.0 0.0)\n(5.0 1.0 0.0)\n");
        std::fs::write(dir.join("constant/polyMesh/points"), &points).unwrap();
        faces.push_str("4(8 10 11 9);\n");
        std::fs::write(dir.join("constant/polyMesh/faces"), faces).unwrap();
        std::fs::write(
            dir.join("constant/polyMesh/boundary"),
            "FoamFile\n{\n    class polyBoundaryMesh;\n}\n\n(\nwall\n{\n    type wall;\n    nFaces 4;\n    startFace 0;\n}\ninlet\n{\n    type patch;\n    nFaces 1;\n    startFace 4;\n}\n)\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("system/snappyHexMeshDict"),
            format!(
                "addLayersControls\n{{\n    layers\n    {{\n        wall\n        {{\n            nSurfaceLayers {requested};\n        }}\n    }}\n}}\n"
            ),
        )
        .unwrap();
        let field_file = |object: &str, values: &[f64]| -> String {
            let mut s = format!(
                "FoamFile\n{{\n    class volScalarField;\n    object {object};\n}}\n\ndimensions [0 0 0 0 0 0 0];\n\ninternalField uniform 0;\n\nboundaryField\n{{\n    wall\n    {{\n        value nonuniform List<scalar>\n"
            );
            s.push_str(&format!("{}\n        (\n", values.len()));
            for v in values {
                s.push_str(&format!("        {v}\n"));
            }
            s.push_str("        );\n    }\n    inlet\n    {\n        value uniform 0;\n    }\n}\n");
            s
        };
        std::fs::write(
            dir.join("0/nSurfaceLayers"),
            field_file(
                "nSurfaceLayers",
                &counts.iter().map(|&c| c as f64).collect::<Vec<_>>(),
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("0/thickness"),
            field_file(
                "thickness",
                &fractions.iter().map(|f| f * 0.001).collect::<Vec<_>>(),
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("0/thicknessFraction"),
            field_file("thicknessFraction", fractions),
        )
        .unwrap();
    }

    #[test]
    fn a_good_wall_passes_every_measure() {
        let dir = crate::test_dirs::tempdir().unwrap();
        tiny_case(dir.path(), 3, &[3, 3, 3, 3], &[1.0, 0.9, 0.95, 0.8]);
        let verdicts = verdicts(dir.path()).unwrap();
        assert_eq!(verdicts.len(), 1);
        assert!(verdicts[0].passed, "{:?}", verdicts[0]);
        assert!(warnings(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn a_wall_that_misses_every_measure_warns_once_with_its_values() {
        let dir = crate::test_dirs::tempdir().unwrap();
        // Half the area covered; only one face at full depth; thin stack.
        tiny_case(dir.path(), 3, &[3, 0, 1, 0], &[0.5, 0.0, 0.4, 0.0]);
        let verdicts = verdicts(dir.path()).unwrap();
        assert!(!verdicts[0].passed);
        assert_eq!(verdicts[0].reasons.len(), 3, "{:?}", verdicts[0]);
        let warnings = warnings(dir.path()).unwrap();
        assert_eq!(warnings.len(), 1);
        let w = &warnings[0];
        assert!(w.contains("wall"), "{w}");
        // M1: 50 % covered against the 95 % aim.
        assert!(w.contains("50.0 % of the wall's area (aim: 95 %)"), "{w}");
        // M2: 25 % at full depth against the 80 % aim.
        assert!(w.contains("25.0 % of the wall (aim: 80 %)"), "{w}");
        // M3: median of the covered faces' fractions (0.5, 0.4) -> 0.4.
        assert!(
            w.contains("0.40 of the requested thickness (aim: 0.75)"),
            "{w}"
        );
    }

    #[test]
    fn a_wall_missing_from_the_measurement_fails() {
        let dir = crate::test_dirs::tempdir().unwrap();
        tiny_case(dir.path(), 3, &[3, 3, 3, 3], &[1.0, 1.0, 1.0, 1.0]);
        // Name a wall the mesh does not have: the verdict fails it.
        std::fs::write(
            dir.path().join("system/snappyHexMeshDict"),
            "addLayersControls\n{\n    layers\n    {\n        ghost\n        {\n            nSurfaceLayers 3;\n        }\n    }\n}\n",
        )
        .unwrap();
        let verdicts = verdicts(dir.path()).unwrap();
        assert_eq!(verdicts.len(), 1);
        assert!(!verdicts[0].passed);
        assert_eq!(verdicts[0].reasons, vec!["not in the measurement"]);
    }

    #[test]
    fn an_unexpected_layer_count_is_an_error_not_a_pass() {
        let dir = crate::test_dirs::tempdir().unwrap();
        // The dictionary asks 3 layers; a face with 4 is unexpected.
        tiny_case(dir.path(), 3, &[4, 3, 3, 3], &[1.0, 1.0, 1.0, 1.0]);
        assert!(verdicts(dir.path()).is_err());
    }

    #[test]
    fn layers_off_never_warns() {
        let dir = crate::test_dirs::tempdir().unwrap();
        tiny_case(dir.path(), 3, &[3, 3, 3, 3], &[1.0, 1.0, 1.0, 1.0]);
        std::fs::write(
            dir.path().join("system/snappyHexMeshDict"),
            "addLayersControls\n{\n    layers\n    {\n    }\n}\n",
        )
        .unwrap();
        assert!(verdicts(dir.path()).unwrap().is_empty());
        assert!(warnings(dir.path()).unwrap().is_empty());
    }
}
