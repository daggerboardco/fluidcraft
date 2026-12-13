//! OpenFOAM orchestration — run meshing/solver tools as subprocesses.
//!
//! OpenFOAM is treated as a CLI library: Fluidcraft generates case files and
//! invokes `blockMesh`, `snappyHexMesh`, `decomposePar`, and solvers as
//! subprocesses. No FFI.

pub mod case_paths;
pub mod install;

use crate::error::FluidcraftError;
use crate::geometry;
use crate::meshing;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// A discovered OpenFOAM installation.
#[derive(Debug, Clone)]
pub struct Openfoam {
    /// Root of the installation (where `bashrc` / tools live).
    pub root: PathBuf,
    /// Detected version string.
    pub version: String,
}

/// Profile describing how to import geometry into a new case.
///
/// When present, `create_case_with_geometry` converts the STEP model to a
/// normalized ASCII STL, derives the mesh bounding box from it, and generates
/// geometry-aware `blockMeshDict` / `snappyHexMeshDict` entries that enclose
/// the part. The generated blockMesh patches are the External volume's six
/// faces (`xMin` … `zMax`, [`crate::domain::BOX_PATCHES`]), each written with
/// its condition, whether or not geometry is imported.
#[derive(Debug, Clone)]
pub struct GeometryProfile {
    /// Input STEP file path.
    pub input: PathBuf,
    /// Unit scale applied to the STL (1.0 = as-is, 0.001 = mm -> m).
    pub scale: f32,
    /// Optional explicit solidcraft binary path (else $FLUIDCRAFT_SOLIDCRAFT / PATH).
    pub solidcraft: Option<PathBuf>,
    /// Enable prism boundary-layer inflation layers.
    pub add_layers: bool,
}

/// Extract the OpenFOAM *product* version from a tool banner.
///
/// OpenFOAM tools print a `foamVersion : <ver>` line (also emitted by
/// `blockMesh -version`, `foamVersion`, and `blockMesh -help`). We match that
/// token specifically so it never collides with the `version 2.0` line that
/// every `FoamFile` dictionary carries.
///
/// Returns `None` when no `foamVersion`/`blockVersion` token is present.
///
/// This is a pure string parser so it is unit-testable without OpenFOAM
/// installed; `openfoam_version` feeds real banner text into it.
///
/// Recognised forms (case-insensitive on the token):
/// * `foamVersion : v2412`  -> `Some("v2412")`
/// * `blockVersion : 14`    -> `Some("14")`
/// * `foamVersion:v14`       -> `Some("v14")` (no spaces)
pub fn parse_openfoam_version(banner: &str) -> Option<String> {
    for line in banner.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Using: OpenFOAM-") {
            let version = rest.split_whitespace().next()?;
            if version.chars().all(|c| c.is_ascii_digit()) {
                return Some(version.to_string());
            }
        }
        for token in ["foamVersion", "blockVersion"] {
            // Match `token`, then an optional `:` separator, then the value.
            let rest = match line.trim_start().strip_prefix(token) {
                Some(a) => a,
                None => continue,
            };
            // Whole-word boundary: the character immediately after the token
            // must not be alphanumeric, so `foamVersionExtra` / `foamVersion2.0`
            // (token is a prefix of a longer identifier) are rejected rather than
            // yielding a bogus value.
            if rest
                .chars()
                .next()
                .map(|c| c.is_ascii_alphanumeric())
                .unwrap_or(false)
            {
                continue;
            }
            let rest = rest.trim_start();
            let value_part = rest.strip_prefix(':').unwrap_or(rest);
            let value = value_part.trim();
            // A value must look like a version: start with a letter or digit
            // and contain at least one alphanumeric. Reject empty / junk.
            if value.is_empty()
                || !value
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_alphanumeric())
                    .unwrap_or(false)
            {
                continue;
            }
            // Take the first whitespace-delimited token, then trim trailing
            // punctuation (OpenFOAM terminates entries with `;` or `,`).
            let value = value
                .split_whitespace()
                .next()
                .unwrap_or(value)
                .trim_end_matches([';', ',', ' ']);
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// Locate an OpenFOAM installation and report its *exact* version.
///
/// Tries `blockMesh -help`, then `foamVersion`, then `blockMesh -version`,
/// feeding each banner into `parse_openfoam_version`. Returns
/// `FluidcraftError::OpenfoamMissing` when no OpenFOAM tools are on PATH, and a
/// `FluidcraftError::Parse` when a tool exists but prints no recognisable
/// version (the prior behaviour of returning "blockMesh available" silently
/// dropped the version — see audit ISSUE-2).
pub async fn openfoam_version() -> Result<String> {
    openfoam_version_with(|argv| async move { crate::cancellation::output(&argv, None).await })
        .await
}

/// The OpenFOAM this operation runs: the version its tools report and the
/// distribution its installation (`WM_PROJECT_DIR`) names.
pub async fn ran_with() -> Result<install::RanWith> {
    let version = openfoam_version().await?;
    let distribution = crate::launch::current_var(crate::launch::PROJECT_DIR_VAR)
        .and_then(|dir| install::detected_distribution(std::path::Path::new(&dir)));
    Ok(install::RanWith::new(version, distribution))
}

// Missing tools may be skipped, but cancellation and uncertain cleanup must survive fallback.
fn probe_result(result: Result<std::process::Output>) -> Result<Option<std::process::Output>> {
    match result {
        Ok(output) => Ok(Some(output)),
        Err(error)
            if error
                .downcast_ref::<crate::cancellation::CleanupIncomplete>()
                .is_some()
                || error
                    .downcast_ref::<crate::cancellation::Cancelled>()
                    .is_some() =>
        {
            Err(error)
        }
        Err(_) => Ok(None),
    }
}

async fn openfoam_version_with<F, Fut>(mut output: F) -> Result<String>
where
    F: FnMut(Vec<String>) -> Fut,
    Fut: std::future::Future<Output = Result<std::process::Output>>,
{
    let args_list: Vec<Vec<&str>> = vec![
        vec!["blockMesh", "-help"],
        vec!["foamVersion"],
        vec!["blockMesh", "-version"],
    ];
    for args in args_list {
        crate::cancellation::check()?;
        let argv = args.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let result = probe_result(output(argv).await)?;
        crate::cancellation::check()?;
        if let Some(output) = result {
            if !output.status.success() {
                continue;
            }
            let banner = combined_stream(&output);
            if let Some(version) = parse_openfoam_version(&banner) {
                return Ok(version);
            }
        }
    }

    // A tool failed to spawn or printed no version. Distinguish "not installed"
    // from "installed but version undetected offline".
    crate::cancellation::check()?;
    let resolvable = probe_result(output(vec!["which".into(), "blockMesh".into()]).await)?
        .is_some_and(|o| o.status.success());
    crate::cancellation::check()?;

    if resolvable {
        return Err(FluidcraftError::Parse(
            "OpenFOAM present but version could not be parsed from tool output".to_string(),
        )
        .into());
    }
    Err(FluidcraftError::OpenfoamMissing.into())
}

/// A `checkMesh` check that failed, named so the failure can be explained (#219).
///
/// `Other` keeps any `***` failure line checkMesh prints that Fluidcraft does
/// not name yet, so a check added by a later OpenFOAM is still surfaced rather
/// than dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshCheck {
    /// `***Zero or negative cell volume detected.`
    NegativeVolume,
    /// `***Number of non-orthogonality errors:`
    NonOrthogonality,
    /// `***Max skewness = ..., N highly skew faces detected`
    Skewness,
    /// `***Error in face pyramids: N faces are incorrectly oriented.`
    FacePyramids,
    /// `***Open cells found, ...`
    OpenCells,
    /// `***High aspect ratio cells found, ...`
    HighAspectRatio,
    /// `***Zero or negative face area detected.`
    ZeroFaceArea,
    /// Any other `***` failure line, kept verbatim in `MeshFailure::line`.
    Other,
}

/// One `checkMesh` check that failed, with what it measured (#219).
///
/// `measured` is the value the failing line reports (for example the maximum
/// skewness), `limit` the threshold it crossed where OpenFOAM has a standard
/// one, and `count` the number of cells or faces that failed. `line` keeps the
/// checkMesh line verbatim, so nothing is lost even if a field fails to parse.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshFailure {
    /// Which check failed.
    pub check: MeshCheck,
    /// The measured value the line reports, when it reports one.
    pub measured: Option<f64>,
    /// The threshold the measurement crossed, where OpenFOAM has a standard
    /// one; `None` when the limit is a case setting rather than a default.
    pub limit: Option<f64>,
    /// The number of cells or faces that failed, when the line counts them.
    pub count: Option<usize>,
    /// The checkMesh line as printed (trimmed).
    pub line: String,
}

impl MeshFailure {
    /// A short plain-language description of this failure, with its measured
    /// value and count where the line carries them (#219).
    fn describe(&self) -> String {
        let count = self.count.map(|c| c.to_string());
        let measured = self.measured.map(|v| v.to_string());
        match self.check {
            MeshCheck::NegativeVolume => match (count, measured) {
                (Some(c), Some(v)) => {
                    format!("{c} cells with zero or negative volume (minimum {v})")
                }
                (Some(c), None) => format!("{c} cells with zero or negative volume"),
                (None, Some(v)) => format!("cells with zero or negative volume (minimum {v})"),
                (None, None) => "cells with zero or negative volume".into(),
            },
            MeshCheck::NonOrthogonality => match count {
                Some(c) => format!("{c} non-orthogonality errors"),
                None => "non-orthogonality errors".into(),
            },
            MeshCheck::Skewness => match (measured, count) {
                (Some(v), Some(c)) => format!("max skewness {v} on {c} highly-skewed faces"),
                (Some(v), None) => format!("max skewness {v}"),
                (None, Some(c)) => format!("{c} highly-skewed faces"),
                (None, None) => "highly-skewed faces".into(),
            },
            MeshCheck::FacePyramids => match count {
                Some(c) => format!("{c} faces are incorrectly oriented (face pyramids)"),
                None => "faces are incorrectly oriented (face pyramids)".into(),
            },
            MeshCheck::OpenCells => match (count, measured) {
                (Some(c), Some(v)) => format!("{c} open cells (maximum openness {v})"),
                (Some(c), None) => format!("{c} open cells"),
                (None, Some(v)) => format!("open cells (maximum openness {v})"),
                (None, None) => "open cells".into(),
            },
            MeshCheck::HighAspectRatio => match (count, measured) {
                (Some(c), Some(v)) => format!("{c} cells with a high aspect ratio (maximum {v})"),
                (Some(c), None) => format!("{c} cells with a high aspect ratio"),
                (None, Some(v)) => format!("cells with a high aspect ratio (maximum {v})"),
                (None, None) => "cells with a high aspect ratio".into(),
            },
            MeshCheck::ZeroFaceArea => match measured {
                Some(v) => format!("zero or negative face area (minimum {v})"),
                None => "zero or negative face area".into(),
            },
            // An unnamed check: the checkMesh line itself is the description.
            MeshCheck::Other => self.line.clone(),
        }
    }
}

/// Result of parsing a `checkMesh` report.
///
/// `valid` is `true` only when checkMesh reported the mesh as OK ("Mesh ok")
/// and no `ERROR`/invalid markers or `***` failure lines were found. The
/// numeric fields are best-effort extractions of the standard checkMesh
/// summary lines; they are `None` when the corresponding line is absent.
/// `failures` holds one entry per `***` line checkMesh printed, naming the
/// failed check and what it measured (#219).
#[derive(Debug, Clone, PartialEq)]
pub struct MeshQuality {
    pub valid: bool,
    pub num_cells: Option<usize>,
    pub max_non_orthogonality: Option<f64>,
    pub max_skewness: Option<f64>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    /// The failed checks, in the order checkMesh printed them (#219).
    pub failures: Vec<MeshFailure>,
}

impl Default for MeshQuality {
    fn default() -> Self {
        Self {
            valid: true,
            num_cells: None,
            max_non_orthogonality: None,
            max_skewness: None,
            warnings: Vec::new(),
            errors: Vec::new(),
            failures: Vec::new(),
        }
    }
}

impl MeshQuality {
    /// A plain-language report of the failed checks, for the error shown when
    /// the mesh is invalid (#219).
    ///
    /// It names each failed check with its measured value and count, gives a
    /// next step in plain words, and points at the Log for the full checkMesh
    /// output, so the user is not left with a generic "mesh reported invalid".
    pub fn failure_report(&self) -> String {
        if self.failures.is_empty() {
            // Nothing structured was parsed: keep the first recorded error or a
            // generic line, but still point at the full output.
            let detail = self
                .errors
                .first()
                .cloned()
                .unwrap_or_else(|| "checkMesh reported the mesh invalid".to_string());
            return format!("{detail} The full checkMesh output is in the Log.");
        }

        let parts: Vec<String> = self.failures.iter().map(|f| f.describe()).collect();
        let mut report = format!(
            "checkMesh found {} problem{}: {}.",
            self.failures.len(),
            if self.failures.len() == 1 { "" } else { "s" },
            parts.join("; ")
        );

        // Next steps, chosen by what actually failed (#219).
        let mut geometry = false;
        let mut quality = false;
        let mut orientation = false;
        for f in &self.failures {
            match f.check {
                MeshCheck::NegativeVolume | MeshCheck::ZeroFaceArea | MeshCheck::OpenCells => {
                    geometry = true
                }
                MeshCheck::NonOrthogonality | MeshCheck::Skewness | MeshCheck::HighAspectRatio => {
                    quality = true
                }
                MeshCheck::FacePyramids => orientation = true,
                MeshCheck::Other => {}
            }
        }
        let mut advice: Vec<&str> = Vec::new();
        if geometry {
            advice.push("check the geometry for gaps or overlaps and try a finer cell size");
        }
        if quality {
            advice
                .push("try a finer cell size, fewer coarsening steps, or turning wall layers off");
        }
        if orientation {
            advice.push("the surface orientation may be inconsistent; check the imported geometry");
        }
        if !advice.is_empty() {
            report.push_str(&format!(" Next: {}.", advice.join("; ")));
        }
        report.push_str(" The full checkMesh output is in the Log.");
        report
    }
}

/// Parse `checkMesh` stdout/stderr into a `MeshQuality` verdict.
///
/// Recognises the standard checkMesh summary lines:
/// * `Number of cells: N` / `#of cells: N` / `Total number of cells: N`
/// * `Maximum non-orthogonality: X`
/// * `Maximum skewness: X`
/// * the terminal verdict: "Mesh ok" vs "Mesh is invalid" / `ERROR:`
///
/// `valid` is true **iff** checkMesh emitted an explicit "Mesh ok" verdict
/// **and** no `ERROR:`/invalid line was seen. Errors are sticky: once recorded,
/// a later "Mesh ok" cannot clear them. This enforces the documented invariant
/// "Mesh ok AND no errors" rather than letting the last verdict line win.
///
/// Pure parser, unit-testable without OpenFOAM installed.
pub fn parse_check_mesh(output: &str) -> MeshQuality {
    let mut q = MeshQuality::default();
    let mut saw_ok = false;
    for raw in output.lines() {
        let line = raw.trim();
        let low = line.to_ascii_lowercase();

        // Verdict lines. An explicit invalid verdict or `ERROR:` records an
        // error; errors are sticky and can never be cleared by a later
        // "Mesh ok" (see the validity computation at the end).
        if low.contains("mesh is invalid") || low.contains("error:") {
            if !line.is_empty() {
                q.errors.push(line.to_string());
            }
            continue;
        }
        if low.contains("mesh ok") {
            saw_ok = true;
        }

        // A `***` line is a failed check: name it and keep what it measured
        // (#219). These only appear when the mesh is invalid, so a failure also
        // keeps the mesh invalid (see the validity computation at the end).
        if let Some(failure) = classify_failure(line) {
            if failure.check == MeshCheck::Skewness {
                // Keep the summary metric in step with the failure line.
                if let Some(v) = failure.measured {
                    q.max_skewness = Some(v);
                }
            }
            q.failures.push(failure);
            continue;
        }

        // Cell count (accept both "Number of cells" and "#of cells").
        for key in ["number of cells", "#of cells"] {
            if let Some(idx) = low.find(key) {
                if let Some(n) = extract_after_colon(&line[idx..]).and_then(parse_usize) {
                    q.num_cells = Some(n);
                }
            }
        }

        // Foundation 14 summary spellings (keep absent metrics unknown).
        if let Some(value) = low.strip_prefix("cells:") {
            q.num_cells = parse_usize(value);
        }
        if let Some(value) = low.strip_prefix("mesh non-orthogonality max:") {
            q.max_non_orthogonality = parse_f64(value);
        }
        if let Some(value) = low.strip_prefix("max skewness =") {
            q.max_skewness = parse_f64(value);
        }

        // Maximum non-orthogonality.
        if let Some(idx) = low.find("maximum non-orthogonality") {
            if let Some(v) = extract_after_colon(&line[idx..]).and_then(parse_f64) {
                q.max_non_orthogonality = Some(v);
            }
        }

        // Maximum skewness.
        if let Some(idx) = low.find("maximum skewness") {
            if let Some(v) = extract_after_colon(&line[idx..]).and_then(parse_f64) {
                q.max_skewness = Some(v);
            }
        }

        // Record other quality warnings (bounded, non-fatal).
        if low.contains("non-orthogonal") && !low.contains("maximum") && !line.is_empty() {
            q.warnings.push(line.to_string());
        }
    }
    // Enforce "Mesh ok AND no errors AND no failed checks": a bare/absent
    // verdict is not OK, any recorded error keeps the mesh invalid even if a
    // "Mesh ok" line follows, and a parsed `***` failure does too (#219).
    q.valid = saw_ok && q.errors.is_empty() && q.failures.is_empty();
    q
}

/// Classify a `checkMesh` failure line (one starting `***`) into a
/// [`MeshFailure`], naming the failed check and keeping its measured value and
/// count where the line carries them (#219).
///
/// Returns `None` for a line that is not a `***` failure. Any `***` line that
/// does not match a named check becomes [`MeshCheck::Other`], keeping the line
/// verbatim so a check added by a later OpenFOAM is still surfaced.
///
/// The `limit` is OpenFOAM's default `meshQualityDict` threshold where one
/// applies (a physical bound for volume/area, `maxNonOrtho` for
/// non-orthogonality); it is `None` where the limit is a case setting rather
/// than a default.
fn classify_failure(line: &str) -> Option<MeshFailure> {
    if !line.starts_with("***") {
        return None;
    }
    let low = line.to_ascii_lowercase();
    let (check, measured, limit, count) = if low.contains("zero or negative cell volume") {
        // "***Zero or negative cell volume detected.  Minimum negative volume:
        // -0.000875, Number of negative volume cells: 2"
        let measured = after_label(&low, "minimum negative volume:").and_then(parse_f64);
        let count = after_label(&low, "number of negative volume cells:").and_then(parse_count);
        (MeshCheck::NegativeVolume, measured, Some(0.0), count)
    } else if low.contains("number of non-orthogonality errors") {
        // "***Number of non-orthogonality errors: 1."
        let count = after_label(&low, "number of non-orthogonality errors:").and_then(parse_count);
        // checkMesh's default non-orthogonality threshold is 70 degrees
        // (checkMesh.C degToRad(70.0)); the case's own setting may differ.
        (MeshCheck::NonOrthogonality, None, Some(70.0), count)
    } else if low.contains("max skewness") {
        // "***Max skewness = 4.96591, 4 highly skew faces detected ..."
        let measured = after_label(&low, "max skewness =").and_then(parse_f64);
        let count = low.split(',').nth(1).and_then(parse_count);
        (MeshCheck::Skewness, measured, None, count)
    } else if low.contains("error in face pyramids") {
        // "***Error in face pyramids: 8 faces are incorrectly oriented."
        let count = after_label(&low, "error in face pyramids:").and_then(parse_count);
        (MeshCheck::FacePyramids, None, None, count)
    } else if low.contains("open cells found") {
        // "***Open cells found, max cell openness: 1, number of open cells 2"
        // or the zipUpMesh spelling "***Open cells found, number of cells: N."
        let measured = after_label(&low, "max cell openness:").and_then(parse_f64);
        let count = after_label(&low, "number of open cells")
            .and_then(parse_count)
            .or_else(|| after_label(&low, "number of cells:").and_then(parse_count));
        (MeshCheck::OpenCells, measured, None, count)
    } else if low.contains("high aspect ratio cells") {
        // "***High aspect ratio cells found, Max aspect ratio: 7.7e+100, number of cells 2"
        let measured = after_label(&low, "max aspect ratio:").and_then(parse_f64);
        let count = after_label(&low, "number of cells").and_then(parse_count);
        (MeshCheck::HighAspectRatio, measured, None, count)
    } else if low.contains("zero or negative face area") {
        // "***Zero or negative face area detected.  Minimum area: 0"
        let measured = after_label(&low, "minimum area:").and_then(parse_f64);
        (MeshCheck::ZeroFaceArea, measured, Some(0.0), None)
    } else {
        (MeshCheck::Other, None, None, None)
    };
    Some(MeshFailure {
        check,
        measured,
        limit,
        count,
        line: line.to_string(),
    })
}

/// The text after the first occurrence of `label` in `s`, trimmed. `s` is
/// expected to be already lowercased and `label` lowercased.
fn after_label<'a>(s: &'a str, label: &str) -> Option<&'a str> {
    s.find(label).map(|i| s[i + label.len()..].trim())
}

/// The first integer in `s`, tolerating the trailing period or comma
/// OpenFOAM sometimes appends to a count ("1." or "1,").
fn parse_count(s: &str) -> Option<usize> {
    for tok in s.split_whitespace() {
        let clean = tok.trim_end_matches(['.', ',', ';']);
        if let Ok(n) = clean.parse::<usize>() {
            return Some(n);
        }
    }
    None
}

/// Run `checkMesh` over a case and enforce the mesh-quality gate.
///
/// Returns `FluidcraftError::MeshQuality` (carrying the parsed `MeshQuality`) if
/// checkMesh reports the mesh invalid. This is the missing acceptance step
/// between snappyHexMesh and solve called out in audit ISSUE-2.
pub async fn check_mesh(case: &Path) -> Result<MeshQuality> {
    let case = resolve_case(case);
    let output = run_tool(
        "checkMesh",
        &["-case", &case.to_string_lossy(), "-latestTime"],
        Some(&case),
    )
    .await
    .context("checkMesh failed")?;

    let quality = parse_check_mesh(&combined_stream(&output));
    if !quality.valid {
        // #219: name the specific failed checks and give a plain-language next
        // step, instead of a generic "mesh reported invalid". The report always
        // points at the Log for the full output, even when nothing structured
        // was parsed (truncated output), so the generic text is never shown
        // alone.
        let reason = quality.failure_report();
        return Err(FluidcraftError::MeshQuality { reason, quality }.into());
    }
    Ok(quality)
}

/// A single field's residuals from a solver or `residuals` functionObject report.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResidualEntry {
    pub field: String,
    pub initial_residual: Option<f64>,
    pub final_residual: Option<f64>,
}

impl ResidualEntry {
    /// `true` if either residual parsed to NaN, which OpenFOAM treats as a
    /// diverged solve.
    pub fn is_nan(&self) -> bool {
        self.initial_residual.map(|v| v.is_nan()).unwrap_or(false)
            || self.final_residual.map(|v| v.is_nan()).unwrap_or(false)
    }
}

/// Result of parsing residuals for one field block.
#[derive(Debug, Default, PartialEq)]
struct ResidualBlock {
    field: Option<String>,
    initial: Option<f64>,
    final_residual: Option<f64>,
}

/// Parse OpenFOAM residuals from either the solver's PIMPLE/SIMPLE iteration log
/// or `postProcess -func residuals` output.
///
/// Standard solver logs use comma-separated "Solving for" lines. Legacy
/// diagnostics are also accepted in this brace-block form:
/// ```text
/// Ux
/// {
///     convergence-type   fixedNumber,
///     initial-residual   1.234e-03,
///     final-residual     4.56e-08,
///     ...
/// }
/// ```
///
/// The field name sits on its own line and the `{` opens on the next line, so
/// the walker remembers a bare-identifier line as a pending field name and
/// commits it only when the following line is `{`. A `name {` header on one
/// line (e.g. `FoamFile {`) is a dictionary header, not a field, and is
/// skipped. Pure parser, unit-testable without OpenFOAM installed.
pub fn validate_residual_records(text: &str) -> Result<()> {
    for line in text.lines() {
        anyhow::ensure!(
            !line.to_ascii_lowercase().contains("solution singularity"),
            "solver reported solution singularity"
        );
        if line.contains("Solving for ")
            && (line.contains("Initial residual") || line.contains("Final residual"))
        {
            let entries = parse_residuals(line);
            anyhow::ensure!(
                entries.len() == 1
                    && entries[0]
                        .initial_residual
                        .is_some_and(|v| v.is_finite() && v >= 0.0)
                    && entries[0]
                        .final_residual
                        .is_some_and(|v| v.is_finite() && v >= 0.0),
                "malformed or nonfinite solver residual record"
            );
        }
    }
    Ok(())
}

pub fn parse_residuals(output: &str) -> Vec<ResidualEntry> {
    let mut entries: Vec<ResidualEntry> = Vec::new();
    let mut block: ResidualBlock = ResidualBlock::default();
    let mut in_block = false;
    let mut pending_field: Option<String> = None;

    for raw in output.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let low = line.to_ascii_lowercase();
        if let Some((_, rest)) = line.split_once("Solving for ") {
            let parts: Vec<_> = rest.split(',').map(str::trim).collect();
            if parts.len() >= 3 {
                let initial = parts[1]
                    .strip_prefix("Initial residual = ")
                    .and_then(|v| v.parse().ok());
                let final_residual = parts[2]
                    .strip_prefix("Final residual = ")
                    .and_then(|v| v.parse().ok());
                if initial.is_some() && final_residual.is_some() {
                    entries.push(ResidualEntry {
                        field: parts[0].to_string(),
                        initial_residual: initial,
                        final_residual,
                    });
                }
            }
            continue;
        }

        if in_block {
            // Entries are `keyword value,` (space-separated, no colon), e.g.
            // `final-residual     4.56e-08,`. Take the first numeric token
            // after the keyword.
            let mut toks = low.split_whitespace();
            match toks.next() {
                Some("initial-residual") | Some("final-residual") => {
                    if let Some(v) = toks.next().and_then(parse_f64) {
                        if low.starts_with("initial-residual") {
                            block.initial = Some(v);
                        } else {
                            block.final_residual = Some(v);
                        }
                    }
                }
                _ => {}
            }
            if line.trim_end().ends_with('}') {
                if let Some(field) = block.field.clone() {
                    entries.push(ResidualEntry {
                        field,
                        initial_residual: block.initial,
                        final_residual: block.final_residual,
                    });
                }
                in_block = false;
                block = ResidualBlock::default();
                pending_field = None;
            }
            continue;
        }

        // Opening brace on its own line commits the pending field name.
        if line == "{" {
            if let Some(name) = pending_field.take() {
                block.field = Some(name);
                in_block = true;
            }
            continue;
        }

        // A `name {` header on one line (e.g. `FoamFile {`) is a dictionary
        // header, not a field block; ignore it and clear any pending name.
        if line.ends_with('{') {
            pending_field = None;
            continue;
        }

        // A bare identifier line is a candidate field name; anything else
        // clears the pending name.
        if is_bare_identifier(line) {
            pending_field = Some(line.to_string());
        } else {
            pending_field = None;
        }
    }
    entries
}

/// `true` for a single-token OpenFOAM identifier line (a candidate field name):
/// non-empty, not a comment, no `:`/`=`, and only identifier characters.
fn is_bare_identifier(s: &str) -> bool {
    if s.is_empty() || s.starts_with('/') {
        return false;
    }
    if s.contains('=') || s.contains(':') {
        return false;
    }
    s.split_whitespace().count() == 1
        && s.chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

/// Scan solver output for a free-form NaN diagnostic (e.g. OpenFOAM's
/// "Floating point error: ... Final residual = nan"), which sits outside a
/// recognized residual block and so would be missed by `parse_residuals` alone.
/// A line counts only when it mentions a residual and carries `nan` as a
/// standalone token, so substrings like "canonical" cannot false-positive.
fn contains_nan_diagnostic(text: &str) -> bool {
    text.lines().any(|line| {
        let low = line.to_ascii_lowercase();
        if !low.contains("residual") {
            return false;
        }
        low.split_whitespace()
            .any(|tok| tok.trim_end_matches([';', ',']) == "nan")
    })
}

/// Run a solver and return the parsed residuals, enforcing the acceptance
/// contract: a diverged solve (NaN residuals) or a clean exit that produced no
/// parseable residuals both fail the call. Both stdout and stderr are parsed,
/// so diagnostics on either stream are caught.
pub async fn run_solver(case: &Path, solver: &str) -> Result<RunResult> {
    let case = resolve_case(case);
    let output = run_tool(solver, &["-case", &case.to_string_lossy()], Some(&case))
        .await
        .with_context(|| format!("{solver} failed"))?;

    let text = combined_stream(&output);
    validate_residual_records(&text)?;
    let residuals = parse_residuals(&text);
    let diverged = residuals.iter().any(|r| r.is_nan()) || contains_nan_diagnostic(&text);
    if diverged {
        return Err(FluidcraftError::OpenfoamFailed {
            command: format!("{solver} {}", case.to_string_lossy()),
            code: output.status.code().unwrap_or(-1),
            message: "solver produced NaN residuals (diverged)".to_string(),
        }
        .into());
    }
    // A clean exit with no parseable residuals means we could neither verify nor
    // report convergence — the roadmap Phase 3 contract is "report converged
    // residuals", so an empty result is a failure, not a silent success. This
    // is the missing-residual error contract.
    if residuals.is_empty() {
        return Err(FluidcraftError::OpenfoamFailed {
            command: format!("{solver} {}", case.to_string_lossy()),
            code: output.status.code().unwrap_or(-1),
            message: "solver produced no parseable residuals".to_string(),
        }
        .into());
    }

    Ok(RunResult { residuals })
}

/// The parsed outcome of a solver run.
#[derive(Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunResult {
    pub residuals: Vec<ResidualEntry>,
}

impl RunResult {
    /// Whether every field reached the stated convergence threshold.
    ///
    /// This is the *numerical* convergence contract (roadmap Phase 3: "report
    /// converged residuals"), independent of the process exit status. A solve is
    /// converged only if it produced at least one residual block, every field has
    /// a `final-residual`, none is NaN, and every `final-residual` is <=
    /// `threshold`. A field with no parsed `final-residual` means convergence
    /// could not be verified, so the run is **not** converged.
    pub fn converged(&self, threshold: f64) -> bool {
        if self.residuals.is_empty() {
            return false;
        }
        self.residuals
            .iter()
            .all(|r| !r.is_nan() && r.final_residual.map(|v| v <= threshold).unwrap_or(false))
    }

    /// The largest final residual across all fields (None if unparseable).
    /// Useful for a monitor-style summary of where convergence stands.
    pub fn max_final_residual(&self) -> Option<f64> {
        self.residuals
            .iter()
            .filter_map(|r| r.final_residual)
            .fold(None, |acc, v| Some(acc.map_or(v, |a: f64| a.max(v))))
    }
}

/// Combine a subprocess's stdout and stderr into a single string for parsing.
///
/// OpenFOAM tools split diagnostic output across both streams: `checkMesh`
/// writes quality errors to stderr, and a diverged solver may print NaN
/// diagnostics there too. Parsing only stdout would let a stderr-only `ERROR:`
/// or NaN slip past the gate, so both streams feed the parsers.
fn combined_stream(output: &std::process::Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    // Join with a newline so a stdout line without a trailing newline cannot
    // merge with the first stderr line and corrupt line-oriented parsing.
    format!("{stdout}\n{stderr}")
}

/// Extract the substring after the first `:` in `s`, trimmed.
fn extract_after_colon(s: &str) -> Option<&str> {
    s.find(':').map(|i| s[i + 1..].trim())
}

/// Parse a trailing integer token (ignoring any leading text) as `usize`.
fn parse_usize(s: &str) -> Option<usize> {
    // Take the first whitespace-delimited token that is all digits.
    for tok in s.split_whitespace() {
        if let Ok(n) = tok.parse::<usize>() {
            return Some(n);
        }
    }
    None
}

/// Parse a trailing float token (ignoring any leading text) as `f64`.
fn parse_f64(s: &str) -> Option<f64> {
    for tok in s.split_whitespace() {
        // Strip a trailing comma (OpenFOAM terminates entries with `;` or `,`).
        let clean = tok.trim_end_matches([';', ',']);
        if let Ok(v) = clean.parse::<f64>() {
            return Some(v);
        }
    }
    None
}

/// Resolve a case path to an absolute path so that OpenFOAM tool invocations
/// are unambiguous regardless of the process working directory. Using an
/// absolute path for both the working directory and the `-case` argument keeps
/// them consistent (a relative `-case` combined with `chdir` would otherwise
/// resolve to the wrong location).
fn resolve_case(case: &Path) -> PathBuf {
    if case.is_absolute() {
        case.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|dir| dir.join(case))
            .unwrap_or_else(|_| case.to_path_buf())
    }
}

/// Time directories `foamListTimes` would list: finite numeric names in the case root.
fn has_time_dirs(case: &Path) -> bool {
    std::fs::read_dir(case).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            e.path().is_dir()
                && e.file_name()
                    .to_str()
                    .and_then(|n| n.parse::<f64>().ok())
                    .is_some_and(f64::is_finite)
        })
    })
}

/// A finite number filling a whole trimmed line of OpenFOAM tool output.
fn number_line(line: &str) -> Option<f64> {
    line.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Times printed by `foamListTimes`, as (directory name, value).
///
/// OpenFOAM prints `--> FOAM Warning` blocks (for example "Increasing the
/// timePrecision") and banners on stdout, so only lines that are one finite
/// number are times; everything else is ignored. No time line at all while
/// the case has time directories means the output was not understood.
pub fn parse_list_times(stdout: &str, has_time_dirs: bool) -> Result<Vec<(String, f64)>> {
    let times: Vec<(String, f64)> = stdout
        .lines()
        .filter_map(|l| number_line(l).map(|v| (l.trim().to_owned(), v)))
        .collect();
    anyhow::ensure!(
        !times.is_empty() || !has_time_dirs,
        "foamListTimes listed no time although the case has time directories; saved results preserved"
    );
    Ok(times)
}

/// The scalar printed by `foamDictionary -entry <name> -value`, ignoring any
/// warning or banner lines before it.
pub fn parse_scalar_output(stdout: &str, name: &str) -> Result<f64> {
    stdout
        .lines()
        .rev()
        .find_map(number_line)
        .with_context(|| format!("foamDictionary printed no finite value for {name}"))
}

/// The single word printed by `foamDictionary -entry <name> -value` (the last
/// non-blank line), ignoring any warning lines before it.
pub fn parse_word_output(stdout: &str, name: &str) -> Result<String> {
    let line = stdout
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .with_context(|| format!("foamDictionary printed no value for {name}"))?;
    anyhow::ensure!(
        !line.contains(char::is_whitespace),
        "foamDictionary printed an unexpected value for {name}: {line}"
    );
    Ok(line.to_owned())
}

/// Keywords printed by `foamDictionary -keywords`, one per line; multi-word
/// warning lines are not keywords.
pub fn parse_keywords_output(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.contains(char::is_whitespace))
        .map(str::to_owned)
        .collect()
}

/// Reject an empty end-time run before replacing a completed report.
/// Use OpenFOAM to resolve dictionary includes/macros and time selection.
pub async fn ensure_time_remaining(case: &Path) -> Result<()> {
    let case = resolve_case(case);
    let dict = case.join("system/controlDict");
    let dict = dict.to_string_lossy();
    let raw_entry = async |name: &str| -> Result<String> {
        let out = run_tool(
            "foamDictionary",
            &[&dict, "-entry", name, "-value"],
            Some(&case),
        )
        .await?;
        Ok(String::from_utf8(out.stdout)?)
    };
    let word =
        async |name: &str| -> Result<String> { parse_word_output(&raw_entry(name).await?, name) };
    let scalar =
        async |name: &str| -> Result<f64> { parse_scalar_output(&raw_entry(name).await?, name) };
    // Time::running applies the configured endTime even for stopAt writeNow.
    // Fail closed if controls cannot be resolved; never erase completed evidence.
    let keys = run_tool("foamDictionary", &[&dict, "-keywords"], Some(&case)).await?;
    let keys = parse_keywords_output(&String::from_utf8(keys.stdout)?);
    let end: f64 = scalar("endTime").await?;
    let mode = if keys.iter().any(|k| k == "startFrom") {
        word("startFrom").await?
    } else {
        "latestTime".to_owned()
    };
    let mut selected_name = None;
    let start = match mode.as_str() {
        "startTime" => scalar("startTime").await?,
        mode @ ("latestTime" | "firstTime") => {
            let out = run_tool(
                "foamListTimes",
                &["-case", &case.to_string_lossy(), "-withZero"],
                Some(&case),
            )
            .await?;
            let mut times =
                parse_list_times(&String::from_utf8(out.stdout)?, has_time_dirs(&case))?;
            times.sort_by(|a, b| a.1.total_cmp(&b.1));
            let selected = if mode == "latestTime" {
                times.pop()
            } else {
                times.into_iter().next()
            };
            match selected {
                Some((name, time)) => {
                    selected_name = Some(name);
                    time
                }
                None => 0.0,
            }
        }
        _ => anyhow::bail!("unsupported startFrom; inspect controlDict before rerunning"),
    };
    anyhow::ensure!(
        start.is_finite() && end.is_finite(),
        "nonfinite control time"
    );
    let mut delta: f64 = scalar("deltaT").await?;
    if keys.iter().any(|k| k == "adjustTimeStep") {
        let adjust = word("adjustTimeStep").await?;
        match adjust.as_str() {
            "true" | "yes" | "on" | "1" => {
                // Foundation 14 restores saved deltaT only with adjustTimeStep.
                let name = if let Some(name) = selected_name {
                    name
                } else {
                    let matches = std::fs::read_dir(&case)?
                        .filter_map(|e| e.ok())
                        .filter(|e| e.path().is_dir())
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .filter(|n| n.parse::<f64>().ok() == Some(start))
                        .collect::<Vec<_>>();
                    anyhow::ensure!(
                        matches.len() <= 1,
                        "ambiguous start directory; saved results preserved"
                    );
                    matches
                        .into_iter()
                        .next()
                        .unwrap_or_else(|| start.to_string())
                };
                let saved = case.join(name).join("uniform/time");
                if saved.is_file() {
                    let saved = saved.to_string_lossy();
                    let out =
                        run_tool("foamDictionary", &[&saved, "-keywords"], Some(&case)).await?;
                    if parse_keywords_output(&String::from_utf8(out.stdout)?)
                        .iter()
                        .any(|k| k == "deltaT")
                    {
                        let out = run_tool(
                            "foamDictionary",
                            &[&saved, "-entry", "deltaT", "-value"],
                            Some(&case),
                        )
                        .await?;
                        delta = parse_scalar_output(&String::from_utf8(out.stdout)?, "deltaT")?;
                    }
                }
            }
            "false" | "no" | "off" | "0" => {}
            _ => anyhow::bail!("unrecognized adjustTimeStep; saved results preserved"),
        }
    }
    anyhow::ensure!(
        delta.is_finite() && delta > 0.0,
        "invalid deltaT; saved results preserved"
    );
    // Match Foundation 14 Time::running(), not merely start < end.
    anyhow::ensure!(start < end - 0.5 * delta, "Case is already at or beyond endTime (within half the effective timestep); saved results were preserved. Inspect Results, or explicitly extend endTime before continuing. Restart in a new case to preserve this run.");
    Ok(())
}

/// Run a subprocess, capturing combined stdout/stderr.
async fn run_tool(
    program: &str,
    args: &[&str],
    cwd: Option<&Path>,
) -> Result<std::process::Output> {
    let mut argv: Vec<String> = Vec::with_capacity(args.len() + 1);
    argv.push(program.to_string());
    for a in args {
        argv.push(a.to_string());
    }
    spawn_with(&argv, cwd).await
}

/// Build the argv for an MPI-launched solve: `mpirun -np N <program> <args...>`.
///
/// OpenFOAM's `-parallel` flag only tells the solver it is running in parallel
/// mode (so it reads the `processorN` directories and uses MPI); it does **not**
/// create processes. The processes themselves are spawned by the MPI launcher,
/// so a bare `pimpleFoam -parallel` invocation runs a single rank regardless of
/// how many domains were decomposed. Wrapping the solver in `mpirun -np N` is
/// what actually creates `N` ranks (audit ISSUE-10, point 3). Kept as a pure
/// helper so the exact argv is unit-testable without an MPI installation.
fn mpi_argv(program: &str, args: &[&str], num_domains: usize) -> Vec<String> {
    let mut argv: Vec<String> = Vec::with_capacity(args.len() + 4);
    argv.push(MPI_LAUNCHER.to_string());
    argv.push("-np".to_string());
    argv.push(num_domains.to_string());
    argv.push(program.to_string());
    for a in args {
        argv.push(a.to_string());
    }
    argv
}

/// The `reconstructPar` argv a parallel solve ends with (#291). Kept as a
/// pure helper so the exact arguments are unit-testable without OpenFOAM:
/// every saved time is reconstructed — no `-latestTime` — so the case root
/// holds the same time history a serial solve would have written.
fn reconstruct_argv(case: &str) -> Vec<String> {
    vec!["-case".to_string(), case.to_string()]
}

/// Run a solver under the MPI launcher so `num_domains` ranks are actually
/// spawned (`mpirun -np N <solver> <args>`). Returns the launcher's output so
/// callers can parse residuals exactly as they do for the serial path.
async fn run_mpi(
    program: &str,
    args: &[&str],
    num_domains: usize,
    cwd: Option<&Path>,
) -> Result<std::process::Output> {
    spawn_with(&mpi_argv(program, args, num_domains), cwd).await
}

/// Spawn `argv[0]` with `argv[1..]` as arguments in `cwd`, retrying ETXTBSY
/// (os error 26, "text file busy") a bounded number of times with a short
/// linear backoff.
///
/// `execve` fails with ETXTBSY when the target executable was just written and
/// the filesystem is under concurrent load; that is a transient condition.
/// Any other spawn error propagates immediately, and a non-zero exit is
/// reported as an `OpenfoamFailed` error. Building a fresh `Command` on every
/// attempt (never reusing a `Command`) is what makes the retry safe.
///
/// `cwd` is the Case folder: OpenFOAM reads the case's `system/configDict`
/// from its working folder, which lets it run a case whose path has a space
/// (docs/adr/0024).
async fn spawn_with(argv: &[String], cwd: Option<&Path>) -> Result<std::process::Output> {
    const MAX_SPAWN_RETRIES: u32 = 5;
    if let Some(case) = cwd {
        case_paths::allow_case_path(case)?;
    }
    let mut attempt: u32 = 0;
    loop {
        attempt += 1;
        crate::cancellation::check()?;
        match crate::cancellation::output(argv, cwd).await {
            Ok(output) => {
                if !output.status.success() {
                    let message = String::from_utf8_lossy(&output.stderr);
                    let failed: anyhow::Error = FluidcraftError::OpenfoamFailed {
                        command: argv.join(" "),
                        code: output.status.code().unwrap_or(-1),
                        message: message.trim().to_string(),
                    }
                    .into();
                    let hint = cwd
                        .and_then(|case| case_paths::refusal_hint(case, &combined_stream(&output)));
                    return Err(match hint {
                        Some(hint) => failed.context(hint),
                        None => failed,
                    });
                }
                return Ok(output);
            }
            Err(e)
                if e.downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.raw_os_error() == Some(26))
                    && attempt < MAX_SPAWN_RETRIES =>
            {
                tokio::time::sleep(std::time::Duration::from_millis(25 * attempt as u64)).await;
            }
            Err(e) => {
                return Err(e).with_context(|| format!("failed to spawn `{}`", argv[0]));
            }
        }
    }
}

/// The MPI launcher used to actually create ranks for a parallel solve.
/// `mpirun`/`mpiexec` from OpenMPI or MPICH both accept `-np N`.
const MPI_LAUNCHER: &str = "mpirun";

/// A parallel solve needs at least one rank. Guarded here so `solve_parallel`
/// never spawns `mpirun -np 0`, which would be a no-op or error.
fn num_domains_is_valid(num_domains: usize) -> bool {
    num_domains >= 1
}

/// Create a minimal OpenFOAM case directory skeleton with an analytical box.
///
/// Layout:
/// ```text
/// <case>/
///   0/          initial geometry + fields
///   system/     blockMeshDict, snappyHexMeshDict, controlDict, decomposeParDict
///   constant/   polyMesh, transportProperties, thermophysicalProperties
/// ```
pub async fn create_case(case: &Path, overwrite: bool) -> Result<()> {
    create_case_with_geometry(case, overwrite, None).await
}

/// Create a minimal OpenFOAM case directory skeleton, importing geometry when
/// provided.
///
/// With `geometry`, the STEP model is converted to an ASCII STL under
/// `constant/geometry/`, the mesh bounding box is derived from it, and
/// geometry-aware `blockMeshDict` / `snappyHexMeshDict` are generated to enclose
/// the part. Without it, the analytical-box baseline templates are used.
pub async fn create_case_with_geometry(
    case: &Path,
    overwrite: bool,
    geometry: Option<GeometryProfile>,
) -> Result<()> {
    create_case_with_setup(case, overwrite, geometry, None, &CaseOptions::default()).await
}

/// What a new case is written with besides its geometry and setup.
#[derive(Clone, Debug, Default)]
pub struct CaseOptions {
    /// The density of the fluid the case is for (outlet and initial
    /// pressures, entered in Pa, are written to `0/p` as p/ρ,
    /// [`crate::pressure::written`]) and the initial conditions (#151).
    pub inputs: crate::initial::FieldInputs,
    /// The Scenario's Solve settings (#157).
    pub solve: crate::solve_settings::SolveSettings,
    /// The External volume's faces (#182) when its size is not set (the
    /// generated box); a setup holds its own.
    pub faces: crate::domain::ExternalFaces,
}

/// Generate a case using the explicit supported domain contract, or the
/// baseline box without `setup`, written with `options`. The caller
/// writes the fluid's transport properties (or leaves the defaults, whose
/// density is [`crate::pressure::DEFAULT_PROPERTIES_DENSITY`]).
pub async fn create_case_with_setup(
    case: &Path,
    overwrite: bool,
    geometry: Option<GeometryProfile>,
    setup: Option<&crate::domain::Setup>,
    options: &CaseOptions,
) -> Result<()> {
    let setup = setup.map(|s| (s, crate::external_volume::Sizing::Given));
    create_case_from(case, overwrite, geometry, setup, options)
        .await
        .map(|_| ())
}

/// Generate an External flow case as [`create_case_with_setup`] does, with
/// `setup`'s External volume fitted around the model once its size is
/// known (#190): after the STEP model is converted, or the STL read, and
/// before any file of the case is written, by the app's Fit to model
/// ([`crate::external_volume::fit`]). Returns the fitted setup, which the
/// case records, and the cell warning the app would show for it. Refused
/// for Internal flow, which has no External volume.
pub async fn create_case_fitted_to_model(
    case: &Path,
    geometry: GeometryProfile,
    setup: &crate::domain::Setup,
    options: &CaseOptions,
) -> Result<crate::external_volume::Fitted> {
    use crate::external_volume::{cell_warning, Fitted, Sizing, FIT_NEEDS_MODEL};
    let setup = Some((setup, Sizing::FitToModel));
    let (setup, model) = create_case_from(case, false, Some(geometry), setup, options)
        .await?
        .context(FIT_NEEDS_MODEL)?;
    let warning = cell_warning(&setup, &model, crate::units::Unit::Metre);
    Ok(Fitted { setup, warning })
}

/// [`create_case_with_setup`], with the External volume sized as the
/// setup's [`crate::external_volume::Sizing`] says; returns the setup Fit
/// to model made and the model's bounds it was fitted around.
async fn create_case_from(
    case: &Path,
    overwrite: bool,
    geometry: Option<GeometryProfile>,
    setup: Option<(&crate::domain::Setup, crate::external_volume::Sizing)>,
    options: &CaseOptions,
) -> Result<Option<(crate::domain::Setup, meshing::BoundingBox)>> {
    let fit = setup.is_some_and(|(_, sizing)| sizing == crate::external_volume::Sizing::FitToModel);
    let CaseOptions {
        inputs,
        solve,
        faces,
    } = options;
    solve.validate()?;
    if let Some((setup, sizing)) = setup {
        setup.validate_before_model(sizing, geometry.is_some())?;
        anyhow::ensure!(!overwrite, "Explicit domain setup requires a fresh case");
    } else {
        faces.validate_values()?;
    }
    let setup = setup.map(|(setup, _)| setup);
    if let Some(profile) = &geometry {
        geometry::validate_scale(profile.scale)?;
    }
    let resolved = resolve_case(case);
    anyhow::ensure!(
        !resolved.join(crate::external_volume::CASE_RECORD).exists(),
        "Recorded domain setup cannot be regenerated; use a fresh case"
    );

    if !overwrite && case_exists(&resolved).await? {
        return Err(FluidcraftError::CaseExists {
            path: resolved.to_string_lossy().into_owned(),
        }
        .into());
    }

    if let Some(setup) = setup.filter(|s| s.internal.is_some()) {
        return create_internal_case(&resolved, geometry.as_ref(), setup, inputs, solve)
            .await
            .map(|()| None);
    }

    // Explicit imports are converted and validated before touching case contents.
    let staging = if setup.is_some() && geometry.is_some() {
        Some(crate::domain::Staging::new()?)
    } else {
        None
    };
    let (prepared, fitted) = if let Some(staging) = &staging {
        let profile = geometry.as_ref().unwrap();
        let setup = setup.unwrap();
        let result = async {
            let (stem, bbox) = import_surface(&staging.path, profile).await?;
            // Fit to model, once the model's size is known (#190).
            let fitted = fit.then(|| {
                let mut fitted = setup.clone();
                crate::external_volume::fit(&mut fitted, &bbox);
                (fitted, bbox)
            });
            let dicts = external_dicts(
                &bbox,
                &stem,
                profile.add_layers,
                Some(fitted.as_ref().map_or(setup, |(fitted, _)| fitted)),
            )?;
            anyhow::Ok((dicts, fitted))
        }
        .await;
        if result.as_ref().err().is_some_and(|e| {
            e.downcast_ref::<crate::cancellation::CleanupIncomplete>()
                .is_some()
        }) {
            // Preserve files potentially still owned by an unconfirmed child process.
            staging.preserve();
        }
        let (dicts, fitted) = result?;
        (Some(dicts), fitted)
    } else {
        (None, None)
    };
    let setup = fitted.as_ref().map(|(fitted, _)| fitted).or(setup);
    for sub in ["0", "system", "constant"] {
        crate::cancellation::check()?;
        tokio::fs::create_dir_all(resolved.join(sub))
            .await
            .with_context(|| format!("creating {}", resolved.join(sub).display()))?;
    }

    if let Some(staging) = &staging {
        let name = format!(
            "{}.stl",
            imported_surface_name(&geometry.as_ref().unwrap().input)
        );
        tokio::fs::create_dir_all(resolved.join("constant/geometry")).await?;
        tokio::fs::copy(
            staging.path.join("constant/geometry").join(&name),
            resolved.join("constant/geometry").join(&name),
        )
        .await?;
        crate::run_log::wrote(&resolved.join("constant/geometry").join(&name));
    }
    write_files(
        &resolved,
        geometry.as_ref(),
        (setup, faces),
        prepared,
        inputs,
        solve,
    )
    .await?;
    Ok(fitted)
}

/// Generate an internal-flow case (docs/adr/0002) from a named-region Fluid
/// region STL. Every dictionary is generated and validated before the case
/// directory is touched, so a rejected setup leaves no partial case.
async fn create_internal_case(
    case: &Path,
    geometry: Option<&GeometryProfile>,
    setup: &crate::domain::Setup,
    inputs: &crate::initial::FieldInputs,
    solve: &crate::solve_settings::SolveSettings,
) -> Result<()> {
    let flow = setup.internal.as_ref().expect("internal-flow setup");
    let profile = geometry.context(
        "Internal flow needs a Fluid region STL with named regions (--geometry fluid.stl)",
    )?;
    anyhow::ensure!(
        profile
            .input
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("stl")),
        "Internal flow reads a Fluid region STL with one named solid per region; STEP carries no boundary regions"
    );
    // Parsing and the inside-point search are CPU-bound; keep them off the runtime.
    let (input, scale, settings) = (
        profile.input.clone(),
        f64::from(profile.scale),
        flow.clone(),
    );
    let inputs = *inputs;
    let prepared = tokio::task::spawn_blocking(move || {
        let surface = crate::internal_flow::FluidRegion::read(&input)?;
        crate::internal_flow::prepare(&surface, scale, &settings, &inputs)
    })
    .await
    .context("internal-flow preparation stopped")??;
    let fv_schemes = solve.fv_schemes(&prepared.fv_schemes);
    let control_dict = solve.control_dict(&prepared.control_dict);
    let fv_solution = solve.fv_solution(&prepared.fv_solution);
    crate::cancellation::check()?;
    for sub in ["0", "system", "constant/geometry"] {
        tokio::fs::create_dir_all(case.join(sub))
            .await
            .with_context(|| format!("creating {}", case.join(sub).display()))?;
    }
    let files = [
        (
            format!("constant/geometry/{}", crate::internal_flow::SURFACE_FILE),
            prepared.surface.as_str(),
        ),
        ("system/blockMeshDict".into(), &prepared.block_mesh_dict),
        (
            "system/snappyHexMeshDict".into(),
            &prepared.snappy_hex_mesh_dict,
        ),
        ("system/controlDict".into(), &control_dict),
        ("system/decomposeParDict".into(), DECOMPOSE_DICT),
        ("system/fvSchemes".into(), &fv_schemes),
        ("system/fvSolution".into(), &fv_solution),
        ("0/U".into(), &prepared.u),
        ("0/p".into(), &prepared.p),
        ("constant/transportProperties".into(), TRANSPORT_PROPERTIES),
        (
            "constant/momentumTransport".into(),
            &prepared.momentum_transport,
        ),
    ];
    let turbulence = prepared.turbulence.as_ref().map(|t| {
        [
            ("0/k".to_string(), t.k.as_str()),
            ("0/omega".into(), t.omega.as_str()),
            ("0/nut".into(), t.nut.as_str()),
        ]
    });
    let files = files.into_iter().chain(turbulence.into_iter().flatten());
    for (path, text) in files {
        crate::cancellation::check()?;
        write_file(case.join(&path), text)
            .await
            .with_context(|| format!("writing {path}"))?;
    }
    write_file(
        case.join(crate::external_volume::CASE_RECORD),
        serde_json::to_vec_pretty(setup)?,
    )
    .await?;
    Ok(())
}

/// Returns true when the case directory already contains at least one entry,
/// i.e. it is an existing case rather than a fresh empty target.
async fn case_exists(case: &Path) -> Result<bool> {
    let mut reader = match tokio::fs::read_dir(case).await {
        Ok(reader) => reader,
        // A missing target is a fresh case, not an existing one.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e).with_context(|| format!("reading {}", case.display())),
    };
    while let Some(entry) = reader.next_entry().await? {
        // CLI creation holds this lock before inspecting or writing case files.
        // The log of making this case is written from the start (#251).
        let name = entry.file_name();
        if name != ".fluidcraft-run.lock" && !name.to_str().is_some_and(crate::run_log::is_log_file)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Write one file of a case, and say so in the log.
async fn write_file(path: PathBuf, contents: impl AsRef<[u8]>) -> std::io::Result<()> {
    tokio::fs::write(&path, contents).await?;
    crate::run_log::wrote(&path);
    Ok(())
}

/// Generate the default case files.
///
/// When `geometry` is provided, the STEP model is converted to an ASCII STL and
/// the mesh dictionaries are generated to enclose it; otherwise the analytical
/// box baseline templates are written.
async fn write_files(
    case: &Path,
    geometry: Option<&GeometryProfile>,
    (setup, faces): (Option<&crate::domain::Setup>, &crate::domain::ExternalFaces),
    prepared: Option<(String, String)>,
    inputs: &crate::initial::FieldInputs,
    solve: &crate::solve_settings::SolveSettings,
) -> Result<()> {
    let system = case.join("system");
    let constant = case.join("constant");

    let (block_mesh_dict, snappy_dict) = if let Some(prepared) = prepared {
        prepared
    } else {
        match geometry {
            Some(profile) => generate_geometry_dicts(case, profile, setup).await?,
            None => box_dicts(setup),
        }
    };

    crate::cancellation::check()?;
    write_file(system.join("blockMeshDict"), block_mesh_dict).await?;
    crate::cancellation::check()?;
    write_file(system.join("snappyHexMeshDict"), snappy_dict).await?;
    crate::cancellation::check()?;
    write_file(system.join("controlDict"), external_control_dict(solve)).await?;
    crate::cancellation::check()?;
    write_file(system.join("decomposeParDict"), DECOMPOSE_DICT).await?;
    crate::cancellation::check()?;
    write_file(system.join("fvSchemes"), external_fv_schemes(solve)).await?;
    crate::cancellation::check()?;
    write_file(system.join("fvSolution"), &solve.fv_solution(FV_SOLUTION)).await?;

    // Initial + boundary-condition fields. When geometry is imported, the
    // snappy generator creates a wall patch for the imported triSurface, so the
    // fields must define a matching BC for that patch (audit 2026-11-05).
    let stem = geometry.map(|g| imported_surface_name(&g.input));
    let [u, p, nut, nu_tilda] = external_fields(stem.as_deref(), setup, faces, inputs)?;
    crate::cancellation::check()?;
    write_file(case.join("0").join("U"), u).await?;
    crate::cancellation::check()?;
    write_file(case.join("0").join("p"), p).await?;
    crate::cancellation::check()?;
    write_file(case.join("0").join("nut"), nut).await?;
    crate::cancellation::check()?;
    write_file(case.join("0").join("nuTilda"), nu_tilda).await?;
    crate::cancellation::check()?;
    write_file(constant.join("transportProperties"), TRANSPORT_PROPERTIES).await?;
    crate::cancellation::check()?;
    write_file(constant.join("momentumTransport"), MOMENTUM_TRANSPORT).await?;
    if let Some(setup) = setup {
        write_file(
            case.join(crate::external_volume::CASE_RECORD),
            serde_json::to_vec_pretty(setup)?,
        )
        .await?;
    }

    Ok(())
}

/// Preserve simple nonconflicting names; never interpolate arbitrary path text
/// into OpenFOAM syntax. One imported surface is supported per generated case.
/// `region` and names starting `region_` are kept for refinement regions
/// ([`crate::domain::RefinementRegion`]), whose shapes are named
/// `region_<name>`, so a model can't take a region's name. The box's patch
/// names before #182 stay reserved too, so a model is named as it was.
pub(crate) fn imported_surface_name(input: &Path) -> String {
    const EARLIER: [&str; 5] = ["inlet", "outlet", "lowerWall", "upperWall", "sideWalls"];
    let name = input.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let reserved = crate::domain::BOX_PATCHES;
    if name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && !reserved.contains(&name)
        && !EARLIER.contains(&name)
        && name != "region"
        && !name.starts_with("region_")
    {
        name.to_string()
    } else {
        "importedSurface".to_string()
    }
}

/// Convert an imported STEP model to a normalized ASCII STL and generate the
/// mesh dictionaries that enclose it.
///
/// Returns `(blockMeshDict, snappyHexMeshDict)`. The STL is written to
/// `constant/geometry/<stem>.stl`, and the blockMesh box is sized with a margin
/// equal to half the part's largest dimension so snapping and boundary layers
/// have room to develop.
async fn generate_geometry_dicts(
    case: &Path,
    profile: &GeometryProfile,
    setup: Option<&crate::domain::Setup>,
) -> Result<(String, String)> {
    let (stem, bbox) = import_surface(case, profile).await?;
    external_dicts(&bbox, &stem, profile.add_layers, setup)
}

/// Convert the STEP model (or normalize the STL) of `profile` to
/// `constant/geometry/<stem>.stl` in `case`, and read its bounding box
/// back: the surface's name in the mesher's settings, and the model's
/// bounds in metres.
async fn import_surface(
    case: &Path,
    profile: &GeometryProfile,
) -> Result<(String, meshing::BoundingBox)> {
    let geometry_dir = case.join("constant").join("geometry");
    tokio::fs::create_dir_all(&geometry_dir)
        .await
        .with_context(|| format!("creating {}", geometry_dir.display()))?;

    let stem = imported_surface_name(&profile.input);
    let surface_file = format!("{}.stl", stem);
    let stl_path = geometry_dir.join(&surface_file);

    // Convert STEP (with the solidcraft binary) or normalize STL, then read
    // the bounding box back.
    let bbox = {
        match geometry::SourceKind::of(&profile.input)? {
            geometry::SourceKind::Step => {
                let bin = geometry::locate_solidcraft(profile.solidcraft.as_deref())?;
                geometry::step_to_stl(&profile.input, &stl_path, &bin, profile.scale).await?;
            }
            geometry::SourceKind::Stl => {
                crate::cancellation::check()?;
                geometry::stl_to_stl(&profile.input, &stl_path, profile.scale)?;
            }
        }
        let mesh = geometry::read_stl(&stl_path)?;
        let (min, max) = mesh.bounding_box();
        meshing::BoundingBox {
            min: [min[0] as f64, min[1] as f64, min[2] as f64],
            max: [max[0] as f64, max[1] as f64, max[2] as f64],
        }
    };
    Ok((stem, bbox))
}

/// The mesh dictionaries of an external-flow case without a part: the
/// baseline box, or the explicit setup's box.
pub(crate) fn box_dicts(setup: Option<&crate::domain::Setup>) -> (String, String) {
    (
        setup.map_or_else(|| BLOCK_MESH_DICT.to_string(), |s| s.block_mesh()),
        setup.map_or_else(
            || SNAPPYHEXMESH_DICT.to_string(),
            |s| s.with_refinement_regions(&s.box_snappy(SNAPPYHEXMESH_DICT)),
        ),
    )
}

/// The mesh dictionaries of an external-flow case around the imported
/// surface `constant/geometry/<stem>.stl` with this bounding box.
pub(crate) fn external_dicts(
    bbox: &meshing::BoundingBox,
    stem: &str,
    add_layers: bool,
    setup: Option<&crate::domain::Setup>,
) -> Result<(String, String)> {
    if let Some(setup) = setup {
        setup.validate(Some(*bbox))?;
        // The model's surface is `stem`, and `stem_inside` when its inside
        // is refined; no refinement region may have either name.
        let inside = format!("{stem}_inside");
        if let Some(region) = (setup.refinement_regions.iter())
            .find(|r| [stem, inside.as_str()].contains(&r.entry().as_str()))
        {
            anyhow::bail!(
                "Refinement region {:?} has the same name as the model in the mesher's settings; rename the region or the model file",
                region.name()
            );
        }
    }
    let surface_file = format!("{stem}.stl");
    // The generated box's margin ([`meshing::generated_box`], which the
    // 3D view draws, #184).
    let margin = meshing::generated_margin(bbox);
    let config = meshing::MeshingConfig {
        geometry: *bbox,
        box_margin: margin,
        // Keep the background resolution independent of STEP unit scale.
        base_cell_size: bbox.max_extent() / 10.0,
        add_layers,
        ..Default::default()
    };

    let block_mesh_dict = setup.map_or_else(
        || meshing::generate_block_mesh_dict(bbox, margin, config.base_cell_size),
        |s| s.block_mesh(),
    );
    let snappy_dict = setup.map_or_else(
        || meshing::generate_snappy_hex_mesh_dict(&config, stem, &surface_file),
        |s| {
            s.with_refinement_regions(&meshing::generate_snappy_hex_mesh_dict_at(
                &config,
                stem,
                &surface_file,
                s.fluid_point,
            ))
        },
    );

    Ok((block_mesh_dict, snappy_dict))
}

/// The initial fields `0/U`, `0/p`, `0/nut` and `0/nuTilda` of an
/// external-flow case: each face of the External volume with its
/// condition (the setup's, or `generated`'s for the generated box), and the
/// imported surface `stem` a wall ([`crate::domain::ExternalFaces::fields`]);
/// pressures are written as p/ρ with the density in `inputs`, and its
/// initial conditions are the `internalField`s of `0/U` and `0/p`.
pub(crate) fn external_fields(
    stem: Option<&str>,
    setup: Option<&crate::domain::Setup>,
    generated: &crate::domain::ExternalFaces,
    inputs: &crate::initial::FieldInputs,
) -> Result<[String; 4]> {
    let faces = setup.map_or(generated, |s| &s.faces);
    let [u, p, nut, nu_tilda] = faces.fields(stem, inputs)?;
    let (u, p) = inputs.apply(&u, &p)?;
    Ok([u, p, nut, nu_tilda])
}

/// `system/controlDict` of an external-flow case with the Solve settings `solve`.
pub(crate) fn external_control_dict(solve: &crate::solve_settings::SolveSettings) -> String {
    solve.control_dict(CONTROL_DICT)
}

/// `template` (a dictionary the app generates) with what lies between its
/// one `open` and the next `close` replaced by `with`; `entry` names it.
/// The templates are the app's own: anything but one entry is a bug.
pub(crate) fn replace_entry(
    template: &str,
    open: &str,
    close: &str,
    with: &str,
    entry: &str,
) -> String {
    assert_eq!(
        template.matches(open).count(),
        1,
        "the template has no single {entry} entry"
    );
    let start = template.find(open).unwrap() + open.len();
    let end = start
        + template[start..]
            .find(close)
            .unwrap_or_else(|| panic!("the template's {entry} entry does not end"));
    format!("{}{with}{}", &template[..start], &template[end..])
}

/// `system/fvSchemes` of an external-flow case with the Solve settings `solve`.
pub(crate) fn external_fv_schemes(solve: &crate::solve_settings::SolveSettings) -> String {
    solve.fv_schemes(FV_SCHEMES)
}

/// Run `blockMesh` for the base hex mesh, then `snappyHexMesh` for
/// polyhedral snapping and prism inflation layers — the advertised pipeline.
pub async fn mesh(case: &Path) -> Result<()> {
    let case = resolve_case(case);
    run_tool(
        "blockMesh",
        &["-case", &case.to_string_lossy()],
        Some(&case),
    )
    .await
    .context("blockMesh failed")?;
    snappy_hex_mesh(&case).await?;
    // Mesh-quality gate (audit ISSUE-2): fail the pipeline if checkMesh reports
    // the mesh invalid, before any solve runs against it.
    let quality = check_mesh(&case).await?;
    match quality.num_cells {
        Some(count) => eprintln!("checkMesh OK: {count} cells"),
        None => eprintln!("checkMesh OK: cell count unknown"),
    }
    Ok(())
}

/// Run `snappyHexMesh` for polyhedral snapping + prism layers.
pub async fn snappy_hex_mesh(case: &Path) -> Result<()> {
    let case = resolve_case(case);
    run_tool(
        "snappyHexMesh",
        &["-case", &case.to_string_lossy(), "-overwrite"],
        Some(&case),
    )
    .await
    .context("snappyHexMesh failed")?;
    Ok(())
}

/// Reconstruct one saved time of a decomposed case. A parallel solve
/// reconstructs every saved time (#291); this reconstructs a single one on
/// demand.
pub async fn reconstruct_time(case: &Path, time: &str) -> Result<()> {
    let case = resolve_case(case);
    run_tool(
        "reconstructPar",
        &["-case", &case.to_string_lossy(), "-time", time],
        Some(&case),
    )
    .await
    .context("reconstructPar failed")?;
    Ok(())
}

/// Run `decomposePar` for parallel domain decomposition.
pub async fn decompose(case: &Path, num_domains: usize) -> Result<()> {
    let case = resolve_case(case);
    if num_domains < 2 {
        anyhow::bail!("decomposition requires at least two ranks");
    }
    // Preserve custom decomposition methods and coefficients.
    run_tool(
        "foamDictionary",
        &[
            "-case",
            &case.to_string_lossy(),
            "system/decomposeParDict",
            "-entry",
            "numberOfSubdomains",
            "-set",
            &num_domains.to_string(),
        ],
        Some(&case),
    )
    .await
    .context("updating decomposition rank count failed")?;
    run_tool(
        "decomposePar",
        &["-case", &case.to_string_lossy()],
        Some(&case),
    )
    .await
    .context("decomposePar failed")?;
    Ok(())
}

/// Solver accelerator backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Backend {
    /// CPU (default) — the caller-supplied solver runs as-is.
    #[default]
    Cpu,
    /// GPU accelerator path (roadmap Phase 4). Reuses OpenFOAM solvers driven
    /// with a GPU GAMG linear solver; see `GPU_SOLVER` / `solver_for_backend`.
    Gpu,
}

impl std::str::FromStr for Backend {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "cpu" => Ok(Backend::Cpu),
            "gpu" => Ok(Backend::Gpu),
            other => Err(anyhow::anyhow!(
                "invalid backend: expected `cpu` or `gpu`, got `{other}`"
            )),
        }
    }
}

/// Run a solver over the case directory and report parsed residuals.
///
/// Thin wrapper around `run_solver` that discards the `RunResult` and keeps the
/// historical `Result<()>` signature for existing callers. Use `run_solver`
/// when you need the residuals.
pub async fn solve(case: &Path, solver: &str) -> Result<()> {
    run_solver(case, solver).await?;
    Ok(())
}

/// GPU-backend solver name. The GPU path (roadmap Phase 4) reuses OpenFOAM's
/// solvers with a GPU-accelerated GAMG linear solver; until a dedicated binary
/// is installed we select the same transient solver but flag the backend so the
/// CLI can document which accelerator path was used.
const GPU_SOLVER: &str = "pimpleFoam";

/// Select the solver binary for a requested backend. Returns an owned string so
/// both the CPU (caller-supplied) and GPU (fixed) selections can be returned.
pub fn solver_for_backend(solver: &str, backend: Backend) -> String {
    match backend {
        Backend::Cpu => solver.to_string(),
        Backend::Gpu => GPU_SOLVER.to_string(),
    }
}

/// Parse a backend name (`cpu` or `gpu`, case-insensitive). Standalone so it can
/// be used directly as a clap `value_parser` without requiring `FromStr` in scope.
pub fn parse_backend(s: &str) -> Result<Backend, anyhow::Error> {
    match s.to_ascii_lowercase().as_str() {
        "cpu" => Ok(Backend::Cpu),
        "gpu" => Ok(Backend::Gpu),
        other => Err(anyhow::anyhow!(
            "invalid backend: expected `cpu` or `gpu`, got `{other}`"
        )),
    }
}

/// Run a solver in parallel: decompose the case into `num_domains` ranks with
/// `decomposePar`, run the solver under `mpirun -np N` across the `processorN`
/// dirs, then reconstruct. This is the MPI/parallel-launch path that ISSUE-10
/// flagged as missing — `solve` above never decomposed or passed `-parallel`,
/// and `-parallel` alone never spawns ranks (the launcher does).
pub async fn solve_parallel(case: &Path, solver: &str, num_domains: usize) -> Result<RunResult> {
    if !num_domains_is_valid(num_domains) {
        return Err(anyhow::anyhow!("parallel solve requires num_domains >= 1"));
    }
    if num_domains == 1 {
        return run_solver(case, solver).await;
    }
    let case = resolve_case(case);
    decompose(&case, num_domains).await?;
    let out = case.to_string_lossy().into_owned();
    // Route the solver through the MPI launcher so `num_domains` ranks are
    // actually spawned. `-parallel` alone only puts the solver in parallel
    // mode; `mpirun -np N` is what creates the processes (audit ISSUE-10).
    let status = run_mpi(
        solver,
        &["-case", &out, "-parallel"],
        num_domains,
        Some(&case),
    )
    .await
    .with_context(|| format!("{solver} -parallel failed"))?;
    // Reconstruction is required for successful completion. Every saved time
    // is reconstructed, not just the latest: a serial solve writes every saved
    // time to the case root, so the parallel path must leave the same history
    // behind or the app's saved times, Animate and later inspection see only
    // the last one (#291).
    let reconstruct = reconstruct_argv(&out);
    run_tool(
        "reconstructPar",
        &reconstruct.iter().map(String::as_str).collect::<Vec<_>>(),
        Some(&case),
    )
    .await
    .context("reconstructPar failed")?;
    let text = combined_stream(&status);
    validate_residual_records(&text)?;
    let residuals = parse_residuals(&text);
    let diverged = residuals.iter().any(|r| r.is_nan()) || contains_nan_diagnostic(&text);
    if diverged {
        return Err(FluidcraftError::OpenfoamFailed {
            command: format!(
                "{solver} {} (parallel, {num_domains} ranks)",
                case.to_string_lossy()
            ),
            code: status.status.code().unwrap_or(-1),
            message: "solver produced NaN residuals (diverged)".to_string(),
        }
        .into());
    }
    if residuals.is_empty() {
        return Err(FluidcraftError::OpenfoamFailed {
            command: format!(
                "{solver} {} (parallel, {num_domains} ranks)",
                case.to_string_lossy()
            ),
            code: status.status.code().unwrap_or(-1),
            message: "solver produced no parseable residuals".to_string(),
        }
        .into());
    }
    Ok(RunResult { residuals })
}

// --- Default case file contents -------------------------------------------

const BLOCK_MESH_DICT: &str = r#"/* Fluidcraft default blockMeshDict */
FoamFile {
    version     2.0;
    format      ascii;
    class       dictionary;
    object      blockMeshDict;
}

deltaX    1e-3;
scale     1.0;

vertices
(
    (0 0 0)
    (1 0 0)
    (1 1 0)
    (0 1 0)
    (0 0 1)
    (1 0 1)
    (1 1 1)
    (0 1 1)
);

blocks
(
    hex (0 1 2 3 4 5 6 7) (10 10 10) simpleGrading (1 1 1)
);

edges
(
);

boundary
(
    xMin
    {
        type            patch;
        faces           ((0 4 7 3));
    }
    xMax
    {
        type            patch;
        faces           ((1 2 6 5));
    }
    yMin
    {
        type            patch;
        faces           ((0 1 5 4));
    }
    yMax
    {
        type            patch;
        faces           ((3 7 6 2));
    }
    zMin
    {
        type            patch;
        faces           ((0 3 2 1));
    }
    zMax
    {
        type            patch;
        faces           ((4 5 6 7));
    }
);

mergePatchPairs
(
);
"#;

const SNAPPYHEXMESH_DICT: &str = r#"/* Fluidcraft default snappyHexMeshDict */
FoamFile {
    version     2.0;
    format      ascii;
    class       dictionary;
    object      snappyHexMeshDict;
}

// Which steps to run for the baseline.
castellatedMesh true;
snap            true;
addLayers       false;

// Geometry. For the baseline we use an analytical `box` so the generated case
// runs with no external surface file. Once real geometry import exists, replace
// with named triSurface entries (STL/OBJ).
geometry
{
    refinementBox
    {
        type box;
        min (0 0 0);
        max (1 1 1);
    }
};

// Settings for the castellatedMesh generation.
castellatedMeshControls
{
    maxLocalCells 100000;
    maxGlobalCells 7000000;
    minRefinementCells 10;
    maxLoadUnbalance 0.10;
    nCellsBetweenLevels 3;

    features
    (
    );

    refinementSurfaces
    {
    }

    resolveFeatureAngle 60;

    refinementRegions
    {
        refinementBox
        {
            mode    inside;
            level   1;
        }
    }

    insidePoint (0.5 0.5 0.5);

    allowFreeStandingZoneFaces false;
}

// Settings for the snapping.
snapControls
{
    nSmoothPatch 3;
    tolerance 4.0;
    nSolveIter 30;
    nRelaxIter 5;
}

// Settings for the layer addition (disabled in baseline).
addLayersControls
{
    relativeSizes true;

    layers
    {
    }

    expansionRatio 1.0;
    finalLayerThickness 0.3;
    minThickness 0.1;
    nGrow 0;
    featureAngle 100;
    slipFeatureAngle 30;
    nRelaxIter 3;
    nSmoothSurfaceNormals 1;
    nSmoothNormals 3;
    nSmoothThickness 2;
    maxFaceThicknessRatio 0.5;
    maxThicknessToMedialRatio 0.3;
    minMedianAxisAngle 90;
    nBufferCellsNoExtrude 0;
    nLayerIter 50;
}

// Generic mesh quality settings.
meshQualityControls
{
    maxNonOrtho 65;
    maxBoundarySkewness 20;
    maxInternalSkewness 4;
    maxConcave 80;
    minFlatness 0.5;
    minVol -1e30;
    minTetQuality 1e-30;
    minTwist 0.02;
    minDeterminant 0.001;
    minFaceWeight 0.02;
    minVolRatio 0.01;

    nSmoothScale 4;
    errorReduction 0.75;
}

// Merge tolerance. Fraction of the overall bounding box of the initial mesh.
mergeTolerance 1e-6;
"#;

const CONTROL_DICT: &str = r#"/* Fluidcraft default controlDict */
FoamFile {
    version     2.0;
    format      ascii;
    class       dictionary;
    object      controlDict;
}

solver          incompressibleFluid;

startFrom       latestTime;

startTime       0;

stopAt          endTime;

endTime         1.0;

deltaT          0.0001;

writeControl    adjustableRunTime;

writeInterval   0.001;

purgeWrite      20;

writeFormat     ascii;

writePrecision  6;

writeCompression off;

timeFormat      general;

timePrecision   6;

runTimeModifiable yes;

adjustTimeStep  yes;

maxCo           1.0;
"#;

const DECOMPOSE_DICT: &str = r#"/* Fluidcraft default decomposition */
FoamFile {
    version 2.0;
    format ascii;
    class dictionary;
    object decomposeParDict;
}
numberOfSubdomains 2;
method scotch;
"#;

const TRANSPORT_PROPERTIES: &str = r#"/* Fluidcraft default transportProperties */
FoamFile {
    version     2.0;
    format      ascii;
    class       dictionary;
    object      transportProperties;
}

transportModel  Newtonian;
viscosityModel  constant;
mu              1.8e-05;
nu              1.4e-05;
rho             1.225;
"#;

// OpenFOAM-14 momentum model selection. Laminar is the minimal baseline that
// needs no turbulence fields (nut/nuTilda). Once real geometry import exists,
// swap to a RAS model (e.g. kEpsilon) with `turbulence on` and add the
// corresponding initial fields.
const MOMENTUM_TRANSPORT: &str = r#"/* Fluidcraft default momentumTransport */
FoamFile {
    version     2.0;
    format      ascii;
    class       dictionary;
    location    "constant";
    object      momentumTransport;
}

simulationType laminar;
"#;

// Transient laminar channel: fvSchemes (discretisation).
const FV_SCHEMES: &str = r#"/* Fluidcraft default fvSchemes */
FoamFile {
    version     2.0;
    format      ascii;
    class       dictionary;
    object      fvSchemes;
}

ddtSchemes
{
    default       Euler;
};

gradSchemes
{
    default         Gauss linear;
    grad(U)         cellLimited Gauss linear 1;
};

divSchemes
{
    default         none;
    div(phi,U)      Gauss upwind;
};

laplacianSchemes
{
    default         Gauss linear corrected;
};

interpolationSchemes
{
    default       linear;
};

snGradSchemes
{
    default       corrected;
};

fluxRequired
{
    default       no;
    p             no;
};
"#;

// Transient laminar channel: fvSolution (PIMPLE + linear solvers).
pub(crate) const FV_SOLUTION: &str = r#"/* Fluidcraft default fvSolution (PIMPLE) */
FoamFile {
    version     2.0;
    format      ascii;
    class       dictionary;
    object      fvSolution;
}

solvers
{
    p
    {
        solver           GAMG;
        smoother         DICGaussSeidel;
        tolerance        1e-7;
        relTol           0;
    }

    pFinal
    {
        $p;
        relTol          0;
    }

    "(U)"
    {
        solver          PBiCGStab;
        preconditioner  DILU;
        tolerance       1e-05;
        relTol          0;
    }

    "(U)Final"
    {
        $U;
        relTol          0;
    }
};

PIMPLE
{
    momentumPredictor no;
    nNonOrthogonalCorrectors 2;
    nOuterCorrectors 2;
    nCorrectors 2;
}

relaxationFactors
{
    equations
    {
        ".*"  1;
    }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    /// The 3D view draws the baseline box as the External volume of a study
    /// with neither a model nor a set size (#184): the baseline
    /// `blockMeshDict`'s corners are its corners.
    #[test]
    fn the_baseline_box_is_the_baseline_block_mesh() {
        let b = meshing::BASELINE_BOX;
        let vertices = BLOCK_MESH_DICT
            .split("vertices")
            .nth(1)
            .and_then(|rest| rest.split(");").next())
            .unwrap();
        let corners: Vec<[f64; 3]> = vertices
            .lines()
            .filter_map(|l| {
                l.trim()
                    .strip_prefix('(')?
                    .strip_suffix(')')
                    .map(str::to_owned)
            })
            .map(|l| {
                let v: Vec<f64> = l.split_whitespace().map(|c| c.parse().unwrap()).collect();
                [v[0], v[1], v[2]]
            })
            .collect();
        assert_eq!(corners.len(), 8);
        for c in corners {
            for i in 0..3 {
                assert!(c[i] == b.min[i] || c[i] == b.max[i], "{c:?}");
            }
        }
        assert!(BLOCK_MESH_DICT.contains("scale     1.0;"));
    }

    /// Every OpenFOAM tool runs in its Case folder; one whose path OpenFOAM
    /// refuses gets the case's configDict first (docs/adr/0024), and the
    /// MPI launcher's ranks too.
    #[tokio::test]
    async fn a_tool_run_in_a_case_with_a_space_lets_openfoam_accept_the_path() {
        let dir = crate::test_dirs::tempdir().unwrap();
        for (name, mpi) in [
            ("Design 1/Scenario 1", false),
            ("Design 2/Scenario 1", true),
        ] {
            let case = dir.path().join(name);
            std::fs::create_dir_all(case.join("system")).unwrap();
            let seen = if mpi {
                spawn_with(
                    &["sh".into(), "-c".into(), "cat system/configDict".into()],
                    Some(&case),
                )
                .await
            } else {
                run_tool("cat", &["system/configDict"], Some(&case)).await
            }
            .unwrap();
            assert_eq!(
                String::from_utf8(seen.stdout).unwrap(),
                case_paths::CONFIG_TEXT,
                "{name}"
            );
        }
    }

    /// OpenFOAM's own refusal of a path is explained in plain words.
    #[tokio::test]
    async fn openfoams_refusal_of_a_path_says_what_to_do() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let case = dir.path().join("My case");
        std::fs::create_dir_all(case.join("system")).unwrap();
        let script =
            "echo 'fileName::stripInvalid() called for invalid fileName /x/Mycase' >&2; exit 134";
        let error = run_tool("sh", &["-c", script], Some(&case))
            .await
            .unwrap_err();
        let text = format!("{error:#}");
        assert!(text.contains("OpenFOAM refused the path"), "{text}");
        assert!(
            text.contains("stripInvalid"),
            "the tool's own output is kept: {text}"
        );
    }

    /// The command line converts outlet pressures with the default
    /// properties' density when it has no fluid: it must be theirs.
    #[test]
    fn the_default_density_is_the_default_transport_properties() {
        let rho = TRANSPORT_PROPERTIES
            .lines()
            .find_map(|l| l.strip_prefix("rho"))
            .and_then(|v| v.trim().trim_end_matches(';').parse::<f64>().ok());
        assert_eq!(rho, Some(crate::pressure::DEFAULT_PROPERTIES_DENSITY));
    }

    /// Exact stdout of OpenFOAM 14 `foamListTimes -withZero` on a case whose
    /// controlDict timePrecision (6) cannot name its latest time directory.
    const PRECISION_WARNING: &str = "--> FOAM Warning : \n    From function void Foam::Time::setControls()\n    in file db/Time/Time.C at line 193\n    Increasing the timePrecision from 6 to 7 to support the formatting of the current time directory 7.862826\n\n0\n7.862826\n";

    #[test]
    fn list_times_ignores_precision_warning() {
        let times = parse_list_times(PRECISION_WARNING, true).unwrap();
        assert_eq!(
            times,
            vec![("0".to_owned(), 0.0), ("7.862826".to_owned(), 7.862826)]
        );
    }

    #[test]
    fn list_times_ignores_banner_blank_and_nonfinite_lines() {
        let out = "/*---------------------------------------------------------------------------*\\\n  =========                 |\nBuild  : 14-1234\nExec   : foamListTimes -withZero\n\n   0.5  \nnan\ninf\n1e-3\n12 13\nEnd\n";
        let times = parse_list_times(out, true).unwrap();
        assert_eq!(
            times,
            vec![("0.5".to_owned(), 0.5), ("1e-3".to_owned(), 1e-3)]
        );
    }

    #[test]
    fn list_times_without_time_lines() {
        // No time directories (a fresh case): nothing to list is not an error.
        assert!(
            parse_list_times(PRECISION_WARNING.split("\n\n").next().unwrap(), false)
                .unwrap()
                .is_empty()
        );
        // Time directories exist but none was listed: fail with a clear message.
        let err = parse_list_times("--> FOAM Warning : \nnan\n", true).unwrap_err();
        assert!(
            err.to_string().contains("foamListTimes listed no time"),
            "{err}"
        );
    }

    #[test]
    fn foam_dictionary_outputs_ignore_warnings() {
        let warn = "--> FOAM Warning : \n    Increasing the timePrecision from 6 to 7 to support the formatting of the current time directory 7.862826\n\n";
        assert_eq!(
            parse_scalar_output(&format!("{warn}7.86283\n"), "endTime").unwrap(),
            7.86283
        );
        assert!(parse_scalar_output(&format!("{warn}nan\n"), "endTime").is_err());
        assert_eq!(
            parse_word_output(&format!("{warn}latestTime\n"), "startFrom").unwrap(),
            "latestTime"
        );
        assert!(parse_word_output(warn, "startFrom").is_err());
        let keys = parse_keywords_output(&format!("{warn}FoamFile\nstartFrom\nendTime\n"));
        assert_eq!(keys, ["FoamFile", "startFrom", "endTime"]);
    }
    use std::path::Path;

    #[test]
    fn resolve_case_returns_absolute_path() {
        // A relative input is resolved against the current directory into an
        // absolute path, so `-case` is unambiguous regardless of cwd.
        let resolved = resolve_case(Path::new("my-case"));
        assert!(
            resolved.is_absolute(),
            "expected absolute path, got {}",
            resolved.display()
        );
    }

    #[test]
    fn resolve_case_passthrough_for_absolute() {
        let abs = std::env::current_dir().unwrap().join("other");
        assert_eq!(resolve_case(&abs), abs);
    }

    #[test]
    fn generated_linear_solvers_disable_relative_early_exit() {
        // All recorded solves must meet the unchanged absolute tolerances.
        let relative: Vec<_> = FV_SOLUTION
            .lines()
            .filter_map(|line| line.trim().strip_prefix("relTol"))
            .map(|value| value.trim().trim_end_matches(';'))
            .collect();
        assert_eq!(relative, ["0", "0", "0", "0"]);
        assert!(FV_SOLUTION.contains("tolerance        1e-7;"));
        assert!(FV_SOLUTION.contains("tolerance       1e-05;"));
        let early_exit = RunResult {
            residuals: vec![ResidualEntry {
                field: "p".into(),
                initial_residual: Some(1.0),
                final_residual: Some(1.84425e-3),
            }],
        };
        assert!(!early_exit.converged(1e-5));
    }

    #[tokio::test]
    async fn create_case_rejects_existing_non_empty_case() {
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let dir = test_dir.path().join("oc-test-exist");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();
        // Seed an existing file so the case is non-empty.
        tokio::fs::create_dir_all(dir.join("system")).await.unwrap();
        tokio::fs::write(dir.join("system").join("seed.txt"), b"keep")
            .await
            .unwrap();

        let err = create_case(&dir, false).await;
        assert!(err.is_err(), "expected rejection of existing case");
        if let Err(e) = err {
            let msg = e.to_string();
            assert!(
                msg.contains("--overwrite"),
                "expected overwrite hint, got: {msg}"
            );
        }

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn create_case_overwrites_when_flagged() {
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let dir = test_dir.path().join("oc-test-over");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();
        tokio::fs::create_dir_all(dir.join("system")).await.unwrap();
        tokio::fs::write(dir.join("system").join("seed.txt"), b"keep")
            .await
            .unwrap();

        let result = create_case(&dir, true).await;
        assert!(
            result.is_ok(),
            "expected success with overwrite: {result:?}"
        );

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn create_case_in_empty_dir_succeeds() {
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let dir = test_dir.path().join("oc-test-empty");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        // Create an existing but empty target directory.
        tokio::fs::create_dir_all(&dir).await.unwrap();

        let result = create_case(&dir, false).await;
        assert!(result.is_ok(), "expected success in empty dir: {result:?}");
        // The generated case must be a complete, runnable baseline: meshing
        // dictionaries, solver control (fvSchemes/fvSolution), and initial
        // field files with boundary conditions.
        assert!(dir.join("system").join("blockMeshDict").exists());
        assert!(dir.join("system").join("fvSchemes").exists());
        assert!(dir.join("system").join("fvSolution").exists());
        assert!(dir.join("0").join("U").exists());
        assert!(dir.join("0").join("p").exists());
        // Every patch defined in blockMeshDict must have matching BCs in U.
        let u_text = std::fs::read_to_string(dir.join("0").join("U")).unwrap_or_default();
        for patch in crate::domain::BOX_PATCHES {
            assert!(
                u_text.contains(patch),
                "U boundary conditions must define patch '{patch}'"
            );
        }

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    // The patches of a field file the app writes, one line each
    // (`name { type ...; }`) in its `boundaryField`.
    fn field_patch_names(text: &str) -> Vec<String> {
        let start = text.find("boundaryField\n{\n").expect("a boundaryField") + 16;
        (text[start..].lines())
            .take_while(|line| *line != "}")
            .filter_map(|line| line.split_once(" {").map(|(name, _)| name.to_string()))
            .collect()
    }

    // Extract the ordered list of patch names declared in a dictionary's
    // `boundaryField` section. A patch name is a bare identifier line
    // immediately followed by a `{` line. The section keyword itself (its
    // opening brace) is skipped, and scanning stops at the section's
    // top-level closing bracket.
    fn patch_names(text: &str, section_kw: &str) -> Vec<String> {
        let lines: Vec<&str> = text.lines().collect();
        let mut names = Vec::new();
        let mut in_section = false;
        for (idx, raw) in lines.iter().enumerate() {
            let line = raw.trim();
            if line == section_kw {
                in_section = true;
                continue;
            }
            if !in_section {
                continue;
            }
            // Section ends at a top-level closing bracket (unindented).
            if !raw.starts_with(char::is_whitespace) && (line == "}" || line == ")" || line == ");")
            {
                break;
            }
            if line.ends_with('{') && idx > 0 {
                let prev = lines[idx - 1].trim();
                if prev == section_kw {
                    // This is the section's opening brace, not a patch.
                    continue;
                }
                if !prev.is_empty() && prev.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    names.push(prev.to_string());
                }
            }
        }
        names
    }

    #[tokio::test]
    async fn generated_case_is_a_consistent_baseline() {
        // The generated case must be a complete, runnable baseline: every
        // dictionary brace-balanced, and the patch set agreeing across
        // blockMeshDict, U, and p so OpenFOAM will not reject unknown patches.
        let test_dir = crate::test_dirs::tempdir().unwrap();
        let dir = test_dir.path().join("oc-test-baseline");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();

        create_case(&dir, false).await.unwrap();

        let read = |rel: &str| std::fs::read_to_string(dir.join(rel)).unwrap_or_default();

        for rel in [
            "system/blockMeshDict",
            "system/snappyHexMeshDict",
            "system/controlDict",
            "system/fvSchemes",
            "system/fvSolution",
            "system/decomposeParDict",
            "constant/transportProperties",
            "0/U",
            "0/p",
        ] {
            let s = read(rel);
            let open = s.chars().filter(|c| *c == '{').count();
            let close = s.chars().filter(|c| *c == '}').count();
            assert_eq!(
                open, close,
                "unbalanced braces in {rel}: {open} open vs {close} close"
            );
        }

        let mut mesh = patch_names(&read("system/blockMeshDict"), "boundary");
        let mut u = field_patch_names(&read("0/U"));
        let mut p = field_patch_names(&read("0/p"));
        mesh.sort();
        u.sort();
        p.sort();
        assert!(!mesh.is_empty(), "expected at least one patch");
        assert_eq!(mesh, u, "blockMeshDict and U patch sets differ");
        assert_eq!(mesh, p, "blockMeshDict and p patch sets differ");

        // The generated templates must use valid OpenFOAM syntax, not just be
        // internally consistent: field files use `boundaryField` (not the
        // misspelled `boundaryCondition`), the internal field has no stray
        // `value` keyword, and blockMesh faces are nested vertex lists.
        for field in ["0/U", "0/p"] {
            let text = read(field);
            assert!(
                text.contains("boundaryField"),
                "{field} must use the OpenFOAM `boundaryField` keyword"
            );
            assert!(
                !text.contains("boundaryCondition"),
                "{field} must not use the invalid `boundaryCondition` spelling"
            );
            assert!(
                !text.contains("internalField   value") && !text.contains("internalField value"),
                "{field} internalField must be `internalField uniform ...` without a stray `value`"
            );
        }
        let mesh_text = read("system/blockMeshDict");
        assert!(
            mesh_text.contains("((0 4 7 3))"),
            "blockMeshDict faces must be nested vertex lists, e.g. ((0 4 7 3))"
        );

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    // --- audit ISSUE-2: pure parsers for version / checkMesh / residuals ---

    #[test]
    fn parse_openfoam_version_reads_foamversion_line() {
        let banner = "Usage: blockMesh\n\n foamVersion : v2412\n build : ...\n";
        assert_eq!(
            parse_openfoam_version(banner),
            Some("v2412".to_string()),
            "must read the foamVersion token, not the FoamFile version 2.0"
        );
    }

    #[test]
    fn parse_openfoam_version_ignores_foamfile_version() {
        // A dictionary header has `version 2.0`; that must NOT be mistaken for
        // the product version (the exact bug the audit flagged).
        let header = "FoamFile {\n    version     2.0;\n    format      ascii;\n}";
        assert_eq!(parse_openfoam_version(header), None);
    }

    #[test]
    fn parse_openfoam_version_rejects_prefix_of_longer_identifier() {
        // The token must be a whole word: `foamVersionExtra` and
        // `foamVersion2.0` have the token as a prefix of a longer identifier,
        // not as the version key, so they must not yield a bogus value.
        assert_eq!(
            parse_openfoam_version("foamVersionExtra : v2412\n"),
            None,
            "foamVersionExtra must not match the foamVersion key"
        );
        assert_eq!(
            parse_openfoam_version("foamVersion2.0\n"),
            None,
            "foamVersion2.0 must not match the foamVersion key"
        );
    }

    #[test]
    fn parse_openfoam_version_reads_blockversion_and_no_space() {
        assert_eq!(
            parse_openfoam_version("blockVersion : 14\n"),
            Some("14".to_string())
        );
        assert_eq!(
            parse_openfoam_version("foamVersion:v14\n"),
            Some("v14".to_string())
        );
    }

    #[test]
    fn parse_openfoam_version_empty_when_absent() {
        assert_eq!(parse_openfoam_version("no version here\n"), None);
    }

    #[test]
    fn foundation14_statistics_and_unknown_count() {
        let q = parse_check_mesh("    cells:            8000\n    Mesh non-orthogonality Max: 0 average: 0\n    Max skewness = 1.77641e-14 OK.\nMesh OK.\n");
        assert!(q.valid);
        assert_eq!(q.num_cells, Some(8000));
        assert_eq!(q.max_non_orthogonality, Some(0.0));
        assert_eq!(q.max_skewness, Some(1.77641e-14));
        assert_eq!(parse_check_mesh("Mesh OK.").num_cells, None);
    }

    #[test]
    fn parse_check_mesh_valid_report() {
        let out = "\nMesh topology:\n#of cells: 1234\n...\nMaximum non-orthogonality: 42.5\n...\nMaximum skewness: 0.8\n...\nMesh ok (bounded).\n";
        let q = parse_check_mesh(out);
        assert!(q.valid, "Mesh ok must be valid");
        assert_eq!(q.num_cells, Some(1234));
        assert!((q.max_non_orthogonality.unwrap() - 42.5).abs() < 1e-9);
        assert!((q.max_skewness.unwrap() - 0.8).abs() < 1e-9);
        assert!(q.errors.is_empty());
    }

    #[test]
    fn parse_check_mesh_invalid_report_flags_error() {
        let out = "\nNumber of cells: 100\n\nERROR: non-orthogonality error exceeds limit\nMesh is invalid.\n";
        let q = parse_check_mesh(out);
        assert!(!q.valid, "Mesh is invalid must be invalid");
        assert_eq!(q.num_cells, Some(100));
        assert!(!q.errors.is_empty(), "error lines must be recorded");
    }

    #[test]
    fn parse_check_mesh_missing_verdict_is_not_valid() {
        // No "Mesh ok" verdict at all: the mesh must NOT be treated as valid
        // (the old default-true behavior was fail-open). Only the cell count
        // is reported; validity is false because no OK verdict was seen.
        let out = "\nNumber of cells: 50\n";
        let q = parse_check_mesh(out);
        assert_eq!(q.num_cells, Some(50));
        assert!(q.max_non_orthogonality.is_none());
        assert!(!q.valid, "absent verdict must not be treated as OK");
    }

    #[test]
    fn parse_check_mesh_error_is_sticky_past_mesh_ok() {
        // Regression for the fail-open bug: an explicit ERROR must keep the
        // mesh invalid even when a later "Mesh ok" line appears. The last
        // verdict line must not override a recorded error.
        let out = "ERROR: invalid cells found\nMesh ok (bounded).\n";
        let q = parse_check_mesh(out);
        assert!(!q.valid, "recorded error must stay invalid past 'Mesh ok'");
        assert_eq!(q.errors.len(), 1, "error line must be recorded");
    }

    #[test]
    fn parse_check_mesh_ok_without_errors_is_valid() {
        // The positive case: an explicit OK verdict with no errors is valid.
        let out = "\nNumber of cells: 999\nMesh ok.\n";
        let q = parse_check_mesh(out);
        assert!(q.valid);
        assert!(q.errors.is_empty());
        assert!(q.failures.is_empty(), "a valid mesh has no failures (#219)");
    }

    // #219: the failure detail parser, driven by real OpenFOAM 14 checkMesh
    // output captured from corrupted cases (the same text as the files under
    // tests/fixtures/checkmesh/). Each test pins the named check, the measured
    // value and the failing cell/face count the parser must extract.

    /// The negvol case: five `***` failures in the order checkMesh printed
    /// them. Real output, verbatim failure lines.
    #[test]
    fn checkmesh_failure_detail_names_each_failed_check() {
        let out = concat!(
            "Checking geometry...\n",
            "    Overall domain bounding box (0 0 -0.5) (0.2 0.1 0.05)\n",
            " ***High aspect ratio cells found, Max aspect ratio: 7.70331e+100, number of cells 2\n",
            "    Minimum face area = 0.005. Maximum face area = 0.0401559.  Face area magnitudes OK.\n",
            " ***Zero or negative cell volume detected.  Minimum negative volume: -0.000875, Number of negative volume cells: 2\n",
            "    Mesh non-orthogonality Max: 180 average: 180\n",
            " ***Number of non-orthogonality errors: 1.\n",
            " ***Error in face pyramids: 8 faces are incorrectly oriented.\n",
            " ***Max skewness = 4.96591, 4 highly skew faces detected which may impair the quality of the results\n",
            "    Coupled point location match (average 0) OK.\n\n",
            "Failed 5 mesh checks.\n\nEnd\n",
        );
        let q = parse_check_mesh(out);
        assert!(!q.valid, "failed checks must make the mesh invalid");
        assert_eq!(q.failures.len(), 5, "every *** line is one failure");

        // Order is preserved as checkMesh printed it.
        assert_eq!(q.failures[0].check, MeshCheck::HighAspectRatio);
        assert_eq!(q.failures[0].count, Some(2));
        assert!(
            q.failures[0].measured.unwrap() > 1e99,
            "aspect ratio is huge"
        );

        assert_eq!(q.failures[1].check, MeshCheck::NegativeVolume);
        assert_eq!(q.failures[1].count, Some(2));
        assert!((q.failures[1].measured.unwrap() - (-0.000875)).abs() < 1e-9);
        assert_eq!(q.failures[1].limit, Some(0.0), "volume must be positive");

        assert_eq!(q.failures[2].check, MeshCheck::NonOrthogonality);
        assert_eq!(q.failures[2].count, Some(1));
        assert_eq!(
            q.failures[2].limit,
            Some(70.0),
            "checkMesh's default non-orthogonality threshold"
        );

        assert_eq!(q.failures[3].check, MeshCheck::FacePyramids);
        assert_eq!(q.failures[3].count, Some(8), "8 wrongly-oriented faces");

        assert_eq!(q.failures[4].check, MeshCheck::Skewness);
        assert!((q.failures[4].measured.unwrap() - 4.96591).abs() < 1e-5);
        assert_eq!(q.failures[4].count, Some(4));

        // The skewness failure also feeds the summary metric, and the
        // non-orthogonality summary line is still read.
        assert!((q.max_skewness.unwrap() - 4.96591).abs() < 1e-5);
        assert_eq!(q.max_non_orthogonality, Some(180.0));

        // The report names the problems, gives a next step, points at the Log.
        let report = q.failure_report();
        assert!(report.contains("5 problems"), "{report}");
        assert!(report.contains("zero or negative volume"), "{report}");
        assert!(report.contains("non-orthogonality"), "{report}");
        assert!(report.contains("incorrectly oriented"), "{report}");
        assert!(report.contains("skewness"), "{report}");
        assert!(report.contains("aspect ratio"), "{report}");
        assert!(report.contains("Next:"), "{report}");
        assert!(report.contains("in the Log"), "{report}");
    }

    /// The skewfar case: a single skewness failure, with its measured value
    /// and face count. Real output.
    #[test]
    fn checkmesh_failure_detail_skewness() {
        let out = concat!(
            "Checking geometry...\n",
            " ***Max skewness = 21.8552, 2 highly skew faces detected which may impair the quality of the results\n\n",
            "Failed 1 mesh checks.\n\nEnd\n",
        );
        let q = parse_check_mesh(out);
        assert!(!q.valid);
        assert_eq!(q.failures.len(), 1);
        assert_eq!(q.failures[0].check, MeshCheck::Skewness);
        assert!((q.failures[0].measured.unwrap() - 21.8552).abs() < 1e-4);
        assert_eq!(q.failures[0].count, Some(2));
        assert!((q.max_skewness.unwrap() - 21.8552).abs() < 1e-4);
        let report = q.failure_report();
        assert!(
            report.contains("1 problem:"),
            "singular for one problem: {report}"
        );
        assert!(report.contains("skewness"), "{report}");
    }

    /// The opencell case: open cells with their openness and count. Real
    /// output.
    #[test]
    fn checkmesh_failure_detail_open_cells() {
        let out = concat!(
            "Checking geometry...\n",
            " ***Open cells found, max cell openness: 1, number of open cells 2\n",
            "    Minimum face area = 0.005. Maximum face area = 0.01.  Face area magnitudes OK.\n\n",
            "Failed 1 mesh checks.\n\nEnd\n",
        );
        let q = parse_check_mesh(out);
        assert!(!q.valid);
        assert_eq!(q.failures.len(), 1);
        assert_eq!(q.failures[0].check, MeshCheck::OpenCells);
        assert!((q.failures[0].measured.unwrap() - 1.0).abs() < 1e-12);
        assert_eq!(q.failures[0].count, Some(2));
        let report = q.failure_report();
        assert!(report.contains("open cells"), "{report}");
        // Open cells are a geometry problem: the next step mentions geometry.
        assert!(report.contains("geometry"), "{report}");
    }

    /// The zipUpMesh spelling of the open-cells failure carries only a count.
    #[test]
    fn checkmesh_failure_detail_open_cells_zipup_spelling() {
        let out = " ***Open cells found, number of cells: 3. This problem may be fixable using the zipUpMesh utility.\n\nFailed 1 mesh checks.\n\nEnd\n";
        let q = parse_check_mesh(out);
        assert!(!q.valid);
        assert_eq!(q.failures.len(), 1);
        assert_eq!(q.failures[0].check, MeshCheck::OpenCells);
        assert_eq!(q.failures[0].count, Some(3));
        assert!(q.failures[0].measured.is_none());
    }

    /// A valid mesh (the base case) has no failures and stays valid. Real
    /// output.
    #[test]
    fn checkmesh_failure_detail_valid_mesh_has_no_failures() {
        let out = concat!(
            "Checking geometry...\n",
            "    Mesh non-orthogonality Max: 0 average: 0\n",
            "    Non-orthogonality check OK.\n",
            "    Face pyramids OK.\n",
            "    Max skewness = 3.88578e-16 OK.\n\n",
            "Mesh OK.\n\nEnd\n",
        );
        let q = parse_check_mesh(out);
        assert!(q.valid);
        assert!(q.failures.is_empty());
    }

    /// An unnamed `***` check from a future OpenFOAM is kept as `Other` with
    /// its line verbatim, so no failure is silently dropped.
    #[test]
    fn checkmesh_failure_detail_unknown_check_is_kept() {
        let out = " ***Some brand new check added by a later OpenFOAM, number of cells 3\n\nFailed 1 mesh checks.\n\nEnd\n";
        let q = parse_check_mesh(out);
        assert!(!q.valid);
        assert_eq!(q.failures.len(), 1);
        assert_eq!(q.failures[0].check, MeshCheck::Other);
        assert_eq!(
            q.failures[0].line,
            "***Some brand new check added by a later OpenFOAM, number of cells 3"
        );
        // The report still surfaces it (via the verbatim line) and the Log.
        let report = q.failure_report();
        assert!(report.contains("brand new check"), "{report}");
        assert!(report.contains("in the Log"), "{report}");
    }

    /// A zero-or-negative face area failure is named with its measured
    /// minimum area and the limit it broke (#219).
    #[test]
    fn checkmesh_failure_detail_zero_face_area() {
        let out = " ***Zero or negative face area detected.  Minimum area: 0\n\nFailed 1 mesh checks.\n\nEnd\n";
        let q = parse_check_mesh(out);
        assert!(!q.valid);
        assert_eq!(q.failures.len(), 1);
        assert_eq!(q.failures[0].check, MeshCheck::ZeroFaceArea);
        assert_eq!(q.failures[0].measured, Some(0.0));
        assert_eq!(q.failures[0].limit, Some(0.0), "area must be positive");
        let report = q.failure_report();
        assert!(report.contains("zero or negative face area"), "{report}");
        assert!(report.contains("in the Log"), "{report}");
    }

    /// When nothing structured was parsed but an error was recorded, the
    /// report still points at the Log instead of a bare generic line.
    #[test]
    fn checkmesh_failure_report_falls_back_and_points_at_log() {
        let out = "ERROR: non-orthogonality error exceeds limit\nMesh is invalid.\n";
        let q = parse_check_mesh(out);
        assert!(!q.valid);
        assert!(q.failures.is_empty());
        let report = q.failure_report();
        assert!(
            report.contains("non-orthogonality error exceeds limit"),
            "{report}"
        );
        assert!(report.contains("in the Log"), "{report}");
    }

    #[test]
    fn parse_residuals_reads_block_format() {
        let out = "Solving for Ux...\nUx\n{\n    convergence-type   fixedNumber,\n    initial-residual   1.234e-03,\n    final-residual     4.56e-08,\n    nNonOrthogonalResiduals 0,\n}\npy\n{\n    initial-residual   5.0e-02,\n    final-residual     1.0e-06,\n}\n";
        let r = parse_residuals(out);
        assert_eq!(r.len(), 2, "expected two field blocks");
        assert_eq!(r[0].field, "Ux");
        assert!((r[0].final_residual.unwrap() - 4.56e-08).abs() < 1e-15);
        assert!((r[0].initial_residual.unwrap() - 1.234e-03).abs() < 1e-9);
        assert_eq!(r[1].field, "py");
        assert!((r[1].final_residual.unwrap() - 1.0e-06).abs() < 1e-13);
    }

    #[test]
    fn parse_residuals_detects_nan() {
        let out = "Ux\n{\n    initial-residual   1.0,\n    final-residual nan,\n}\n";
        let r = parse_residuals(out);
        assert_eq!(r.len(), 1);
        assert!(r[0].is_nan(), "nan final-residual must be flagged");
    }

    #[test]
    fn parse_residuals_ignores_foamfile_version_line() {
        // The `version 2.0` FoamFile header must not be parsed as a field block.
        let out = "FoamFile {\n    version     2.0;\n}\nU\n{\n    final-residual 1e-06,\n}\n";
        let r = parse_residuals(out);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].field, "U");
    }

    #[test]
    fn contains_nan_diagnostic_catches_free_form_line() {
        assert!(
            contains_nan_diagnostic("Floating point error: Final residual = nan"),
            "free-form NaN diagnostic must be detected"
        );
    }

    #[test]
    fn contains_nan_diagnostic_ignores_non_residual_and_substrings() {
        // A line without "residual" is ignored.
        assert!(!contains_nan_diagnostic(
            "Floating point error: division by zero"
        ));
        // "nan" embedded in a larger token (canonical, nanoseconds) is ignored.
        assert!(!contains_nan_diagnostic(
            "canonical field nanoseconds parsed"
        ));
        // A finite residual line is not a divergence.
        assert!(!contains_nan_diagnostic("Final residual = 1.0e-08"));
    }

    #[test]
    fn combined_stream_separates_streams_with_newline() {
        // A stdout line lacking a trailing newline must not merge with the
        // first stderr line and corrupt line-oriented parsing.
        let output = std::process::Output {
            status: std::process::ExitStatus::default(),
            stdout: b"Ux\n{\n    final-residual 1e-08".to_vec(),
            stderr: b"note: trailing diagnostic".to_vec(),
        };
        let joined = combined_stream(&output);
        assert!(
            joined.contains("final-residual 1e-08\n"),
            "stdout line must remain intact before the join newline: {joined:?}"
        );
        assert!(joined.contains("note: trailing diagnostic"));
    }

    // --- run_solver integration: stderr handling + missing-residual contract ---

    // Write an executable fake "solver" shell script that emits the given body
    // to stdout and/or stderr and exits with the given code.
    #[cfg(unix)]
    fn write_fake_solver(
        dir: &std::path::Path,
        name: &str,
        stdout: &str,
        stderr: &str,
        exit_code: i32,
    ) -> std::path::PathBuf {
        let path = dir.join(name);
        let body = format!(
            "#!/bin/sh\nprintf '%s' {q}{stdout}{q}\nprintf '%s' {q}{stderr}{q} >&2\nexit {code}\n",
            q = "'",
            code = exit_code,
        );
        crate::test_scripts::write(&path, body);
        path
    }

    const VALID_RESIDUALS: &str =
        "Ux\n{\n    initial-residual 1.0,\n    final-residual 4.5e-08,\n}\n";

    // Unique temp dir per call: nanosecond clock + an atomic counter. This
    // guarantees no collision across parallel tasks or across repeated test
    // invocations (where the OS may reuse the PID).
    static UNIQUE_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    /// Private, per-process root for test fixtures.
    ///
    /// Keep executable fixtures under the build tree rather than shared temporary
    /// storage, isolating them from unrelated concurrent temporary-file activity.
    fn private_test_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("fluidcraft-test-tmp")
    }

    fn unique_solver_dir(tag: &str) -> std::path::PathBuf {
        use std::sync::atomic::Ordering;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = UNIQUE_COUNTER.fetch_add(1, Ordering::Relaxed);
        // A fully isolated top-level directory per fixture. Keeping each fixture
        // in its own directory (rather than sharing a `proc-<pid>` parent) means
        // one test's `remove_dir_all` cleanup can never race another parallel
        // test's exec of a sibling file in the same directory tree.
        // Named like a user's folder (a space and an apostrophe), as every
        // test folder is (src/test_dirs.rs).
        private_test_root().join(format!(
            "{}{}-{}-{}",
            crate::test_dirs::PREFIX,
            tag,
            nanos,
            n
        ))
    }

    /// A directory created for a test, removed on drop — even if the test panics.
    ///
    /// Keeping fixtures in the private per-process root (see `private_test_root`)
    /// isolates them from other processes' I/O, and the `Drop` cleanup guarantees
    /// no stale executable is left behind to trip `ETXTBSY` on a later run,
    /// regardless of whether the test passed or failed.
    struct SolverTempDir {
        path: std::path::PathBuf,
    }

    impl SolverTempDir {
        fn new(tag: &str) -> Self {
            let path = unique_solver_dir(tag);
            // Clear any residue from a killed prior run before (re)creating.
            let _ = std::fs::remove_dir_all(&path);
            let _ = std::fs::create_dir_all(&path);
            Self { path }
        }

        fn path(&self) -> &std::path::Path {
            &self.path
        }
    }

    impl Drop for SolverTempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn run_solver_accepts_clean_residuals() {
        let tmp = SolverTempDir::new("ok");
        let solver = write_fake_solver(tmp.path(), "ok-solver.sh", VALID_RESIDUALS, "", 0);

        let res = run_solver(tmp.path(), &solver.to_string_lossy()).await;
        assert!(res.is_ok(), "clean residuals should succeed: {res:?}");
        let report = res.unwrap();
        assert_eq!(report.residuals.len(), 1);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn run_solver_fails_on_stderr_nan() {
        // Regression for the ignored-stderr gap: a NaN diagnostic on stderr must
        // still be detected as divergence even with a clean (exit 0) stdout.
        let tmp = SolverTempDir::new("stderr-nan");
        let solver = write_fake_solver(
            tmp.path(),
            "nan-solver.sh",
            "",
            "Floating point error: Final residual = nan",
            0,
        );

        let res = run_solver(tmp.path(), &solver.to_string_lossy()).await;
        assert!(
            res.is_err(),
            "stderr NaN must be detected as divergence: {res:?}"
        );
        let err = res.unwrap_err();
        assert!(
            err.to_string().contains("NaN"),
            "must be a divergence (NaN) error, not the missing-residual gate: {err:?}"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn run_solver_fails_on_valid_stdout_with_stderr_nan_diagnostic() {
        // Decisive fail-open trace (static-inspection gap):
        // valid residuals on stdout plus a free-form NaN diagnostic on stderr.
        // The diagnostic sits outside a recognized block, so it must be caught
        // by the free-form NaN scan, not merely by the missing-residual gate.
        let tmp = SolverTempDir::new("both");
        let solver = write_fake_solver(
            tmp.path(),
            "both-solver.sh",
            VALID_RESIDUALS,
            "Floating point error: Final residual = nan",
            0,
        );

        let res = run_solver(tmp.path(), &solver.to_string_lossy()).await;
        assert!(
            res.is_err(),
            "stderr NaN diagnostic must fail even with valid stdout: {res:?}"
        );
        let err = res.unwrap_err();
        assert!(
            err.to_string().contains("NaN"),
            "must be a divergence (NaN) error: {err:?}"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn run_solver_fails_on_missing_residuals() {
        // Missing-residual error contract: a clean exit with no parseable
        // residuals is a failure, not a silent success.
        let tmp = SolverTempDir::new("missing");
        let solver = write_fake_solver(tmp.path(), "empty-solver.sh", "", "", 0);

        let res = run_solver(tmp.path(), &solver.to_string_lossy()).await;
        assert!(
            res.is_err(),
            "clean exit with no residuals must fail: {res:?}"
        );
        let err = res.unwrap_err();
        assert!(
            err.to_string().contains("no parseable residuals"),
            "must be the missing-residual error: {err:?}"
        );
    }

    // The parallel path must actually launch the MPI launcher with `-np N` so
    // the requested number of ranks is created. `-parallel` alone only puts the
    // solver in parallel mode; the launcher spawns the processes. This test pins
    // the exact argv without needing an MPI installation (audit ISSUE-10).
    #[test]
    fn mpi_argv_launches_requested_ranks() {
        let argv = mpi_argv("pimpleFoam", &["-case", "myCase", "-parallel"], 4);
        assert_eq!(
            argv,
            vec![
                "mpirun".to_string(),
                "-np".to_string(),
                "4".to_string(),
                "pimpleFoam".to_string(),
                "-case".to_string(),
                "myCase".to_string(),
                "-parallel".to_string(),
            ]
        );
    }

    #[test]
    fn mpi_argv_rejects_zero_ranks_via_caller_guard() {
        // solve_parallel rejects num_domains == 0 before ever building argv, so
        // the launcher is never invoked with an invalid rank count. The guard
        // owns this invariant through num_domains_is_valid.
        assert!(!num_domains_is_valid(0), "zero is not a valid rank count");
        assert!(num_domains_is_valid(1), "one rank is valid");
        assert!(num_domains_is_valid(8), "eight ranks are valid");
    }

    // The parallel path must reconstruct every saved time, not just the latest
    // (#291): a serial solve writes every saved time to the case root, so the
    // parallel path must leave the same history behind or the app's saved
    // times and Animate see only the last one. This pins the exact argv
    // without needing OpenFOAM.
    #[test]
    fn reconstruct_argv_covers_the_full_time_history() {
        let argv = reconstruct_argv("/cases/My Study/Scenario 1");
        assert_eq!(
            argv,
            vec![
                "-case".to_string(),
                "/cases/My Study/Scenario 1".to_string()
            ]
        );
        assert!(
            !argv.iter().any(|a| a == "-latestTime" || a == "-time"),
            "reconstruction must not restrict the times: {argv:?}"
        );
    }

    // --- CFD acceptance-gate correctness (audit ISSUE-11) ----------------
    // The convergence gate is the numerical contract the CLI reports against,
    // so it needs direct coverage beyond residual *parsing*.

    fn rr(entries: Vec<ResidualEntry>) -> RunResult {
        RunResult { residuals: entries }
    }

    fn field(field: &str, initial: Option<f64>, final_residual: Option<f64>) -> ResidualEntry {
        ResidualEntry {
            field: field.to_string(),
            initial_residual: initial,
            final_residual,
        }
    }

    #[test]
    fn converged_true_when_all_fields_below_threshold() {
        let r = rr(vec![
            field("p", Some(1.0), Some(1e-8)),
            field("Ux", Some(0.5), Some(2e-7)),
            field("Uy", Some(0.5), Some(9.9e-7)),
        ]);
        assert!(
            r.converged(1e-6),
            "every field below 1e-6 must report converged"
        );
    }

    #[test]
    fn converged_false_when_any_field_exceeds_threshold() {
        let r = rr(vec![
            field("p", Some(1.0), Some(1e-8)),
            field("Ux", Some(0.5), Some(5e-4)), // above 1e-6
        ]);
        assert!(
            !r.converged(1e-6),
            "one field above threshold must not report converged"
        );
    }

    #[test]
    fn converged_false_on_nan_residual() {
        // A NaN residual is a diverged solve and can never be converged.
        let r = rr(vec![
            field("p", Some(1.0), Some(1e-8)),
            field("Ux", Some(f64::NAN), Some(f64::NAN)),
        ]);
        assert!(!r.converged(1e-6), "NaN residual must not report converged");
    }

    #[test]
    fn converged_false_when_final_residual_unparseable() {
        // A field with no parsed final-residual means convergence could not be
        // verified, so the run is NOT converged (not a silent success).
        let r = rr(vec![
            field("p", Some(1.0), Some(1e-8)),
            field("Ux", Some(0.5), None),
        ]);
        assert!(
            !r.converged(1e-6),
            "missing final-residual must not report converged"
        );
    }

    #[test]
    fn converged_false_when_empty() {
        assert!(!rr(vec![]).converged(1e-6), "empty result is not converged");
    }

    #[test]
    fn converged_boundary_inclusive_at_threshold() {
        // `final_residual <= threshold` is inclusive: a field exactly at the
        // threshold counts as converged.
        let r = rr(vec![field("p", Some(1.0), Some(1e-6))]);
        assert!(r.converged(1e-6), "threshold is inclusive");
    }

    #[test]
    fn max_final_residual_returns_largest_final() {
        let r = rr(vec![
            field("p", Some(1.0), Some(1e-8)),
            field("Ux", Some(0.5), Some(5e-4)),
            field("Uy", Some(0.5), Some(2e-7)),
        ]);
        assert_eq!(r.max_final_residual(), Some(5e-4));
    }

    #[test]
    fn max_final_residual_none_when_all_missing() {
        let r = rr(vec![
            field("p", Some(1.0), None),
            field("Ux", Some(0.5), None),
        ]);
        assert_eq!(r.max_final_residual(), None);
    }
}

#[cfg(test)]
mod foundation14_tests {
    use super::*;
    #[test]
    fn foundation_banner_is_not_dictionary_version() {
        assert_eq!(
            parse_openfoam_version("Using: OpenFOAM-14 (see https://openfoam.org)"),
            Some("14".into())
        );
        assert_eq!(parse_openfoam_version("version 2.0;"), None);
    }
    #[test]
    fn standard_solver_lines_are_parsed() {
        let r = parse_residuals("smoothSolver: Solving for Ux, Initial residual = 0.1, Final residual = 1e-8, No Iterations 2");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].field, "Ux");
        assert_eq!(r[0].final_residual, Some(1e-8));
        assert!(
            parse_residuals("Solving for Ux, Initial residual = broken, Final residual = 0")
                .is_empty()
        );
    }
    #[test]
    fn standard_nonfinite_residual_is_retained_for_rejection() {
        let r = parse_residuals(
            "PCG: Solving for p, Initial residual = 1, Final residual = nan, No Iterations 1",
        );
        assert!(r[0].is_nan());
    }
    #[test]
    fn generated_decomposition_uses_foundation_keys() {
        assert!(DECOMPOSE_DICT.contains("object decomposeParDict;"));
        assert!(DECOMPOSE_DICT.contains("numberOfSubdomains 2;"));
        assert!(!DECOMPOSE_DICT.contains("nDomains"));
    }
}

#[cfg(test)]
mod surface_name_tests {
    use super::imported_surface_name;
    use std::path::Path;

    #[test]
    fn keeps_simple_surface_names_and_avoids_patch_collisions() {
        for name in [
            "washer",
            "Part_02",
            "importedSurface",
            "regional",
            "Region_wake",
        ] {
            assert_eq!(
                imported_surface_name(Path::new(&format!("{name}.step"))),
                name
            );
        }
        for name in [
            "pump housing",
            "inlet",
            "outlet",
            "lowerWall",
            "upperWall",
            "sideWalls",
            "xMin",
            "xMax",
            "yMin",
            "yMax",
            "zMin",
            "zMax",
            "1part",
            "part-name",
            "a.b",
            "café",
            "a;bad",
            "a{bad}",
            "region",
            "region_wake",
            "region_inside",
        ] {
            assert_eq!(
                imported_surface_name(Path::new(&format!("{name}.step"))),
                "importedSurface"
            );
        }
    }
    #[tokio::test]
    async fn version_fallback_propagates_cancellation_and_cleanup_failure() {
        for incomplete in [false, true] {
            let mut calls = 0;
            let error = super::openfoam_version_with(|argv| {
                calls += 1;
                let result = if calls < 4 {
                    Err(std::io::Error::from(std::io::ErrorKind::NotFound).into())
                } else {
                    assert_eq!(argv, ["which", "blockMesh"]);
                    if incomplete {
                        Err(crate::cancellation::CleanupIncomplete("fixture".into()).into())
                    } else {
                        Err(crate::cancellation::Cancelled.into())
                    }
                };
                std::future::ready(result)
            })
            .await
            .unwrap_err();
            assert_eq!(calls, 4);
            if incomplete {
                assert!(error
                    .downcast_ref::<crate::cancellation::CleanupIncomplete>()
                    .is_some());
            } else {
                assert!(error
                    .downcast_ref::<crate::cancellation::Cancelled>()
                    .is_some());
            }
        }
    }
}
