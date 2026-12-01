use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{Clip, ClipSource, Project, Time};
use std::time::{Duration, Instant};

fn fixture() -> (Context, EditorApp) {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    project.settings.canvas = [32, 32];
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(200),
                ClipSource::Color([40, 80, 120, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    app.doc = Document::new(project, None);
    (ctx, app)
}

#[test]
fn revoked_cancel_keeps_worker_and_path_authority_until_actual_retirement() {
    let dir = tempfile::tempdir().unwrap();
    let (ctx, app) = fixture();
    let mut services = Services::default();
    let destination = Destination::new(1, dir.path().join("new.mp4"), "mp4").unwrap();
    let (started_tx, started_rx) = crossbeam_channel::bounded(1);
    let (release_tx, release_rx) = crossbeam_channel::bounded(1);
    let run = ExportRun::launch(&ctx, destination.path.clone(), move |cancel, _| {
        started_tx.send(()).unwrap();
        release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(cancel.load(std::sync::atomic::Ordering::Relaxed));
        Err("cancelled".into())
    })
    .unwrap();
    services.job = Some(Job {
        id: 2,
        run,
        _destination: destination,
        cancelled: false,
    });
    started_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    services.revoke();
    services.poll();
    assert!(services.busy());
    assert!(matches!(services.status(2).unwrap(),Outcome::Job{state,..} if state=="cancelling"));
    assert!(!dir.path().join("new.mp4").exists());
    release_tx.send(()).unwrap();
    let until = Instant::now() + Duration::from_secs(3);
    while services.busy() && Instant::now() < until {
        services.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!services.busy());
    assert!(matches!(services.status(2).unwrap(),Outcome::Job{state,..} if state=="cancelled"));
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn granted_generated_export_uses_shared_new_file_worker_and_cannot_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let (ctx, mut app) = fixture();
    let before = app.root_project().clone();
    let mut services = Services::default();
    let path = dir.path().join("generated.mp4");
    services.grant(path.clone(), false).unwrap();
    let grant = services.export.as_ref().unwrap().id;
    let outcome = services
        .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(grant) })
        .unwrap()
        .unwrap();
    let Outcome::Job { job, .. } = outcome else {
        panic!("job")
    };
    let until = Instant::now() + Duration::from_secs(30);
    while services.busy() && Instant::now() < until {
        services.poll();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        matches!(services.status(job.0).unwrap(),Outcome::Job{state,error:None,..} if state=="completed")
    );
    let bytes = fs::read(&path).unwrap();
    assert!(bytes.len() > 100);
    let info = ct_media::probe(&path).unwrap();
    assert_eq!(info.video.len(), 1);
    assert_eq!([info.video[0].width, info.video[0].height], [32, 32]);
    assert!(services.grant(path.clone(), false).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn granted_mp4_and_web_packages_refuse_unrepresentable_root_end_and_final_audio_edge() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clock.mp4");
    let (ctx, mut app) = fixture();
    let mut services = Services::default();
    let frame_ticks = ct_model::time::TICKS_PER_SECOND / 10;
    let last_edge = i64::MAX - i64::MAX % frame_ticks;

    for profile in [
        ExportGrantProfile::SoftwareMp4,
        ExportGrantProfile::OfflineHtml,
        ExportGrantProfile::Scorm12Preview,
    ] {
        let destination = match profile {
            ExportGrantProfile::SoftwareMp4 => {
                services.grant(path.clone(), false).unwrap();
                path.clone()
            }
            ExportGrantProfile::OfflineHtml => {
                let zip = dir.path().join("clock-html.zip");
                services.grant_html(zip.clone()).unwrap();
                zip
            }
            ExportGrantProfile::Scorm12Preview => {
                let zip = dir.path().join("clock-scorm.zip");
                services.grant_scorm_preview(zip.clone()).unwrap();
                zip
            }
            _ => unreachable!(),
        };
        let grant = services.export.as_ref().unwrap().id;
        for (start, duration) in [(Time::MAX, Time(1)), (Time::ZERO, Time(last_edge + 1))] {
            app.doc.editor.apply_root_untracked(|project| {
                project.settings.frame_rate = ct_model::FrameRate::new(10, 1);
                let clip = &mut project.timeline.tracks[0].clips[0];
                clip.start = start;
                clip.duration = duration;
            });
            let before = app.root_project().clone();
            assert_eq!(
                services
                    .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(grant) })
                    .unwrap_err()
                    .code,
                Code::InvalidEdit,
                "{profile:?}"
            );
            assert_eq!(services.export.as_ref().unwrap().id, grant);
            assert!(services.job.is_none());
            assert!(!destination.exists());
            assert_eq!(app.root_project(), &before);
        }
    }
}

#[test]
fn exact_grant_rejects_late_file_and_does_not_modify_the_document() {
    let dir = tempfile::tempdir().unwrap();
    let (ctx, mut app) = fixture();
    let before = app.root_project().clone();
    let mut services = Services::default();
    let path = dir.path().join("occupied.ctproj");
    services.grant(path.clone(), true).unwrap();
    let id = services.save.as_ref().unwrap().id;
    fs::write(&path, b"someone else's new file").unwrap();
    assert!(
        services
            .execute(&mut app, &ctx, &Command::SaveAs { grant: U64(id) })
            .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), b"someone else's new file");
    assert_eq!(app.root_project(), &before);
    assert!(app.doc.path.is_none());
}

/// A UI import stores the ordinary spelling which file dialogs return.
#[cfg(windows)]
fn ui_media(path: std::path::PathBuf) -> ct_model::MediaItem {
    ct_model::MediaItem {
        id: ct_model::MediaId(41),
        path,
        name: "UI-imported source".into(),
        info: ct_model::MediaInfo {
            duration: Time::from_millis(200),
            container: "generated".into(),
            video: Vec::new(),
            audio: Vec::new(),
            file_size: 1,
            is_still_image: false,
        },
        cursor: None,
        provenance: None,
    }
}

#[cfg(windows)]
#[test]
fn granted_save_as_keeps_ordinary_document_path_and_relative_resources() {
    let dir = tempfile::tempdir().unwrap();
    let (ctx, mut app) = fixture();
    let root = ordinary_spelling(&fs::canonicalize(dir.path()).unwrap());
    assert!(!root.to_string_lossy().starts_with(r"\\?\"));
    fs::create_dir(root.join("project")).unwrap();
    let media = root.join("media").join("source.mp4");
    app.doc
        .editor
        .apply_untracked(|project| project.media.push(ui_media(media.clone())));
    let mut services = Services::default();
    let saved = root.join("project").join("new.ctproj");
    services.grant(saved.clone(), true).unwrap();
    let grant = services.save.as_ref().unwrap();
    // Only the pinned grant keeps the canonical extended-length spelling.
    assert!(grant.path.to_string_lossy().starts_with(r"\\?\"));
    let id = grant.id;
    assert_eq!(
        services
            .execute(&mut app, &ctx, &Command::SaveAs { grant: U64(id) })
            .unwrap(),
        None
    );
    assert_eq!(app.doc.path.as_deref(), Some(saved.as_path()));
    assert!(!app.doc.is_dirty());
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&saved).unwrap()).unwrap();
    assert_eq!(
        std::path::Path::new(json["media"][0]["path"].as_str().unwrap()),
        std::path::Path::new("..").join("media").join("source.mp4"),
        "a project saved next to its media stays movable with it"
    );
    assert_eq!(Project::load(&saved).unwrap().media[0].path, media);
}

/// Without long-path awareness only the extended-length spelling can publish a
/// save at or beyond MAX_PATH, both for Save As and for the later Ctrl+S.
#[cfg(windows)]
#[test]
fn granted_save_as_into_a_long_folder_keeps_the_extended_spelling_and_saves_again() {
    let dir = tempfile::tempdir().unwrap();
    let (ctx, mut app) = fixture();
    let root = ordinary_spelling(&fs::canonicalize(dir.path()).unwrap());
    let folder = ["a", "b", "c", "d", "e"]
        .iter()
        .fold(root.clone(), |path, letter| path.join(letter.repeat(48)))
        .join("project");
    fs::create_dir_all(&folder).unwrap();
    let saved = folder.join("new.ctproj");
    assert!(saved.as_os_str().len() >= 260, "ordinary spelling is long");
    let mut services = Services::default();
    services.grant(saved.clone(), true).unwrap();
    let grant = services.save.as_ref().unwrap();
    let canonical = grant.path.clone();
    assert!(canonical.to_string_lossy().starts_with(r"\\?\"));
    let id = grant.id;
    assert_eq!(
        services
            .execute(&mut app, &ctx, &Command::SaveAs { grant: U64(id) })
            .unwrap(),
        None,
        "the long Save As publishes instead of failing on MoveFileExW"
    );
    assert_eq!(app.doc.path.as_deref(), Some(canonical.as_path()));
    assert!(!app.doc.is_dirty());
    assert!(Project::load(&saved).is_ok());
    // Ctrl+S on the adopted long document path publishes again.
    app.doc
        .editor
        .apply_edit("Generated later edit", |project| {
            project.settings.canvas = [48, 48];
            Ok(())
        })
        .unwrap();
    assert!(app.doc.is_dirty());
    app.doc.save_as(&canonical).unwrap();
    assert!(!app.doc.is_dirty());
    assert_eq!(Project::load(&saved).unwrap().settings.canvas, [48, 48]);
}

#[cfg(windows)]
#[test]
fn finished_export_releases_destination_folder_pins_but_keeps_its_status() {
    let dir = tempfile::tempdir().unwrap();
    let (ctx, _app) = fixture();
    let folder = dir.path().join("clip-a");
    fs::create_dir(&folder).unwrap();
    let mut services = Services::default();
    services.grant(folder.join("video.mp4"), false).unwrap();
    let destination = services.export.take().unwrap();
    let output = destination.path.clone();
    let (release_tx, release_rx) = crossbeam_channel::bounded(1);
    let run = ExportRun::launch(&ctx, output.clone(), move |_, _| {
        release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        fs::write(&output, b"generated export").map_err(|e| e.to_string())
    })
    .unwrap();
    services.job = Some(Job {
        id: 2,
        run,
        _destination: destination,
        cancelled: false,
    });
    let moved = dir.path().join("clip-a-renamed");
    services.poll();
    // While the worker may still write, the approved folder stays pinned.
    assert!(services.busy());
    assert!(fs::rename(&folder, &moved).is_err());
    release_tx.send(()).unwrap();
    let until = Instant::now() + Duration::from_secs(3);
    while services.busy() && Instant::now() < until {
        services.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!services.busy());
    fs::rename(&folder, &moved).unwrap();
    assert_eq!(
        fs::read(moved.join("video.mp4")).unwrap(),
        b"generated export"
    );
    // The finished job is still retained for status queries.
    assert!(
        matches!(services.status(2).unwrap(), Outcome::Job { state, .. } if state == "completed")
    );
    assert!(services.last_job().is_some());
}

#[path = "tests/html.rs"]
mod html_grant;

#[path = "tests/scorm_preview.rs"]
mod scorm_preview_grant;
