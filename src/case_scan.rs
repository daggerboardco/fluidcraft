//! What a case would make OpenFOAM do beyond reading its own files, found
//! before meshing or solving it (#118, #119), without running anything.
//!
//! - **Code**: OpenFOAM compiles and runs code written in case files
//!   (`#codeStream`, `#calc`, `#{ … #}` blocks, `coded…` types), runs shell
//!   commands (`systemCall`) and loads shared libraries (`libs`).
//! - **Outside the case folder**: `#include` and file names that lead out of
//!   the case folder, and links inside it that point out of it.
//!
//! The scan reads the files a run reads: `system`, `constant` (not the mesh
//! points and faces, nor surfaces), the `0` folder and the latest time
//! folder, also inside `processor*` folders. Files at the top of the case
//! (`Allrun` scripts, which Fluidcraft never runs) and `*.orig` copies are
//! not read by a run and not scanned. Links are never followed. Fluidcraft's
//! own cases contain neither: `#includeEtc` of an installation file
//! (`caseDicts/…`) and `#includeFunc` are not findings, and [`decide`] lets
//! `libs` load the OpenFOAM installation's own libraries.
use std::path::{Component, Path, PathBuf};

/// Most files read in one scan.
const MAX_FILES: usize = 20_000;
/// Largest file read; a larger one is listed as not checked.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Most findings of each kind kept.
const MAX_LISTED: usize = 200;
/// Deepest folder walked below the case folder.
const MAX_DEPTH: usize = 8;
/// Longest snippet kept, in characters.
const SNIPPET: usize = 160;

/// One piece of code a case file holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    /// The file, relative to the case folder.
    pub file: PathBuf,
    /// 1-based line.
    pub line: usize,
    /// What it does, in plain words.
    pub what: String,
    /// The line as written (trimmed, shortened).
    pub snippet: String,
    /// For `libs`: the libraries named on its line. Empty when they can't
    /// all be read there (a list over several lines): then it always asks.
    pub libraries: Vec<String>,
}

/// One reference that leads out of the case folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outside {
    /// The file (or link), relative to the case folder.
    pub file: PathBuf,
    /// 1-based line; 0 for a link.
    pub line: usize,
    /// The path as written ("../shared/U", "$HOME/x", the link's target).
    pub target: String,
    /// Where it leads, when that can be told without guessing: an absolute
    /// path, made from the file's folder and `$FOAM_CASE`. `None` for a path
    /// through another variable or `~`.
    pub resolved: Option<PathBuf>,
}

/// What [`scan`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    pub code: Vec<Code>,
    pub outside: Vec<Outside>,
    /// Files not checked, with why (too large, unreadable, past the limits).
    pub unchecked: Vec<(PathBuf, String)>,
}

impl Scan {
    /// Nothing to ask about: no code, nothing outside, every file checked.
    pub fn is_clean(&self) -> bool {
        self.code.is_empty() && self.outside.is_empty() && self.unchecked.is_empty()
    }
}

/// Scan the case folder `case`. Fails only when `case` is not a folder.
pub fn scan(case: &Path) -> std::io::Result<Scan> {
    let meta = std::fs::symlink_metadata(case)?;
    if !meta.is_dir() {
        return Err(std::io::Error::other(format!(
            "{} is not a folder",
            case.display()
        )));
    }
    let mut out = Scan::default();
    let mut files = Vec::new();
    collect(case, case, 0, &mut files, &mut out);
    files.sort();
    for (index, file) in files.iter().enumerate() {
        let relative = file.strip_prefix(case).unwrap_or(file).to_path_buf();
        if index >= MAX_FILES {
            out.unchecked
                .push((relative, "more files than one check reads".into()));
            continue;
        }
        match read(file) {
            Ok(text) => scan_text(case, &relative, &text, &mut out),
            Err(why) => out.unchecked.push((relative, why)),
        }
    }
    out.code.truncate(MAX_LISTED);
    out.outside.truncate(MAX_LISTED);
    out.unchecked.truncate(MAX_LISTED);
    Ok(out)
}

fn read(file: &Path) -> Result<String, String> {
    use std::io::Read;
    let meta = std::fs::symlink_metadata(file).map_err(|e| e.to_string())?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(format!(
            "larger than {} MiB",
            MAX_FILE_BYTES / (1024 * 1024)
        ));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .and_then(|f| f.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    // Binary field files are read as text: directives are plain ASCII.
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Whether a folder name is a time (`0`, `0.5`, `1e-05`).
fn is_time(name: &str) -> bool {
    !name.is_empty() && name.parse::<f64>().is_ok_and(f64::is_finite)
}

/// The files of `dir` a run reads, links listed as findings, not followed.
fn collect(case: &Path, dir: &Path, depth: usize, files: &mut Vec<PathBuf>, out: &mut Scan) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        let relative = dir.strip_prefix(case).unwrap_or(dir).to_path_buf();
        out.unchecked
            .push((relative, "the folder could not be read".into()));
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    // A case root (the case or a processor folder): only its latest time,
    // and 0 and 0.orig, are read by a run.
    let root = dir == case
        || dir
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("processor"))
            && dir.parent() == Some(case);
    let latest = root
        .then(|| {
            entries
                .iter()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let time: f64 = name.parse().ok()?;
                    time.is_finite().then_some((time, name))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, name)| name)
        })
        .flatten();
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let relative = path.strip_prefix(case).unwrap_or(&path).to_path_buf();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            link(case, &path, relative, out);
            continue;
        }
        if kind.is_dir() {
            if depth + 1 > MAX_DEPTH {
                out.unchecked
                    .push((relative, "deeper than one check reads".into()));
                continue;
            }
            let wanted = if root {
                match name.as_str() {
                    "system" | "constant" | "0" => true,
                    _ if name.starts_with("processor") && dir == case => true,
                    _ if is_time(&name) => latest.as_deref() == Some(name.as_str()),
                    // postProcessing, VTK, dynamicCode and anything else a run
                    // writes but does not read.
                    _ => false,
                }
            } else {
                // Surfaces and edge meshes are geometry, not dictionaries.
                !matches!(
                    name.as_str(),
                    "triSurface" | "extendedFeatureEdgeMesh" | "geometry"
                )
            };
            if wanted {
                collect(case, &path, depth + 1, files, out);
            }
            continue;
        }
        // Top-level files (Allrun, README) and saved copies are not read
        // by a run.
        if !kind.is_file()
            || root
            || name.starts_with('.')
            || name.starts_with("log.")
            || name.ends_with(".orig")
        {
            continue;
        }
        // The mesh's points, faces and cells are numbers: only `boundary`
        // (patch types) is a dictionary there.
        if dir.ends_with("polyMesh") && name != "boundary" {
            continue;
        }
        files.push(path);
    }
}

/// A link inside the case: a finding when it points out of the case folder.
fn link(case: &Path, path: &Path, relative: PathBuf, out: &mut Scan) {
    let Ok(target) = std::fs::read_link(path) else {
        out.unchecked
            .push((relative, "the link could not be read".into()));
        return;
    };
    let base = path.parent().unwrap_or(case);
    let resolved = normalize(&base.join(&target));
    if !resolved.starts_with(normalize(case)) {
        out.outside.push(Outside {
            file: relative,
            line: 0,
            target: target.to_string_lossy().into_owned(),
            resolved: Some(resolved),
        });
    }
}

/// `path` with `.` and `..` worked out as written, links not followed.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// One file's text: comments removed, then each line checked.
fn scan_text(case: &Path, file: &Path, text: &str, out: &mut Scan) {
    let mut in_comment = false;
    let mut in_code = false;
    for (index, raw) in text.lines().enumerate() {
        let line = strip_comments(raw, &mut in_comment);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let number = index + 1;
        let snippet = || {
            let mut s: String = raw.trim().chars().take(SNIPPET).collect();
            if raw.trim().chars().count() > SNIPPET {
                s.push('…');
            }
            s
        };
        let mut code = |what: String, libraries: Vec<String>| {
            out.code.push(Code {
                file: file.to_path_buf(),
                line: number,
                what,
                snippet: snippet(),
                libraries,
            })
        };
        if in_code {
            // Inside a #{ … #} block: C++, not dictionary entries.
            if trimmed.contains("#}") {
                in_code = false;
            }
            continue;
        }
        if contains_word(trimmed, "#codeStream") {
            code(
                "#codeStream: compiles and runs the code in the entry while the file is read"
                    .into(),
                Vec::new(),
            );
        }
        if contains_word(trimmed, "#calc") {
            code(
                "#calc: compiles and runs the calculation as code while the file is read".into(),
                Vec::new(),
            );
        }
        if let Some(at) = trimmed.find("#{") {
            code(
                "A code block (#{ … #}): compiled and run by OpenFOAM".into(),
                Vec::new(),
            );
            in_code = !trimmed[at + 2..].contains("#}");
        }
        let tokens: Vec<&str> = trimmed
            .split(|c: char| c.is_whitespace() || c == ';')
            .filter(|t| !t.is_empty())
            .collect();
        for pair in tokens.windows(2) {
            if pair[0] == "type" {
                let kind = pair[1].trim_matches('"');
                if kind.starts_with("coded") {
                    code(
                        format!("type {kind}: compiles and runs the code written in its entries"),
                        Vec::new(),
                    );
                } else if kind == "systemCall" {
                    code("type systemCall: runs shell commands".into(), Vec::new());
                }
            }
        }
        if tokens
            .first()
            .is_some_and(|t| *t == "libs" || t.starts_with("libs(") || t.starts_with("libs["))
        {
            // The whole list on this line, or it can't be told what loads.
            let complete = trimmed.contains(')') || trimmed.contains(']');
            let libraries = if complete {
                quoted(trimmed).iter().map(|l| (*l).to_owned()).collect()
            } else {
                Vec::new()
            };
            code(
                "libs: loads shared libraries, which run compiled code".into(),
                libraries,
            );
        }
        outside_refs(case, file, number, trimmed, out);
    }
}

/// Removes `//` and `/* … */` comments outside quoted strings.
fn strip_comments(line: &str, in_comment: &mut bool) -> String {
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        if *in_comment {
            if c == '*' && chars.peek() == Some(&'/') {
                chars.next();
                *in_comment = false;
            }
            continue;
        }
        if c == '"' {
            quoted = !quoted;
        } else if !quoted && c == '/' {
            match chars.peek() {
                Some('/') => break,
                Some('*') => {
                    chars.next();
                    *in_comment = true;
                    continue;
                }
                _ => {}
            }
        }
        out.push(c);
    }
    out
}

/// `word` in `text`, not followed by a letter or digit (`#calc` but not
/// `#calcX`).
fn contains_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        !text[at + word.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// The quoted strings of a line.
fn quoted(line: &str) -> Vec<&str> {
    line.split('"').skip(1).step_by(2).collect()
}

/// `#include` targets and quoted file names that lead out of the case.
fn outside_refs(case: &Path, file: &Path, line: usize, text: &str, out: &mut Scan) {
    let directive = text.split_whitespace().next().unwrap_or("");
    let strings = quoted(text);
    let mut report = |target: &str, resolved: Option<PathBuf>| {
        out.outside.push(Outside {
            file: file.to_path_buf(),
            line,
            target: target.to_owned(),
            resolved,
        })
    };
    match directive {
        // An installation file (caseDicts/…) or a function object by name.
        "#includeEtc" | "#includeFunc" | "#includeModel" => {
            for target in strings {
                if target.starts_with('/') || target.starts_with('~') || has_parent(target) {
                    report(target, None);
                }
            }
            return;
        }
        "#include" | "#includeIfPresent" | "#sinclude" => {
            // An unquoted target is still a target.
            let target = strings.first().copied().or_else(|| {
                text.split_whitespace()
                    .nth(1)
                    .map(|t| t.trim_end_matches(';'))
            });
            if let Some(target) = target {
                if let Some(resolved) = leaves(case, file, target) {
                    report(target, resolved);
                }
            }
            return;
        }
        _ => {}
    }
    for target in strings {
        // Only what looks like a path: names, words and expressions are not.
        let pathlike = target.contains('/') || target.starts_with('~');
        if pathlike {
            if let Some(resolved) = leaves(case, file, target) {
                report(target, resolved);
            }
        }
    }
}

fn has_parent(path: &str) -> bool {
    path.split('/').any(|part| part == "..")
}

/// Whether `target`, written in `file`, leads out of the case: `None` when
/// it stays inside; `Some(resolved)` when it leaves (`Some(None)` when where
/// it leads can't be told, as with `~` or another variable).
fn leaves(case: &Path, file: &Path, target: &str) -> Option<Option<PathBuf>> {
    let case = normalize(case);
    let path = if let Some(rest) = target
        .strip_prefix("$FOAM_CASE")
        .or_else(|| target.strip_prefix("${FOAM_CASE}"))
        .or_else(|| target.strip_prefix("<case>"))
    {
        case.join(rest.trim_start_matches('/'))
    } else if target.starts_with('$') || target.starts_with('~') || target.starts_with('<') {
        return Some(None);
    } else if target.starts_with('/') {
        PathBuf::from(target)
    } else {
        // Relative to the folder of the file it is written in.
        let folder = file.parent().unwrap_or(Path::new(""));
        case.join(folder).join(target)
    };
    let resolved = normalize(&path);
    (!resolved.starts_with(&case)).then_some(Some(resolved))
}

/// How a case's code is treated (Preferences → Security, Run code in cases).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodePolicy {
    /// Show the code and its file, and run only when the user allows it.
    #[default]
    Ask,
    /// Run code in cases created on this computer; ask for any other.
    AllowCreated,
    /// Run code in cases created on this computer and in signed cases
    /// (#120). An unsigned case from elsewhere still asks.
    Always,
}

/// How references out of the case folder are treated (Preferences →
/// Security, Case files outside this case folder).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutsidePolicy {
    Allow,
    /// Ask, unless every reference is inside an allowed folder.
    #[default]
    Ask,
    /// Only references inside the allowed folders; refuse any other.
    AllowedFolders,
}

/// What to do before running a scanned case.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Decision {
    /// Code to show the user before it may run.
    pub ask_code: Vec<Code>,
    /// References out of the case to show the user before it may run.
    pub ask_outside: Vec<Outside>,
    /// References refused outright (only allowed folders).
    pub refused: Vec<Outside>,
    /// Files that could not be checked, shown with the question.
    pub unchecked: Vec<(PathBuf, String)>,
}

impl Decision {
    pub fn run(&self) -> bool {
        self.ask_code.is_empty()
            && self.ask_outside.is_empty()
            && self.refused.is_empty()
            && self.unchecked.is_empty()
    }
    pub fn ask(&self) -> bool {
        self.refused.is_empty() && !self.run()
    }
}

/// Whether `outside` leads into one of `allowed` (absolute folders).
fn allowed_by(outside: &Outside, allowed: &[PathBuf]) -> bool {
    outside.resolved.as_ref().is_some_and(|resolved| {
        allowed
            .iter()
            .any(|folder| folder.is_absolute() && resolved.starts_with(normalize(folder)))
    })
}

/// Where a case came from, as far as Fluidcraft can tell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Origin {
    /// New case made it on this computer.
    pub created: bool,
    /// Its signature verifies (#120).
    pub signed: bool,
}

/// What `scan` means under the settings. Files not checked are asked about
/// whenever code is, since they could hold code. An unsigned case from
/// elsewhere always asks about its code.
pub fn decide(
    scan: &Scan,
    code: CodePolicy,
    outside: OutsidePolicy,
    allowed: &[PathBuf],
    origin: Origin,
    installed: &std::collections::BTreeSet<String>,
) -> Decision {
    let code_runs = match code {
        CodePolicy::Always => origin.created || origin.signed,
        CodePolicy::AllowCreated => origin.created,
        CodePolicy::Ask => false,
    };
    let mut decision = Decision::default();
    if !code_runs {
        // `libs` naming only the OpenFOAM installation's own libraries loads
        // nothing that came with the case.
        decision.ask_code = scan
            .code
            .iter()
            .filter(|c| {
                c.libraries.is_empty()
                    || !c
                        .libraries
                        .iter()
                        .all(|l| installed.contains(&library_name(l)))
            })
            .cloned()
            .collect();
        decision.unchecked = scan.unchecked.clone();
    }
    for reference in &scan.outside {
        match outside {
            OutsidePolicy::Allow => {}
            _ if allowed_by(reference, allowed) => {}
            OutsidePolicy::Ask => decision.ask_outside.push(reference.clone()),
            OutsidePolicy::AllowedFolders => decision.refused.push(reference.clone()),
        }
    }
    decision
}

/// A library's name without folder, `lib` prefix and `.so` suffix, as
/// OpenFOAM accepts it either way: "libfoo.so" and "foo" are both "foo".
pub fn library_name(library: &str) -> String {
    let file = library.rsplit('/').next().unwrap_or(library);
    let file = file.strip_suffix(".so").unwrap_or(file);
    file.strip_prefix("lib").unwrap_or(file).to_owned()
}

/// The libraries an OpenFOAM installation ships: every `*.so` under
/// `<root>/platforms/*/lib`, at most two folders deep, named by
/// [`library_name`]. Links are not followed.
pub fn installed_libraries(root: &Path) -> std::collections::BTreeSet<String> {
    let mut names = std::collections::BTreeSet::new();
    let Ok(platforms) = std::fs::read_dir(root.join("platforms")) else {
        return names;
    };
    let mut stack: Vec<(PathBuf, usize)> = platforms
        .flatten()
        .take(64)
        .map(|p| (p.path().join("lib"), 0))
        .collect();
    let mut read = 0;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            read += 1;
            if read > 50_000 {
                return names;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_dir() && depth < 2 {
                stack.push((entry.path(), depth + 1));
            } else if (kind.is_file() || kind.is_symlink()) && name.ends_with(".so") {
                names.insert(library_name(&name));
            }
        }
    }
    names
}

/// The folder "Always allow" adds for a reference: the folder it leads into
/// (a link to a folder: that folder).
pub fn folder_to_allow(outside: &Outside) -> Option<PathBuf> {
    let resolved = outside.resolved.as_ref()?;
    if std::fs::symlink_metadata(resolved).is_ok_and(|m| m.is_dir()) {
        Some(resolved.clone())
    } else {
        resolved.parent().map(Path::to_path_buf)
    }
}

#[cfg(test)]
#[path = "case_scan_tests.rs"]
mod tests;
