//! Every difference `Dialect` names, decided once for each reader. The stages
//! themselves are tested with the readers that use them.

use super::{
    Dialect::{self, Reference, ShotlistMeta1},
    archive, json,
    report::{Report, Severity},
    schema::{self, Members, Rule, fields},
    semantic,
};
use serde_json::{Value, json};

/// The codes of errors and of warnings, in the order they were reported.
fn codes(report: &Report) -> (Vec<&str>, Vec<&str>) {
    let of = |severity: Severity| {
        report
            .issues
            .iter()
            .filter(|issue| issue.severity == severity)
            .map(|issue| issue.code.as_str())
            .collect()
    };
    (of(Severity::Error), of(Severity::Warning))
}

fn schema_of(text: &str, shape: schema::Shape, dialect: Dialect) -> (Vec<String>, Vec<String>) {
    let parsed = json::parse(text.as_bytes()).unwrap();
    let mut report = Report::accepted();
    schema::validate(&parsed, false, shape, dialect, &mut report);
    let (errors, warnings) = codes(&report);
    let owned = |list: Vec<&str>| list.into_iter().map(str::to_owned).collect();
    (owned(errors), owned(warnings))
}

fn canvas(_: &Value) -> Members {
    Members::closed(vec![
        ("width", true, Rule::Int(16, 8192)),
        ("extensions", false, Rule::Extensions),
    ])
}

#[test]
fn integer_diagnostics_match_for_both_profiles() {
    for dialect in [ShotlistMeta1, Reference] {
        let errors = |text| schema_of(text, canvas, dialect).0;
        assert_eq!(errors(r#"{"width":1920.0}"#), ["JSON-012"]);
        assert_eq!(errors(r#"{"width":192e1}"#), ["JSON-012"]);
        assert_eq!(errors(r#"{"width":1920.5}"#), ["SCH-001"]);
        assert_eq!(errors(r#"{"width":1e5}"#), ["JSON-012", "SCH-001"]);
        assert_eq!(errors(r#"{"width":1e-400}"#), ["JSON-012", "SCH-001"]);
        assert_eq!(errors(r#"{"width":8193}"#), ["SCH-001"]);
    }
}

#[test]
fn dialects_report_extension_namespaces_differently() {
    let text = r#"{"width":16,"extensions":{"org.example":1}}"#;
    assert_eq!(
        schema_of(text, canvas, ShotlistMeta1),
        (vec![], vec!["SCH-002".to_owned()])
    );
    assert_eq!(schema_of(text, canvas, Reference), (vec![], vec![]));
}

#[test]
fn dialects_close_an_undecided_object_differently() {
    // A medium of no known kind: the kind is the error. Whether its other members
    // are then listed as unknown is the difference.
    let text = r#"{"id":"m","kind":"movie","path":"a","provenance":{"status":"unknown","reasons":[]},
        "rights":{"redistributable":false,"license":"x","source":"y"}}"#;
    assert_eq!(
        schema_of(text, fields::media, ShotlistMeta1).0,
        ["SCH-001", "SCH-001"]
    );
    assert_eq!(schema_of(text, fields::media, Reference).0, ["SCH-001"]);
}

fn semantic_of(root: &Value, dialect: Dialect) -> Vec<String> {
    let mut report = Report::accepted();
    semantic::calendar(root, &mut report);
    semantic::media(root, dialect, &mut report);
    codes(&report).0.into_iter().map(str::to_owned).collect()
}

fn package() -> Value {
    json!({
        "createdAt": "2026-11-05T10:12:00Z",
        "files": [{"path": "media/a.wav", "bytes": 1, "sha256": "00"}],
        "media": [{
            "id": "a", "kind": "audio", "path": "media/a.wav", "duration": 705600000u64,
            "sampleRate": 48000, "channels": 1,
            "provenance": {"status": "unknown", "reasons": []},
            "rights": {"redistributable": false, "license": "x", "source": "y"}
        }]
    })
}

#[test]
fn year_zero_reference_paths_and_segments_complete() {
    assert!(semantic_of(&package(), ShotlistMeta1).is_empty());
    assert!(semantic_of(&package(), Reference).is_empty());

    let mut year_zero = package();
    year_zero["createdAt"] = json!("0000-02-29T00:00:00Z");
    assert!(semantic_of(&year_zero, ShotlistMeta1).is_empty());
    assert!(semantic_of(&year_zero, Reference).is_empty());

    // A device name in a path that is not listed: unlisted for both, and for the
    // shotlist reader also a path fault of its own.
    let mut device = package();
    device["media"][0]["rights"]["licensePath"] = json!("licenses/nul.txt");
    assert_eq!(semantic_of(&device, ShotlistMeta1), ["SEM-002", "SEM-003"]);
    assert_eq!(semantic_of(&device, Reference), ["SEM-003"]);
    // Listed, it is the fault of the listed path for both.
    device["files"]
        .as_array_mut()
        .unwrap()
        .push(json!({"path": "licenses/nul.txt", "bytes": 1, "sha256": "00"}));
    assert_eq!(semantic_of(&device, Reference), ["SEM-002"]);

    let mut complete = package();
    complete["media"][0]["provenance"] = json!({
        "status": "synthetic", "reasons": ["ai-voice"],
        "assertedBy": {"kind": "user", "name": "x"}, "segmentsComplete": true
    });
    assert_eq!(semantic_of(&complete, ShotlistMeta1), ["SEM-020"]);
    assert_eq!(semantic_of(&complete, Reference), ["SEM-020"]);
}

#[test]
fn dialects_differ_on_a_sequence_without_a_whole_frame_duration() {
    // Eleven frames in a million seconds: a frame of about 25 hours that is no whole
    // number of flicks (SEM-026). Two of them exceed 24 hours, but only the rounded
    // duration of the shotlist reader is there to be compared with the limit.
    let frames = json!(["s/1.png", "s/2.png"]);
    let mut sequence = package();
    sequence["files"] = json!([
        {"path": "s/1.png", "bytes": 1, "sha256": "00"},
        {"path": "s/2.png", "bytes": 1, "sha256": "00"}
    ]);
    sequence["media"] = json!([{
        "id": "s", "kind": "imageSequence", "frames": frames,
        "frameRate": {"num": 11, "den": 1000000}, "width": 16, "height": 16, "hasAlpha": false,
        "provenance": {"status": "unknown", "reasons": []},
        "rights": {"redistributable": false, "license": "x", "source": "y"}
    }]);
    assert_eq!(
        semantic_of(&sequence, ShotlistMeta1),
        ["SEM-026", "SEM-025"]
    );
    assert_eq!(semantic_of(&sequence, Reference), ["SEM-026"]);
}

#[test]
fn a_content_file_named_twice_is_refused_for_both() {
    // A file that is the content of a medium is named as content exactly once
    // (spec 8.1, settled in draft 0.4.10): an image sequence that shows one frame
    // file twice is SEM-003, like a second medium that names the file.
    let mut sequence = package();
    sequence["files"] = json!([{"path": "s/1.png", "bytes": 1, "sha256": "00"}]);
    sequence["media"] = json!([{
        "id": "s", "kind": "imageSequence", "frames": ["s/1.png", "s/1.png"],
        "frameRate": {"num": 1, "den": 1}, "width": 16, "height": 16, "hasAlpha": false,
        "provenance": {"status": "unknown", "reasons": []},
        "rights": {"redistributable": false, "license": "x", "source": "y"}
    }]);
    assert_eq!(semantic_of(&sequence, ShotlistMeta1), ["SEM-003"]);
    assert_eq!(semantic_of(&sequence, Reference), ["SEM-003"]);
    let other = sequence["media"][0].clone();
    sequence["media"].as_array_mut().unwrap().push(other);
    sequence["media"][1]["frames"] = json!(["s/1.png"]);
    for dialect in [ShotlistMeta1, Reference] {
        assert_eq!(semantic_of(&sequence, dialect), ["SEM-003", "SEM-003"]);
    }
    // A licence file may be shared, and may be the content of one medium as well.
    let mut licence = package();
    licence["media"][0]["rights"]["licensePath"] = json!("media/a.wav");
    for dialect in [ShotlistMeta1, Reference] {
        assert!(semantic_of(&licence, dialect).is_empty());
    }
}

/// A stored entry has equal compressed and uncompressed sizes, and that is decided
/// on the central directory, before a local header or a payload is read (spec 4.1,
/// settled in draft 0.4.10). Until then the payload stage found it, as ZIP-064.
#[test]
fn a_stored_entry_of_two_sizes_is_refused_on_the_central_directory_for_both() {
    use std::io::{Cursor, Write};
    use std::sync::atomic::AtomicBool;
    use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, bytes) in [
        ("manifest.json", &b"{}"[..]),
        ("media/a.bin", &b"12345"[..]),
    ] {
        writer.start_file(name, stored).unwrap();
        writer.write_all(bytes).unwrap();
    }
    let package = writer.finish().unwrap().into_inner();
    let directory = |bytes: &[u8]| {
        archive::structure::read(
            &mut Cursor::new(bytes),
            bytes.len() as u64,
            &AtomicBool::new(false),
        )
    };
    let find = |signature: &[u8; 4], nth: usize| {
        let found = package
            .windows(4)
            .enumerate()
            .filter(|(_, window)| window == signature);
        found.map(|(at, _)| at).nth(nth).unwrap()
    };
    // The uncompressed size of the second entry, in its local header (offset 22)
    // and in the central directory (offset 24): both say 6 for 5 stored bytes, so
    // the two headers agree with each other.
    let (local, central) = (find(b"PK\x03\x04", 1), find(b"PK\x01\x02", 1));
    assert_eq!(directory(&package).unwrap().len(), 2);
    let mut unequal = package.clone();
    for at in [local + 22, central + 24] {
        assert_eq!(unequal[at], 5);
        unequal[at] = 6;
    }
    let refused = directory(&unequal).unwrap_err();
    assert_eq!(refused.issues[0].code, "ZIP-040");
    assert_eq!(refused.issues[0].pointer, "media/a.bin");
    // The same with only the central directory changed: it is read first.
    let mut central_only = package.clone();
    central_only[central + 24] = 6;
    let refused = directory(&central_only).unwrap_err();
    assert_eq!(refused.issues[0].code, "ZIP-040");
    assert!(refused.issues[0].message.contains("Stored entry"));
}
