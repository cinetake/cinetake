//! Test access to `testdata/`: the format's own examples and what its reference
//! validator decided about them and about the differential corpus (see the README
//! there).

use super::{Report, Severity};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, path::PathBuf};

pub(super) fn path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src/scene_package/project/testdata")
        .join(relative)
}

pub(super) fn bytes(relative: &str) -> Vec<u8> {
    std::fs::read(path(relative)).unwrap_or_else(|error| panic!("{relative}: {error}"))
}

pub(super) fn json(relative: &str) -> Value {
    serde_json::from_slice(&bytes(relative)).unwrap_or_else(|error| panic!("{relative}: {error}"))
}

/// A decision as the reference validator summarizes one: its codes are the distinct
/// codes of its errors, a reader's or profile's refusals included, and of its
/// warnings.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(super) struct Verdict {
    pub valid: bool,
    pub accepted: bool,
    pub errors: BTreeSet<String>,
    pub warnings: BTreeSet<String>,
}

impl Verdict {
    pub(super) fn of(report: &Report) -> Self {
        let codes = |wanted: &[Severity]| {
            report
                .issues
                .iter()
                .filter(|issue| wanted.contains(&issue.severity))
                .map(|issue| issue.code.clone())
                .collect()
        };
        Self {
            valid: report.valid,
            accepted: report.accepted,
            errors: codes(&[Severity::Error, Severity::Refusal]),
            warnings: codes(&[Severity::Warning]),
        }
    }
    /// `accepted`, `refused` (valid, and the reader does not take it) or `invalid`.
    pub(super) fn state(&self) -> &'static str {
        match (self.valid, self.accepted) {
            (true, true) => "accepted",
            (true, false) => "refused",
            (false, _) => "invalid",
        }
    }
}

#[derive(Debug, Deserialize)]
pub(super) struct Example {
    pub file: String,
    /// `None` where the reference never learned the kind: the archive, the JSON or
    /// the schema failed first.
    pub kind: Option<String>,
    #[serde(flatten)]
    pub verdict: Verdict,
    /// Lowercase hex SHA-256 of the file in the format repository.
    pub sha256: String,
    /// Whether `testdata/examples/` holds a copy. Every manifest is copied, and a
    /// few packages; the others are read from a format-repository checkout.
    pub copied: bool,
}

impl Example {
    /// The bytes of the example: the copy, or the file of the checkout that
    /// `CT_SCENE_PACKAGE_SPEC` names. `None` where neither is there. A file of the
    /// checkout that is not the recorded one stops the test.
    pub(super) fn path(&self) -> Option<PathBuf> {
        if self.copied {
            return Some(path(&format!("examples/{}", self.file)));
        }
        let checkout = PathBuf::from(std::env::var_os("CT_SCENE_PACKAGE_SPEC")?);
        let file = checkout.join("examples").join(&self.file);
        let bytes = std::fs::read(&file).unwrap_or_else(|error| panic!("{file:?}: {error}"));
        let digest: String = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            digest, self.sha256,
            "{file:?} is not the file the reference verdict was recorded for"
        );
        Some(file)
    }
}

pub(super) fn examples() -> Vec<Example> {
    serde_json::from_value(json("reference/examples.json")["examples"].take()).unwrap()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Corpus {
    /// The example serialized without whitespace.
    base: String,
    /// The reference import of the example, serialized without whitespace.
    base_import: String,
    /// The reference markings of the example.
    base_markings: Value,
    pub cases: Vec<Case>,
}

/// `(offset, length, insert)`: replace `length` bytes at byte `offset` of a base
/// text, in ascending order.
type Edits = Vec<(usize, usize, String)>;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Case {
    pub name: String,
    /// Whether the mutation leaves the subset of the profile (overlays, stills,
    /// sequences, keyframes, playback, transcripts, a finished render).
    pub outside: bool,
    reference: Value,
    pub divergence: Option<Divergence>,
    /// For a manifest the reference accepts: its reference import as edits of the
    /// example's import, and its markings or `"unchanged"` for the example's.
    import_edits: Option<Edits>,
    markings: Option<Value>,
    /// The reference validator accepted the manifest and the reference import
    /// stopped with this exception.
    pub import_crashed: Option<String>,
    /// The manifest as edits of the example.
    edits: Edits,
}

/// Where the reader deliberately decides otherwise than the reference.
#[derive(Debug, Deserialize)]
pub(super) struct Divergence {
    pub why: String,
    pub reader: Verdict,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MarkingCase {
    pub start: i64,
    pub end: i64,
    pub muted_tracks: Vec<String>,
    pub marking: Value,
}

impl Case {
    /// The reference's verdict; `None` where the reference validator stopped with
    /// an exception.
    pub(super) fn reference(&self) -> Option<Verdict> {
        self.reference
            .get("crashed")
            .is_none()
            .then(|| serde_json::from_value(self.reference.clone()).unwrap())
    }
}

impl Corpus {
    /// The reference import of a manifest the reference accepts.
    pub(super) fn import(&self, case: &Case) -> Option<Value> {
        let text = applied(&self.base_import, case.import_edits.as_ref()?);
        Some(serde_json::from_slice(&text).unwrap())
    }
    /// The reference markings of a manifest the reference accepts.
    pub(super) fn markings(&self, case: &Case) -> Vec<MarkingCase> {
        let markings = match &case.markings {
            Some(Value::String(same)) if same == "unchanged" => &self.base_markings,
            Some(own) => own,
            None => return Vec::new(),
        };
        serde_json::from_value(markings.clone()).unwrap()
    }
    /// The manifest of a case.
    pub(super) fn manifest(&self, case: &Case) -> Vec<u8> {
        applied(&self.base, &case.edits)
    }
}

fn applied(base: &str, edits: &Edits) -> Vec<u8> {
    let base = base.as_bytes();
    let (mut text, mut kept) = (Vec::new(), 0);
    for (offset, length, insert) in edits {
        text.extend_from_slice(&base[kept..*offset]);
        text.extend_from_slice(insert.as_bytes());
        kept = offset + length;
    }
    text.extend_from_slice(&base[kept..]);
    text
}

/// The corpus the reference was recorded for, or another one of the same form that
/// `CT_PROJECT_CUT_CORPUS` names (`reference.mjs --random`), and whether it is the
/// recorded one.
pub(super) fn corpus() -> (Corpus, bool) {
    match std::env::var_os("CT_PROJECT_CUT_CORPUS") {
        Some(other) => {
            let text = std::fs::read(&other).unwrap_or_else(|error| panic!("{other:?}: {error}"));
            (serde_json::from_slice(&text).unwrap(), false)
        }
        None => (
            serde_json::from_value(json("reference/corpus.json")).unwrap(),
            true,
        ),
    }
}

/// Whether two JSON values are equal as JSON: a number is its value, however it is
/// spelled (`1` and `1.0`), and binary64 values are compared exactly.
pub(super) fn same_json(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_json(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(name, a)| b.get(name).is_some_and(|b| same_json(a, b)))
        }
        _ => a == b,
    }
}

/// The entries of a package other than its manifest, in archive order.
pub(super) fn payloads(package: &[u8]) -> Vec<(String, Vec<u8>)> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(package)).unwrap();
    let mut files = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        if entry.is_file() && name != "manifest.json" {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            files.push((name, bytes));
        }
    }
    files
}

/// The example package with a change to its manifest or to the bytes of its media,
/// written into a new temporary directory. The inventory follows the payloads, so
/// the result is admitted unless the change itself is what the reader refuses.
pub(super) fn example_package(
    change: impl FnOnce(&mut Value, &mut Vec<(String, Vec<u8>)>),
) -> (tempfile::TempDir, PathBuf) {
    use std::io::Write;
    use zip::{CompressionMethod, write::SimpleFileOptions};
    let mut manifest = json("examples/manifests/valid/project-cut.json");
    let mut files = payloads(&bytes("examples/packages/project-cut.scenepkg"));
    change(&mut manifest, &mut files);
    for listed in manifest["files"].as_array_mut().unwrap() {
        let path = listed["path"].as_str().unwrap().to_owned();
        if let Some((_, bytes)) = files.iter().find(|(name, _)| *name == path) {
            let digest: String = Sha256::digest(bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            listed["bytes"] = bytes.len().into();
            listed["sha256"] = digest.into();
        }
    }
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.start_file("manifest.json", deflated).unwrap();
    writer
        .write_all(&serde_json::to_vec(&manifest).unwrap())
        .unwrap();
    for (name, bytes) in &files {
        writer.start_file(name.as_str(), stored).unwrap();
        writer.write_all(bytes).unwrap();
    }
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("package.scenepkg");
    std::fs::write(&path, writer.finish().unwrap().into_inner()).unwrap();
    (directory, path)
}
