//! The window's work, driven as the editor drives it: a package is chosen or
//! dropped, its report is read, a destination is chosen, and the project opens.
//!
//! What the window says is compared before it is put into words, so that the
//! language another test may have switched to does not matter here; that every
//! language has the words is a test of its own.

use super::super::{
    adapter,
    confined::test_runtime,
    fixtures, import,
    panel::{MESSAGES, Said, Tone, lines, status, worded},
};
use super::*;
use crate::{actions::Action, settings::Settings};
use std::time::{Duration, Instant};

fn fixture() -> (EditorApp, egui::Context) {
    let ctx = egui::Context::default();
    let settings = Settings {
        language: Some(ct_i18n::Language::English),
        ..Default::default()
    };
    let app = EditorApp::new_without_playback(&ctx, settings, None, None);
    (app, ctx)
}

fn wait(app: &mut EditorApp, ctx: &egui::Context) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while app.project_import.is_busy() {
        update(app, ctx);
        assert!(
            Instant::now() < deadline,
            "the background work does not end"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Whether the report has an error line whose code and pointer begin with `code`.
fn refused_with(app: &EditorApp, code: &str) -> bool {
    lines(&app.project_import).iter().any(|(tone, said)| {
        *tone == Tone::Error
            && matches!(said, Said::Issue { code: found, pointer, .. }
                if format!("{found} {pointer}").starts_with(code))
    })
}

fn listing(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn every_language_has_the_words_of_the_window() {
    for language in ct_i18n::Language::ALL {
        let known = ct_i18n::message_ids(language);
        for message in MESSAGES {
            assert!(known.contains(message), "{language:?} lacks {message}");
        }
        // The messages of other windows that this one borrows.
        for message in ["shotlist-choose", "shotlist-report", "shotlist-progress"] {
            assert!(known.contains(message), "{language:?} lacks {message}");
        }
    }
}

#[test]
fn windows_offers_the_import_and_routes_dropped_packages_by_kind() {
    let (mut app, ctx) = fixture();
    let package = fixtures::path("examples/packages/project-cut.scenepkg");
    let other = PathBuf::from("clip.mp4");
    assert!(enabled() && can_open(&app) && app.is_enabled(Action::ImportProjectPackage));
    assert!(Action::offered().any(|offered| offered == Action::ImportProjectPackage));
    let shotlist = fixtures::path("examples/packages/shotlist.scenepkg");
    let left = take_dropped(&mut app, &ctx, vec![shotlist.clone(), other.clone()]);
    assert_eq!(left, std::slice::from_ref(&other));
    assert!(!app.project_import.open);
    assert_eq!(app.shotlist.chosen(), Some(shotlist.as_path()));
    let left = take_dropped(&mut app, &ctx, vec![other.clone(), package.clone()]);
    assert_eq!(left, [other]);
    assert!(app.project_import.open);
    assert_eq!(app.project_import.path.as_deref(), Some(package.as_path()));
    wait(&mut app, &ctx);
    assert!(matches!(app.project_import.state, State::Ready { .. }));
    close(&mut app);
    assert!(!app.project_import.open);
}

/// A package that is refused or invalid shows its report with the codes as they
/// are, also when it was dropped: it is never taken for media, and never nothing.
#[test]
fn refused_and_invalid_packages_show_their_report() {
    let directory = tempfile::tempdir().unwrap();
    let no_package = directory.path().join("notes.scenepkg");
    std::fs::write(&no_package, b"not a package at all").unwrap();
    let (mut app, ctx) = fixture();
    for (package, code) in [
        // Another kind than this reader takes, a damaged archive, no archive.
        (
            fixtures::path("examples/packages/shotlist.scenepkg"),
            "PRF-001 ",
        ),
        (
            fixtures::path("examples/packages/bad-descriptor-mismatch.scenepkg"),
            "ZIP-",
        ),
        (no_package.clone(), "ZIP-"),
    ] {
        open_path(&mut app, &ctx, package.clone());
        wait(&mut app, &ctx);
        assert!(
            matches!(app.project_import.state, State::Refused(_)),
            "{package:?}"
        );
        assert_eq!(status(&app.project_import), "project-import-refused");
        let report = lines(&app.project_import);
        assert!(refused_with(&app, code), "{package:?}: {report:?}");
        // Put into words, every line says something.
        let words = worded(&app.project_import);
        assert!(words.iter().all(|line| !line.trim().is_empty()));
    }
    close(&mut app);
    let left = take_dropped(&mut app, &ctx, vec![no_package.clone()]);
    assert_eq!(left, [] as [PathBuf; 0]);
    wait(&mut app, &ctx);
    assert!(matches!(app.project_import.state, State::Refused(_)));
    assert!(refused_with(&app, "ZIP-"));
}

/// A package with the given manifest text and nothing else.
fn bare_package(directory: &Path, name: &str, manifest: &str) -> PathBuf {
    use std::io::Write;
    use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};
    let mut writer = ZipWriter::new(std::fs::File::create(directory.join(name)).unwrap());
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    writer.start_file("manifest.json", stored).unwrap();
    writer.write_all(manifest.as_bytes()).unwrap();
    writer.finish().unwrap();
    directory.join(name)
}

/// A dropped package goes to the reader of the kind it names, and the kind is read
/// by the stages admission starts with and nothing laxer. What a lenient reader
/// would still find a kind in (a member named twice, a directory that contradicts
/// its entries) is taken by this window, which shows the strict report.
#[test]
fn a_dropped_package_is_dispatched_by_its_strict_reading() {
    let directory = tempfile::tempdir().unwrap();
    let at = directory.path();
    let (mut app, ctx) = fixture();
    let drop_one =
        |app: &mut EditorApp, package: &Path| take_dropped(app, &ctx, vec![package.to_owned()]);

    // Strictly read kinds: a shot list goes to the guide, takes are left alone.
    let shotlist = bare_package(
        at,
        "a.scenepkg",
        r#"{"format":"scene-package","kind":"shotlist"}"#,
    );
    assert_eq!(kind(&shotlist).as_deref(), Some("shotlist"));
    assert!(drop_one(&mut app, &shotlist).is_empty());
    assert_eq!(app.shotlist.chosen(), Some(shotlist.as_path()));
    assert!(!app.project_import.open);
    let takes = bare_package(
        at,
        "b.scenepkg",
        r#"{"format":"scene-package","kind":"takes"}"#,
    );
    assert_eq!(drop_one(&mut app, &takes), std::slice::from_ref(&takes));
    assert!(!app.project_import.open);

    // The last of two members wins for a lenient reader, which would hand this to
    // the guide as a shot list, or leave it to the media import as takes.
    for (name, manifest, code) in [
        (
            "c.scenepkg",
            r#"{"format":"scene-package","kind":"project","kind":"shotlist"}"#,
            "JSON-004 ",
        ),
        (
            "d.scenepkg",
            r#"{"format":"scene-package","kind":"project","kind":"takes"}"#,
            "JSON-004 ",
        ),
        // A byte order mark, and text after the manifest.
        (
            "e.scenepkg",
            "\u{feff}{\"format\":\"scene-package\",\"kind\":\"shotlist\"}",
            "JSON-002 ",
        ),
        (
            "f.scenepkg",
            r#"{"format":"scene-package","kind":"takes"} x"#,
            "JSON-003 ",
        ),
        // Not a Scene Package by its own word, whatever kind it names.
        (
            "g.scenepkg",
            r#"{"format":"other","kind":"takes"}"#,
            "SCH-003 ",
        ),
    ] {
        let package = bare_package(at, name, manifest);
        assert_eq!(kind(&package), None, "{name}");
        assert!(drop_one(&mut app, &package).is_empty(), "{name}");
        assert_eq!(app.shotlist.chosen(), Some(shotlist.as_path()), "{name}");
        assert_eq!(app.project_import.path.as_deref(), Some(package.as_path()));
        wait(&mut app, &ctx);
        let report = lines(&app.project_import);
        assert!(refused_with(&app, code), "{name}: {report:?}");
        close(&mut app);
    }

    // An archive whose directory and entries disagree: its manifest can be found
    // and names a kind, and the strict stages refuse the archive before that.
    let damaged = fixtures::path("examples/packages/bad-descriptor-mismatch.scenepkg");
    let lenient = {
        let file = std::fs::File::open(&damaged).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let manifest = archive.by_name("manifest.json").unwrap();
        let read: serde_json::Value = serde_json::from_reader(manifest).unwrap();
        read["kind"].as_str().map(str::to_owned)
    };
    assert!(lenient.is_some());
    assert_eq!(kind(&damaged), None);
    assert!(drop_one(&mut app, &damaged).is_empty());
    wait(&mut app, &ctx);
    assert!(refused_with(&app, "ZIP-"));
    close(&mut app);
}

/// The whole flow through the window, with the import report in the plan's order.
#[test]
fn window_imports_the_example_and_opens_the_new_project() {
    let home = tempfile::tempdir().unwrap();
    let package = fixtures::path("examples/packages/project-cut.scenepkg");
    let parent = home.path().join("projects");
    std::fs::create_dir(&parent).unwrap();
    let (mut app, ctx) = fixture();
    app.project_import.runtime = Some(test_runtime(&home.path().join("runtime")));
    open_path(&mut app, &ctx, package.clone());
    wait(&mut app, &ctx);
    assert_eq!(app.project_import.name, "project-cut");
    assert_eq!(status(&app.project_import), "project-import-ready");

    // The report after admission: accepted, what admission says with its codes,
    // then the lines of the import report in the plan's fixed order.
    let report = lines(&app.project_import);
    assert_eq!(
        report[0],
        (Tone::Plain, Said::Message("project-import-accepted"))
    );
    let about = |message: &'static str, subject: &str, objects: &[&str]| Said::About {
        message,
        subject: Some(subject.to_owned()),
        objects: objects.iter().map(|object| (*object).to_owned()).collect(),
    };
    let (approximated, discarded, synthetic, unreviewed) = (
        "project-import-line-approximation",
        "project-import-line-discarded",
        "project-import-line-synthetic",
        "project-import-line-unreviewed",
    );
    let planned = [
        about(approximated, "transitions.dissolve", &["tr_1"]),
        about(approximated, "captionStyles.wordEmphasis", &["cap_de"]),
        about(approximated, "loudness", &[]),
        about(discarded, "words", &["cap_de"]),
        about(discarded, "scenes", &["scn_1", "scn_2", "scn_3"]),
        about(discarded, "shots", &["sht_1", "sht_2", "sht_3"]),
        about(synthetic, "vid_scene_1", &["ai-image"]),
        about(synthetic, "aud_n1", &["ai-voice"]),
        about(synthetic, "aud_n2", &["ai-voice"]),
        about(unreviewed, "disclosure.deepfake", &[]),
        about(unreviewed, "disclosure.platformFlags.youtubeGenAi", &[]),
    ];
    let first = report.len() - planned.len();
    let said: Vec<_> = report[first..]
        .iter()
        .map(|(_, said)| said.clone())
        .collect();
    assert_eq!(said, planned);
    // What admission says: each issue by its code and pointer, with the sentence
    // for its code and what it names of the package.
    let issue = |code: &str, pointer: &str, sentence: &'static str, values: &[&str]| Said::Issue {
        code: code.to_owned(),
        pointer: pointer.to_owned(),
        sentence,
        values: values.iter().map(|value| (*value).to_owned()).collect(),
    };
    let admitted: Vec<_> = report[1..first]
        .iter()
        .map(|(_, said)| said.clone())
        .collect();
    for expected in [
        issue(
            "SEM-020",
            "/media/0/provenance",
            "project-import-issue-sem-020",
            &[],
        ),
        issue(
            "RDR-002",
            "/optionalFeatures/0",
            "project-import-issue-rdr-002",
            &["transitions.dissolve"],
        ),
        issue(
            "PRF-011",
            "/timeline/scenes",
            "project-import-issue-prf-011-scenes",
            &[],
        ),
    ] {
        assert!(admitted.contains(&expected), "{expected:?}: {admitted:?}");
    }
    // That media-level checks are not performed is true of the manifest stage
    // and not of this import: the window does not say it.
    assert!(
        !admitted
            .iter()
            .any(|said| matches!(said, Said::Issue { code, .. } if code == "PRF-010")),
        "{admitted:?}"
    );
    assert!(
        admitted
            .iter()
            .all(|said| matches!(said, Said::Issue { .. }))
    );
    let words = worded(&app.project_import);
    assert!(words.iter().all(|line| !line.trim().is_empty()));

    // Nothing starts without a destination, and a destination that exists is
    // said with its code while the package stays admitted.
    start(&mut app, &ctx);
    assert!(!app.project_import.is_busy());
    std::fs::create_dir(parent.join("project-cut")).unwrap();
    choose_destination(&mut app, parent.clone());
    start(&mut app, &ctx);
    assert!(!app.project_import.is_busy());
    assert!(matches!(app.project_import.state, State::Ready { .. }));
    assert!(refused_with(&app, "IO-011 "));
    app.project_import.name = "Imported cut".into();
    let untouched = app.root_project().to_json(None).unwrap();
    start(&mut app, &ctx);
    assert!(app.project_import.is_busy());
    assert!(matches!(app.project_import.state, State::Importing));
    // The open document is the same while the import runs.
    assert_eq!(app.root_project().to_json(None).unwrap(), untouched);
    wait(&mut app, &ctx);
    let State::Done(done) = &app.project_import.state else {
        panic!("{:?}", lines(&app.project_import));
    };
    let folder = parent.join("Imported cut");
    assert_eq!(done.folder, folder);
    assert_eq!(listing(&parent), ["Imported cut", "project-cut"]);
    assert_eq!(status(&app.project_import), "project-import-done");
    // The report of a finished import: the plan's lines again, then what the
    // editor wrote in its own terms.
    let report: Vec<_> = lines(&app.project_import)
        .into_iter()
        .map(|(_, said)| said)
        .collect();
    assert_eq!(report[..planned.len()], planned);
    let note = |message: &'static str| Said::About {
        message,
        subject: None,
        objects: Vec::new(),
    };
    // The captions stand where the package puts them; only their language has no
    // place in the editor.
    assert_eq!(report[11..], [note("project-import-note-caption-language")]);
    assert!(worded(&app.project_import)[0].contains("Imported cut"));

    // The new project is the open document, read from its file like any other.
    let project = folder.join("Imported cut.ctproj");
    assert_eq!(app.doc.path.as_deref(), Some(project.as_path()));
    assert!(!app.doc.is_dirty());
    let admitted = super::super::read(&package, &AtomicBool::new(false), |_| {}).unwrap();
    let plan = import::plan(&admitted.manifest);
    adapter::tests::holds(app.root_project(), &plan, &admitted.manifest);
    // It saves like any project, and reads back from its file the same.
    assert!(app.save());
    let saved = crate::document::Document::open(&project).unwrap();
    adapter::tests::holds(saved.root_project(), &plan, &admitted.manifest);
    drop(saved);

    // A failure through the window: its code, and nothing left where the project
    // would have gone.
    let (_built, short) = fixtures::example_package(|_, files| {
        let sound = files
            .iter_mut()
            .find(|(path, _)| path == "media/music.wav")
            .unwrap();
        let half = 44 + (sound.1.len() - 44) / 2;
        sound.1.truncate(half);
        let (riff, data) = ((half - 8) as u32, (half - 44) as u32);
        sound.1[4..8].copy_from_slice(&riff.to_le_bytes());
        sound.1[40..44].copy_from_slice(&data.to_le_bytes());
    });
    let runtime = app.project_import.runtime.take();
    close(&mut app);
    app.project_import.runtime = runtime;
    open_path(&mut app, &ctx, short);
    wait(&mut app, &ctx);
    choose_destination(&mut app, parent.clone());
    app.project_import.name = "Short".into();
    start(&mut app, &ctx);
    wait(&mut app, &ctx);
    assert!(matches!(app.project_import.state, State::Failed { .. }));
    assert_eq!(status(&app.project_import), "project-import-failed");
    let report = lines(&app.project_import);
    assert!(refused_with(&app, "MED-004 /media/5"), "{report:?}");
    assert_eq!(listing(&parent), ["Imported cut", "project-cut"]);
    // The project that was opened before is still the open one.
    assert_eq!(app.doc.path.as_deref(), Some(project.as_path()));
    close(&mut app);
    drop(app);
}

/// The example admitted and a destination chosen: the import can start.
fn ready(home: &Path, name: &str) -> (EditorApp, egui::Context, PathBuf) {
    let parent = home.join("projects");
    if !parent.is_dir() {
        std::fs::create_dir(&parent).unwrap();
    }
    let (mut app, ctx) = fixture();
    app.project_import.runtime = Some(test_runtime(&home.join("runtime")));
    open_path(
        &mut app,
        &ctx,
        fixtures::path("examples/packages/project-cut.scenepkg"),
    );
    wait(&mut app, &ctx);
    choose_destination(&mut app, parent.clone());
    app.project_import.name = name.into();
    (app, ctx, parent)
}

/// Waits until the runs of closed windows have ended and reported.
fn settled(app: &mut EditorApp, ctx: &egui::Context) -> Duration {
    let began = Instant::now();
    while !app.project_import.ending.is_empty() {
        update(app, ctx);
        assert!(
            began.elapsed() < Duration::from_secs(120),
            "a run does not end"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    began.elapsed()
}

/// Closing the window during an import returns at once: the run is cancelled and
/// removes what it created in the background. Nothing is said when nothing is
/// left; what could not be removed is said in the editor's notice afterwards.
#[test]
fn closing_the_window_during_an_import_does_not_wait_for_it() {
    let home = tempfile::tempdir().unwrap();
    let (mut app, ctx, parent) = ready(home.path(), "Closed");
    let before = listing(&parent);
    start(&mut app, &ctx);
    assert!(app.project_import.is_busy());
    let began = Instant::now();
    close(&mut app);
    let closing = began.elapsed();
    // The window is gone and free for another package while the run still ends.
    assert!(!app.project_import.open && !app.project_import.is_busy());
    assert!(matches!(app.project_import.state, State::Idle));
    assert_eq!(app.project_import.ending.len(), 1);
    let ending = settled(&mut app, &ctx);
    println!("close returned after {closing:?}; the run ended {ending:?} later");
    assert!(closing < Duration::from_millis(250), "{closing:?}");
    assert_eq!(listing(&parent), before);
    assert!(app.state.notice.is_none());

    // The same with something in the run's folder that cannot be removed: a file
    // another program holds open without sharing it.
    drop(app);
    let (mut app, ctx, parent) = ready(home.path(), "Closed again");
    start(&mut app, &ctx);
    assert!(app.project_import.is_busy());
    let deadline = Instant::now() + Duration::from_secs(60);
    let private = loop {
        let found = listing(&parent)
            .into_iter()
            .find(|name| name.starts_with(".scene-import-"));
        if let Some(found) = found {
            break parent.join(found);
        }
        assert!(Instant::now() < deadline, "the run creates no folder");
        std::thread::sleep(Duration::from_millis(1));
    };
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(private.join("held-by-another-program"))
            .unwrap()
    };
    close(&mut app);
    assert!(!app.project_import.open && app.state.notice.is_none());
    settled(&mut app, &ctx);
    let notice = app.state.notice.clone().expect("what is left is said");
    let name = private.file_name().unwrap().to_string_lossy().into_owned();
    assert!(notice.is_error && notice.text.contains(&name), "{notice:?}");
    assert_eq!(listing(&parent), [name]);
    assert!(!parent.join("Closed again").exists());
    drop(held);
    std::fs::remove_dir_all(&private).unwrap();
}

/// The person keeps the open document when the editor asks about its unsaved
/// changes: the new project stays where it is, the window says where, and offers
/// to open it.
#[test]
fn a_kept_document_leaves_the_new_project_on_offer() {
    let home = tempfile::tempdir().unwrap();
    let (mut app, ctx, parent) = ready(home.path(), "Offered");
    // A change nobody saved.
    app.edit("Mark", |project| {
        project.timeline.add_marker(ct_model::Time::ZERO, "kept");
        Ok(())
    });
    assert!(app.doc.is_dirty());
    assert!(unopened(&app).is_none());
    start(&mut app, &ctx);
    wait(&mut app, &ctx);
    let project = parent.join("Offered").join("Offered.ctproj");
    assert!(project.is_file());
    // The editor asks first, and the person says no.
    assert!(matches!(&app.state.pending, Some(Pending::Open(Some(path))) if *path == project));
    app.state.pending = None;
    assert!(app.doc.is_dirty() && app.doc.path.is_none());
    assert_eq!(app.root_project().timeline.markers.len(), 1);
    // The window still says where the project is, and offers it.
    assert_eq!(status(&app.project_import), "project-import-done");
    assert!(worded(&app.project_import)[0].contains("Offered"));
    assert_eq!(unopened(&app), Some(project.as_path()));
    open_project(&mut app);
    // The same question again; this time the changes are given up.
    let Some(pending) = app.state.pending.take() else {
        panic!("the editor asks about the unsaved changes again");
    };
    app.perform(pending);
    assert_eq!(app.doc.path.as_deref(), Some(project.as_path()));
    assert!(unopened(&app).is_none());
    close(&mut app);
}

/// Later opens of the editing copies. The import names them as editing copies, and
/// under that name every reader opens them as Matroska with FFV1 or 32-bit float
/// PCM and as nothing else. A file of the package put in a copy's place under its
/// name is not opened by any of them, and the media bin says so.
#[test]
fn a_replaced_editing_copy_is_not_opened_and_the_editor_says_so() {
    use crate::media_library::EntryStatus;
    let home = tempfile::tempdir().unwrap();
    let (mut app, ctx, parent) = ready(home.path(), "Copies");
    start(&mut app, &ctx);
    wait(&mut app, &ctx);
    let project = parent.join("Copies").join("Copies.ctproj");
    assert_eq!(app.doc.path.as_deref(), Some(project.as_path()));
    let media = app.root_project().media.clone();
    assert_eq!(media.len(), 7);
    let opens = |path: &Path| {
        let quiet = AtomicBool::new(false);
        [
            ct_media::probe(path).is_ok(),
            ct_media::stream_layout(path).is_ok(),
            ct_media::VideoDecoder::open(path, None).is_ok(),
            ct_media::thumbnail(path, ct_model::Time::ZERO, 96, 54).is_ok(),
            ct_media::AudioDecoder::open(path, None, 48_000, 2).is_ok(),
            ct_media::waveform(path, None, 50, &quiet).is_ok(),
        ]
    };
    for medium in &media {
        assert!(ct_media::editing_copy::named(&medium.path), "{medium:?}");
        // The readers of its kind open it; the other kind finds no stream.
        let picture = medium.info.audio.is_empty();
        let expected = [true, true, picture, picture, !picture, !picture];
        assert_eq!(opens(&medium.path), expected, "{}", medium.path.display());
    }

    // Packed into a project package and unpacked elsewhere, the copies are still
    // named as copies: the package keeps of a file's name its extension, which is
    // the mark. A file put in the place of one of them there is not opened either.
    let quiet = AtomicBool::new(false);
    let packed = home.path().join("Copies.ctpkg");
    crate::project_package::pack(app.root_project(), &packed, &quiet, |_| {}).unwrap();
    let unpacked =
        crate::project_package::unpack(&packed, &home.path().join("Unpacked"), &quiet, |_| {})
            .unwrap();
    let moved = ct_model::Project::load(&unpacked).unwrap();
    assert_eq!(moved.media.len(), 7);
    for (medium, original) in moved.media.iter().zip(&media) {
        assert_ne!(medium.path, original.path);
        assert!(ct_media::editing_copy::named(&medium.path), "{medium:?}");
        assert!(ct_media::probe(&medium.path).is_ok());
        assert_eq!(medium.provenance, original.provenance);
    }

    // A clip and a sound of the package, each in the place of its copy.
    let package = fixtures::bytes("examples/packages/project-cut.scenepkg");
    let brought = fixtures::payloads(&package);
    let file = |name: &str| &brought.iter().find(|(path, _)| path == name).unwrap().1;
    let (clip, voice) = (&media[0], &media[3]);
    std::fs::write(&clip.path, file("media/scene-1.mp4")).unwrap();
    std::fs::write(&voice.path, file("media/narration-1.wav")).unwrap();
    for replaced in [clip, voice] {
        assert_eq!(
            opens(&replaced.path),
            [false; 6],
            "{}",
            replaced.path.display()
        );
    }
    std::fs::write(&moved.media[0].path, file("media/scene-1.mp4")).unwrap();
    assert_eq!(opens(&moved.media[0].path), [false; 6]);
    // Under another name the same bytes are the media they are.
    let elsewhere = home.path().join("scene-1.mp4");
    std::fs::write(&elsewhere, file("media/scene-1.mp4")).unwrap();
    assert!(ct_media::probe(&elsewhere).is_ok());

    // The editor opens the project as before and says which files it does not read.
    app.perform(Pending::Open(Some(project.clone())));
    assert_eq!(app.doc.path.as_deref(), Some(project.as_path()));
    let refused = |app: &EditorApp, id| {
        app.media
            .get(id)
            .is_some_and(|entry| entry.is_refused_copy())
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    while !(refused(&app, clip.id) && refused(&app, voice.id)) {
        app.media.poll(&ctx);
        assert!(Instant::now() < deadline, "the media bin says nothing");
        std::thread::sleep(Duration::from_millis(2));
    }
    // The others had the same check; give it the time it took the two.
    let settle = Instant::now() + Duration::from_millis(500);
    while Instant::now() < settle {
        app.media.poll(&ctx);
        app.media.sync(app.doc.root_project());
        std::thread::sleep(Duration::from_millis(2));
    }
    for medium in &media {
        let entry = app.media.get(medium.id).unwrap();
        let replaced = medium.id == clip.id || medium.id == voice.id;
        assert_eq!(
            entry.is_refused_copy(),
            replaced,
            "{}",
            medium.path.display()
        );
        assert_eq!(matches!(entry.status, EntryStatus::Failed(_)), replaced);
    }
    // What it says is a sentence of its own in every language.
    for language in ct_i18n::Language::ALL {
        assert!(ct_i18n::message_ids(language).contains("media-copy-refused"));
    }
    close(&mut app);
}

/// Every line of a report is said in the person's language: a code of this reader
/// has a sentence, every language has every sentence, and no language but English
/// says it in English. The reader's own words for what it names stay values.
#[test]
fn report_lines_have_words_in_every_language() {
    use super::super::panel::{clock, sentence};
    // Every code the reader and the stages it shares can report.
    let failures = [
        "JSON-001",
        "JSON-013",
        "SCH-001",
        "SCH-002",
        "SCH-003",
        "VER-001",
        "SEM-001",
        "SEM-016",
        "SEM-033",
        "RDR-001",
        "PRF-001",
        "PRF-002",
        "ZIP-001",
        "ZIP-040",
        "ZIP-066",
        "ZIP-070",
        "ZIP-073",
        "MED-001",
        "MED-004",
        "MED-008",
        "MED-012",
        "SBX-001",
        "SBX-002",
        "SBX-003",
        "SBX-004",
        "SBX-005",
        "SBX-006",
        "SBX-007",
        "IO-001",
        "IO-002",
        "IO-010",
        "IO-011",
        "IO-012",
        "LIMIT-001",
        "LIMIT-002",
        "CANCELLED",
    ];
    let remarks = [
        "SCH-002", "VER-002", "SEM-016", "SEM-020", "SEM-022", "SEM-033", "RDR-002", "RDR-003",
        "PRF-011", "MED-008", "MED-013",
    ];
    let mut used = std::collections::BTreeSet::new();
    for code in failures {
        used.insert(sentence(&Issue::error(
            code,
            "",
            "English words of the reader",
        )));
    }
    for code in remarks {
        used.insert(sentence(&Issue::warning(
            code,
            "",
            "English words of the reader",
        )));
    }
    for pointer in [
        "/timeline/captionTracks/0",
        "/timeline/scenes",
        "/timeline/shots",
        "/timeline/duration",
    ] {
        used.insert(sentence(&Issue::warning("PRF-011", pointer, "")));
    }
    used.insert(sentence(&Issue::info("SEM-future", "", "")));
    // A rule is said as broken when it failed and as a remark when it did not.
    let same =
        |code: &str| sentence(&Issue::error(code, "", "")) == sentence(&Issue::info(code, "", ""));
    assert!(!same("SEM-020") && !same("MED-008") && !same("SEM-016"));
    assert!(same("RDR-001") && same("ZIP-001"));
    // Every sentence the window can say is one of its messages, and all are used.
    let sentences: Vec<_> = MESSAGES
        .iter()
        .filter(|message| message.starts_with("project-import-issue-"))
        .collect();
    assert_eq!(sentences.len(), 41);
    for message in &sentences {
        assert!(used.contains(**message), "{message} is said for no code");
    }
    assert_eq!(used.len(), sentences.len());

    let english = ct_i18n::Translator::new(ct_i18n::Language::English);
    for language in ct_i18n::Language::ALL {
        let own = ct_i18n::Translator::new(language);
        for message in &sentences {
            let said = own.format(message, None);
            assert!(
                !said.trim().is_empty() && said != **message,
                "{language:?} {message}"
            );
            if language != ct_i18n::Language::English {
                assert_ne!(
                    said,
                    english.format(message, None),
                    "{language:?} {message}"
                );
            }
        }
    }
    // The words as the window puts them: code, pointer, sentence, and what the
    // issue names in brackets; the sentence about disk space takes its values.
    let mut report = Report::accepted();
    report.push(
        Issue::warning("RDR-002", "/optionalFeatures/0", "English").with(["transitions.dissolve"]),
    );
    report.push(Issue::error("SBX-006", "", "English").with(["12.0 GiB", "4.1 GiB"]));
    report.push(Issue::info("PRF-010", "/media", "English"));
    report.not_performed.push("English".into());
    let review = Review {
        state: State::Refused(report),
        ..Review::default()
    };
    let shown = lines(&review);
    assert_eq!(shown.len(), 2, "{shown:?}");
    assert!(matches!(&shown[0], (Tone::Warning, Said::Issue { code, .. }) if code == "RDR-002"));
    // A line of a report is shown as one run of text, whatever direction it has.
    let words: Vec<String> = worded(&review)
        .into_iter()
        .map(|line| line.trim_matches(['\u{2068}', '\u{2069}']).to_owned())
        .collect();
    assert!(
        words[1].starts_with("RDR-002 /optionalFeatures/0: "),
        "{words:?}"
    );
    assert!(words[1].ends_with("(transitions.dissolve)"), "{words:?}");
    assert!(words[2].starts_with("SBX-006: "), "{words:?}");
    assert!(words[2].contains("12.0 GiB") && words[2].contains("4.1 GiB"));
    assert!(
        words.iter().all(|line| !line.contains("English")),
        "{words:?}"
    );

    assert_eq!(clock(Duration::from_secs(0)), "0:00");
    assert_eq!(clock(Duration::from_secs(75)), "1:15");
    assert_eq!(clock(Duration::from_millis(599_999)), "9:59");
}
