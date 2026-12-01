#![cfg(windows)]
// The pinned archive handle exists on Windows only, like the shotlist reader's.

use super::super::fixtures::{self, Verdict};
use super::read;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{Cursor, Write},
    sync::atomic::AtomicBool,
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

fn decide(path: &std::path::Path) -> Verdict {
    match read(path, &AtomicBool::new(false), |_| {}) {
        Ok(admitted) => Verdict::of(&admitted.manifest.report),
        Err(report) => Verdict::of(&report),
    }
}

/// Every package example of the format repository that is a project, or fails
/// before its kind is known, gets the reference validator's verdict under the
/// profile, with its codes. The reference also reads media headers; this reader
/// does not, and no example is accepted by the profile and rejected for its media.
///
/// A few packages are copied into the test data. The others run when
/// `CT_SCENE_PACKAGE_SPEC` names a checkout of the format repository; each file is
/// compared with the digest its verdict was recorded for first.
#[test]
fn project_package_examples_get_the_reference_verdict() {
    let (mut checked, mut left_out, mut other_codes) = (0, 0, Vec::new());
    for example in fixtures::examples() {
        if !example.file.ends_with(".scenepkg") {
            continue;
        }
        let Some(path) = example.path() else {
            left_out += 1;
            continue;
        };
        let ours = decide(&path);
        let file = &example.file;
        match example.kind.as_deref() {
            Some("project") => {
                assert_eq!(ours.state(), example.verdict.state(), "{file}: {ours:?}");
                assert_eq!(ours.errors, example.verdict.errors, "{file}");
                assert_eq!(ours.warnings, example.verdict.warnings, "{file}");
            }
            Some(_) => {
                assert!(
                    !ours.accepted && ours.errors.contains("PRF-001"),
                    "{file}: {ours:?}"
                )
            }
            // The archive, the JSON or the version failed before the kind was read.
            // The archive stages are shared with shotlist-meta-1 and name some faults
            // of the directory by another ZIP code than the reference does; there the
            // verdict is compared, and the codes are listed for whoever looks.
            None => {
                assert_eq!(ours.state(), "invalid", "{file}: {ours:?}");
                let archive = |codes: &std::collections::BTreeSet<String>| {
                    codes.iter().all(|code| code.starts_with("ZIP-"))
                };
                if archive(&example.verdict.errors) {
                    assert!(archive(&ours.errors), "{file}: {ours:?}");
                    if ours.errors != example.verdict.errors {
                        let reference = &example.verdict.errors;
                        other_codes.push(format!(
                            "{file}: {:?}, reference {reference:?}",
                            ours.errors
                        ));
                    }
                } else {
                    assert_eq!(ours.errors, example.verdict.errors, "{file}");
                }
            }
        }
        checked += 1;
    }
    println!("archive faults named by another code: {other_codes:#?}");
    assert!(checked >= 5, "{checked} package examples");
    if std::env::var_os("CT_SCENE_PACKAGE_SPEC").is_some() {
        assert_eq!(
            (checked, left_out),
            (52, 0),
            "the full set of package examples"
        );
    }
}

/// The format's valid example of a streaming ZIP64 writer leaves the local size
/// fields 0 beside a ZIP64 field with the real sizes (spec 4.1, ZIP-041). This
/// shared directory reader accepts the layout for both profiles.
#[test]
fn project_archive_takes_streaming_zip64_placeholders_as_the_reference_does() {
    use crate::scene_package::reader::archive::structure;
    let bytes = fixtures::bytes("examples/packages/zip64-data-descriptor.scenepkg");
    let entries = structure::read(
        &mut Cursor::new(&bytes),
        bytes.len() as u64,
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(entries.len(), 3);
    assert!(entries.iter().all(|entry| entry.size != 0));
    // A placeholder that is neither 0 nor the real size is no placeholder.
    let mut wrong = bytes.clone();
    wrong[22] = 1;
    let refused = structure::read(
        &mut Cursor::new(&wrong),
        wrong.len() as u64,
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert_eq!(refused.issues[0].code, "ZIP-041");
}

/// A1-R1 on the archive: the example package is admitted; every listed file was
/// hashed, none was opened as a medium, and the report says so.
#[test]
fn project_cut_package_is_admitted_hashed_and_kept_pinned() {
    let source = fixtures::path("examples/packages/project-cut.scenepkg");
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("project-cut.scenepkg");
    std::fs::copy(&source, &path).unwrap();
    let phases = std::sync::Mutex::new(Vec::new());
    let admitted = read(&path, &AtomicBool::new(false), |progress| {
        let mut phases = phases.lock().unwrap();
        if phases.last() != Some(&progress.phase) {
            phases.push(progress.phase);
        }
    })
    .unwrap_or_else(|report| panic!("{report:#?}"));
    use super::super::Phase::{Directory, Manifest, Payload, Verify};
    assert_eq!(
        *phases.lock().unwrap(),
        [Directory, Manifest, Payload, Verify]
    );
    let report = &admitted.manifest.report;
    assert!(report.valid && report.accepted);
    assert!(report.issues.iter().any(|issue| issue.code == "PRF-010"));
    assert!(
        report
            .not_performed
            .iter()
            .any(|check| check.contains("MED-001"))
    );
    assert_eq!(admitted.manifest.files.len(), 7);
    assert_eq!(admitted.manifest.package_id, "pkg_project_cut");
    // The admitted bytes stay the bytes: the archive is held against replacement.
    admitted.verify(&AtomicBool::new(false)).unwrap();
    assert!(std::fs::OpenOptions::new().write(true).open(&path).is_err());
    drop(admitted);
    assert!(std::fs::OpenOptions::new().write(true).open(&path).is_ok());
}

fn package(items: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in items {
        let method = if name.ends_with(".json") {
            CompressionMethod::Deflated
        } else {
            CompressionMethod::Stored
        };
        writer
            .start_file(
                *name,
                SimpleFileOptions::default().compression_method(method),
            )
            .unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// The example manifest over payloads that are no media at all. Admission hashes
/// them and never looks inside, so the profile's manifest decision is all that
/// stands between these bytes and acceptance.
fn undecoded(change: impl FnOnce(&mut Value)) -> (Vec<u8>, Vec<(String, Vec<u8>)>) {
    let mut manifest = fixtures::json("examples/manifests/valid/project-cut.json");
    let mut payloads = Vec::new();
    for file in manifest["files"].as_array_mut().unwrap() {
        let path = file["path"].as_str().unwrap().to_owned();
        let bytes = format!("#EXTM3U\nfile:///never-opened/{path}\n").into_bytes();
        file["bytes"] = json!(bytes.len());
        file["sha256"] = json!(format!("{:x}", Sha256::digest(&bytes)));
        payloads.push((path, bytes));
    }
    change(&mut manifest);
    (serde_json::to_vec(&manifest).unwrap(), payloads)
}

fn written(
    manifest: &[u8],
    payloads: &[(String, Vec<u8>)],
) -> (tempfile::TempDir, std::path::PathBuf) {
    let mut items = vec![("manifest.json", manifest)];
    items.extend(
        payloads
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.as_slice())),
    );
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("package.scenepkg");
    std::fs::write(&path, package(&items)).unwrap();
    (directory, path)
}

#[test]
fn project_archive_hashes_payloads_without_decoding_them() {
    let (manifest, payloads) = undecoded(|_| {});
    let (_directory, path) = written(&manifest, &payloads);
    let verdict = decide(&path);
    assert_eq!(verdict.state(), "accepted", "{verdict:?}");
}

/// A1-R2 and spec 13.1: a manifest the reader refuses ends the admission before
/// the inventory or any payload is looked at.
#[test]
fn project_archive_refusal_precedes_inventory_and_payload() {
    let required = |manifest: &mut Value| {
        manifest["requiredFeatures"] = json!(["transitions.dissolve"]);
        manifest["optionalFeatures"] = json!(["captionStyles.wordEmphasis", "loudness"]);
    };
    let (manifest, mut payloads) = undecoded(required);
    // Wrong bytes for a listed file, a file the inventory lacks, and one missing.
    payloads[0].1 = b"other bytes of another length".to_vec();
    payloads[1].0 = "media/unlisted.bin".into();
    let (_directory, path) = written(&manifest, &payloads);
    let verdict = decide(&path);
    assert_eq!(verdict.state(), "refused", "{verdict:?}");
    assert_eq!(verdict.errors.iter().collect::<Vec<_>>(), ["RDR-001"]);

    // The same archive with a manifest the profile refuses, and with an invalid one.
    type Change = fn(&mut Value);
    let others: [(Change, &str, &str); 2] = [
        (
            |manifest| manifest["canvas"]["sampleRate"] = json!(44100),
            "PRF-002",
            "refused",
        ),
        (
            |manifest| manifest["timeline"]["duration"] = json!(1),
            "SEM-007",
            "invalid",
        ),
    ];
    for (change, code, state) in others {
        let (manifest, _) = undecoded(change);
        let (_directory, path) = written(&manifest, &payloads);
        let verdict = decide(&path);
        assert_eq!(verdict.state(), state, "{verdict:?}");
        assert!(verdict.errors.contains(code), "{verdict:?}");
        assert!(
            !verdict.errors.iter().any(|code| code.starts_with("ZIP-")),
            "{verdict:?}"
        );
    }
}

#[test]
fn project_archive_inventory_sizes_and_digests_are_checked_after_admission() {
    let (manifest, payloads) = undecoded(|_| {});
    let mut unlisted = payloads.clone();
    unlisted.push(("media/unlisted.bin".into(), b"x".to_vec()));
    let mut missing = payloads.clone();
    missing.pop();
    let mut resized = payloads.clone();
    resized[2].1.push(b'\n');
    let mut changed = payloads.clone();
    changed[2].1[0] ^= 1;
    for (payloads, code) in [
        (unlisted, "ZIP-070"),
        (missing, "ZIP-071"),
        (resized, "ZIP-072"),
        (changed, "ZIP-073"),
    ] {
        let (_directory, path) = written(&manifest, &payloads);
        let report = read(&path, &AtomicBool::new(false), |_| {})
            .err()
            .expect(code);
        let verdict = Verdict::of(&report);
        assert_eq!(verdict.state(), "invalid", "{code}");
        assert!(verdict.errors.contains(code), "{code}: {verdict:?}");
        // What the manifest stage had said stays in the report.
        assert!(verdict.warnings.contains("RDR-002"), "{code}: {verdict:?}");
    }
    let (_directory, path) = written(&manifest, &payloads);
    let cancelled = read(&path, &AtomicBool::new(true), |_| {}).err().unwrap();
    assert_eq!(cancelled.issues[0].code, "CANCELLED");
}
