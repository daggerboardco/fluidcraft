//! Production Document scale evidence; synthetic CFD-shaped data, not a solver benchmark.
use anyhow::Result;
use fluidcraft::document::{AssetKind, Document, Limits};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    time::Instant,
};
const CELLS: usize = 1_048_576;
// Binary f64 arrays: structured mesh coordinates and transient velocity/pressure.
struct Field {
    word: usize,
    words: usize,
    step: usize,
    components: usize,
}
impl Read for Field {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let count = (out.len() / 8).min(self.words - self.word);
        for dst in out[..count * 8].as_chunks_mut::<8>().0 {
            let cell = self.word / self.components;
            let axis = self.word % self.components;
            let x = (cell % 128) as f64 / 127.;
            let y = ((cell / 128) % 128) as f64 / 127.;
            let z = (cell / 16384) as f64 / 63.;
            let v = if self.step == 0 {
                [x, y, z][axis]
            } else {
                let t = self.step as f64 * 0.025;
                if self.components == 1 {
                    101325. + 120. * (x + t).sin() * (y - z).cos()
                } else {
                    (x * 3.1 + y * 1.7 + z * 0.9 + t + axis as f64).sin() * (1. + z)
                }
            };
            dst.copy_from_slice(&v.to_le_bytes());
            self.word += 1;
        }
        Ok(count * 8)
    }
}
fn field(step: usize, components: usize) -> Field {
    Field {
        word: 0,
        words: CELLS * components,
        step,
        components,
    }
}
#[derive(Default)]
struct HashWriter(Sha256);
impl Write for HashWriter {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.update(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn rss() -> String {
    fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .filter(|s| s.starts_with("VmRSS:") || s.starts_with("VmHWM:"))
        .collect::<Vec<_>>()
        .join(" ")
}
fn main() -> Result<()> {
    // A benchmark's scratch folder, not a test folder (see clippy.toml).
    #[allow(clippy::disallowed_methods)]
    let root = tempfile::tempdir()?;
    let path = root.path().join("scale.flc");
    println!("baseline {}", rss());
    let mut doc = Document::new("Synthetic transient dataset", Limits::default())?;
    let start = Instant::now();
    doc.add_reader("mesh/points", AssetKind::Mesh, field(0, 3))?;
    for step in 1..=8 {
        doc.add_reader(
            &format!("result/{step}/U"),
            AssetKind::Output,
            field(step, 3),
        )?;
        doc.add_reader(
            &format!("result/{step}/p"),
            AssetKind::Output,
            field(step, 1),
        )?;
    }
    assert_eq!(doc.retained_bytes(), 280 << 20);
    println!(
        "import logical_bytes={} seconds={:.6} {}",
        doc.retained_bytes(),
        start.elapsed().as_secs_f64(),
        rss()
    );
    let start = Instant::now();
    doc.save(&path)?;
    let initial = fs::metadata(&path)?.len();
    println!(
        "save bytes={initial} seconds={:.6} {}",
        start.elapsed().as_secs_f64(),
        rss()
    );
    let before = doc.stored_bytes()?;
    let start = Instant::now();
    doc.add_reader("retained/duplicate-U", AssetKind::Output, field(8, 3))?;
    let after = doc.stored_bytes()?;
    assert_eq!(before, after, "duplicate content allocated database pages");
    assert_eq!(
        doc.manifest().assets["result/8/U"].chunks,
        doc.manifest().assets["retained/duplicate-U"].chunks
    );
    println!(
        "dedup logical_added={} physical_added={} seconds={:.6}",
        24 << 20,
        after - before,
        start.elapsed().as_secs_f64()
    );
    let start = Instant::now();
    doc.save(&path)?;
    println!(
        "dedup_save bytes={} seconds={:.6}",
        fs::metadata(&path)?.len(),
        start.elapsed().as_secs_f64()
    );
    let start = Instant::now();
    doc.set_view(serde_json::json!({"camera":[1,2,3]}));
    doc.save(&path)?;
    println!(
        "view_update_save bytes={} seconds={:.6} {}",
        fs::metadata(&path)?.len(),
        start.elapsed().as_secs_f64(),
        rss()
    );
    drop(doc);
    let start = Instant::now();
    let doc = Document::open(&path, Limits::default())?;
    println!(
        "open_validate seconds={:.6} {}",
        start.elapsed().as_secs_f64(),
        rss()
    );
    assert_eq!(doc.manifest().view, serde_json::json!({"camera":[1,2,3]}));
    let mut expected = HashWriter::default();
    std::io::copy(&mut field(8, 3), &mut expected)?;
    let start = Instant::now();
    let mut actual = HashWriter::default();
    doc.read_asset("result/8/U", &mut actual)?;
    assert_eq!(expected.0.finalize(), actual.0.finalize());
    println!(
        "read_verified bytes={} seconds={:.6} {}",
        24 << 20,
        start.elapsed().as_secs_f64(),
        rss()
    );
    let start = Instant::now();
    for (name, step, components) in
        std::iter::once(("mesh/points".to_owned(), 0, 3)).chain((1..=8).flat_map(|step| {
            [
                (format!("result/{step}/U"), step, 3),
                (format!("result/{step}/p"), step, 1),
            ]
        }))
    {
        let mut expected = HashWriter::default();
        std::io::copy(&mut field(step, components), &mut expected)?;
        let mut actual = HashWriter::default();
        doc.read_asset(&name, &mut actual)?;
        assert_eq!(expected.0.finalize(), actual.0.finalize(), "asset {name}");
    }
    println!(
        "all_assets_verified bytes={} seconds={:.6} {}",
        280 << 20,
        start.elapsed().as_secs_f64(),
        rss()
    );
    Ok(())
}
