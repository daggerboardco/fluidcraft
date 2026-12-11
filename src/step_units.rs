//! The length unit a STEP file states (#173, docs/adr/0007).
//!
//! A STEP file states its length unit in the units its geometric
//! representation contexts assign (`GLOBAL_UNIT_ASSIGNED_CONTEXT`). The unit
//! is an SI unit with an optional prefix, for example
//! `(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))`, or a unit
//! converted from one, for example `CONVERSION_BASED_UNIT('INCH', #12)`.
//! A unit that appears elsewhere (a stray unit no context uses) says nothing.
//!
//! What the STEP converter (`solidcraft-cli`) writes depends on how the unit
//! is stated, so the reader says that too ([`StepUnit::converter_scale`]):
//! an SI unit, or a converted unit whose factor the converter follows, is
//! written in millimetres at the stated size; a converted unit whose factor
//! it does not follow (the factor written as the complex instance
//! `(LENGTH_MEASURE_WITH_UNIT()MEASURE_WITH_UNIT(…))`, or no factor at all)
//! is written as the file's own numbers. This was measured with
//! solidcraft-cli 0.52.0; the ignored test
//! `the_converter_writes_what_the_reader_says` checks it again against the
//! fixtures in `tests/fixtures/step-units`.
//!
//! The file is streamed, never read whole: only the instances that name a
//! unit are kept, each and all of them bounded, and at most [`HEAD_LIMIT`]
//! bytes from the start and [`TAIL_LIMIT`] from the end are read (many
//! exporters write the contexts near the end). Nothing here panics on
//! malformed input; what cannot be read is [`StepUnit::Unstated`] with the
//! reason.
use crate::units::LengthUnit;
use std::collections::BTreeMap;
use std::io::{Read, Seek};
use std::path::Path;

/// Most bytes read from the start of a STEP file for its unit.
pub const HEAD_LIMIT: u64 = 64 * 1024 * 1024;
/// Most bytes read from the end of a STEP file larger than
/// [`HEAD_LIMIT`] + [`TAIL_LIMIT`]; a smaller file is read whole.
pub const TAIL_LIMIT: u64 = 16 * 1024 * 1024;
/// Longest instance kept; a longer one names no unit.
const INSTANCE_LIMIT: usize = 16 * 1024;
/// Most bytes of unit and context instances kept, all together; as much
/// again for the other instances that mention a unit (measures).
const KEPT_LIMIT: usize = 4 * 1024 * 1024;
/// Metres per number in what the STEP converter writes when it converts.
const MILLIMETRES: f64 = 0.001;

/// What a STEP file says of its length unit.
#[derive(Clone, Debug, PartialEq)]
pub enum StepUnit {
    /// Every representation context with a length unit uses `unit`, which
    /// Fluidcraft offers. `scale`: metres per number in what the STEP
    /// converter writes for the file, None when that cannot be told.
    Stated {
        unit: LengthUnit,
        scale: Option<f64>,
    },
    /// The file states a length unit that cannot be a Unit system: one
    /// Fluidcraft does not offer, several, or none found in the parts read
    /// of a very large file. The reason, as a phrase that follows "the
    /// STEP file …"; `scale` as for [`StepUnit::Stated`].
    NotUsable { reason: String, scale: Option<f64> },
    /// No length unit stated (or not a STEP file, or unreadable): the
    /// reason, as a phrase that follows "the STEP file …" ("states no
    /// length unit"). The converter writes the file's numbers as they are.
    Unstated(String),
}

impl StepUnit {
    /// The stated unit, if it is one Fluidcraft offers.
    pub fn unit(&self) -> Option<LengthUnit> {
        match self {
            Self::Stated { unit, .. } => Some(*unit),
            _ => None,
        }
    }

    /// Metres per number in what the STEP converter writes for the file,
    /// when the file states its unit and that can be told; None for a file
    /// that states none, whose numbers are in no known unit.
    pub fn converter_scale(&self) -> Option<f64> {
        match self {
            Self::Stated { scale, .. } | Self::NotUsable { scale, .. } => *scale,
            Self::Unstated(_) => None,
        }
    }

    /// Why no unit is stated or usable, as a phrase that follows "the STEP
    /// file …"; None when one is stated.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Stated { .. } => None,
            Self::NotUsable { reason, .. } | Self::Unstated(reason) => Some(reason),
        }
    }
}

/// The STEP converter version whose output [`StepUnit::converter_scale`]
/// follows: measured with it, and checked again by the ignored test
/// `the_converter_writes_what_the_reader_says`.
pub const CHECKED_CONVERTER: &str = "0.52.0";
/// Longest wait for the converter's `--version`.
const VERSION_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// The version in what `solidcraft-cli --version` prints
/// ("solidcraft-cli 0.52.0"): the second word of its first line, when it
/// starts with a digit and there is no third.
pub fn parse_converter_version(printed: &str) -> Option<String> {
    let mut words = printed.lines().next()?.split_whitespace();
    let (_, version) = (words.next()?, words.next()?);
    (words.next().is_none() && version.starts_with(|c: char| c.is_ascii_digit()))
        .then(|| version.to_owned())
}

/// The version of the STEP converter at `converter`, asked with
/// `--version` (at most [`VERSION_WAIT`]); None when it cannot be told.
pub fn converter_version(converter: &Path) -> Option<String> {
    use std::process::{Command, Stdio};
    let mut command = Command::new(converter);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (mut child, mut log) = crate::run_log::spawn(&mut command).ok()?;
    let deadline = std::time::Instant::now() + VERSION_WAIT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let mut printed = String::new();
    child
        .stdout
        .take()?
        .take(4096)
        .read_to_string(&mut printed)
        .ok()?;
    log.out(printed.as_bytes());
    let mut errors = Vec::new();
    let _ = child.stderr.take()?.take(4096).read_to_end(&mut errors);
    log.err(&errors);
    log.end(&status);
    status
        .success()
        .then(|| parse_converter_version(&printed))
        .flatten()
}

/// [`converter_version`], asked once per converter path in a session.
pub fn converter_version_cached(converter: &Path) -> Option<String> {
    use std::sync::{Mutex, OnceLock};
    type Versions = BTreeMap<std::path::PathBuf, Option<String>>;
    static VERSIONS: OnceLock<Mutex<Versions>> = OnceLock::new();
    let versions = VERSIONS.get_or_init(Default::default);
    if let Some(known) = versions.lock().ok()?.get(converter) {
        return known.clone();
    }
    let version = converter_version(converter);
    if let Ok(mut versions) = versions.lock() {
        versions.insert(converter.to_path_buf(), version.clone());
    }
    version
}

/// What an import says when the scale of a file that states its unit
/// rests on a converter other than [`CHECKED_CONVERTER`] (`version`, None
/// when it cannot be told): how the converter writes a stated unit decides
/// the model's size, so it is to be checked. None when the file states no
/// unit or the converter is the checked one.
pub fn converter_caution(unit: &StepUnit, version: Option<&str>) -> Option<String> {
    unit.converter_scale()?;
    let which = match version {
        Some(CHECKED_CONVERTER) => return None,
        Some(version) => format!("is version {version}"),
        None => "version could not be told".into(),
    };
    Some(format!(
        "Check the model's dimensions: the STEP converter {which}, and the size of a model whose file states its unit was checked with version {CHECKED_CONVERTER}."
    ))
}

/// The length unit the STEP file at `path` states. A file that cannot be
/// opened or is not a regular file states none.
pub fn stated_length_unit(path: &Path) -> StepUnit {
    read_path(path, HEAD_LIMIT, TAIL_LIMIT)
}

/// [`stated_length_unit`], reading at most `head` bytes from the start
/// and `tail` from the end of a file larger than both.
fn read_path(path: &Path, head: u64, tail: u64) -> StepUnit {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) => return StepUnit::Unstated(format!("cannot be read ({error})")),
    };
    let len = match file.metadata() {
        Ok(m) if m.is_file() => m.len(),
        _ => return StepUnit::Unstated("is not a regular file".into()),
    };
    let mut scan = Scan::default();
    let mut file = std::io::BufReader::new(file);
    if len <= head + tail {
        if let Err(error) = scan.feed(&mut file, len) {
            return error;
        }
    } else {
        // The start, then the end from its first line that starts an
        // instance: what lies between is not read.
        if let Err(error) = scan.feed(&mut file, head) {
            return error;
        }
        scan.gap = true;
        if let Err(error) = file.seek(std::io::SeekFrom::Start(len - tail)) {
            return StepUnit::Unstated(format!("cannot be read ({error})"));
        }
        scan.scanner.resync();
        if let Err(error) = scan.feed(&mut file, tail) {
            return error;
        }
    }
    scan.decide()
}

/// The length unit the STEP text in `reader` states, reading at most
/// `limit` bytes; text past `limit` counts as unread.
pub fn stated_length_unit_in(mut reader: impl Read, limit: u64) -> StepUnit {
    let mut scan = Scan::default();
    if let Err(error) = scan.feed(&mut reader, limit) {
        return error;
    }
    // More text past the limit: a unit may be in it.
    if reader.read(&mut [0u8; 1]).is_ok_and(|n| n > 0) {
        scan.gap = true;
    }
    scan.decide()
}

/// The instances read so far.
#[derive(Default)]
struct Scan {
    scanner: Scanner,
    instances: BTreeMap<u64, String>,
    /// Bytes kept of unit and context instances, and of the others.
    kept_units: usize,
    kept_other: usize,
    /// Part of the file was not read, or an instance not kept: a unit
    /// may be in it.
    gap: bool,
}

impl Scan {
    fn feed(&mut self, reader: &mut impl Read, limit: u64) -> Result<(), StepUnit> {
        let mut buffer = [0u8; 64 * 1024];
        let mut reader = reader.take(limit);
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => return Ok(()),
                Ok(n) => {
                    for &byte in &buffer[..n] {
                        if let Some((id, body)) = self.scanner.push(byte) {
                            self.keep(id, body);
                        }
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(StepUnit::Unstated(format!("cannot be read ({error})"))),
            }
        }
    }

    fn keep(&mut self, id: u64, body: String) {
        if !body.contains("UNIT") {
            return;
        }
        let unit = [
            "GLOBAL_UNIT_ASSIGNED_CONTEXT",
            "SI_UNIT",
            "CONVERSION_BASED_UNIT",
        ]
        .iter()
        .any(|name| body.contains(name));
        let kept = if unit {
            &mut self.kept_units
        } else {
            &mut self.kept_other
        };
        if *kept + body.len() > KEPT_LIMIT {
            self.gap = true;
            return;
        }
        *kept += body.len();
        self.instances.insert(id, body);
    }

    fn decide(&self) -> StepUnit {
        if !self.scanner.seen_header {
            return StepUnit::Unstated("is not a STEP file".into());
        }
        decide(&self.instances, self.gap)
    }
}

/// Splits STEP text into entity instances `#id = body;`, outside strings
/// and comments; the body is kept without white space outside strings.
#[derive(Default)]
struct Scanner {
    state: State,
    /// The text of the current statement, white space outside strings left out.
    text: Vec<u8>,
    /// The statement grew past [`INSTANCE_LIMIT`]: it is skipped.
    overflow: bool,
    /// The file started `ISO-10303-21`.
    seen_header: bool,
    /// Bytes of the first statement looked at for the header.
    first: Vec<u8>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum State {
    #[default]
    Text,
    /// Inside '…'; a quote may close it or start a doubled quote.
    String,
    StringQuote,
    /// After a slash outside a string: a comment may start.
    Slash,
    /// Inside /* … */; a star may end it.
    Comment,
    CommentStar,
    /// Reading starts mid-file: skip to a line that starts an instance.
    Skip,
    /// After a line break while skipping.
    SkipLine,
}

impl Scanner {
    /// Start again mid-file, at the next line that starts with `#`.
    fn resync(&mut self) {
        self.state = State::Skip;
        self.text.clear();
        self.overflow = false;
    }

    /// Feed one byte; returns a finished instance's id and body.
    fn push(&mut self, byte: u8) -> Option<(u64, String)> {
        // White space and a UTF-8 byte order mark may come first.
        if !self.seen_header && self.first.len() < 64 && !byte.is_ascii_whitespace() && byte < 0x80
        {
            self.first.push(byte);
            if self.first.starts_with(b"ISO-10303-21") {
                self.seen_header = true;
            }
        }
        match self.state {
            State::Skip => {
                if byte == b'\n' || byte == b'\r' {
                    self.state = State::SkipLine;
                }
                None
            }
            State::SkipLine => {
                if byte == b'#' {
                    self.state = State::Text;
                    self.keep(byte);
                } else if !byte.is_ascii_whitespace() {
                    self.state = State::Skip;
                }
                None
            }
            State::String => {
                if byte == b'\'' {
                    self.state = State::StringQuote;
                } else {
                    self.keep(byte);
                }
                None
            }
            State::StringQuote => {
                if byte == b'\'' {
                    // A doubled quote is one quote in the string.
                    self.keep(byte);
                    self.state = State::String;
                    None
                } else {
                    self.keep(b'\'');
                    self.state = State::Text;
                    self.text_byte(byte)
                }
            }
            State::Slash => {
                if byte == b'*' {
                    self.state = State::Comment;
                    None
                } else {
                    self.keep(b'/');
                    self.state = State::Text;
                    self.text_byte(byte)
                }
            }
            State::Comment => {
                if byte == b'*' {
                    self.state = State::CommentStar;
                }
                None
            }
            State::CommentStar => {
                self.state = match byte {
                    b'/' => State::Text,
                    b'*' => State::CommentStar,
                    _ => State::Comment,
                };
                None
            }
            State::Text => self.text_byte(byte),
        }
    }

    fn text_byte(&mut self, byte: u8) -> Option<(u64, String)> {
        match byte {
            b'\'' => {
                self.keep(byte);
                self.state = State::String;
                None
            }
            b'/' => {
                self.state = State::Slash;
                None
            }
            b';' => self.finish(),
            b if b.is_ascii_whitespace() => None,
            b => {
                self.keep(b.to_ascii_uppercase());
                None
            }
        }
    }

    fn keep(&mut self, byte: u8) {
        if self.text.len() >= INSTANCE_LIMIT {
            self.overflow = true;
        } else {
            self.text.push(byte);
        }
    }

    /// The statement ends: an instance `#id=body` if it is one.
    fn finish(&mut self) -> Option<(u64, String)> {
        let text = std::mem::take(&mut self.text);
        if std::mem::take(&mut self.overflow) {
            return None;
        }
        let rest = text.strip_prefix(b"#")?;
        let equals = rest.iter().position(|b| *b == b'=')?;
        let id = std::str::from_utf8(rest.get(..equals)?)
            .ok()?
            .parse()
            .ok()?;
        let body = String::from_utf8_lossy(rest.get(equals + 1..)?).into_owned();
        Some((id, body))
    }
}

/// What the STEP converter writes for numbers in a unit.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Output {
    /// Millimetres at the stated size: it converts them.
    Millimetres,
    /// The numbers as they are, in the stated unit.
    Raw,
    /// Cannot be told (a factor it follows to a unit it does not).
    Unknown,
}

/// A length unit a context assigns.
#[derive(Clone, Debug)]
struct Length {
    /// Metres in one, from its prefix, its factor or else its name.
    metres: Option<f64>,
    /// Its name, for a unit Fluidcraft does not offer.
    name: String,
    output: Output,
}

impl Length {
    fn offered(&self) -> Option<LengthUnit> {
        let metres = self.metres?;
        LengthUnit::ALL
            .into_iter()
            .find(|u| close(u.metres(), metres))
    }

    /// Metres per number of what the converter writes.
    fn scale(&self) -> Option<f64> {
        match self.output {
            Output::Millimetres => Some(MILLIMETRES),
            Output::Raw => self.metres,
            Output::Unknown => None,
        }
    }
}

/// The decision from the kept instances: the length units of every
/// `GLOBAL_UNIT_ASSIGNED_CONTEXT`. `gap`: part of the file was not read.
fn decide(instances: &BTreeMap<u64, String>, gap: bool) -> StepUnit {
    let mut found: Vec<Length> = Vec::new();
    for body in instances.values() {
        let Some(args) = call_args(body, "GLOBAL_UNIT_ASSIGNED_CONTEXT") else {
            continue;
        };
        // The one argument is a list of unit references.
        let list = args.trim_start_matches('(').trim_end_matches(')');
        for reference in list.split(',') {
            let Some(unit) = reference_id(reference).and_then(|id| instances.get(&id)) else {
                continue;
            };
            if let Some(length) = length_unit(unit, instances, 0) {
                found.push(length);
            }
        }
    }
    // One scale for them all, else none.
    let scale = found.first().and_then(Length::scale).filter(|first| {
        found
            .iter()
            .all(|l| l.scale().is_some_and(|s| close(*first, s)))
    });
    let mut offered: Vec<LengthUnit> = Vec::new();
    let mut other: Vec<String> = Vec::new();
    for length in &found {
        match length.offered() {
            Some(unit) if !offered.contains(&unit) => offered.push(unit),
            None if !other.contains(&length.name) => other.push(length.name.clone()),
            _ => {}
        }
    }
    match (offered.as_slice(), other.first()) {
        ([unit], None) => StepUnit::Stated { unit: *unit, scale },
        // A file this large almost always states its unit, and the
        // converter then writes millimetres: the safest scale.
        ([], None) if gap => StepUnit::NotUsable {
            reason: "is larger than Fluidcraft reads for its unit, and no length unit was found in the parts read".into(),
            scale: Some(MILLIMETRES),
        },
        ([], None) => StepUnit::Unstated("states no length unit".into()),
        ([], Some(name)) if other.len() == 1 => StepUnit::NotUsable {
            reason: format!("states its length unit as {name}, which Fluidcraft does not offer"),
            scale,
        },
        _ => {
            let mut names: Vec<String> = offered.iter().map(|u| u.symbol().to_owned()).collect();
            names.extend(other.iter().cloned());
            StepUnit::NotUsable {
                reason: format!("states several length units ({})", names.join(", ")),
                scale,
            }
        }
    }
}

/// `#12` as 12.
fn reference_id(text: &str) -> Option<u64> {
    text.trim().strip_prefix('#')?.parse().ok()
}

/// The arguments of the first call to `name` in `body`, between its
/// parentheses, and where the name starts; None when `body` does not call
/// it. `name` must start a word.
fn call_at<'a>(body: &'a str, name: &str) -> Option<(usize, &'a str)> {
    let mut from = 0;
    while let Some(at) = body.get(from..)?.find(name) {
        let start = from + at;
        let before = body.get(..start)?.chars().next_back();
        let word_start = !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        let open = start + name.len();
        if word_start && body.get(open..open + 1) == Some("(") {
            return Some((start, balanced(body.get(open..)?)?));
        }
        from = open;
    }
    None
}

/// The arguments of the call to `name` in `body`, between its parentheses,
/// or None when `body` does not call it. `name` must start a word.
fn call_args<'a>(body: &'a str, name: &str) -> Option<&'a str> {
    call_at(body, name).map(|(_, args)| args)
}

/// The text inside the parentheses that open `text`, minding strings.
fn balanced(text: &str) -> Option<&str> {
    let mut depth = 0usize;
    let mut quoted = false;
    for (i, c) in text.char_indices() {
        match c {
            '\'' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return text.get(1..i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Metres in one of an SI prefix.
fn prefix_metres(prefix: &str) -> Option<f64> {
    Some(match prefix {
        "$" => 1.,
        ".EXA." => 1e18,
        ".PETA." => 1e15,
        ".TERA." => 1e12,
        ".GIGA." => 1e9,
        ".MEGA." => 1e6,
        ".KILO." => 1e3,
        ".HECTO." => 1e2,
        ".DECA." => 1e1,
        ".DECI." => 1e-1,
        ".CENTI." => 1e-2,
        ".MILLI." => 1e-3,
        ".MICRO." => 1e-6,
        ".NANO." => 1e-9,
        ".PICO." => 1e-12,
        ".FEMTO." => 1e-15,
        ".ATTO." => 1e-18,
        _ => return None,
    })
}

/// The length unit an instance is, or None for no length unit (a plane
/// angle unit, a missing instance). `depth` bounds the references followed.
fn length_unit(body: &str, instances: &BTreeMap<u64, String>, depth: usize) -> Option<Length> {
    if depth > 4 {
        return None;
    }
    if let Some(args) = call_args(body, "SI_UNIT") {
        // SI_UNIT(prefix, name), or with the derived dimensions first.
        let args: Vec<&str> = args.split(',').collect();
        let (prefix, name) = match args.as_slice() {
            [prefix, name] | [_, prefix, name] => (*prefix, *name),
            _ => return None,
        };
        if name != ".METRE." {
            return None;
        }
        return Some(Length {
            metres: prefix_metres(prefix),
            name: format!(
                "{}metre",
                prefix.trim_matches(['.', '$']).to_ascii_lowercase()
            ),
            output: Output::Millimetres,
        });
    }
    let converted = call_args(body, "CONVERSION_BASED_UNIT")?;
    call_args(body, "LENGTH_UNIT")?;
    let (name, factor) = converted.split_once(',')?;
    let name = name.trim_matches('\'').trim();
    let shown = if name.is_empty() {
        "an unnamed unit".to_owned()
    } else {
        name.to_ascii_lowercase()
    };
    // The conversion factor decides, when it can be followed to an SI length.
    if let Some((metres, output)) = conversion_factor(factor, instances, depth) {
        return Some(Length {
            metres: Some(metres),
            name: shown,
            output,
        });
    }
    // Else its name; the converter writes the numbers as they are.
    let metres = match name.to_ascii_uppercase().as_str() {
        "INCH" | "INCHES" | "IN" => Some(LengthUnit::Inch.metres()),
        "FOOT" | "FEET" | "FT" => Some(LengthUnit::Foot.metres()),
        "MILLIMETRE" | "MILLIMETER" | "MM" => Some(LengthUnit::Millimetre.metres()),
        "CENTIMETRE" | "CENTIMETER" | "CM" => Some(LengthUnit::Centimetre.metres()),
        "METRE" | "METER" | "M" => Some(LengthUnit::Metre.metres()),
        _ => None,
    };
    // A factor the converter reads but this reader cannot follow: what it
    // writes cannot be told.
    let output = match reference_id(factor).and_then(|id| instances.get(&id)) {
        Some(measure) if first_measure_call(measure).is_some_and(|args| !args.is_empty()) => {
            Output::Unknown
        }
        _ => Output::Raw,
    };
    Some(Length {
        metres,
        name: shown,
        output,
    })
}

/// The arguments of the first `LENGTH_MEASURE_WITH_UNIT` or
/// `MEASURE_WITH_UNIT` call in a measure instance: the one the converter
/// reads.
fn first_measure_call(measure: &str) -> Option<&str> {
    [
        call_at(measure, "LENGTH_MEASURE_WITH_UNIT"),
        call_at(measure, "MEASURE_WITH_UNIT"),
    ]
    .into_iter()
    .flatten()
    .min_by_key(|(at, _)| *at)
    .map(|(_, args)| args)
}

/// The metres in one of a converted unit, from its
/// `LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(v), #unit)` (simple, or the
/// complex `(LENGTH_MEASURE_WITH_UNIT()MEASURE_WITH_UNIT(…))`), with
/// `#unit` an SI length; and what the converter writes for it. The
/// converter reads the arguments of the first of those calls in the
/// instance: in the complex form they are empty, so it does not convert.
fn conversion_factor(
    reference: &str,
    instances: &BTreeMap<u64, String>,
    depth: usize,
) -> Option<(f64, Output)> {
    let measure = instances.get(&reference_id(reference)?)?;
    let first = first_measure_call(measure)?;
    let args = [
        call_args(measure, "LENGTH_MEASURE_WITH_UNIT"),
        call_args(measure, "MEASURE_WITH_UNIT"),
    ]
    .into_iter()
    .flatten()
    .find(|args| !args.is_empty())?;
    let value: f64 = call_args(args, "LENGTH_MEASURE")
        .or_else(|| call_args(args, "POSITIVE_LENGTH_MEASURE"))?
        .parse()
        .ok()?;
    let (_, base) = args.rsplit_once(',')?;
    let base = length_unit(instances.get(&reference_id(base)?)?, instances, depth + 1)?;
    let metres = value * base.metres?;
    if !(metres.is_finite() && metres > 0.) {
        return None;
    }
    let output = match (first.is_empty(), base.output) {
        (true, _) => Output::Raw,
        (false, Output::Millimetres) => Output::Millimetres,
        (false, _) => Output::Unknown,
    };
    Some((metres, output))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * a.abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_of(text: &str) -> StepUnit {
        stated_length_unit_in(text.as_bytes(), HEAD_LIMIT)
    }

    /// `unit` stated, and the converter writes numbers of `scale` metres.
    fn stated(unit: LengthUnit, scale: f64) -> StepUnit {
        StepUnit::Stated {
            unit,
            scale: Some(scale),
        }
    }

    /// A STEP file with `data` as its DATA section.
    fn step(data: &str) -> String {
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('part.step','',(''),(''),'','','');\nFILE_SCHEMA(('CONFIG_CONTROL_DESIGN'));\nENDSEC;\nDATA;\n{data}\nENDSEC;\nEND-ISO-10303-21;\n"
        )
    }

    /// A representation context assigning `#1` as its length unit, `#2`
    /// its plane angle unit, `#3` its solid angle unit.
    const CONTEXT: &str = "#9=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#8))GLOBAL_UNIT_ASSIGNED_CONTEXT((#1,#2,#3))REPRESENTATION_CONTEXT('Context #1','3D Context with UNIT and UNCERTAINTY'));
#2=(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.));
#3=(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT());
#8=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),#1,'distance_accuracy_value','confusion accuracy');";

    fn with_length(unit: &str) -> String {
        step(&format!("{unit}\n{CONTEXT}"))
    }

    #[test]
    fn si_length_units_are_read_with_their_prefix() {
        for (unit, expected) in [
            (
                "#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));",
                LengthUnit::Millimetre,
            ),
            (
                "#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.));",
                LengthUnit::Metre,
            ),
            (
                "#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.CENTI.,.METRE.));",
                LengthUnit::Centimetre,
            ),
            // Spaced out, lower case and across lines, as some exporters write.
            (
                "#1 = ( length_unit ( )\n named_unit ( * )\n si_unit ( .milli. , .metre. ) ) ;",
                LengthUnit::Millimetre,
            ),
            // The subtypes in another order.
            (
                "#1=(NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.)LENGTH_UNIT());",
                LengthUnit::Millimetre,
            ),
        ] {
            assert_eq!(
                unit_of(&with_length(unit)),
                stated(expected, MILLIMETRES),
                "{unit}"
            );
        }
    }

    /// AP203 and AP214 exporters state inches and feet as units converted
    /// from millimetres or metres.
    #[test]
    fn inch_and_foot_are_read_from_their_conversion() {
        let inch = "#1=(CONVERSION_BASED_UNIT('INCH',#4)LENGTH_UNIT()NAMED_UNIT(#5));
#4=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#6);
#5=DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);
#6=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));";
        assert_eq!(
            unit_of(&with_length(inch)),
            stated(LengthUnit::Inch, MILLIMETRES)
        );
        let foot = "#1=(LENGTH_UNIT()NAMED_UNIT(#5)CONVERSION_BASED_UNIT('foot',#4));
#4=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(0.3048),#6);
#5=DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);
#6=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.));";
        assert_eq!(
            unit_of(&with_length(foot)),
            stated(LengthUnit::Foot, MILLIMETRES)
        );
        // The factor decides over the name; without a factor to follow, the name.
        let misnamed = inch.replace("'INCH'", "'UNIT'");
        assert_eq!(
            unit_of(&with_length(&misnamed)),
            stated(LengthUnit::Inch, MILLIMETRES)
        );
        // The converter writes the numbers of a unit known by its name
        // alone as they are: in inches.
        let unfollowed = "#1=(CONVERSION_BASED_UNIT('Inch',#4)LENGTH_UNIT()NAMED_UNIT(#5));";
        assert_eq!(
            unit_of(&with_length(unfollowed)),
            stated(LengthUnit::Inch, 0.0254)
        );
    }

    /// AP214 exporters write the factor as a complex instance, its
    /// subtypes in alphabetical order. The converter reads the arguments of
    /// its first call, which are empty, so it writes the numbers as they
    /// are; in the other order it converts them (#173).
    #[test]
    fn a_complex_conversion_factor_is_read() {
        let complex = "#1=(CONVERSION_BASED_UNIT('INCH',#4)LENGTH_UNIT()NAMED_UNIT(#5));
#4=(LENGTH_MEASURE_WITH_UNIT()MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#6));
#5=DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.);
#6=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));";
        assert_eq!(
            unit_of(&with_length(complex)),
            stated(LengthUnit::Inch, 0.0254)
        );
        // Known by its factor, not its name.
        let misnamed = complex.replace("'INCH'", "'UNIT'");
        assert_eq!(
            unit_of(&with_length(&misnamed)),
            stated(LengthUnit::Inch, 0.0254)
        );
        // A foot in metres, spaced and in lower case.
        let foot = "#1=(conversion_based_unit('FT',#4)length_unit()named_unit(#5));
#4 = ( length_measure_with_unit ( ) measure_with_unit ( length_measure ( 3.048E-1 ) , #6 ) ) ;
#6=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.));";
        assert_eq!(
            unit_of(&with_length(foot)),
            stated(LengthUnit::Foot, 0.3048)
        );
        let reversed = complex.replace(
            "(LENGTH_MEASURE_WITH_UNIT()MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#6))",
            "(MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#6)LENGTH_MEASURE_WITH_UNIT())",
        );
        assert_eq!(
            unit_of(&with_length(&reversed)),
            stated(LengthUnit::Inch, MILLIMETRES)
        );
        // A plain MEASURE_WITH_UNIT is followed too.
        let plain = complex.replace(
            "(LENGTH_MEASURE_WITH_UNIT()MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#6))",
            "MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#6)",
        );
        assert_eq!(
            unit_of(&with_length(&plain)),
            stated(LengthUnit::Inch, MILLIMETRES)
        );
        // A factor the converter reads but that leads to no SI length:
        // what it writes cannot be told.
        let lost = complex.replace(
            "(LENGTH_MEASURE_WITH_UNIT()MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#6))",
            "LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#77)",
        );
        assert_eq!(
            unit_of(&with_length(&lost)),
            StepUnit::Stated {
                unit: LengthUnit::Inch,
                scale: None
            }
        );
    }

    /// The committed fixtures, each the pipe example with its unit stated
    /// another way (tests/fixtures/step-units/README.md).
    #[test]
    fn the_fixtures_state_what_their_names_say() {
        for (name, expected) in fixtures() {
            assert_eq!(stated_length_unit(&fixture(name)), expected, "{name}");
        }
    }

    /// The version a converter prints, as `--version` writes it.
    #[test]
    fn the_converter_version_is_read_from_what_it_prints() {
        assert_eq!(
            parse_converter_version("solidcraft-cli 0.52.0\n").as_deref(),
            Some("0.52.0")
        );
        assert_eq!(
            parse_converter_version("solidcraft-cli 1.2.3-beta.1\nmore").as_deref(),
            Some("1.2.3-beta.1")
        );
        for nothing in [
            "",
            "\n",
            "solidcraft-cli",
            "error: unknown flag",
            "x 1.2.3 here",
        ] {
            assert_eq!(parse_converter_version(nothing), None, "{nothing:?}");
        }
    }

    /// A file that states its unit is imported at a scale that follows
    /// what the checked converter writes; with another converter (or one
    /// whose version cannot be told) the import says to check the size, so
    /// a changed converter cannot silently import a model 25.4× off. A file
    /// that states no unit does not depend on it.
    #[test]
    fn another_converter_version_is_cautioned_for_a_stated_unit() {
        let inch = stated(LengthUnit::Inch, 0.0254);
        assert_eq!(converter_caution(&inch, Some(CHECKED_CONVERTER)), None);
        let other = converter_caution(&inch, Some("0.53.0")).expect("a caution");
        assert!(
            other.contains("0.53.0") && other.contains(CHECKED_CONVERTER),
            "{other}"
        );
        assert!(other.contains("Check the model's dimensions"), "{other}");
        let unknown = converter_caution(&inch, None).expect("a caution");
        assert!(unknown.contains("could not be told"), "{unknown}");
        let not_usable = StepUnit::NotUsable {
            reason: "states micrometres".into(),
            scale: Some(1e-6),
        };
        assert!(converter_caution(&not_usable, Some("0.53.0")).is_some());
        let unstated = StepUnit::Unstated("states no length unit".into());
        assert_eq!(converter_caution(&unstated, Some("0.53.0")), None);
        assert_eq!(converter_caution(&unstated, None), None);
    }

    /// `--version` is run with a time limit, and what it prints is read.
    #[cfg(unix)]
    #[test]
    fn the_converter_version_is_asked_of_the_converter() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let script = |name: &str, body: &str| {
            let path = dir.path().join(name);
            crate::test_scripts::write(&path, format!("#!/bin/sh\n{body}\n"));
            path
        };
        let good = script(
            "good",
            "[ \"$1\" = --version ] && echo 'solidcraft-cli 9.8.7'",
        );
        assert_eq!(converter_version(&good).as_deref(), Some("9.8.7"));
        let failing = script(
            "failing",
            "echo 'solidcraft-cli 9.8.7'; echo why >&2; exit 3",
        );
        // What it printed and how it ended are in the log (#251).
        let log = crate::run_log::Log::default();
        let version = crate::run_log::scope_sync(&log, || converter_version(&failing));
        assert_eq!(version, None);
        log.read(|lines, _| {
            for text in ["solidcraft-cli 9.8.7", "why", "Ended: exit status 3"] {
                let text = format!("[failing] {text}");
                assert!(lines.iter().any(|l| l.contains(&text)), "{text}: {lines:?}");
            }
        });
        let hung = script("hung", "exec sleep 30");
        let started = std::time::Instant::now();
        assert_eq!(converter_version(&hung), None);
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
        assert_eq!(converter_version(&dir.path().join("missing")), None);
    }

    pub(crate) fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/step-units")
            .join(format!("{name}.step"))
    }

    /// Each fixture, what the reader says of it.
    fn fixtures() -> Vec<(&'static str, StepUnit)> {
        vec![
            ("inch-factor", stated(LengthUnit::Inch, MILLIMETRES)),
            ("inch-complex", stated(LengthUnit::Inch, 0.0254)),
            (
                "inch-complex-reversed",
                stated(LengthUnit::Inch, MILLIMETRES),
            ),
            ("inch-name-only", stated(LengthUnit::Inch, 0.0254)),
            ("foot-factor", stated(LengthUnit::Foot, MILLIMETRES)),
            (
                "micrometre",
                StepUnit::NotUsable {
                    reason: "states its length unit as micrometre, which Fluidcraft does not offer"
                        .into(),
                    scale: Some(MILLIMETRES),
                },
            ),
            (
                "two-contexts",
                StepUnit::NotUsable {
                    reason: "states several length units (mm, in)".into(),
                    scale: Some(MILLIMETRES),
                },
            ),
            (
                "no-unit",
                StepUnit::Unstated("states no length unit".into()),
            ),
        ]
    }

    /// The real STEP converter writes, for each fixture, numbers of the
    /// scale the reader says: the model comes out at the size its file
    /// states (the pipe's 77.678 in its unit across). A file that states
    /// no unit is written as its own numbers.
    #[test]
    #[ignore = "requires the real STEP converter (solidcraft-cli on PATH)"]
    fn the_converter_writes_what_the_reader_says() {
        let converter = crate::geometry::locate_solidcraft(None).unwrap();
        // When this passes with another converter, that converter is the
        // checked one: set CHECKED_CONVERTER to the version printed here.
        println!("CONVERTER version: {:?}", converter_version(&converter));
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let dir = crate::test_dirs::tempdir().unwrap();
        // Metres per number of each fixture, as its file means them.
        let meant = |name: &str| match name {
            "inch-factor" | "inch-complex" | "inch-complex-reversed" | "inch-name-only" => 0.0254,
            "foot-factor" => 0.3048,
            "micrometre" => 1e-6,
            // The shape's own context states millimetres.
            "two-contexts" | "mm" => 0.001,
            _ => 1.,
        };
        let mut fixtures = fixtures();
        fixtures.push(("mm", stated(LengthUnit::Millimetre, MILLIMETRES)));
        for (name, expected) in fixtures {
            let path = if name == "mm" {
                Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pipe/fluid.step")
            } else {
                fixture(name)
            };
            let unit = stated_length_unit(&path);
            assert_eq!(unit, expected, "{name}");
            let scale = unit.converter_scale().unwrap_or(1.);
            let out = dir.path().join(format!("{name}.stl"));
            runtime
                .block_on(crate::geometry::step_to_stl(
                    &path,
                    &out,
                    &converter,
                    scale as f32,
                ))
                .unwrap();
            let (lo, hi) = crate::geometry::read_stl(&out).unwrap().bounding_box();
            let span = f64::from(hi[0] - lo[0]);
            let size = 77.6777 * meant(name);
            println!("CONVERTER {name}: {span:e} m across, meant {size:e} m");
            assert!(
                (span - size).abs() <= 1e-4 * size,
                "{name}: {span} m across, meant {size} m"
            );
        }
    }

    /// The AP242 file the pipe example ships, as the STEP converter writes it.
    #[test]
    fn the_pipe_example_states_millimetres() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pipe/fluid.step");
        assert_eq!(
            stated_length_unit(&path),
            stated(LengthUnit::Millimetre, MILLIMETRES)
        );
    }

    #[test]
    fn only_the_unit_a_context_assigns_counts() {
        // A stray inch nothing assigns, beside the context's millimetres.
        let stray = "#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));
#40=(CONVERSION_BASED_UNIT('INCH',#41)LENGTH_UNIT()NAMED_UNIT(#5));
#41=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#1);";
        assert_eq!(
            unit_of(&with_length(stray)),
            stated(LengthUnit::Millimetre, MILLIMETRES)
        );
        // A length unit with no context assigning it states nothing.
        let alone = step("#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));");
        assert_eq!(
            unit_of(&alone),
            StepUnit::Unstated("states no length unit".into())
        );
        // Two contexts with the same unit agree.
        let same = with_length("#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));")
            .replace(
                "ENDSEC;\nEND",
                "#20=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#1,#2,#3))REPRESENTATION_CONTEXT('',''));\nENDSEC;\nEND",
            );
        assert_eq!(unit_of(&same), stated(LengthUnit::Millimetre, MILLIMETRES));
    }

    #[test]
    fn contexts_with_different_units_state_none() {
        let two = with_length(
            "#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));
#21=(CONVERSION_BASED_UNIT('INCH',#22)LENGTH_UNIT()NAMED_UNIT(#5));
#22=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#1);
#20=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#21,#2,#3))REPRESENTATION_CONTEXT('',''));",
        );
        assert_eq!(
            unit_of(&two),
            StepUnit::NotUsable {
                reason: "states several length units (mm, in)".into(),
                scale: Some(MILLIMETRES)
            }
        );
        // One of them the converter writes as its own numbers: which it
        // used cannot be told.
        let raw = two.replace("#22=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#1);", "");
        assert_eq!(
            unit_of(&raw),
            StepUnit::NotUsable {
                reason: "states several length units (mm, in)".into(),
                scale: None
            }
        );
    }

    #[test]
    fn a_unit_fluidcraft_does_not_offer_is_said() {
        let micro = with_length("#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MICRO.,.METRE.));");
        assert_eq!(
            unit_of(&micro),
            StepUnit::NotUsable {
                reason: "states its length unit as micrometre, which Fluidcraft does not offer"
                    .into(),
                scale: Some(MILLIMETRES)
            }
        );
        let kilo = with_length("#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.KILO.,.METRE.));");
        assert_eq!(
            unit_of(&kilo).reason(),
            Some("states its length unit as kilometre, which Fluidcraft does not offer")
        );
        assert_eq!(unit_of(&kilo).converter_scale(), Some(MILLIMETRES));
        let mil = with_length(
            "#1=(CONVERSION_BASED_UNIT('MIL',#4)LENGTH_UNIT()NAMED_UNIT(#5));
#4=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(0.0254),#6);
#6=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));",
        );
        assert_eq!(
            unit_of(&mil),
            StepUnit::NotUsable {
                reason: "states its length unit as mil, which Fluidcraft does not offer".into(),
                scale: Some(MILLIMETRES)
            }
        );
        // A unit known by a name Fluidcraft does not know: its numbers are
        // in no known unit.
        let named =
            with_length("#1=(CONVERSION_BASED_UNIT('FURLONG',#4)LENGTH_UNIT()NAMED_UNIT(#5));");
        assert_eq!(
            unit_of(&named),
            StepUnit::NotUsable {
                reason: "states its length unit as furlong, which Fluidcraft does not offer".into(),
                scale: None
            }
        );
    }

    /// Strings and comments that look like units are not read as units.
    #[test]
    fn strings_and_comments_are_not_instances() {
        let text = with_length(
            "/* #1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.)); */
#30=PRODUCT('a;b''#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.));','x','',());
#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));",
        );
        assert_eq!(unit_of(&text), stated(LengthUnit::Millimetre, MILLIMETRES));
    }

    #[test]
    fn missing_and_malformed_input_states_none_without_panicking() {
        assert_eq!(unit_of(""), StepUnit::Unstated("is not a STEP file".into()));
        assert_eq!(
            unit_of("solid part\nendsolid part\n"),
            StepUnit::Unstated("is not a STEP file".into())
        );
        assert_eq!(
            unit_of(&step("#10=CARTESIAN_POINT('',(0.,0.,0.));")),
            StepUnit::Unstated("states no length unit".into())
        );
        // Truncated, unbalanced, references to nothing, a loop of references.
        for data in [
            "#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.)",
            "#9=(GLOBAL_UNIT_ASSIGNED_CONTEXT((#1,#2,#3)",
            "#9=GLOBAL_UNIT_ASSIGNED_CONTEXT((#77));",
            "#9=GLOBAL_UNIT_ASSIGNED_CONTEXT((#1));#1=(CONVERSION_BASED_UNIT('X',#4)LENGTH_UNIT());#4=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(2.),#1);",
            "#9=GLOBAL_UNIT_ASSIGNED_CONTEXT(((((;#1=SI_UNIT();#=;#x=SI_UNIT(.MILLI.,.METRE.);'",
            "#9=GLOBAL_UNIT_ASSIGNED_CONTEXT((#1));#1=(CONVERSION_BASED_UNIT('INCH',#4)LENGTH_UNIT());#4=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(NaN),#1);",
        ] {
            let _ = unit_of(&step(data));
        }
        let mut garbage = b"ISO-10303-21;".to_vec();
        garbage.extend((0..200_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8));
        let _ = stated_length_unit_in(garbage.as_slice(), HEAD_LIMIT);
        assert!(matches!(
            stated_length_unit(Path::new("no/such/part.step")),
            StepUnit::Unstated(_)
        ));
    }

    /// Only `limit` bytes are read: a unit past it is not seen.
    #[test]
    fn reading_stops_at_the_limit() {
        let text = with_length("#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));");
        let padding = "#100=CARTESIAN_POINT('',(0.,0.,0.));\n".repeat(1000);
        let late = text.replace("DATA;\n", &format!("DATA;\n{padding}"));
        assert_eq!(
            stated_length_unit_in(late.as_bytes(), HEAD_LIMIT),
            stated(LengthUnit::Millimetre, MILLIMETRES)
        );
        // Not read: the unit may be there, and the converter then writes
        // millimetres.
        assert_eq!(
            stated_length_unit_in(late.as_bytes(), padding.len() as u64),
            StepUnit::NotUsable {
                reason: "is larger than Fluidcraft reads for its unit, and no length unit was found in the parts read".into(),
                scale: Some(MILLIMETRES)
            }
        );
        // An instance longer than the instance limit is skipped, not kept.
        let long = format!(
            "#50=PRODUCT('{}','','',());",
            "x".repeat(INSTANCE_LIMIT * 2)
        );
        let text = text.replace("DATA;\n", &format!("DATA;\n{long}\n"));
        assert_eq!(unit_of(&text), stated(LengthUnit::Millimetre, MILLIMETRES));
    }

    /// A file larger than the start and end read: its unit near the end is
    /// found, from the first instance that starts a line; one in between
    /// is not, and counts as not read.
    #[test]
    fn the_end_of_a_large_file_is_read_too() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let mm = "#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));";
        let padding = "#100=PRODUCT('it''s a ;\n#2=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.));','','',());\n".repeat(2000);
        // The context and its unit after the padding, at the end.
        let late = step(&format!("{padding}{mm}\n{CONTEXT}"));
        let path = dir.path().join("late.step");
        std::fs::write(&path, &late).unwrap();
        let (head, tail) = (padding.len() as u64 / 2, 4096);
        assert!(late.len() as u64 > head + tail);
        assert_eq!(
            read_path(&path, head, tail),
            stated(LengthUnit::Millimetre, MILLIMETRES)
        );
        // In the middle, neither read.
        let middle = step(&format!("{padding}{mm}\n{CONTEXT}\n{padding}"));
        std::fs::write(&path, &middle).unwrap();
        assert_eq!(
            read_path(&path, head, tail).reason(),
            Some("is larger than Fluidcraft reads for its unit, and no length unit was found in the parts read")
        );
        // A file no larger than both is read whole.
        assert_eq!(
            read_path(&path, middle.len() as u64, 0),
            stated(LengthUnit::Millimetre, MILLIMETRES)
        );
    }

    /// Many measures with a unit (as in a file with many tolerances) do not
    /// crowd out the units and contexts.
    #[test]
    fn many_measures_do_not_crowd_out_the_units() {
        let measures: String = (1000..1000 + KEPT_LIMIT / 80 + 1000)
            .map(|id| {
                format!("#{id}=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),#1,'distance_accuracy_value','x');\n")
            })
            .collect();
        let text = step(&format!(
            "{measures}#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.CENTI.,.METRE.));\n{CONTEXT}"
        ));
        assert!(text.len() > KEPT_LIMIT);
        assert_eq!(unit_of(&text), stated(LengthUnit::Centimetre, MILLIMETRES));
    }

    /// A reader that fails with the queued errors before reading its data
    /// (#201).
    struct FlakyRead {
        fails: std::collections::VecDeque<std::io::Error>,
        data: std::io::Cursor<Vec<u8>>,
    }

    impl Read for FlakyRead {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.fails.pop_front() {
                Some(error) => Err(error),
                None => self.data.read(buf),
            }
        }
    }

    /// The unit a file states is the unit itself: Stated says it, and the
    /// other variants say none (#201).
    #[test]
    fn the_unit_a_file_states_is_the_unit_itself() {
        assert_eq!(
            StepUnit::Stated {
                unit: LengthUnit::Foot,
                scale: Some(0.3048)
            }
            .unit(),
            Some(LengthUnit::Foot)
        );
        assert_eq!(
            StepUnit::NotUsable {
                reason: "r".into(),
                scale: None
            }
            .unit(),
            None
        );
        assert_eq!(StepUnit::Unstated("r".into()).unit(), None);
        assert_eq!(
            unit_of(&with_length(
                "#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));"
            ))
            .unit(),
            Some(LengthUnit::Millimetre)
        );
    }

    /// A read that fails once: an interrupted read is tried again, and any
    /// other error is said, not swallowed (#201).
    #[test]
    fn a_read_that_fails_once_is_retried_or_reported() {
        let text = with_length("#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));");
        let interrupted = FlakyRead {
            fails: [std::io::ErrorKind::Interrupted.into()].into(),
            data: std::io::Cursor::new(text.as_bytes().to_vec()),
        };
        assert_eq!(
            stated_length_unit_in(interrupted, HEAD_LIMIT),
            stated(LengthUnit::Millimetre, MILLIMETRES)
        );
        let other = FlakyRead {
            fails: [std::io::Error::other("boom")].into(),
            data: std::io::Cursor::new(text.as_bytes().to_vec()),
        };
        assert_eq!(
            stated_length_unit_in(other, HEAD_LIMIT).reason(),
            Some("cannot be read (boom)")
        );
    }

    /// A directory is not a regular file: it states no unit, and says why,
    /// instead of being read as one (#201).
    #[cfg(unix)]
    #[test]
    fn a_directory_is_not_a_regular_file() {
        let dir = crate::test_dirs::tempdir().unwrap();
        assert_eq!(
            stated_length_unit(dir.path()).reason(),
            Some("is not a regular file")
        );
    }

    /// A file no larger than the start and end reads together is read
    /// whole: a unit instance straddling the start read's edge is still
    /// found, because the whole file was read (#201).
    #[test]
    fn a_unit_straddling_the_read_edge_is_found_when_the_file_is_small() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let path = dir.path().join("edge.step");
        let (head, tail) = (2000u64, 800u64);
        let unit = "#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));";
        let mut text = String::from("ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n");
        while text.len() + 30 < head as usize - 10 {
            text.push_str("#100=PRODUCT('pad','','',());\n");
        }
        while text.len() < head as usize - 10 {
            text.push(' ');
        }
        text.push_str(unit);
        text.push('\n');
        text.push_str(CONTEXT);
        while text.len() < (head + tail) as usize {
            text.push(' ');
        }
        assert_eq!(text.len(), (head + tail) as usize);
        std::fs::write(&path, &text).unwrap();
        assert_eq!(
            read_path(&path, head, tail),
            stated(LengthUnit::Millimetre, MILLIMETRES)
        );
    }

    /// A unit instance as long as the instance limit allows is kept and
    /// read; only one past the limit is skipped (#201).
    #[test]
    fn a_unit_instance_near_the_instance_limit_is_read() {
        let pad = "p".repeat(2000);
        let text = with_length(&format!(
            "#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.),'{pad}');"
        ));
        assert_eq!(unit_of(&text), stated(LengthUnit::Millimetre, MILLIMETRES));
    }

    /// Measures alone, more than a megabyte of kept bytes but far below the
    /// four megabytes kept: they state no unit, and mark no gap (#201).
    #[test]
    fn measures_alone_state_no_unit_without_marking_a_gap() {
        let measures: String = (1000..1000 + 13000)
            .map(|id| {
                format!("#{id}=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),#1,'distance_accuracy_value','x');\n")
            })
            .collect();
        let text = step(&measures);
        assert!(text.len() > 1024 * 1024);
        assert!(text.len() < 4 * 1024 * 1024);
        assert_eq!(
            unit_of(&text),
            StepUnit::Unstated("states no length unit".into())
        );
    }

    /// The converter's version is asked once per converter path in a
    /// session: the second answer comes from the cache (#201).
    #[cfg(unix)]
    #[test]
    fn the_converter_version_is_asked_once_per_converter_path() {
        let dir = crate::test_dirs::tempdir().unwrap();
        let path = dir.path().join("good-cached");
        crate::test_scripts::write(
            &path,
            "#!/bin/sh\n[ \"$1\" = --version ] && echo 'solidcraft-cli 9.8.7'\n",
        );
        assert_eq!(converter_version_cached(&path).as_deref(), Some("9.8.7"));
        assert_eq!(converter_version_cached(&path).as_deref(), Some("9.8.7"));
        assert_eq!(
            converter_version_cached(&dir.path().join("missing-cached")),
            None
        );
    }

    /// A file within the start and end reads is read whole, so its unit is
    /// found wherever it lies: the end read covers the whole of
    /// TAIL_LIMIT, not a corner of it (#201).
    #[test]
    fn a_unit_beyond_the_start_read_is_found_within_the_end_read() {
        use std::io::Write;
        let dir = crate::test_dirs::tempdir().unwrap();
        let path = dir.path().join("big.step");
        // Larger than the start read, smaller than start plus end: read
        // whole. The unit lies a megabyte past the start read's end, in no
        // corner the end read could miss.
        let len = 68 * 1024 * 1024;
        let mut file = std::fs::File::create(&path).unwrap();
        file.set_len(len as u64).unwrap();
        file.seek(std::io::SeekFrom::Start(0)).unwrap();
        file.write_all(b"ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n")
            .unwrap();
        let at = (64 * 1024 * 1024 + 1024 * 1024) as u64;
        file.seek(std::io::SeekFrom::Start(at)).unwrap();
        // The leading ";" ends the run of unread zeros before the unit:
        // the scanner keeps at most INSTANCE_LIMIT bytes of one statement,
        // and a stray ";" is no instance.
        file.write_all(
            format!(";\n#1=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n{CONTEXT}\n")
                .as_bytes(),
        )
        .unwrap();
        drop(file);
        assert_eq!(
            stated_length_unit(&path),
            stated(LengthUnit::Millimetre, MILLIMETRES)
        );
    }
}
