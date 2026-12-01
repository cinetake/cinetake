use super::*;
use crate::document::Document;
use ct_model::{Clip, ClipSource, MediaId, MediaItem, Project, Time};
use std::path::Path;

fn app(directory: &Path) -> (Context, EditorApp, Registry) {
    let ctx = Context::default();
    let settings = crate::settings::Settings {
        language: Some(ct_i18n::Language::English),
        ..Default::default()
    };
    let mut app = EditorApp::new(&ctx, settings, None, None);
    let registry = Registry::new(directory.join("registry"));
    app.recording_recovery = Some(crate::recording_recovery::State::new(registry.clone()));
    app.recording_checkpoint_dir = Some(directory.join("autosave"));
    (ctx, app, registry)
}

fn recording(registry: &Registry, directory: &Path) -> PublishedRecording {
    use ct_media::{
        AudioSettings, AudioStream, InputFormat, MediaWriter, RateControl, VideoSettings,
        VideoStream,
    };
    use ct_model::{
        FrameRate,
        cursor::{CursorRecord, CursorWriter},
        media::stream_title,
    };
    let session = registry.begin(&directory.join("Recording.mkv")).unwrap();
    let video = |title: &str, size: [u32; 2]| VideoStream {
        settings: VideoSettings {
            encoder: "ffv1".into(),
            width: size[0],
            height: size[1],
            frame_rate: FrameRate::new(10, 1),
            rate: RateControl::Quality(0),
            keyframe_interval: Some(1),
            preset: None,
        },
        input: InputFormat::Rgba,
        title: Some(title.into()),
    };
    let audio = |title: &str| AudioStream {
        settings: AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: 48000,
            channels: 2,
            bitrate: None,
        },
        title: Some(title.into()),
    };
    let mut writer = MediaWriter::create_recording(
        &session.paths().media,
        &[
            video(stream_title::SCREEN, [64, 48]),
            video(stream_title::WEBCAM, [32, 24]),
        ],
        &[
            audio(stream_title::MICROPHONE),
            audio(stream_title::SYSTEM_AUDIO),
        ],
    )
    .unwrap();
    for _ in 0..5 {
        writer
            .write_video_to(0, &[180, 20, 40, 255].repeat(64 * 48), 64, 48)
            .unwrap();
        writer
            .write_video_to(1, &[20, 180, 40, 255].repeat(32 * 24), 32, 24)
            .unwrap();
        writer.write_audio_to(0, &vec![0.1; 4800 * 2]).unwrap();
        writer.write_audio_to(1, &vec![-0.1; 4800 * 2]).unwrap();
    }
    writer.finish().unwrap();
    let mut cursor = CursorWriter::new(
        std::fs::File::create(&session.paths().cursor).unwrap(),
        64,
        48,
    )
    .unwrap();
    cursor
        .write(&CursorRecord::Marker {
            t: Time::ZERO,
            label: "Recorded marker".into(),
        })
        .unwrap();
    cursor.flush().unwrap();
    drop(cursor);
    session.finish().unwrap()
}

fn settle(ctx: &Context, app: &mut EditorApp) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        app.media.poll(ctx);
        app.poll_recording_recovery();
        app.adopt_imported_media();
        if !app.media.is_busy() && app.pending_recordings.is_empty() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "managed import did not settle"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn checkpoint(directory: &Path) -> Project {
    let autosave = directory.join("autosave");
    let ownership = autosave.join(".ct-autosave-owners");
    assert!(ownership.is_dir());
    let entries = std::fs::read_dir(autosave)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path != &ownership)
        .collect::<Vec<_>>();
    assert_eq!(entries.len(), 1);
    Project::load(&entries[0]).unwrap()
}

#[test]
fn managed_import_places_all_parts_and_media_in_one_undo_before_acknowledging() {
    let directory = tempfile::tempdir().unwrap();
    let (ctx, mut app, registry) = app(directory.path());
    let published = recording(&registry, directory.path());
    let id = published.session.id().to_owned();
    let before = app.doc.root_project().clone();
    app.import_managed_recording(published);
    assert!(
        registry.discover().unwrap().is_empty(),
        "pending import still owns its lease"
    );
    settle(&ctx, &mut app);
    assert_eq!(app.project().media.len(), 1);
    assert_eq!(app.project().timeline.clips_recursive().len(), 4);
    assert_eq!(
        app.project()
            .timeline
            .clips_recursive()
            .iter()
            .map(|clip| clip.markers.len())
            .sum::<usize>(),
        1
    );
    assert!(app.state.quick_layout.is_some());
    let saved = checkpoint(directory.path());
    assert_eq!(saved.media, app.doc.root_project().media);
    assert_eq!(saved.timeline, app.doc.root_project().timeline);
    assert!(app.doc.is_dirty());
    assert!(
        registry.claim(&id).is_ok(),
        "the completed handoff releases every lease clone"
    );
    assert!(
        registry.discover().unwrap().is_empty(),
        "durable handoff is acknowledged"
    );
    assert_eq!(app.doc.editor.undo_label(), Some("Add recording"));
    assert!(app.doc.editor.undo());
    assert_eq!(app.doc.root_project(), &before);
    assert!(!app.doc.editor.undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.project().timeline.clips_recursive().len(), 4);
}

#[test]
fn failed_checkpoint_leaves_the_recording_recoverable_and_retry_does_not_place_twice() {
    let directory = tempfile::tempdir().unwrap();
    let (ctx, mut app, registry) = app(directory.path());
    let blocked = directory.path().join("blocked");
    std::fs::write(&blocked, b"keep").unwrap();
    app.recording_checkpoint_dir = Some(blocked.clone());
    let published = recording(&registry, directory.path());
    let id = published.session.id().to_owned();
    app.import_managed_recording(published);
    settle(&ctx, &mut app);
    assert_eq!(app.project().timeline.clips_recursive().len(), 4);
    assert_eq!(registry.discover().unwrap().len(), 1);
    assert_eq!(std::fs::read(blocked).unwrap(), b"keep");
    let before = app.doc.root_project().clone();
    let undo = app.doc.editor.undo_id();
    let published = registry
        .claim(&id)
        .unwrap()
        .recover(&std::sync::atomic::AtomicBool::new(false))
        .unwrap();
    app.recording_checkpoint_dir = Some(directory.path().join("autosave"));
    app.import_managed_recording(published);
    assert_eq!(app.doc.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(registry.discover().unwrap().is_empty());
    assert_eq!(checkpoint(directory.path()).timeline, before.timeline);
}

#[test]
fn an_existing_reference_outside_the_focused_group_is_acknowledged_without_duplicate_placement() {
    let directory = tempfile::tempdir().unwrap();
    let (_ctx, mut app, registry) = app(directory.path());
    let published = recording(&registry, directory.path());
    let mut project = Project::default();
    project.media.push(MediaItem {
        id: MediaId(1),
        path: published.path.clone(),
        name: "Existing".into(),
        info: ct_media::probe(&published.path).unwrap(),
        cursor: published.cursor_path.clone(),
        provenance: None,
    });
    let length = project.media[0].info.duration;
    // A matte or relink can leave a second bin binding to the same path.
    project.media.insert(
        0,
        MediaItem {
            id: MediaId(9),
            ..project.media[0].clone()
        },
    );
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                length,
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(length),
            ),
        )
        .unwrap();
    let color = project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                length,
                ClipSource::Color([20, 30, 40, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let group = project.timeline.group_clips(&[color]).unwrap();
    app.load_document(Document::new(project.clone(), None));
    assert!(app.doc.editor.focus(vec![group]));
    app.import_managed_recording(published);
    assert_eq!(app.doc.root_project(), &project);
    assert!(app.doc.editor.undo_label().is_none());
    assert!(app.pending_recordings.is_empty());
    assert!(registry.discover().unwrap().is_empty());
    assert_eq!(checkpoint(directory.path()).timeline, project.timeline);
}

#[test]
fn handoff_of_a_bin_item_keeps_the_explicit_log_through_a_media_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let (ctx, mut app, registry) = app(dir.path());
    let mut published = recording(&registry, dir.path());
    let explicit = dir.path().join("external.ctcursor");
    std::fs::rename(published.cursor_path.as_ref().unwrap(), &explicit).unwrap();
    published.cursor_path = Some(explicit.clone());
    app.import_files(vec![published.path.clone()]);
    settle(&ctx, &mut app);
    let id = app.project().media[0].id;
    assert!(app.project().media[0].cursor.is_none());
    app.import_managed_recording(published);
    app.media.sync(app.doc.root_project());
    settle(&ctx, &mut app);
    let saved = checkpoint(dir.path());
    assert_eq!(saved.media.len(), 1);
    assert_eq!(saved.media(id).unwrap().cursor.as_ref(), Some(&explicit));
    assert_eq!(
        saved
            .timeline
            .clips_recursive()
            .iter()
            .map(|clip| clip.markers.len())
            .sum::<usize>(),
        1
    );
}

#[test]
fn queued_recordings_share_a_probed_webcam_and_each_checkpoint_keeps_its_own_screen() {
    let dir = tempfile::tempdir().unwrap();
    let (ctx, mut app, registry) = app(dir.path());
    let camera = dir.path().join("common-camera.mkv");
    let mut published = Vec::new();
    for name in ["first", "second"] {
        let folder = dir.path().join(name);
        std::fs::create_dir(&folder).unwrap();
        let mut take = recording(&registry, &folder);
        if !camera.exists() {
            std::fs::copy(&take.path, &camera).unwrap();
        }
        take.webcam = Some(camera.clone());
        published.push(take);
    }
    for take in published {
        app.import_managed_recording(take);
    }
    app.request(crate::app::Pending::Quit);
    settle(&ctx, &mut app);
    let saved = checkpoint(dir.path());
    assert_eq!(saved.media.len(), 3);
    let camera_id = saved
        .media
        .iter()
        .find(|item| item.path == camera)
        .unwrap()
        .id;
    let camera_starts: Vec<_> = saved.timeline.clips_recursive().into_iter()
        .filter(|clip| matches!(clip.source, ClipSource::Media { media, video_stream: Some(_), .. } if media == camera_id))
        .map(|clip| clip.start).collect();
    assert_eq!(camera_starts.len(), 2);
    assert_ne!(camera_starts[0], camera_starts[1]);
    assert!(registry.discover().unwrap().is_empty());
}

#[test]
fn separate_webcam_is_placed_after_cleanup_and_when_already_in_the_bin() {
    for managed in [false, true] {
        for cleanup in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let (ctx, mut app, registry) = app(directory.path());
            let mut published = recording(&registry, directory.path());
            let camera = directory.path().join("separate-webcam.mkv");
            std::fs::copy(&published.path, &camera).unwrap();
            app.import_files(vec![camera.clone()]);
            settle(&ctx, &mut app);
            let first = app.project().media[0].id;
            if cleanup {
                app.remove_media(first);
                assert!(app.project().media.is_empty());
            }
            // The handoff may arrive while a normal screen-file probe is still pending.
            app.import_files(vec![published.path.clone()]);
            published.webcam = Some(camera.clone());
            if managed {
                app.import_managed_recording(published);
            } else {
                app.import_recording_with_webcam(
                    published.path.clone(),
                    published.cursor_path.clone().unwrap(),
                    Some(camera.clone()),
                );
            }
            settle(&ctx, &mut app);
            let project = app.doc.root_project();
            let cameras: Vec<_> = project
                .media
                .iter()
                .filter(|item| item.path == camera)
                .collect();
            assert_eq!(cameras.len(), 1);
            assert_eq!(cameras[0].id == first, !cleanup);
            assert!(project.timeline.clips_recursive().iter().any(|clip|
                matches!(clip.source, ClipSource::Media { media, video_stream: Some(_), .. } if media == cameras[0].id)));
            assert_eq!(
                project
                    .timeline
                    .clips_recursive()
                    .iter()
                    .map(|clip| clip.markers.len())
                    .sum::<usize>(),
                1
            );
            let reopened = if managed {
                assert!(registry.discover().unwrap().is_empty());
                checkpoint(directory.path())
            } else {
                let file = directory.path().join("placed.ctproj");
                project.save(&file).unwrap();
                Project::load(&file).unwrap()
            };
            assert_eq!(reopened.media, project.media);
            assert_eq!(reopened.timeline, project.timeline);
        }
    }
}

#[test]
fn a_failed_probe_releases_the_lease_and_keeps_the_registry_candidate() {
    let directory = tempfile::tempdir().unwrap();
    let (ctx, mut app, registry) = app(directory.path());
    let published = recording(&registry, directory.path());
    let path = published.path.clone();
    let saved = directory.path().join("temporarily-unavailable.mkv");
    std::fs::rename(&path, &saved).unwrap();
    app.import_managed_recording(published);
    settle(&ctx, &mut app);
    assert!(app.project().media.is_empty());
    assert!(app.project().timeline.clips_recursive().is_empty());
    assert!(app.doc.editor.undo_label().is_none());
    assert_eq!(registry.discover().unwrap().len(), 1);
    std::fs::rename(saved, path).unwrap();
}

#[test]
fn an_existing_but_failed_media_entry_is_not_placed_from_stale_metadata() {
    let directory = tempfile::tempdir().unwrap();
    let (ctx, mut app, registry) = app(directory.path());
    let published = recording(&registry, directory.path());
    let mut project = Project::default();
    project.media.push(MediaItem {
        id: MediaId(1),
        path: published.path.clone(),
        name: "Existing".into(),
        info: ct_media::probe(&published.path).unwrap(),
        cursor: published.cursor_path.clone(),
        provenance: None,
    });
    std::fs::remove_file(&published.path).unwrap();
    app.load_document(Document::new(project.clone(), None));
    app.import_managed_recording(published);
    settle(&ctx, &mut app);
    assert_eq!(
        app.doc.root_project().timeline,
        project.timeline,
        "failed existing media must not be placed using stale metadata"
    );
    assert!(app.doc.editor.undo_label().is_none());
    assert_eq!(registry.discover().unwrap().len(), 1);
}

#[test]
fn switching_documents_during_probe_never_places_the_old_recording_in_the_new_document() {
    let directory = tempfile::tempdir().unwrap();
    let (ctx, mut app, registry) = app(directory.path());
    let published = recording(&registry, directory.path());
    let path = directory.path().join("next-project-media.mkv");
    std::fs::copy(&published.path, &path).unwrap();
    let mut next = Project::default();
    next.media.push(MediaItem {
        id: MediaId(99),
        info: ct_media::probe(&path).unwrap(),
        path,
        name: "Next project media".into(),
        cursor: None,
        provenance: None,
    });
    app.import_managed_recording(published);
    // reset_for queues the new project's thumbnail after the old probe. Waiting
    // for that asset is a deterministic worker barrier, not a timing-only sleep.
    app.load_document(Document::new(next.clone(), None));
    settle(&ctx, &mut app);
    assert_eq!(app.doc.root_project(), &next);
    assert_eq!(registry.discover().unwrap().len(), 1);
    assert!(app.doc.editor.undo_label().is_none());
}

#[test]
fn leaving_during_probe_waits_for_placement_and_saves_the_original_document() {
    use crate::app::Pending;
    for action in [Pending::NewProject, Pending::Open(None), Pending::Quit] {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut app, registry) = app(dir.path());
        let document = app.doc.instance_id();
        let published = recording(&registry, dir.path());
        app.import_managed_recording(published);
        app.request(action.clone());
        assert_eq!(app.state.pending.as_ref(), Some(&action));
        assert_eq!(app.doc.instance_id(), document);
        settle(&ctx, &mut app);
        assert_eq!(app.state.pending.as_ref(), Some(&action));
        assert!(!app.is_placing_recording());
        assert!(app.doc.is_dirty());
        assert!(app.state.quick_layout.is_none());
        let saved = dir.path().join("placed.ctproj");
        app.doc.save_as(&saved).unwrap();
        assert_eq!(
            Project::load(&saved)
                .unwrap()
                .timeline
                .clips_recursive()
                .len(),
            4
        );
    }
}
