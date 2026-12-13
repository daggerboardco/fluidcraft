//! What a case would make OpenFOAM do beyond reading its own files, found
//! before meshing or solving it (#118, #119), without running anything.
//!
//! - **Code**: OpenFOAM compiles and runs code written in case files
//!   (`#codeStream`, `#calc`, `#{ … #}` blocks, `code…` entries, `coded…`
//!   types), runs shell commands (`systemCall`) and loads shared libraries
//!   (`libs`). Any directive not known to be harmless, any `type` or `libs`
//!   set through a macro, and any pattern keyword that could stand for them
//!   counts as code too: the check asks rather than guesses.
//! - **Outside the case folder**: `#include`s and file names that lead out
//!   of the case folder, and links.
//! - **Compiled code from an earlier run** (`dynamicCode`): OpenFOAM reuses
//!   it instead of compiling the source it would show, so it is refused
//!   unless the case's code may run without asking anyway.
//!
//! Every file in the case is read (top level, hidden files, copies, every
//! time folder, the mesh, `postProcessing`, surfaces), with OpenFOAM's own
//! tokenizer rules ([`lexer`]). Three kinds are read only when a case file
//! `#include`s them, since OpenFOAM reads them as nothing else: `log.*`
//! files, scripts (`#!` first, such as `Allrun`) and binary geometry or
//! pictures (`.stl`, `.obj`, `.vtk`, … holding a zero byte). Compressed files (`.gz`, which OpenFOAM reads in place of
//! the plain one) are read uncompressed. Links are never followed: each one
//! counts as a file not checked, and as outside the case when it points out.
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

#[path = "case_scan_lexer.rs"]
pub mod lexer;
use lexer::{Lexer, Tok, Token};

/// Most files read in one scan.
const MAX_FILES: usize = 100_000;
/// Largest file read; a larger one is listed as not checked.
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
/// Most bytes read in one scan; files past it are listed as not checked.
const MAX_TOTAL_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// Most findings of each kind kept.
const MAX_LISTED: usize = 200;
/// Deepest folder walked below the case folder.
const MAX_DEPTH: usize = 16;
/// Longest snippet kept, in characters.
const SNIPPET: usize = 160;

/// Directives that only read, merge or remove entries. Any other directive
/// counts as code.
const HARMLESS_DIRECTIVES: [&str; 10] = [
    "#remove",
    "#inputMode",
    "#merge",
    "#overwrite",
    "#default",
    "#warn",
    "#error",
    "#else",
    "#endif",
    "#neg",
];

/// Extensions of files OpenFOAM reads only as geometry or never: skipped
/// when they hold a zero byte (binary) and nothing includes them.
const BINARY_EXTENSIONS: [&str; 17] = [
    "stl", "stlb", "obj", "vtk", "vtp", "vtu", "vtm", "ply", "glb", "png", "jpg", "jpeg", "gif",
    "bmp", "pdf", "step", "stp",
];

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
    /// For `libs`: the libraries it names, each a bare name (no folder,
    /// variable or `..`). Empty when it names anything else or can't be
    /// read as a plain list: then it always asks.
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
    /// path, made from the case folder (or, for `#include`, the folder of
    /// the file) and `$FOAM_CASE`. `None` for a path through another
    /// variable or `~`.
    pub resolved: Option<PathBuf>,
}

/// What [`scan`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    pub code: Vec<Code>,
    pub outside: Vec<Outside>,
    /// Files not checked, with why (links, too large, unreadable, past the
    /// limits).
    pub unchecked: Vec<(PathBuf, String)>,
    /// `dynamicCode` folders holding anything: compiled code from an
    /// earlier run that OpenFOAM would load as it is.
    pub prebuilt: Vec<PathBuf>,
}

impl Scan {
    /// Nothing to ask about: no code, nothing outside, every file checked.
    pub fn is_clean(&self) -> bool {
        self.code.is_empty()
            && self.outside.is_empty()
            && self.unchecked.is_empty()
            && self.prebuilt.is_empty()
    }
}

/// Files found by the walk.
#[derive(Default)]
struct Walk {
    files: Vec<PathBuf>,
    /// Read only if a case file includes them.
    if_included: Vec<PathBuf>,
}

/// What reading has used so far.
#[derive(Default)]
struct Budget {
    files: usize,
    bytes: u64,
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
    let mut walk = Walk::default();
    collect(case, case, 0, &mut walk, &mut out);
    walk.files.sort();
    walk.if_included.sort();
    let mut budget = Budget::default();
    // Absolute, normalized targets of #include inside the case.
    let mut included = BTreeSet::new();
    let mut waiting = walk.if_included;
    for file in &walk.files {
        if !scan_file(case, file, true, &mut budget, &mut included, &mut out) {
            waiting.push(file.clone());
        }
    }
    // What only an include reads, as long as includes find more.
    waiting.sort();
    loop {
        let (now, later): (Vec<_>, Vec<_>) = waiting
            .into_iter()
            .partition(|f| included.contains(&normalize(f)));
        if now.is_empty() {
            break;
        }
        for file in &now {
            scan_file(case, file, false, &mut budget, &mut included, &mut out);
        }
        waiting = later;
    }
    out.code.truncate(MAX_LISTED);
    out.outside.truncate(MAX_LISTED);
    out.unchecked.truncate(MAX_LISTED);
    out.prebuilt.truncate(MAX_LISTED);
    Ok(out)
}

fn relative_to(case: &Path, path: &Path) -> PathBuf {
    path.strip_prefix(case).unwrap_or(path).to_path_buf()
}

/// Reads and checks one file. `may_wait`: a script, binary picture or
/// surface is left for the second round instead (read only if included);
/// false when it was.
fn scan_file(
    case: &Path,
    file: &Path,
    may_wait: bool,
    budget: &mut Budget,
    included: &mut BTreeSet<PathBuf>,
    out: &mut Scan,
) -> bool {
    let relative = relative_to(case, file);
    budget.files += 1;
    if budget.files > MAX_FILES {
        out.unchecked
            .push((relative, "more files than one check reads".into()));
        return true;
    }
    match read(file, budget) {
        Ok(text) => {
            if may_wait && only_if_included(file, &text) && !included.contains(&normalize(file)) {
                budget.files -= 1;
                budget.bytes = budget.bytes.saturating_sub(text.len() as u64);
                return false;
            }
            scan_text(case, &relative, &text, included, out)
        }
        Err(why) => out.unchecked.push((relative, why)),
    }
    true
}

/// A file OpenFOAM reads only when a case file includes it: a script
/// (`#!` first) or a binary surface or picture (one of
/// [`BINARY_EXTENSIONS`] holding a zero byte near its start).
fn only_if_included(file: &Path, text: &str) -> bool {
    if text.starts_with("#!") {
        return true;
    }
    let binary_name = file
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| BINARY_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
    binary_name && text.as_bytes().iter().take(8192).any(|b| *b == 0)
}

fn read(file: &Path, budget: &mut Budget) -> Result<String, String> {
    use std::io::Read;
    let meta = std::fs::symlink_metadata(file).map_err(|e| e.to_string())?;
    let too_large = || format!("larger than {} MiB", MAX_FILE_BYTES / (1024 * 1024));
    if meta.len() > MAX_FILE_BYTES {
        return Err(too_large());
    }
    if budget.bytes + meta.len() > MAX_TOTAL_BYTES {
        return Err("more data than one check reads".into());
    }
    let mut bytes = Vec::new();
    let opened = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let gz = file.extension().is_some_and(|e| e == "gz");
    if gz {
        flate2::read::GzDecoder::new(opened)
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("could not be uncompressed ({e})"))?;
    } else {
        opened
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
    }
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(too_large());
    }
    budget.bytes += bytes.len() as u64;
    // Directives are plain ASCII; anything else is read as it comes.
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    })
}

/// Walks every entry of `dir`. Links are findings, not followed;
/// `dynamicCode` is listed, not read.
fn collect(case: &Path, dir: &Path, depth: usize, walk: &mut Walk, out: &mut Scan) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        out.unchecked.push((
            relative_to(case, dir),
            "the folder could not be read".into(),
        ));
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let relative = relative_to(case, &path);
        let Ok(kind) = entry.file_type() else {
            out.unchecked
                .push((relative, "it could not be read".into()));
            continue;
        };
        if kind.is_symlink() {
            link(case, &path, relative, out);
        } else if kind.is_dir() {
            if name == "dynamicCode" {
                if std::fs::read_dir(&path).map_or(true, |mut e| e.next().is_some()) {
                    out.prebuilt.push(relative);
                }
            } else if depth + 1 > MAX_DEPTH {
                out.unchecked
                    .push((relative, "deeper than one check reads".into()));
            } else {
                collect(case, &path, depth + 1, walk, out);
            }
        } else if kind.is_file() {
            // #302: the signature's own files are GnuPG's bytes, not
            // OpenFOAM text, and OpenFOAM never reads them: their random
            // bytes can lex as references leaving the case and refuse a
            // case a trusted key signed.
            if crate::signing::own_file(&relative) {
                continue;
            }
            if name.starts_with("log.") {
                walk.if_included.push(path);
            } else {
                walk.files.push(path);
            }
        } else {
            out.unchecked.push((relative, "not a plain file".into()));
        }
    }
}

/// A link inside the case: OpenFOAM follows it, Fluidcraft does not, so
/// what it leads to is not checked; pointing out of the case, it is also a
/// reference outside.
fn link(case: &Path, path: &Path, relative: PathBuf, out: &mut Scan) {
    let Ok(target) = std::fs::read_link(path) else {
        out.unchecked
            .push((relative, "the link could not be read".into()));
        return;
    };
    out.unchecked.push((
        relative.clone(),
        "a link, which Fluidcraft does not follow, so what it leads to is not checked".into(),
    ));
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

/// Whether `word` names code OpenFOAM compiles: `code` and `codeInclude`,
/// `codeOptions`, `codeLibs`, `codeExecute`, … (any `code` followed by a
/// capital).
fn is_code_keyword(word: &str) -> bool {
    word == "code"
        || word
            .strip_prefix("code")
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()))
}

/// Whether `word` loads libraries: `libs`, `codeLibs`, `functionObjectLibs`.
fn is_libs_keyword(word: &str) -> bool {
    word == "libs" || word.ends_with("Libs")
}

/// A library named by its bare name: no folder, variable, `~` or `..`.
pub fn bare_library(library: &str) -> bool {
    !library.is_empty() && !library.contains(['/', '\\', '$', '~', '<']) && !library.contains("..")
}

/// A quoted keyword OpenFOAM reads as a pattern (it can stand for any key).
fn is_pattern(key: &str) -> bool {
    key.contains([
        '.', '*', '+', '?', '[', ']', '(', ')', '|', '^', '$', '\\', '{', '}',
    ])
}

fn is_number(word: &str) -> bool {
    word.parse::<f64>().is_ok()
}

/// What the token after a keyword decides.
enum Pending {
    None,
    /// After `type`, at this token.
    Type(usize),
    /// After a pattern keyword, at this token.
    Pattern(usize),
    /// Reading a `libs` list.
    Libs {
        at: usize,
        open: bool,
        libraries: Vec<String>,
        plain: bool,
    },
    /// After `#include` and the like (`etc`: `#includeEtc`).
    Include {
        at: usize,
        etc: bool,
    },
}

/// One file's checks.
struct FileScan<'a, 'b> {
    case: &'a Path,
    file: &'a Path,
    text: &'a str,
    included: &'b mut BTreeSet<PathBuf>,
    out: &'b mut Scan,
}

impl FileScan<'_, '_> {
    fn line_of(&self, at: usize) -> &str {
        let start = self.text[..at].rfind('\n').map_or(0, |i| i + 1);
        let end = self.text[at..]
            .find('\n')
            .map_or(self.text.len(), |i| at + i);
        &self.text[start..end]
    }

    fn line_number(&self, at: usize) -> usize {
        self.text.as_bytes()[..at]
            .iter()
            .filter(|b| **b == b'\n')
            .count()
            + 1
    }

    fn code(&mut self, at: usize, what: String, libraries: Vec<String>) {
        let raw = self.line_of(at).trim();
        let mut snippet: String = raw.chars().take(SNIPPET).collect();
        if raw.chars().count() > SNIPPET {
            snippet.push('…');
        }
        let line = self.line_number(at);
        self.out.code.push(Code {
            file: self.file.to_path_buf(),
            line,
            what,
            snippet,
            libraries,
        });
    }

    fn outside(&mut self, at: usize, target: &str, resolved: Option<PathBuf>) {
        let line = self.line_number(at);
        self.out.outside.push(Outside {
            file: self.file.to_path_buf(),
            line,
            target: target.to_owned(),
            resolved,
        });
    }

    /// The folder of this file, relative to the case.
    fn folder(&self) -> PathBuf {
        self.file.parent().unwrap_or(Path::new("")).to_path_buf()
    }

    /// A file name in an entry: OpenFOAM runs in the case folder, so a
    /// relative name is taken from there (and from the file's own folder,
    /// for entries that read beside the file); either leaving is reported.
    fn file_name(&mut self, at: usize, target: &str) {
        let pathlike =
            target.contains('/') || target.starts_with(['~', '$', '<']) || target == "..";
        if !pathlike {
            return;
        }
        let from_case = leaves(self.case, Path::new(""), target);
        let from_file = leaves(self.case, &self.folder(), target);
        if let Some(resolved) = from_case.or(from_file) {
            self.outside(at, target, resolved);
        }
    }

    /// An `#include` target, from the folder of the file it is written in.
    fn include(&mut self, at: usize, target: &str) {
        let folder = self.folder();
        match leaves(self.case, &folder, target) {
            Some(resolved) => self.outside(at, target, resolved),
            None => {
                if let Some(path) = expand(self.case, &folder, target) {
                    self.included.insert(normalize(&path));
                }
            }
        }
    }

    /// An `#includeEtc` target: a file of the installation or of the user's
    /// own OpenFOAM settings, named relative to them.
    fn include_etc(&mut self, at: usize, target: &str) {
        if target.starts_with('/') {
            self.outside(at, target, Some(normalize(Path::new(target))));
        } else if target.contains(['$', '~', '<', '\\'])
            || target.split('/').any(|part| part == "..")
        {
            self.outside(at, target, None);
        }
    }

    /// `#includeFunc` and `#includeModel`: the rest of the line (and on,
    /// while brackets are open) names a function and may set its entries.
    /// Arguments that set libraries, types or code, or use macros or
    /// directives, count as code; file names in them are checked.
    fn include_function(&mut self, at: usize, directive: &str, lexer: &mut Lexer) {
        let from = lexer.offset();
        let bytes = self.text.as_bytes();
        let mut end = from;
        let mut depth = 0i64;
        let mut quoted = false;
        let mut escaped = false;
        while end < bytes.len() {
            let c = bytes[end];
            if quoted {
                match c {
                    b'\\' => escaped = !escaped,
                    b'"' if !escaped => quoted = false,
                    _ => escaped = false,
                }
            } else {
                match c {
                    b'"' => quoted = true,
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    b'\n' if depth <= 0 => break,
                    _ => {}
                }
            }
            end += 1;
        }
        lexer.skip_to(end);
        let arguments = &self.text[from..end];
        let sets_code = [
            "libs",
            "Libs",
            "type",
            "code",
            "Code",
            "systemCall",
            "$",
            "#",
        ]
        .iter()
        .any(|word| arguments.contains(word));
        if sets_code {
            self.code(
                at,
                format!(
                    "{directive} with entries that can load libraries or run code: OpenFOAM adds them to the function it includes"
                ),
                Vec::new(),
            );
        }
        let name = arguments.trim_start();
        let name = &name[..name.find(['(', ' ', '\t', '\n', ';']).unwrap_or(name.len())];
        if name.contains(['/', '~', '<']) || name.contains("..") {
            self.outside(at, name, None);
        }
        for token in Lexer::new(arguments) {
            if let Tok::Str(target) = &token.tok {
                let target = target.to_string();
                self.file_name(at, &target);
            }
        }
    }

    fn run(&mut self) {
        let text = self.text;
        let mut lexer = Lexer::new(text);
        // Open brackets: `{` dictionaries, `(`/`[` lists.
        let mut open: Vec<char> = Vec::new();
        let mut key_position = true;
        let mut pending = Pending::None;
        let mut after_type = false;
        while let Some(token) = lexer.next() {
            let Token { tok, start, .. } = token;
            // What the previous keyword waits for.
            let mut handled = false;
            match std::mem::replace(&mut pending, Pending::None) {
                Pending::None => {}
                Pending::Type(at) => {
                    if let Tok::Macro(name) = &tok {
                        self.code(
                            at,
                            format!("type set through {name}: what it selects can't be told without running OpenFOAM, and it may be code"),
                            Vec::new(),
                        );
                    }
                }
                Pending::Pattern(at) => {
                    let harmless = match &tok {
                        Tok::Punct('{') => true,
                        Tok::Word(w) => is_number(w),
                        _ => false,
                    };
                    if !harmless {
                        self.code(
                            at,
                            "A pattern keyword: it also sets libs, type or code entries, which load libraries or run code".into(),
                            Vec::new(),
                        );
                    }
                }
                Pending::Libs {
                    at,
                    open: list_open,
                    mut libraries,
                    mut plain,
                } => {
                    let mut done = false;
                    match &tok {
                        Tok::Punct('(') if !list_open => handled = true,
                        // A list's length before it: `1("libx.so")`.
                        Tok::Word(w) if !list_open && w.parse::<u64>().is_ok() => handled = true,
                        Tok::Punct(')') if list_open => {
                            done = true;
                            handled = true;
                        }
                        Tok::Word(name) if list_open => {
                            plain &= bare_library(name);
                            libraries.push((*name).to_owned());
                        }
                        Tok::Str(name) if list_open => {
                            plain &= bare_library(name);
                            libraries.push(name.to_string());
                        }
                        _ => {
                            // A macro, directive or anything else: what loads
                            // can't be told.
                            plain = false;
                            done = true;
                        }
                    }
                    if done {
                        let libraries = if plain { libraries } else { Vec::new() };
                        self.code(
                            at,
                            "libs: loads shared libraries, which run compiled code".into(),
                            libraries,
                        );
                    } else {
                        pending = Pending::Libs {
                            at,
                            open: list_open || matches!(tok, Tok::Punct('(')),
                            libraries,
                            plain,
                        };
                    }
                }
                Pending::Include { at, etc } => match &tok {
                    Tok::Str(target) => {
                        let target = target.to_string();
                        if etc {
                            self.include_etc(at, &target)
                        } else {
                            self.include(at, &target)
                        }
                        handled = true;
                        key_position = open.last().is_none_or(|c| *c == '{');
                    }
                    Tok::Word(target) | Tok::Macro(target) => {
                        if etc {
                            self.include_etc(at, target)
                        } else {
                            self.include(at, target)
                        }
                        handled = true;
                        key_position = open.last().is_none_or(|c| *c == '{');
                    }
                    _ => {}
                },
            }
            if handled {
                after_type = false;
                continue;
            }
            let was_key_position = key_position;
            key_position = false;
            let was_after_type = std::mem::replace(&mut after_type, false);
            match &tok {
                Tok::Code => self.code(
                    start,
                    "A code block (#{ … #}): compiled and run by OpenFOAM".into(),
                    Vec::new(),
                ),
                Tok::Directive(name) => match *name {
                    "#include" | "#includeIfPresent" | "#sinclude" => {
                        pending = Pending::Include {
                            at: start,
                            etc: false,
                        };
                    }
                    "#includeEtc" => {
                        pending = Pending::Include {
                            at: start,
                            etc: true,
                        };
                    }
                    "#includeFunc" | "#includeModel" | "#includeConstraint" => {
                        self.include_function(start, name, &mut lexer);
                        key_position = open.last().is_none_or(|c| *c == '{');
                    }
                    _ if HARMLESS_DIRECTIVES.contains(name) => {}
                    "#codeStream" => self.code(
                        start,
                        "#codeStream: compiles and runs the code in the entry while the file is read".into(),
                        Vec::new(),
                    ),
                    "#calc" => self.code(
                        start,
                        "#calc: compiles and runs the calculation as code while the file is read".into(),
                        Vec::new(),
                    ),
                    _ => self.code(
                        start,
                        format!("{name}: a directive that can compile and run code, or one Fluidcraft does not know"),
                        Vec::new(),
                    ),
                },
                Tok::Word(_) | Tok::Str(_) => {
                    let word: &str = match &tok {
                        Tok::Word(w) => w,
                        Tok::Str(s) => s,
                        _ => unreachable!(),
                    };
                    let prefix = if was_after_type { "type " } else { "" };
                    if is_code_keyword(word) {
                        self.code(
                            start,
                            format!("{word}: C++ that OpenFOAM compiles and runs"),
                            Vec::new(),
                        );
                    }
                    if word.starts_with("coded") {
                        self.code(
                            start,
                            format!("{prefix}{word}: compiles and runs the code written in its entries"),
                            Vec::new(),
                        );
                    } else if word == "systemCall" {
                        self.code(
                            start,
                            format!("{prefix}systemCall: runs shell commands"),
                            Vec::new(),
                        );
                    }
                    if word == "type" {
                        pending = Pending::Type(start);
                        after_type = true;
                    } else if is_libs_keyword(word) {
                        pending = Pending::Libs {
                            at: start,
                            open: false,
                            libraries: Vec::new(),
                            plain: true,
                        };
                    } else if let Tok::Str(s) = &tok {
                        if was_key_position && is_pattern(s) {
                            pending = Pending::Pattern(start);
                        } else {
                            let s = s.to_string();
                            self.file_name(start, &s);
                        }
                    }
                }
                Tok::Macro(_) => {}
                Tok::Punct(c) => match c {
                    '{' | '(' | '[' => {
                        open.push(*c);
                        key_position = *c == '{';
                    }
                    '}' | ')' | ']' => {
                        open.pop();
                        key_position = open.last().is_none_or(|c| *c == '{');
                    }
                    ';' => key_position = open.last().is_none_or(|c| *c == '{'),
                    _ => {}
                },
            }
            // `type` takes the type's own name next; anything but a word or
            // string there is a macro or worse (handled above).
            if was_after_type && !matches!(tok, Tok::Word(_) | Tok::Str(_)) {
                after_type = false;
            }
        }
        // A file that ends inside a `libs` list or after a pattern.
        match pending {
            Pending::Libs { at, .. } => self.code(
                at,
                "libs: loads shared libraries, which run compiled code".into(),
                Vec::new(),
            ),
            Pending::Pattern(at) => self.code(
                at,
                "A pattern keyword: it also sets libs, type or code entries, which load libraries or run code".into(),
                Vec::new(),
            ),
            _ => {}
        }
    }
}

/// One file's text, checked token by token.
fn scan_text(
    case: &Path,
    file: &Path,
    text: &str,
    included: &mut BTreeSet<PathBuf>,
    out: &mut Scan,
) {
    FileScan {
        case,
        file,
        text,
        included,
        out,
    }
    .run();
}

/// Where `target` leads, written in a file of `folder` (relative to the
/// case), when that can be told: `$FOAM_CASE`, `${FOAM_CASE}` and `<case>`
/// are the case folder, `<constant>` and `<system>` its folders. Any other
/// variable, `~` or tag: `None`.
fn expand(case: &Path, folder: &Path, target: &str) -> Option<PathBuf> {
    let case = normalize(case);
    let roots = [
        ("$FOAM_CASE", case.clone()),
        ("${FOAM_CASE}", case.clone()),
        ("<case>", case.clone()),
        ("<constant>", case.join("constant")),
        ("<system>", case.join("system")),
    ];
    for (prefix, root) in roots {
        if let Some(rest) = target.strip_prefix(prefix) {
            // `$FOAM_CASEX` is another variable.
            if rest.is_empty() || rest.starts_with('/') {
                if rest.contains(['$', '~', '<']) {
                    return None;
                }
                return Some(root.join(rest.trim_start_matches('/')));
            }
        }
    }
    if target.contains(['$', '~', '<']) {
        return None;
    }
    if target.starts_with('/') {
        return Some(PathBuf::from(target));
    }
    Some(case.join(folder).join(target))
}

/// Whether `target`, written in a file of `folder`, leads out of the case:
/// `None` when it stays inside; `Some(resolved)` when it leaves
/// (`Some(None)` when where it leads can't be told).
fn leaves(case: &Path, folder: &Path, target: &str) -> Option<Option<PathBuf>> {
    match expand(case, folder, target) {
        None => Some(None),
        Some(path) => {
            let resolved = normalize(&path);
            (!resolved.starts_with(normalize(case))).then_some(Some(resolved))
        }
    }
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
    /// `dynamicCode` folders: refused, since OpenFOAM would load the
    /// compiled code in them rather than the source the question shows.
    pub prebuilt: Vec<PathBuf>,
}

impl Decision {
    pub fn run(&self) -> bool {
        self.ask_code.is_empty()
            && self.ask_outside.is_empty()
            && self.refused.is_empty()
            && self.unchecked.is_empty()
            && self.prebuilt.is_empty()
    }
    pub fn ask(&self) -> bool {
        self.refused.is_empty() && self.prebuilt.is_empty() && !self.run()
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
    /// New case made a case at this folder on this computer. This is trust
    /// by place: whatever is in that folder now counts, even if it was
    /// replaced since (docs/case-checks.md, Limits).
    pub created: bool,
    /// Its signature verifies (#120).
    pub signed: bool,
}

/// What `scan` means under the settings. Files not checked are asked about
/// whenever code is, since they could hold code. An unsigned case from
/// elsewhere always asks about its code, and compiled code from an earlier
/// run (`dynamicCode`) is refused whenever code would be asked about: the
/// user must never allow source while a library built elsewhere runs.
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
                        .all(|l| bare_library(l) && installed.contains(&library_name(l)))
            })
            .cloned()
            .collect();
        decision.unchecked = scan.unchecked.clone();
        decision.prebuilt = scan.prebuilt.clone();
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

/// A bare library's name without `lib` prefix and `.so` suffix, as
/// OpenFOAM accepts it either way: "libfoo.so" and "foo" are both "foo".
/// Only for [`bare_library`] names: one with a folder is loaded from that
/// folder, not from the installation, whatever its name.
pub fn library_name(library: &str) -> String {
    let file = library.strip_suffix(".so").unwrap_or(library);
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
/// (a link to a folder: that folder). `None` when that can't be told, or
/// when it is a folder too wide to allow ([`allowable_folder`]).
pub fn folder_to_allow(outside: &Outside) -> Option<PathBuf> {
    let resolved = outside.resolved.as_ref()?;
    let folder = if std::fs::symlink_metadata(resolved).is_ok_and(|m| m.is_dir()) {
        resolved.clone()
    } else {
        resolved.parent()?.to_path_buf()
    };
    let home = std::env::var_os("HOME").map(PathBuf::from);
    allowable_folder(&folder, home.as_deref()).then_some(folder)
}

/// Whether "Always allow" may add `folder`: an absolute folder that is not
/// the root, nor the home folder or a folder holding it, since allowing
/// those would allow nearly everything.
pub fn allowable_folder(folder: &Path, home: Option<&Path>) -> bool {
    let folder = normalize(folder);
    folder.is_absolute()
        && folder.parent().is_some()
        && home.is_none_or(|home| !normalize(home).starts_with(&folder))
}

#[cfg(test)]
#[path = "case_scan_tests.rs"]
mod tests;
