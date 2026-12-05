//! Synthetic storage comparison; no engineering accuracy claim.
use anyhow::Result;
use flate2::{write::ZlibEncoder, Compression};
use rusqlite::{params, Connection};
use std::{
    fs::File,
    io::{Read, Write},
    time::Instant,
};
fn field(step: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(2_400_000);
    for cell in 0..100_000 {
        for axis in 0..3 {
            let value = if step == 0 {
                cell as f64 * 0.001 + axis as f64
            } else {
                (cell as f64 * 0.001 + step as f64 * 0.01 + axis as f64).sin()
            };
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}
fn main() -> Result<()> {
    let mode = std::env::args().nth(1).unwrap_or("sqlite".into());
    // A benchmark's scratch folder, not a test folder (see clippy.toml).
    #[allow(clippy::disallowed_methods)]
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("sample");
    let start = Instant::now();
    if mode == "sqlite" {
        let mut db = Connection::open(&path)?;
        db.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL; CREATE TABLE assets(id INTEGER PRIMARY KEY, data BLOB);")?;
        let tx = db.transaction()?;
        for i in 0..12 {
            let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
            z.write_all(&field(i))?;
            tx.execute(
                "INSERT INTO assets VALUES(?1,?2)",
                params![i as i64, z.finish()?],
            )?;
        }
        tx.commit()?;
        let write = start.elapsed();
        let before = std::fs::metadata(&path)?.len();
        let start = Instant::now();
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO assets VALUES(12,?1)",
            params![b"changed view settings"],
        )?;
        tx.commit()?;
        let update = start.elapsed();
        let start = Instant::now();
        let bytes: Vec<u8> =
            db.query_row("SELECT data FROM assets WHERE id=6", [], |r| r.get(0))?;
        let mut result = Vec::new();
        flate2::read::ZlibDecoder::new(&bytes[..]).read_to_end(&mut result)?;
        assert_eq!(result, field(6));
        let read = start.elapsed();
        {
            let tx = db.transaction()?;
            tx.execute("DELETE FROM assets", [])?;
        } // interrupted transaction rolls back
        assert_eq!(
            db.query_row("SELECT count(*) FROM assets", [], |r| r.get::<_, i64>(0))?,
            13
        );
        println!(
            "sqlite bytes={before} write_ms={} update_us={} read_ms={} rollback=pass",
            write.as_millis(),
            update.as_micros(),
            read.as_millis()
        );
    } else {
        let mut zip = zip::ZipWriter::new(File::create(&path)?);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for i in 0..12 {
            zip.start_file(format!("field-{i}"), options)?;
            zip.write_all(&field(i))?;
        }
        zip.finish()?.sync_all()?;
        let write = start.elapsed();
        let before = std::fs::metadata(&path)?.len();
        let start = Instant::now();
        let mut zip = zip::ZipWriter::new_append(
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&path)?,
        )?;
        zip.start_file("view", options)?;
        zip.write_all(b"changed view settings")?;
        zip.finish()?.sync_all()?;
        let update = start.elapsed();
        let start = Instant::now();
        let mut zip = zip::ZipArchive::new(File::open(&path)?)?;
        let mut result = Vec::new();
        zip.by_name("field-6")?.read_to_end(&mut result)?;
        assert_eq!(result, field(6));
        println!(
            "zip bytes={before} write_ms={} update_us={} read_ms={} rollback=requires-copy",
            write.as_millis(),
            update.as_micros(),
            start.elapsed().as_millis()
        );
    }
    Ok(())
}
