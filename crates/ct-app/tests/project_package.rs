//! Portable archives keep file bytes and edits while rejecting unsafe inputs.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use ct_app::project_package::{self, PackageError};
use ct_model::{Clip, ClipSource, Group, MediaId, MediaInfo, MediaItem, Project, Time, Timeline};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

#[path = "project_package/malformed.rs"]
mod malformed;

struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "ct-package-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture(root: &Path) -> Project {
    let mut project = Project::default();
    // Names deliberately include Unicode, spaces, and differing extension case.
    for (i, name) in ["Grüße 世界.MP4", "unused sound.WAV"].iter().enumerate() {
        let path = root.join(name);
        fs::write(&path, format!("media bytes {i}")).unwrap();
        project.media.push(MediaItem {
            id: MediaId(i as u64 + 1),
            path,
            name: (*name).into(),
            cursor: None,
            info: MediaInfo {
                duration: Time::from_seconds(2.0),
                container: "test".into(),
                video: vec![],
                audio: vec![],
                file_size: 13,
                is_still_image: false,
            },
            provenance: None,
        });
    }
    let sidecar = root.join("Tasten протокол.ctcursor");
    fs::write(&sidecar, b"cursor and keystroke log").unwrap();
    project.media[0].cursor = Some(sidecar);
    let lut = root.join("look.CUBE");
    fs::write(&lut, b"LUT_3D_SIZE 2\n").unwrap();
    let mut child = Clip::new(
        Time::ZERO,
        Time::from_seconds(2.0),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        Time::ZERO,
        Some(Time::from_seconds(2.0)),
    );
    child.effects.lut = Some(ct_model::effects::LutFilter {
        path: lut,
        strength: 0.5,
    });
    let mut timeline = Timeline::with_tracks(1);
    timeline.insert_clip(0, child).unwrap();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Group(Box::new(Group::new(timeline))),
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
    let watermark = root.join("logo.PNG");
    fs::write(&watermark, b"watermark bytes").unwrap();
    project.settings.watermark = Some(ct_model::project::Watermark {
        enabled: false,
        path: watermark,
        ..Default::default()
    });
    project
}

fn archive(path: &Path, entries: &[(&str, &[u8])]) {
    let mut writer = ZipWriter::new(fs::File::create(path).unwrap());
    for (name, data) in entries {
        writer
            .start_file(
                *name,
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )
            .unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap();
}

#[test]
fn round_trip_owns_all_dependencies_and_preserves_edits() {
    let root = Directory::new();
    let original = fixture(&root.0);
    let package = root.0.join("Projekt.ctpack");
    let cancel = AtomicBool::new(false);
    let mut progress = Vec::new();
    project_package::pack(&original, &package, &cancel, |p| progress.push(p)).unwrap();
    let mut zip = ZipArchive::new(fs::File::open(&package).unwrap()).unwrap();
    assert_eq!(zip.len(), 6);
    for index in 0..zip.len() {
        let file = zip.by_index(index).unwrap();
        assert!(file.name().unwrap().is_ascii());
        assert!(!file.name().unwrap().contains('\\'));
        assert_eq!(file.compression(), CompressionMethod::Stored);
    }
    let mut json = String::new();
    zip.by_name("project.ctproj")
        .unwrap()
        .read_to_string(&mut json)
        .unwrap();
    assert!(!json.contains(&root.0.to_string_lossy().replace('\\', "\\\\")));
    let mut expected = original.clone();
    let mut bytes = Vec::new();
    expected.for_each_path_mut(|path| {
        bytes.push(fs::read(&path).unwrap());
        fs::remove_file(&path).unwrap();
        *path = PathBuf::new();
    });
    let path =
        project_package::unpack(&package, &root.0.join("entpackt"), &cancel, |_| {}).unwrap();
    let mut loaded = Project::load(&path).unwrap();
    let mut actual = Vec::new();
    loaded.for_each_path_mut(|dependency| {
        assert!(dependency.starts_with(path.parent().unwrap()));
        actual.push(fs::read(&dependency).unwrap());
        *dependency = PathBuf::new();
    });
    assert_eq!(bytes, actual);
    assert_eq!(expected, loaded);
    let last = progress.last().unwrap();
    assert_eq!(last.completed_bytes, last.total_bytes);
    assert_eq!(last.completed_files, last.total_files);
}

#[test]
fn duplicate_source_files_are_stored_once_and_old_schema_stays_old() {
    let root = Directory::new();
    let mut duplicate = fixture(&root.0);
    duplicate.media[1].path = duplicate.media[0].path.clone();
    let duplicate_package = root.0.join("duplicate.ctpack");
    project_package::pack(
        &duplicate,
        &duplicate_package,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let zip = ZipArchive::new(fs::File::open(&duplicate_package).unwrap()).unwrap();
    assert_eq!(zip.len(), 5);
    let mut project = Project::default();
    let source = root.0.join("same.PNG");
    fs::write(&source, b"same").unwrap();
    project.settings.watermark = Some(ct_model::project::Watermark {
        path: source,
        ..Default::default()
    });
    let package = root.0.join("old.ctpack");
    project_package::pack(&project, &package, &AtomicBool::new(false), |_| {}).unwrap();
    let mut zip = ZipArchive::new(fs::File::open(package).unwrap()).unwrap();
    assert_eq!(zip.len(), 2);
    let mut json = String::new();
    zip.by_name("project.ctproj")
        .unwrap()
        .read_to_string(&mut json)
        .unwrap();
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["version"], project.required_version());
    assert!(json.get("theme").is_none());
}

#[test]
fn cancellation_missing_files_and_existing_destinations_leave_no_partial_output() {
    let root = Directory::new();
    let project = fixture(&root.0);
    let package = root.0.join("cancel.ctpack");
    let cancel = AtomicBool::new(false);
    assert!(matches!(
        project_package::pack(&project, &package, &cancel, |p| {
            if p.completed_files > 0 {
                cancel.store(true, Ordering::Relaxed);
            }
        }),
        Err(PackageError::Cancelled)
    ));
    assert!(!package.exists());
    cancel.store(false, Ordering::Relaxed);
    project_package::pack(&project, &package, &cancel, |_| {}).unwrap();
    let packed = fs::read(&package).unwrap();
    assert!(project_package::pack(&project, &package, &cancel, |_| {}).is_err());
    assert_eq!(packed, fs::read(&package).unwrap());
    let destination = root.0.join("cancelled");
    assert!(matches!(
        project_package::unpack(&package, &destination, &cancel, |p| {
            if p.completed_files > 0 {
                cancel.store(true, Ordering::Relaxed);
            }
        }),
        Err(PackageError::Cancelled)
    ));
    assert!(!destination.exists());
    cancel.store(false, Ordering::Relaxed);
    fs::create_dir(&destination).unwrap();
    fs::write(destination.join("sentinel"), b"untouched").unwrap();
    assert!(project_package::unpack(&package, &destination, &cancel, |_| {}).is_err());
    assert_eq!(
        fs::read(destination.join("sentinel")).unwrap(),
        b"untouched"
    );
    fs::remove_file(&project.media[0].path).unwrap();
    let missing = root.0.join("missing.ctpack");
    assert!(matches!(
        project_package::pack(&project, &missing, &cancel, |_| {}),
        Err(PackageError::MissingFile(_))
    ));
    assert!(!missing.exists());
    assert!(!fs::read_dir(&root.0).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".ct-package-")
    }));
}

#[test]
fn unsafe_names_symlinks_missing_references_and_corruption_are_rejected() {
    let root = Directory::new();
    let json = Project::default().to_json(None).unwrap();
    for (i, name) in [
        "../outside",
        "/absolute",
        "C:/drive",
        "files\\evil",
        "files/../evil",
        "files/CON",
        "files/a:stream",
        "files/name.",
        "files/UPPER.png",
    ]
    .iter()
    .enumerate()
    {
        let package = root.0.join(format!("unsafe-{i}.ctpack"));
        archive(
            &package,
            &[("project.ctproj", json.as_bytes()), (name, b"bad")],
        );
        let destination = root.0.join(format!("out-{i}"));
        assert!(
            project_package::unpack(&package, &destination, &AtomicBool::new(false), |_| {})
                .is_err(),
            "{name}"
        );
        assert!(!destination.exists());
    }
    let package = root.0.join("symlink.ctpack");
    let mut zip = ZipWriter::new(fs::File::create(&package).unwrap());
    zip.add_symlink(
        "files/00000000.bin",
        "../../outside",
        SimpleFileOptions::default(),
    )
    .unwrap();
    zip.finish().unwrap();
    assert!(
        project_package::unpack(
            &package,
            &root.0.join("link"),
            &AtomicBool::new(false),
            |_| {}
        )
        .is_err()
    );
    let mut project = Project::default();
    project.settings.watermark = Some(ct_model::project::Watermark {
        path: "files/00000000.png".into(),
        ..Default::default()
    });
    archive(
        &package,
        &[("project.ctproj", project.to_json(None).unwrap().as_bytes())],
    );
    assert!(
        project_package::unpack(
            &package,
            &root.0.join("missing"),
            &AtomicBool::new(false),
            |_| {}
        )
        .is_err()
    );
    for path in ["../outside.png", "C:\\outside.png", "/outside.png"] {
        project.settings.watermark.as_mut().unwrap().path = path.into();
        archive(
            &package,
            &[("project.ctproj", project.to_json(None).unwrap().as_bytes())],
        );
        assert!(
            project_package::unpack(
                &package,
                &root.0.join("escape"),
                &AtomicBool::new(false),
                |_| {}
            )
            .is_err()
        );
    }
    fs::write(&package, b"not a ZIP").unwrap();
    assert!(
        project_package::unpack(
            &package,
            &root.0.join("corrupt"),
            &AtomicBool::new(false),
            |_| {}
        )
        .is_err()
    );
}
