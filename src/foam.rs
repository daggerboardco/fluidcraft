//! Streaming, read-only parser for the OpenFOAM file subset that results viewing
//! needs: `FoamFile` headers, label/vector/face lists and volume-field
//! `internalField`s, in ASCII or binary, optionally gzip-compressed.
//!
//! Dictionaries are never executed: `#` directives and `$` substitutions are
//! rejected wherever they are met, and reading a field stops after its
//! `internalField`, so boundary entries are never interpreted.
use anyhow::{bail, ensure, Context, Result};
use std::io::{BufRead, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The reader was cancelled through [`Progress::cancel`].
#[derive(Debug, thiserror::Error)]
#[error("loading cancelled")]
pub struct Cancelled;

/// Shared progress and cancellation for a load running on a worker thread.
#[derive(Debug, Default)]
pub struct Progress {
    cancel: AtomicBool,
    done: AtomicU64,
    total: AtomicU64,
    fixed: AtomicBool,
}
impl Progress {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    /// Fraction of the input bytes (compressed size for gzip) read so far.
    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 {
            return 0.0;
        }
        (self.done.load(Ordering::Relaxed) as f64 / total as f64).clamp(0.0, 1.0) as f32
    }
    /// Adds a file's size, unless the whole total was set up front.
    pub(crate) fn add_total(&self, bytes: u64) {
        if !self.fixed.load(Ordering::Relaxed) {
            self.total.fetch_add(bytes, Ordering::Relaxed);
        }
    }
    /// Sets the total for everything that will be read, before reading, so
    /// the fraction never goes back when another file is opened.
    pub(crate) fn set_total(&self, bytes: u64) {
        self.total.store(bytes, Ordering::Relaxed);
        self.fixed.store(true, Ordering::Relaxed);
    }
    pub(crate) fn check(&self) -> Result<()> {
        if self.cancelled() {
            return Err(Cancelled.into());
        }
        Ok(())
    }
}

/// Counts raw bytes read (for progress) and stops when cancelled.
pub(crate) struct Counting<'a, R> {
    pub inner: R,
    pub progress: &'a Progress,
}
impl<R: Read> Read for Counting<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.progress.cancelled() {
            return Err(std::io::Error::other(Cancelled));
        }
        let n = self.inner.read(buf)?;
        self.progress.done.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Ascii,
    Binary,
}

/// The parts of a `FoamFile` header this reader uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub format: Format,
    pub class: String,
    pub object: String,
    /// Binary label width in bytes (4 or 8).
    pub label_bytes: usize,
    /// Binary scalar width in bytes (4 or 8).
    pub scalar_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Word,
    Text,
    Punct(u8),
    End,
}

/// Byte-level tokenizer over a buffered stream; never looks ahead past the
/// token it returns, so binary list data can follow a `(` directly.
pub(crate) struct Lexer<R> {
    src: R,
    word: Vec<u8>,
    read: u64,
    limit: u64,
    pub header: Option<Header>,
}

const DELIMS: &[u8] = b"(){};[]\"";

impl<R: BufRead> Lexer<R> {
    pub fn new(src: R, limit: u64) -> Self {
        Self {
            src,
            word: Vec::with_capacity(64),
            read: 0,
            limit,
            header: None,
        }
    }
    fn io<T>(r: std::io::Result<T>) -> Result<T> {
        r.map_err(|e| {
            if e.get_ref().is_some_and(|inner| inner.is::<Cancelled>()) {
                anyhow::Error::new(Cancelled)
            } else {
                anyhow::Error::new(e).context("saved file unreadable")
            }
        })
    }
    fn peek(&mut self) -> Result<Option<u8>> {
        let buf = Self::io(self.src.fill_buf())?;
        Ok(buf.first().copied())
    }
    fn bump(&mut self) -> Result<()> {
        self.src.consume(1);
        self.read += 1;
        ensure!(
            self.read <= self.limit,
            "saved file exceeds the file size limit"
        );
        Ok(())
    }
    fn skip_space(&mut self) -> Result<()> {
        while let Some(b) = self.peek()? {
            if b.is_ascii_whitespace() {
                self.bump()?;
            } else if b == b'/' {
                self.bump()?;
                match self.peek()? {
                    Some(b'/') => {
                        while let Some(b) = self.peek()? {
                            self.bump()?;
                            if b == b'\n' {
                                break;
                            }
                        }
                    }
                    Some(b'*') => {
                        self.bump()?;
                        let mut star = false;
                        loop {
                            let b = self.peek()?.context("unterminated comment")?;
                            self.bump()?;
                            if star && b == b'/' {
                                break;
                            }
                            star = b == b'*';
                        }
                    }
                    _ => bail!("unsupported token"),
                }
            } else {
                return Ok(());
            }
        }
        Ok(())
    }
    fn token(&mut self) -> Result<Kind> {
        self.skip_space()?;
        self.word.clear();
        let Some(b) = self.peek()? else {
            return Ok(Kind::End);
        };
        ensure!(
            b != b'#' && b != b'$',
            "dictionary directives and substitutions are not supported"
        );
        if b == b'"' {
            self.bump()?;
            loop {
                let b = self.peek()?.context("unterminated string")?;
                self.bump()?;
                if b == b'"' {
                    break;
                }
                ensure!(b != b'\\', "escaped strings are not supported");
                ensure!(self.word.len() < 4096, "string too long");
                self.word.push(b);
            }
            return Ok(Kind::Text);
        }
        if DELIMS.contains(&b) {
            self.bump()?;
            return Ok(Kind::Punct(b));
        }
        while let Some(b) = self.peek()? {
            if b.is_ascii_whitespace() || DELIMS.contains(&b) || b == b'/' {
                break;
            }
            ensure!(b != b'$', "substitutions are not supported");
            ensure!(self.word.len() < 256, "token too long");
            self.word.push(b);
            self.bump()?;
        }
        Ok(Kind::Word)
    }
    fn word(&mut self) -> Result<&str> {
        ensure!(self.token()? == Kind::Word, "expected a word");
        std::str::from_utf8(&self.word).context("text input required")
    }
    fn expect_word(&mut self, s: &str) -> Result<()> {
        ensure!(self.word()? == s, "expected {s}");
        Ok(())
    }
    fn expect(&mut self, p: u8) -> Result<()> {
        ensure!(
            self.token()? == Kind::Punct(p),
            "expected '{}'",
            char::from(p)
        );
        Ok(())
    }
    fn label(&mut self) -> Result<u64> {
        ensure!(self.token()? == Kind::Word, "expected an integer");
        parse_label(&self.word)
    }
    fn scalar(&mut self) -> Result<f64> {
        ensure!(self.token()? == Kind::Word, "expected a number");
        parse_scalar(&self.word)
    }
    fn raw(&mut self, out: &mut [u8]) -> Result<()> {
        let r = self.src.read_exact(out);
        if let Err(e) = &r {
            if e.kind() == std::io::ErrorKind::UnexpectedEof {
                bail!("truncated binary list");
            }
        }
        Self::io(r)?;
        self.read += out.len() as u64;
        ensure!(
            self.read <= self.limit,
            "saved file exceeds the file size limit"
        );
        Ok(())
    }

    /// Reads `FoamFile { … }` and checks the class against `classes`.
    pub fn header(&mut self, classes: &[&str], object: Option<&str>) -> Result<Header> {
        self.expect_word("FoamFile")?;
        self.expect(b'{')?;
        let (mut format, mut class, mut name, mut arch) = (None, None, None, None);
        loop {
            match self.token()? {
                Kind::Punct(b'}') => break,
                // A stray `;` after a sub-dictionary.
                Kind::Punct(b';') => continue,
                Kind::Word => {}
                _ => bail!("malformed header"),
            }
            let key = String::from_utf8(self.word.clone()).context("text input required")?;
            // Other entries (version, originalName, notes, …) carry nothing used here.
            if !matches!(key.as_str(), "format" | "class" | "object" | "arch") {
                self.skip_header_entry()?;
                continue;
            }
            let value = match self.token()? {
                Kind::Word | Kind::Text => {
                    String::from_utf8(self.word.clone()).context("text input required")?
                }
                _ => bail!("malformed header"),
            };
            self.expect(b';')?;
            let slot = match key.as_str() {
                "format" => &mut format,
                "class" => &mut class,
                "object" => &mut name,
                "arch" => &mut arch,
                _ => unreachable!("filtered above"),
            };
            ensure!(slot.is_none(), "repeated header entry");
            *slot = Some(value);
        }
        let format = match format.as_deref() {
            Some("ascii") => Format::Ascii,
            Some("binary") => Format::Binary,
            _ => bail!("unsupported or missing format"),
        };
        let class = class.context("incomplete header")?;
        ensure!(
            classes.contains(&class.as_str()),
            "unsupported class {class}"
        );
        let name = name.context("incomplete header")?;
        if let Some(object) = object {
            ensure!(name == object, "object mismatch");
        }
        let (mut label_bytes, mut scalar_bytes) = (4, 8);
        if let Some(arch) = arch {
            for part in arch.split(';') {
                match part.split_once('=') {
                    Some(("label", "32")) => label_bytes = 4,
                    Some(("label", "64")) => label_bytes = 8,
                    Some(("scalar", "32")) => scalar_bytes = 4,
                    Some(("scalar", "64")) => scalar_bytes = 8,
                    None if part == "LSB" || part.is_empty() => {}
                    _ => bail!("unsupported binary architecture {arch}"),
                }
            }
        }
        let header = Header {
            format,
            class,
            object: name,
            label_bytes,
            scalar_bytes,
        };
        self.header = Some(header.clone());
        Ok(header)
    }
    fn fmt(&self) -> &Header {
        self.header.as_ref().expect("header read first")
    }

    /// `N ( … )` or `N { value }`; returns the count and whether it is uniform.
    fn list_start(&mut self, limit: u64, what: &str) -> Result<(usize, bool)> {
        let n = self.label()?;
        ensure!(n <= limit, "{what} count {n} exceeds the limit of {limit}");
        match self.token()? {
            Kind::Punct(b'(') => Ok((n as usize, false)),
            Kind::Punct(b'{') => Ok((n as usize, true)),
            _ => bail!("expected a list"),
        }
    }
    /// Decodes `n` binary items of `width` bytes in bounded chunks, so the
    /// raw bytes are never held next to the decoded list.
    fn binary_each(
        &mut self,
        width: usize,
        n: usize,
        mut each: impl FnMut(&[u8]) -> Result<()>,
    ) -> Result<()> {
        const CHUNK: usize = 1 << 16;
        let mut buf = vec![0; CHUNK * width];
        let mut left = n;
        while left > 0 {
            let k = left.min(CHUNK);
            let chunk = &mut buf[..k * width];
            self.raw(chunk)?;
            for item in chunk.chunks_exact(width) {
                each(item)?;
            }
            left -= k;
        }
        Ok(())
    }

    /// A list of labels, each below `bound`.
    pub fn labels(&mut self, limit: u64, bound: u64, what: &str) -> Result<Vec<u32>> {
        let (n, uniform) = self.list_start(limit, what)?;
        let check = |v: u64| -> Result<u32> {
            ensure!(
                v < bound && v <= u32::MAX as u64,
                "{what} index out of range"
            );
            Ok(v as u32)
        };
        if uniform {
            let v = check(self.label()?)?;
            self.expect(b'}')?;
            return Ok(vec![v; n]);
        }
        let mut out = Vec::with_capacity(reserve(n));
        if self.fmt().format == Format::Binary {
            let width = self.fmt().label_bytes;
            self.binary_each(width, n, |c| {
                let v = if width == 4 {
                    i32::from_le_bytes(c.try_into().unwrap()) as i64
                } else {
                    i64::from_le_bytes(c.try_into().unwrap())
                };
                ensure!(v >= 0, "negative {what} index");
                out.push(check(v as u64)?);
                Ok(())
            })?;
        } else {
            for _ in 0..n {
                out.push(check(self.label()?)?);
            }
        }
        self.expect(b')')?;
        Ok(out)
    }

    /// Binary scalars, `per` at a time (1 for scalars, 3 for vectors).
    fn scalars_binary<T>(
        &mut self,
        n: usize,
        per: usize,
        mut make: impl FnMut(&[f64]) -> T,
    ) -> Result<Vec<T>> {
        let width = self.fmt().scalar_bytes;
        let mut out = Vec::with_capacity(reserve(n));
        let mut item = [0.0; 3];
        let mut k = 0;
        self.binary_each(width, n * per, |c| {
            let v = if width == 8 {
                f64::from_le_bytes(c.try_into().unwrap())
            } else {
                f32::from_le_bytes(c.try_into().unwrap()) as f64
            };
            item[k] = finite(v)?;
            k += 1;
            if k == per {
                out.push(make(&item[..per]));
                k = 0;
            }
            Ok(())
        })?;
        Ok(out)
    }
    fn vector_ascii(&mut self) -> Result<[f64; 3]> {
        self.expect(b'(')?;
        let v = [self.scalar()?, self.scalar()?, self.scalar()?];
        self.expect(b')')?;
        Ok(v)
    }

    /// A list of 3-vectors (`vectorField` points or `List<vector>` values),
    /// each mapped as it is read.
    pub fn vectors<T: Clone>(
        &mut self,
        limit: u64,
        what: &str,
        map: impl Fn([f64; 3]) -> T,
    ) -> Result<Vec<T>> {
        let (n, uniform) = self.list_start(limit, what)?;
        if uniform {
            let v = map(self.vector_ascii()?);
            self.expect(b'}')?;
            return Ok(vec![v; n]);
        }
        let out = if self.fmt().format == Format::Binary {
            self.scalars_binary(n, 3, |c| map([c[0], c[1], c[2]]))?
        } else {
            let mut out = Vec::with_capacity(reserve(n));
            for _ in 0..n {
                out.push(map(self.vector_ascii()?));
            }
            out
        };
        self.expect(b')')?;
        Ok(out)
    }

    pub fn scalars(&mut self, limit: u64, what: &str) -> Result<Vec<f64>> {
        let (n, uniform) = self.list_start(limit, what)?;
        if uniform {
            let v = self.scalar()?;
            self.expect(b'}')?;
            return Ok(vec![v; n]);
        }
        let out = if self.fmt().format == Format::Binary {
            self.scalars_binary(n, 1, |c| c[0])?
        } else {
            let mut out = Vec::with_capacity(reserve(n));
            for _ in 0..n {
                out.push(self.scalar()?);
            }
            out
        };
        self.expect(b')')?;
        Ok(out)
    }

    /// `faceList` (`N ( k(a b c) … )`) or `faceCompactList` (offsets, then
    /// labels) as compact offsets and point labels.
    pub fn faces(&mut self, limits: &crate::fields::Limits, points: u64) -> Result<Faces> {
        let class = self.fmt().class.clone();
        let faces = if class == "faceCompactList" {
            let offsets = self.labels(limits.faces + 1, u64::MAX, "face offset")?;
            let labels = self.labels(limits.face_points, points, "face point")?;
            Faces { offsets, labels }
        } else {
            ensure!(
                self.fmt().format == Format::Ascii,
                "binary faces must be a faceCompactList"
            );
            let (n, uniform) = self.list_start(limits.faces, "face")?;
            ensure!(!uniform, "uniform face list unsupported");
            let mut offsets = Vec::with_capacity(reserve(n + 1));
            let mut labels = Vec::with_capacity(reserve(n * 4));
            offsets.push(0);
            for _ in 0..n {
                let k = self.label()?;
                ensure!(k <= 1 << 16, "face size out of range");
                self.expect(b'(')?;
                for _ in 0..k {
                    let v = self.label()?;
                    ensure!(v < points, "face point index out of range");
                    labels.push(v as u32);
                }
                self.expect(b')')?;
                ensure!(
                    labels.len() as u64 <= limits.face_points,
                    "face point count exceeds the limit of {}",
                    limits.face_points
                );
                offsets.push(labels.len() as u32);
            }
            self.expect(b')')?;
            Faces { offsets, labels }
        };
        faces.validate()?;
        Ok(faces)
    }

    /// Accepts an optional trailing `;` then end of input.
    pub fn end(&mut self) -> Result<()> {
        let mut t = self.token()?;
        if t == Kind::Punct(b';') {
            t = self.token()?;
        }
        ensure!(t == Kind::End, "unexpected trailing data");
        Ok(())
    }

    /// Skips an unused header entry's value: `value;` or a `{ … }` dictionary.
    fn skip_header_entry(&mut self) -> Result<()> {
        let mut depth = 0usize;
        let mut first = true;
        let mut dictionary = false;
        loop {
            match self.token()? {
                Kind::Punct(b'{') if first => {
                    dictionary = true;
                    depth += 1;
                }
                Kind::Punct(b'(' | b'{' | b'[') => depth += 1,
                Kind::Punct(b')' | b'}' | b']') => {
                    ensure!(depth > 0, "malformed header");
                    depth -= 1;
                    if depth == 0 && dictionary {
                        return Ok(());
                    }
                }
                Kind::Punct(b';') if depth == 0 => return Ok(()),
                Kind::End => bail!("truncated header"),
                _ => {}
            }
            first = false;
            ensure!(depth <= 64, "nesting limit exceeded");
        }
    }
    /// Skips one value up to and including its `;`, balancing brackets.
    fn skip_entry(&mut self) -> Result<()> {
        let mut depth = 0usize;
        loop {
            match self.token()? {
                Kind::Punct(b'(' | b'{' | b'[') => depth += 1,
                Kind::Punct(b')' | b'}' | b']') => {
                    ensure!(depth > 0, "unbalanced syntax");
                    depth -= 1;
                }
                Kind::Punct(b';') if depth == 0 => return Ok(()),
                Kind::End => bail!("truncated entry"),
                _ => {}
            }
            ensure!(depth <= 64, "nesting limit exceeded");
        }
    }
    /// `polyBoundaryMesh`: patch name, type and face range.
    pub fn boundary(&mut self, limit: u64) -> Result<Vec<RawPatch>> {
        let n = self.label()?;
        ensure!(n <= limit, "patch count exceeds the limit of {limit}");
        self.expect(b'(')?;
        let mut patches = Vec::with_capacity(reserve(n as usize));
        for _ in 0..n {
            let name = self.word()?.to_owned();
            self.expect(b'{')?;
            let (mut kind, mut faces, mut start, mut groups) = (None, None, None, Vec::new());
            loop {
                match self.token()? {
                    Kind::Punct(b'}') => break,
                    Kind::Word => {}
                    _ => bail!("malformed boundary entry"),
                }
                let key = String::from_utf8(self.word.clone()).context("text input required")?;
                match key.as_str() {
                    "type" => kind = Some(self.word()?.to_owned()),
                    "nFaces" => faces = Some(self.label()?),
                    "startFace" => start = Some(self.label()?),
                    "inGroups" => {
                        // `List<word> 2(a b)` or `2(a b)`.
                        let mut t = self.token()?;
                        if t == Kind::Word && self.word.starts_with(b"List<") {
                            t = self.token()?;
                        }
                        ensure!(t == Kind::Word, "malformed inGroups");
                        let k = parse_label(&self.word)?;
                        ensure!(k <= 64, "too many groups");
                        self.expect(b'(')?;
                        for _ in 0..k {
                            groups.push(self.word()?.to_owned());
                        }
                        self.expect(b')')?;
                        self.expect(b';')?;
                        continue;
                    }
                    _ => {
                        self.skip_entry()?;
                        continue;
                    }
                }
                self.expect(b';')?;
            }
            patches.push(RawPatch {
                name,
                kind: kind.context("patch without type")?,
                groups,
                faces: faces.context("patch without nFaces")?,
                start: start.context("patch without startFace")?,
            });
        }
        self.expect(b')')?;
        self.end()?;
        Ok(patches)
    }

    /// Reads a volume field's dimensions and internal field, then stops:
    /// boundary entries are never read.
    /// The `dimensions` entry, read up to the `internalField` keyword.
    fn dimensions_to_internal_field(&mut self) -> Result<[f64; 7]> {
        let mut dimensions = None;
        loop {
            let key = self.word()?.to_owned();
            match key.as_str() {
                "dimensions" => {
                    ensure!(dimensions.is_none(), "repeated dimensions");
                    self.expect(b'[')?;
                    dimensions = Some(self.dimensions_body()?);
                    self.expect(b';')?;
                }
                "internalField" => break,
                "boundaryField" => bail!("internalField missing"),
                _ => self.skip_entry()?,
            }
        }
        dimensions.context("dimensions missing")
    }

    /// The exponents inside a `dimensions` entry's brackets: seven numbers,
    /// a named dimension set (#307), or nothing when dimensionless.
    fn dimensions_body(&mut self) -> Result<[f64; 7]> {
        match self.token()? {
            // `dimensions [];` — dimensionless.
            Kind::Punct(b']') => Ok([0.0; 7]),
            Kind::Word => {
                let word = std::str::from_utf8(&self.word).context("text input required")?;
                match parse_scalar(word.as_bytes()) {
                    Ok(first) => {
                        let mut d = [0.0; 7];
                        d[0] = first;
                        for v in &mut d[1..] {
                            *v = self.scalar()?;
                        }
                        self.expect(b']')?;
                        Ok(d)
                    }
                    Err(err) => {
                        // A named set never contains a digit; a token that
                        // does was meant to be a number, so its own parse
                        // error is the honest one to report.
                        if word.bytes().any(|b| b.is_ascii_digit()) {
                            return Err(err);
                        }
                        let d = named_dimensions(word)?;
                        self.expect(b']')?;
                        Ok(d)
                    }
                }
            }
            // A quoted name, as OpenFOAM's own reader accepts.
            Kind::Text => {
                let name = std::str::from_utf8(&self.word).context("text input required")?;
                let d = named_dimensions(name)?;
                self.expect(b']')?;
                Ok(d)
            }
            _ => bail!("unsupported dimensions entry"),
        }
    }

    /// A volVectorField's internal values with their components kept.
    pub fn internal_vectors(&mut self, cells: usize) -> Result<([f64; 7], Vec<[f64; 3]>)> {
        let dimensions = self.dimensions_to_internal_field()?;
        let values = match self.word()? {
            "uniform" => vec![self.vector_ascii()?; cells],
            "nonuniform" => {
                ensure!(self.word()? == "List<vector>", "expected List<vector>");
                let v = self.vectors(cells as u64, "field value", |v| v)?;
                ensure!(v.len() == cells, "field/cell count mismatch");
                v
            }
            _ => bail!("unsupported internal field encoding"),
        };
        self.expect(b';')?;
        Ok((dimensions, values))
    }

    pub fn internal_field(&mut self, cells: usize, vector: bool) -> Result<([f64; 7], Vec<f64>)> {
        let dimensions = self.dimensions_to_internal_field()?;
        let values = match self.word()? {
            "uniform" => {
                let v = if vector {
                    magnitude(self.vector_ascii()?)
                } else {
                    self.scalar()?
                };
                vec![v; cells]
            }
            "nonuniform" => {
                let list = self.word()?.to_owned();
                let v = if vector {
                    ensure!(list == "List<vector>", "expected List<vector>");
                    self.vectors(cells as u64, "field value", magnitude)?
                } else {
                    ensure!(list == "List<scalar>", "expected List<scalar>");
                    self.scalars(cells as u64, "field value")?
                };
                ensure!(v.len() == cells, "field/cell count mismatch");
                v
            }
            _ => bail!("unsupported internal field encoding"),
        };
        self.expect(b';')?;
        Ok((dimensions, values))
    }
}

/// Up-front reservation for a list of `n` items: capped, so a count that
/// passes the limits but is not backed by data never reserves much; lists
/// grow as items are actually read.
fn reserve(n: usize) -> usize {
    n.min(1 << 16)
}
fn magnitude(v: [f64; 3]) -> f64 {
    v[0].hypot(v[1]).hypot(v[2])
}
fn finite(v: f64) -> Result<f64> {
    ensure!(
        v.is_finite() && v.abs() <= 1e100,
        "nonfinite or excessive number"
    );
    Ok(v)
}
fn parse_label(word: &[u8]) -> Result<u64> {
    ensure!(
        !word.is_empty() && word.len() <= 19 && word.iter().all(u8::is_ascii_digit),
        "invalid index/count"
    );
    Ok(word.iter().fold(0u64, |n, d| n * 10 + u64::from(d - b'0')))
}
fn parse_scalar(word: &[u8]) -> Result<f64> {
    let s = std::str::from_utf8(word).context("invalid number")?;
    ensure!(
        s.bytes()
            .all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b)),
        "invalid number"
    );
    finite(s.parse().context("invalid number")?)
}

/// Field files can give a `dimensions` entry as one name instead of the
/// seven exponents (`[velocity]`, `[turbulentViscosity]`, …; #307): OpenFOAM
/// 14's tutorials and templates ship them that way, and its own reader
/// resolves the names through `dimensions::table`
/// (src/OpenFOAM/dimensionSet/dimensions.C). This table is that registry,
/// dumped from OpenFOAM 14; the exponents are kg m s K mol A cd.
const NAMED_DIMENSIONS: [(&str, [f64; 7]); 54] = [
    ("acceleration", [0.0, 1.0, -2.0, 0.0, 0.0, 0.0, 0.0]),
    ("area", [0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("charge", [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0]),
    ("chargeDensity", [0.0, -3.0, 1.0, 0.0, 0.0, 1.0, 0.0]),
    ("compressibility", [0.0, -2.0, 2.0, 0.0, 0.0, 0.0, 0.0]),
    ("current", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]),
    ("density", [1.0, -3.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("dynamicDiffusivity", [1.0, -1.0, -1.0, 0.0, 0.0, 0.0, 0.0]),
    ("dynamicViscosity", [1.0, -1.0, -1.0, 0.0, 0.0, 0.0, 0.0]),
    ("electricPotential", [1.0, 2.0, -3.0, 0.0, 0.0, -1.0, 0.0]),
    ("energy", [1.0, 2.0, -2.0, 0.0, 0.0, 0.0, 0.0]),
    ("energyDensity", [1.0, -1.0, -2.0, 0.0, 0.0, 0.0, 0.0]),
    ("entropy", [1.0, 2.0, -2.0, -1.0, 0.0, 0.0, 0.0]),
    ("force", [1.0, 1.0, -2.0, 0.0, 0.0, 0.0, 0.0]),
    ("gasConstant", [0.0, 2.0, -2.0, -1.0, 0.0, 0.0, 0.0]),
    ("heatCapacity", [1.0, 2.0, -2.0, -1.0, 0.0, 0.0, 0.0]),
    ("heatFlux", [1.0, 2.0, -3.0, 0.0, 0.0, 0.0, 0.0]),
    ("heatFluxDensity", [1.0, 0.0, -3.0, 0.0, 0.0, 0.0, 0.0]),
    ("kinematicDiffusivity", [0.0, 2.0, -1.0, 0.0, 0.0, 0.0, 0.0]),
    ("kinematicPressure", [0.0, 2.0, -2.0, 0.0, 0.0, 0.0, 0.0]),
    ("kinematicStress", [0.0, 2.0, -2.0, 0.0, 0.0, 0.0, 0.0]),
    ("kinematicViscosity", [0.0, 2.0, -1.0, 0.0, 0.0, 0.0, 0.0]),
    ("kineticEnergy", [1.0, 2.0, -2.0, 0.0, 0.0, 0.0, 0.0]),
    (
        "kineticEnergyDensity",
        [1.0, -1.0, -2.0, 0.0, 0.0, 0.0, 0.0],
    ),
    ("length", [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("luminousIntensity", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
    ("magneticFluxDensity", [1.0, 0.0, -2.0, 0.0, 0.0, -1.0, 0.0]),
    (
        "magneticFluxPressure",
        [1.0, 1.0, -3.0, 0.0, 0.0, -1.0, 0.0],
    ),
    ("mass", [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("massFlux", [1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0]),
    ("massFluxDensity", [1.0, -2.0, -1.0, 0.0, 0.0, 0.0, 0.0]),
    ("momentum", [1.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0]),
    ("momentumDensity", [1.0, -2.0, -1.0, 0.0, 0.0, 0.0, 0.0]),
    ("moles", [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
    ("power", [1.0, 2.0, -3.0, 0.0, 0.0, 0.0, 0.0]),
    ("powerDensity", [1.0, -1.0, -3.0, 0.0, 0.0, 0.0, 0.0]),
    ("pressure", [1.0, -1.0, -2.0, 0.0, 0.0, 0.0, 0.0]),
    ("rate", [0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0]),
    ("ReynoldsStress", [0.0, 2.0, -2.0, 0.0, 0.0, 0.0, 0.0]),
    ("specificEnergy", [0.0, 2.0, -2.0, 0.0, 0.0, 0.0, 0.0]),
    ("specificEntropy", [0.0, 2.0, -2.0, -1.0, 0.0, 0.0, 0.0]),
    (
        "specificHeatCapacity",
        [0.0, 2.0, -2.0, -1.0, 0.0, 0.0, 0.0],
    ),
    ("specificPower", [0.0, 2.0, -3.0, 0.0, 0.0, 0.0, 0.0]),
    ("temperature", [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]),
    ("thermalConductivity", [1.0, 1.0, -3.0, -1.0, 0.0, 0.0, 0.0]),
    ("time", [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0]),
    ("turbulentEpsilon", [0.0, 2.0, -3.0, 0.0, 0.0, 0.0, 0.0]),
    (
        "turbulentKineticEnergy",
        [0.0, 2.0, -2.0, 0.0, 0.0, 0.0, 0.0],
    ),
    ("turbulentOmega", [0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0]),
    ("turbulentViscosity", [0.0, 2.0, -1.0, 0.0, 0.0, 0.0, 0.0]),
    ("velocity", [0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0]),
    ("volume", [0.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("volumetricFlux", [0.0, 3.0, -1.0, 0.0, 0.0, 0.0, 0.0]),
    (
        "volumetricFluxDensity",
        [0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0],
    ),
];

/// The exponents a named dimension set has (#307), or an error naming the
/// set when this table has no such name.
fn named_dimensions(name: &str) -> Result<[f64; 7]> {
    NAMED_DIMENSIONS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, d)| *d)
        .with_context(|| format!("unknown named dimension set `{name}`"))
}

/// Faces as compact offsets into a point-label array.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Faces {
    pub offsets: Vec<u32>,
    pub labels: Vec<u32>,
}
impl Faces {
    pub fn len(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn face(&self, i: usize) -> &[u32] {
        &self.labels[self.offsets[i] as usize..self.offsets[i + 1] as usize]
    }
    fn validate(&self) -> Result<()> {
        ensure!(
            self.offsets.first() == Some(&0)
                && *self.offsets.last().unwrap() as usize == self.labels.len(),
            "inconsistent face offsets"
        );
        for w in self.offsets.windows(2) {
            // Widened and ordered first: hostile offsets never overflow.
            let (a, b) = (u64::from(w[0]), u64::from(w[1]));
            ensure!(b > a, "inconsistent face offsets");
            ensure!((3..=1024).contains(&(b - a)), "unsupported face size");
        }
        for i in 0..self.len() {
            let f = self.face(i);
            for (k, v) in f.iter().enumerate() {
                ensure!(*v != f[(k + 1) % f.len()], "repeated face vertex");
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawPatch {
    pub name: String,
    pub kind: String,
    pub groups: Vec<String>,
    pub faces: u64,
    pub start: u64,
}
