//! Bounded read-only static ASCII OpenFOAM visualization; never executes dictionaries.
use anyhow::{bail, ensure, Context, Result};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
const MAX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ITEMS: usize = 100_000;
#[derive(Debug)]
pub struct SavedField {
    pub source: PathBuf,
    pub time: String,
    pub name: String,
    pub dimensions: String,
    pub vector: bool,
    pub points: Vec<[f64; 3]>,
    /// Exterior faces colored with adjacent internal-cell values, not wall values.
    pub faces: Vec<(Vec<usize>, f64)>,
    pub range: [f64; 2],
}
fn component(s: &str) -> Result<()> {
    ensure!(
        !s.is_empty()
            && s.len() < 128
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))
            && s != "."
            && s != "..",
        "invalid saved selection"
    );
    Ok(())
}
fn read_file(root: &Path, path: &Path) -> Result<String> {
    let actual = path.canonicalize().context("saved file unavailable")?;
    ensure!(actual.starts_with(root), "saved file escapes case");
    ensure!(
        fs::symlink_metadata(&actual)?.is_file(),
        "not a regular file"
    );
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let f = options.open(actual)?;
    ensure!(f.metadata()?.is_file(), "not a regular file");
    let mut bytes = Vec::new();
    f.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_BYTES,
        "saved file exceeds 16 MiB limit"
    );
    String::from_utf8(bytes).context("text input required")
}
struct Tokens {
    words: Vec<String>,
    at: usize,
}
impl Tokens {
    fn new(text: &str) -> Result<Self> {
        ensure!(
            text.len() as u64 <= MAX_BYTES && text.is_ascii(),
            "unsupported or oversized text"
        );
        let b = text.as_bytes();
        let mut i = 0;
        let mut words = Vec::new();
        while i < b.len() {
            if b[i].is_ascii_whitespace() {
                i += 1;
                continue;
            }
            if b[i..].starts_with(b"//") {
                while i < b.len() && b[i] != 10 {
                    i += 1;
                }
                continue;
            }
            if b[i..].starts_with(b"/*") {
                i += 2;
                while i + 1 < b.len() && !b[i..].starts_with(b"*/") {
                    i += 1;
                }
                ensure!(i + 1 < b.len(), "unterminated comment");
                i += 2;
                continue;
            }
            ensure!(
                !b"#$".contains(&b[i]),
                "dictionary directives and substitutions unsupported"
            );
            let start = i;
            if b[i] == b'"' {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    ensure!(b[i] != 92, "escaped strings unsupported");
                    i += 1;
                }
                ensure!(i < b.len(), "unterminated string");
                i += 1;
            } else if b"(){};[]".contains(&b[i]) {
                i += 1;
            } else {
                while i < b.len()
                    && !b[i].is_ascii_whitespace()
                    && !b"(){};[]/#$".contains(&b[i])
                    && b[i] != b'"'
                {
                    i += 1;
                }
                ensure!(i > start, "unsupported token");
            }
            words.push(text[start..i].to_owned());
            ensure!(words.len() <= 2_000_000, "token limit exceeded");
        }
        Ok(Self { words, at: 0 })
    }
    fn next(&mut self) -> Result<String> {
        let s = self
            .words
            .get(self.at)
            .context("truncated saved input")?
            .clone();
        self.at += 1;
        Ok(s)
    }
    fn expect(&mut self, s: &str) -> Result<()> {
        ensure!(self.next()? == s, "expected {s}");
        Ok(())
    }
    fn count(&mut self) -> Result<usize> {
        let n: usize = self.next()?.parse().context("invalid index/count")?;
        ensure!(n <= MAX_ITEMS, "item limit exceeded");
        Ok(n)
    }
    fn number(&mut self) -> Result<f64> {
        let n: f64 = self.next()?.parse().context("invalid number")?;
        ensure!(
            n.is_finite() && n.abs() <= 1e100,
            "nonfinite or excessive number"
        );
        Ok(n)
    }
    fn header(&mut self, class: &str, object: &str) -> Result<()> {
        self.expect("FoamFile")?;
        self.expect("{")?;
        let mut format = false;
        let mut kind = false;
        let mut name = false;
        while self.words.get(self.at).map(String::as_str) != Some("}") {
            let key = self.next()?;
            let value = self.next()?;
            self.expect(";")?;
            match key.as_str() {
                "format" => {
                    ensure!(!format && value == "ascii", "only ASCII supported");
                    format = true;
                }
                "class" => {
                    ensure!(!kind && value == class, "unsupported field/mesh class");
                    kind = true;
                }
                "object" => {
                    ensure!(!name && value == object, "object mismatch");
                    name = true;
                }
                "version" | "location" | "arch" | "note" => {}
                _ => bail!("unsupported header entry"),
            }
        }
        self.expect("}")?;
        ensure!(format && kind && name, "incomplete header");
        Ok(())
    }
    fn end(&mut self) -> Result<()> {
        if self.words.get(self.at).map(String::as_str) == Some(";") {
            self.at += 1;
        }
        ensure!(self.at == self.words.len(), "unexpected trailing data");
        Ok(())
    }
}
fn tokens(root: &Path, path: &Path, class: &str, object: &str) -> Result<Tokens> {
    let mut t = Tokens::new(&read_file(root, path)?)?;
    t.header(class, object)?;
    Ok(t)
}
fn labels(root: &Path, path: &Path, object: &str) -> Result<Vec<usize>> {
    let mut t = tokens(root, path, "labelList", object)?;
    let n = t.count()?;
    t.expect("(")?;
    let v = (0..n).map(|_| t.count()).collect::<Result<Vec<_>>>()?;
    t.expect(")")?;
    t.end()?;
    Ok(v)
}
/// Numeric time directories; no filesystem changes or external programs.
pub fn times(case: &Path) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for (i, entry) in fs::read_dir(case)?.enumerate() {
        ensure!(i < 4096, "case directory limit exceeded");
        let e = entry?;
        let s = e.file_name().to_string_lossy().into_owned();
        if e.file_type()?.is_dir() && s.parse::<f64>().is_ok_and(|n| n.is_finite() && n >= 0.0) {
            component(&s)?;
            out.push(s);
        }
    }
    out.sort_by(|a, b| {
        a.parse::<f64>()
            .unwrap()
            .total_cmp(&b.parse::<f64>().unwrap())
            .then(a.cmp(b))
    });
    Ok(out)
}
pub fn load(case: &Path, time: &str, name: &str) -> Result<SavedField> {
    component(time)?;
    component(name)?;
    ensure!(
        time.parse::<f64>().is_ok_and(|n| n.is_finite() && n >= 0.0),
        "invalid time"
    );
    let root = case.canonicalize()?;
    ensure!(
        !root.join(".fluidcraft-run.lock").exists(),
        "case operation in progress"
    );
    for t in times(&root)? {
        ensure!(
            !root.join(t).join("polyMesh").exists(),
            "time-varying meshes unsupported"
        );
    }
    let mesh = root.join("constant/polyMesh");
    let mut p = tokens(&root, &mesh.join("points"), "vectorField", "points")?;
    let n = p.count()?;
    ensure!(n > 0, "empty points");
    p.expect("(")?;
    let mut points = Vec::new();
    for _ in 0..n {
        p.expect("(")?;
        points.push([p.number()?, p.number()?, p.number()?]);
        p.expect(")")?;
    }
    p.expect(")")?;
    p.end()?;
    let mut f = tokens(&root, &mesh.join("faces"), "faceList", "faces")?;
    let n = f.count()?;
    ensure!(n > 0, "empty faces");
    f.expect("(")?;
    let mut faces = Vec::new();
    let mut vertices = 0;
    for _ in 0..n {
        let m = f.count()?;
        ensure!((3..=256).contains(&m), "unsupported face size");
        vertices += m;
        ensure!(vertices <= 600_000, "face vertex limit exceeded");
        f.expect("(")?;
        let mut face = Vec::new();
        for _ in 0..m {
            let v = f.count()?;
            ensure!(
                v < points.len() && !face.contains(&v),
                "invalid face vertex"
            );
            face.push(v);
        }
        f.expect(")")?;
        faces.push(face);
    }
    f.expect(")")?;
    f.end()?;
    let owner = labels(&root, &mesh.join("owner"), "owner")?;
    let neighbour = labels(&root, &mesh.join("neighbour"), "neighbour")?;
    ensure!(
        owner.len() == faces.len() && neighbour.len() < faces.len(),
        "mesh addressing mismatch"
    );
    let cells = owner
        .iter()
        .chain(&neighbour)
        .copied()
        .max()
        .context("empty owners")?
        + 1;
    ensure!(cells <= MAX_ITEMS, "cell limit exceeded");
    let mut seen = vec![false; cells];
    for &v in owner.iter().chain(&neighbour) {
        seen[v] = true;
    }
    ensure!(seen.iter().all(|v| *v), "noncontiguous cell addressing");
    for (i, &v) in neighbour.iter().enumerate() {
        ensure!(v != owner[i], "self-neighbour face");
    }
    let text = read_file(&root, &root.join(time).join(name))?;
    let mut t = Tokens::new(&text)?;
    let vector = t
        .words
        .windows(2)
        .any(|w| w[0] == "class" && w[1] == "volVectorField");
    t.header(
        if vector {
            "volVectorField"
        } else {
            "volScalarField"
        },
        name,
    )?;
    t.expect("dimensions")?;
    t.expect("[")?;
    let mut dims = Vec::new();
    for _ in 0..7 {
        dims.push(t.number()?.to_string());
    }
    t.expect("]")?;
    t.expect(";")?;
    t.expect("internalField")?;
    let value = |t: &mut Tokens| -> Result<f64> {
        if vector {
            t.expect("(")?;
            let x = t.number()?;
            let y = t.number()?;
            let z = t.number()?;
            t.expect(")")?;
            Ok(x.hypot(y).hypot(z))
        } else {
            t.number()
        }
    };
    let values = match t.next()?.as_str() {
        "uniform" => vec![value(&mut t)?; cells],
        "nonuniform" => {
            t.expect(if vector {
                "List<vector>"
            } else {
                "List<scalar>"
            })?;
            ensure!(t.count()? == cells, "field/cell count mismatch");
            t.expect("(")?;
            let v = (0..cells)
                .map(|_| value(&mut t))
                .collect::<Result<Vec<_>>>()?;
            t.expect(")")?;
            v
        }
        _ => bail!("unsupported internal field encoding"),
    };
    t.expect(";")?;
    t.expect("boundaryField")?;
    t.expect("{")?;
    let mut stack = vec!["}".to_string()];
    while !stack.is_empty() {
        let s = t.next()?;
        match s.as_str() {
            "{" => stack.push("}".into()),
            "(" => stack.push(")".into()),
            "[" => stack.push("]".into()),
            "}" | ")" | "]" => ensure!(
                stack.pop().as_deref() == Some(s.as_str()),
                "unbalanced boundary syntax"
            ),
            _ => {}
        }
        ensure!(stack.len() <= 64, "boundary nesting limit");
    }
    t.end()?;
    let range = values
        .iter()
        .fold([f64::INFINITY, f64::NEG_INFINITY], |r, v| {
            [r[0].min(*v), r[1].max(*v)]
        });
    let faces = faces
        .into_iter()
        .enumerate()
        .skip(neighbour.len())
        .map(|(i, f)| (f, values[owner[i]]))
        .collect();
    ensure!(
        !root.join(".fluidcraft-run.lock").exists(),
        "case changed during inspection"
    );
    Ok(SavedField {
        source: root,
        time: time.into(),
        name: name.into(),
        dimensions: format!("[{}]", dims.join(" ")),
        vector,
        points,
        faces,
        range,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Case(PathBuf);
    impl Drop for Case {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn header(class: &str, name: &str) -> String {
        format!("FoamFile {{ version 2.0; format ascii; class {class}; object {name}; }} ")
    }
    fn fixture() -> Case {
        let p = std::env::temp_dir().join(format!(
            "field-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(p.join("constant/polyMesh")).unwrap();
        fs::create_dir(p.join("1")).unwrap();
        for (name, class, body) in [
            ("points", "vectorField", "4((0 0 0)(1 0 0)(0 1 0)(0 0 1))"),
            ("faces", "faceList", "4(3(0 2 1)3(0 1 3)3(1 2 3)3(2 0 3))"),
            ("owner", "labelList", "4(0 0 0 0)"),
            ("neighbour", "labelList", "0()"),
        ] {
            fs::write(
                p.join("constant/polyMesh").join(name),
                header(class, name) + body,
            )
            .unwrap();
        }
        fs::write(p.join("1/p"), header("volScalarField","p")+"dimensions [0 2 -2 0 0 0 0]; internalField nonuniform List<scalar> 1(7); boundaryField { walls { type zeroGradient; } }").unwrap();
        Case(p)
    }
    #[cfg(unix)]
    #[test]
    fn reject_fifo_without_writer() {
        use std::os::unix::ffi::OsStrExt;
        let c = fixture();
        let path = c.0.join("constant/polyMesh/points");
        fs::remove_file(&path).unwrap();
        let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: name is a valid NUL-terminated path; mkfifo retains no pointer.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        assert!(load(&c.0, "1", "p").is_err());
    }
    #[test]
    fn scalar_source_and_read_only() {
        let c = fixture();
        let before = fs::read(c.0.join("1/p")).unwrap();
        let d = load(&c.0, "1", "p").unwrap();
        assert_eq!(d.range, [7.0, 7.0]);
        assert_eq!(d.faces.len(), 4);
        assert_eq!(d.source, c.0.canonicalize().unwrap());
        assert_eq!(d.time, "1");
        assert_eq!(d.name, "p");
        assert_eq!(fs::read(c.0.join("1/p")).unwrap(), before);
        assert!(!c.0.join(".fluidcraft-run.lock").exists());
    }
    #[test]
    fn uniform_vector_magnitude() {
        let c = fixture();
        fs::write(
            c.0.join("1/U"),
            header("volVectorField", "U")
                + "dimensions [0 1 -1 0 0 0 0]; internalField uniform (3 4 0); boundaryField {}",
        )
        .unwrap();
        assert_eq!(load(&c.0, "1", "U").unwrap().range, [5.0, 5.0]);
    }
    #[test]
    fn malformed_and_unsupported_fields() {
        let c = fixture();
        let original = fs::read_to_string(c.0.join("1/p")).unwrap();
        for bad in [
            original.replace("1(7)", "2(7 8)"),
            original.replace("1(7)", "1(nan)"),
            original.replace("ascii", "binary"),
            original.replace("zeroGradient", "#include"),
            original.replace("walls {", "walls ("),
            original.replace("object p", "object q"),
            original.replace("1(7)", "100001(7)"),
        ] {
            fs::write(c.0.join("1/p"), bad).unwrap();
            assert!(load(&c.0, "1", "p").is_err());
        }
    }
    #[test]
    fn malformed_topology_and_limits() {
        for (file, old, new) in [
            ("points", "4(", "100001("),
            ("points", "(1 0 0)", "(inf 0 0)"),
            ("faces", "3(0 2 1)", "3(0 8 1)"),
            ("faces", "3(0 2 1)", "3(0 0 1)"),
            ("owner", "4(0 0 0 0)", "4(0 2 0 0)"),
            ("neighbour", "0()", "1(0)"),
        ] {
            let c = fixture();
            let p = c.0.join("constant/polyMesh").join(file);
            let s = fs::read_to_string(&p).unwrap();
            fs::write(p, s.replace(old, new)).unwrap();
            assert!(load(&c.0, "1", "p").is_err());
        }
        assert!(Tokens::new("/* unfinished").is_err());
        assert!(Tokens::new("#codeStream").is_err());
        assert!(Tokens::new(&" ".repeat(MAX_BYTES as usize + 1)).is_err());
    }
    #[test]
    fn reject_paths_locks_and_moving_mesh() {
        let c = fixture();
        assert!(load(&c.0, "../1", "p").is_err());
        assert!(load(&c.0, "1", "../p").is_err());
        fs::write(c.0.join(".fluidcraft-run.lock"), "").unwrap();
        assert!(load(&c.0, "1", "p").is_err());
        fs::remove_file(c.0.join(".fluidcraft-run.lock")).unwrap();
        fs::create_dir(c.0.join("1/polyMesh")).unwrap();
        assert!(load(&c.0, "1", "p").is_err());
    }
    #[cfg(unix)]
    #[test]
    fn reject_symlink_escape() {
        let c = fixture();
        let other = fixture();
        fs::remove_file(c.0.join("1/p")).unwrap();
        std::os::unix::fs::symlink(other.0.join("1/p"), c.0.join("1/p")).unwrap();
        assert!(load(&c.0, "1", "p").is_err());
    }
}
