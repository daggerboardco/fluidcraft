//! The face-tagged preview of a STEP model, kept in the document (#147,
//! #129), so a reopened study lists its faces, their boundary regions and
//! its Geometry pieces without running the STEP converter again: opening a
//! document stays inert.
//!
//! The preview is the converter's face-tagged surface (an ASCII STL with
//! one solid per face, in the model's units), stored as the asset
//! [`ASSET`]. A record in the document view says which source it was made
//! from: the SHA-256 of the source file's bytes and the preview's own. It
//! is used only when both still match, so a document whose source was
//! replaced, or whose preview asset was changed, is previewed again on
//! request instead of showing faces of another model. A document saved
//! before #147 has neither, and opens as it did.
//!
//! The asset is kept with kind `View` (a drawing, not setup), which
//! documents of every earlier version already accept. The format is
//! unchanged (no schema bump): an earlier version opens such a document
//! and keeps the asset and the record when it saves it. If the model is
//! replaced there, the record no longer matches the new source, so this
//! version ignores the preview and drops it at its next save.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// The preview's asset name in the document.
pub const ASSET: &str = "preview/faces.stl";
/// The record's key in the document view.
pub const VIEW_KEY: &str = "geometry_preview";
/// Saved-form version.
const VERSION: u64 = 1;

/// Which source a stored preview was made from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// SHA-256 of the source file's bytes, lower-case hex.
    pub source: String,
    /// SHA-256 of the stored preview's bytes, lower-case hex.
    pub preview: String,
}

/// SHA-256 of `bytes`, lower-case hex, as a [`Record`] keeps it.
pub fn digest(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A [`digest`] of bytes written in pieces, such as a document asset read
/// back chunk by chunk.
#[derive(Default)]
pub struct Hasher(Sha256);

impl Hasher {
    /// The digest of everything written.
    pub fn finish(self) -> String {
        hex(&self.0.finalize())
    }
}

impl std::io::Write for Hasher {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Record {
    /// The record of `preview`, made from the source file `source`.
    pub fn of(source: &[u8], preview: &[u8]) -> Self {
        Self {
            source: digest(source),
            preview: digest(preview),
        }
    }
    /// True when `preview` is the stored preview of this source.
    pub fn matches(&self, source: &[u8], preview: &[u8]) -> bool {
        self.source == digest(source) && self.preview == digest(preview)
    }
    /// The saved form, under the view's [`VIEW_KEY`].
    pub fn value(&self) -> Value {
        json!({"version": VERSION, "source": self.source, "preview": self.preview})
    }
    /// Reads the saved form: `None` for a document without one, a newer
    /// version, or a damaged entry.
    pub fn from_value(value: &Value) -> Option<Self> {
        if value["version"].as_u64() != Some(VERSION) {
            return None;
        }
        let hex = |v: &Value| {
            v.as_str()
                .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(str::to_ascii_lowercase)
        };
        Some(Self {
            source: hex(&value["source"])?,
            preview: hex(&value["preview"])?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_matches_only_its_own_source_and_preview() {
        let record = Record::of(b"step source", b"solid face_1\nendsolid face_1\n");
        assert!(record.matches(b"step source", b"solid face_1\nendsolid face_1\n"));
        assert!(!record.matches(b"another source", b"solid face_1\nendsolid face_1\n"));
        assert!(!record.matches(b"step source", b"solid face_1\nendsolid face_2\n"));
    }

    #[test]
    fn the_hasher_gives_the_digest_of_what_is_written_in_pieces() {
        use std::io::Write;
        let mut hasher = Hasher::default();
        hasher.write_all(b"step ").unwrap();
        hasher.write_all(b"source").unwrap();
        let whole = hasher.finish();
        assert_eq!(whole, digest(b"step source"));
        assert_eq!(whole, Record::of(b"step source", b"").source);
        assert_eq!(whole.len(), 64);
    }

    #[test]
    fn the_record_survives_its_saved_form_and_damage_is_none() {
        let record = Record::of(b"a", b"b");
        let text = serde_json::to_string(&record.value()).unwrap();
        assert_eq!(
            Record::from_value(&serde_json::from_str(&text).unwrap()),
            Some(record.clone())
        );
        // A document from before #147 has no record.
        assert_eq!(Record::from_value(&Value::Null), None);
        // A newer version, or a damaged entry, is not used.
        let mut newer = record.value();
        newer["version"] = json!(2);
        assert_eq!(Record::from_value(&newer), None);
        for (key, bad) in [
            ("source", json!("abc")),
            ("source", json!(7)),
            ("preview", json!("z".repeat(64))),
            ("preview", Value::Null),
        ] {
            let mut damaged = record.value();
            damaged[key] = bad;
            assert_eq!(Record::from_value(&damaged), None, "{key}");
        }
    }
}
