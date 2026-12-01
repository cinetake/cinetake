//! Delayed probe completion must never retarget a take to the currently open tab.
use super::*;
use ct_model::{
    AudioStreamInfo, Clip, ClipId, ClipSource, Group, MediaId, MediaInfo, Speed, Timeline,
};

fn editor() -> EditorApp {
    EditorApp::new(
        &Context::default(),
        crate::settings::Settings {
            language: Some(ct_i18n::Language::English),
            ..Default::default()
        },
        None,
        None,
    )
}

fn group(app: &mut EditorApp) -> ClipId {
    app.edit_root("Group fixture", |project| {
        let mut child = Timeline::default();
        child.add_track(0);
        child.insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(4.0),
                ClipSource::Color([30, 50, 70, 255]),
                Time::ZERO,
                None,
            ),
        )?;
        let mut wrapper = Clip::new(
            Time::from_seconds(10.0),
            Time::from_seconds(2.0),
            ClipSource::Group(Box::new(Group::new(child))),
            Time::ZERO,
            Some(Time::from_seconds(4.0)),
        );
        wrapper.speed = Speed::from_ppm(2_000_000);
        project.timeline.insert_clip(0, wrapper)
    })
    .unwrap()
}

fn queued(app: &mut EditorApp, directory: &Path) -> MediaItem {
    let path = directory.join("take.wav");
    // A minimal valid mono PCM wave lets the normal import queue read synthetic
    // data; placement below receives deterministic metadata, without waiting on it.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&38_u32.to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&48_000_u32.to_le_bytes());
    bytes.extend_from_slice(&96_000_u32.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&2_u32.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    std::fs::write(&path, bytes).unwrap();
    import(app, path.clone(), Time::from_seconds(0.75));
    let id = app
        .media
        .entries()
        .iter()
        .find(|entry| entry.path == path)
        .unwrap()
        .id;
    MediaItem {
        id,
        path,
        name: "Synthetic narration".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_seconds(1.0),
            container: "wav".into(),
            video: Vec::new(),
            audio: vec![AudioStreamInfo {
                index: 0,
                sample_rate: 48_000,
                channels: 1,
                codec: "pcm_s16le".into(),
                bit_rate: None,
                title: None,
            }],
            file_size: 46,
            is_still_image: false,
        },
        provenance: None,
    }
}

fn media_clips(timeline: &Timeline, id: MediaId) -> usize {
    timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| clip.source.media_id() == Some(id))
        .count()
}

#[test]
fn narration_probe_completion_retains_its_original_group_and_local_clock() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = editor();
    let owner = group(&mut app);
    crate::ui::groups::open(&mut app, owner);
    let item = queued(&mut app, directory.path());
    let id = item.id;
    crate::ui::groups::navigate(&mut app, Vec::new());
    let before = app.root_project().clone();
    assert!(adopt(&mut app, item).is_none());
    let child = app.root_project().timeline.at_path(&[owner]).unwrap();
    let clip = child
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .find(|clip| clip.source.media_id() == Some(id));
    assert!(
        clip.is_some(),
        "the take belongs to the child in which import began"
    );
    let clip = clip.unwrap();
    assert_eq!(
        clip.start,
        Time::from_seconds(0.75),
        "parent speed/start do not rewrite child-local recording time"
    );
    assert_eq!(media_clips(&app.root_project().timeline, id), 0);
    assert!(app.doc.editor.path().is_empty());
    app.doc.editor.undo();
    assert_eq!(
        app.root_project(),
        &before,
        "one undo restores both clip and root media table"
    );
}

#[test]
fn narration_finish_retains_the_scope_in_which_the_synthetic_take_started() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = editor();
    let owner = group(&mut app);
    crate::ui::groups::open(&mut app, owner);
    app.state.playhead = Time::from_seconds(0.75);
    let path = directory.path().join("running.mka");
    let clock = ct_capture::RecordingClock::start();
    clock.pause();
    let (sender, receiver) = crossbeam_channel::unbounded();
    let recorder = VoiceRecorder::from_blocks(receiver, 48_000, clock, path.clone()).unwrap();
    begin(&mut app, recorder);
    // Each stereo block contains 480 frames: its source-clock end advances
    // by 10 ms, independently of how quickly this host queues the blocks.
    let beginning = std::time::Instant::now();
    for index in 0..20 {
        sender
            .send(ct_capture::audio::AudioBlock {
                samples: vec![0.25; 960],
                received: beginning + Duration::from_millis((index + 1) * 10),
            })
            .unwrap();
    }
    crate::ui::groups::navigate(&mut app, Vec::new());
    finish(&mut app);
    let id = app
        .media
        .entries()
        .iter()
        .find(|entry| entry.path == path)
        .expect("synthetic take was queued")
        .id;
    let item = MediaItem {
        id,
        path,
        name: "Synthetic narration".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_seconds(0.4),
            container: "matroska".into(),
            video: Vec::new(),
            audio: vec![AudioStreamInfo {
                index: 0,
                sample_rate: 48_000,
                channels: 1,
                codec: "flac".into(),
                bit_rate: None,
                title: None,
            }],
            file_size: 0,
            is_still_image: false,
        },
        provenance: None,
    };
    assert!(adopt(&mut app, item).is_none());
    let child = app.root_project().timeline.at_path(&[owner]).unwrap();
    let clip = child
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .find(|clip| clip.source.media_id() == Some(id));
    assert!(
        clip.is_some(),
        "finishing after tab navigation retains the start scope"
    );
    assert_eq!(clip.unwrap().start, Time::from_seconds(0.75));
    assert_eq!(media_clips(&app.root_project().timeline, id), 0);
}

#[test]
fn narration_does_not_redirect_into_root_when_its_owner_was_removed_or_locked() {
    for remove in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let mut app = editor();
        let owner = group(&mut app);
        crate::ui::groups::open(&mut app, owner);
        let item = queued(&mut app, directory.path());
        let id = item.id;
        let path = item.path.clone();
        crate::ui::groups::navigate(&mut app, Vec::new());
        app.edit_root("Owner changed", |project| {
            if remove {
                project.timeline.tracks[0].clips.clear();
            } else {
                project.timeline.tracks[0].locked = true;
            }
            Ok(())
        })
        .unwrap();
        let unhandled = adopt(&mut app, item);
        assert_eq!(
            media_clips(&app.root_project().timeline, id),
            0,
            "rejected owner must not redirect into current root"
        );
        assert!(
            unhandled.is_some() || app.root_project().media(id).is_some(),
            "the take remains available as media"
        );
        assert!(
            app.state
                .notice
                .as_ref()
                .is_some_and(|notice| notice.is_error)
        );
        assert!(path.exists(), "the recorded file is retained");
    }
}

#[test]
fn narration_does_not_retarget_after_document_replacement_or_undo_id_reuse() {
    for new_document in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let mut app = editor();
        let owner = group(&mut app);
        crate::ui::groups::open(&mut app, owner);
        let item = queued(&mut app, directory.path());
        let id = item.id;
        crate::ui::groups::navigate(&mut app, Vec::new());
        if new_document {
            app.doc = crate::document::Document::new(Default::default(), None);
        } else {
            app.doc.editor.undo();
            assert_eq!(
                group(&mut app),
                owner,
                "fixture must recycle the numeric group ID"
            );
        }
        let _ = adopt(&mut app, item);
        assert_eq!(
            media_clips(&app.root_project().timeline, id),
            0,
            "a delayed take cannot target a different document or identity epoch"
        );
        if !new_document {
            assert_eq!(
                media_clips(app.root_project().timeline.at_path(&[owner]).unwrap(), id),
                0
            );
        }
        assert!(
            app.state
                .notice
                .as_ref()
                .is_some_and(|notice| notice.is_error)
        );
    }
}

#[test]
fn nested_narration_extends_all_full_length_ancestors_in_one_root_undo() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = editor();
    let (outer, inner) = app
        .edit_root("Nested owners", |project| {
            let mut child = Timeline::default();
            child.add_track(0);
            child.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(1.0),
                    ClipSource::Color([30, 50, 70, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            let mut middle = Timeline::default();
            middle.add_track(0);
            let inner = middle.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(1.0),
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(Time::from_seconds(1.0)),
                ),
            )?;
            let outer = project.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(1.0),
                    ClipSource::Group(Box::new(Group::new(middle))),
                    Time::ZERO,
                    Some(Time::from_seconds(1.0)),
                ),
            )?;
            Ok((outer, inner))
        })
        .unwrap();
    crate::ui::groups::open(&mut app, outer);
    crate::ui::groups::open(&mut app, inner);
    let mut item = queued(&mut app, directory.path());
    item.info.duration = Time::from_seconds(3.0);
    let media = item.id;
    crate::ui::groups::navigate(&mut app, Vec::new());
    app.state.selection = vec![outer];
    let before = app.root_project().clone();
    assert!(adopt(&mut app, item).is_none());
    let root = &app.root_project().timeline;
    assert_eq!(root.clip(outer).unwrap().duration, Time::from_seconds(3.75));
    assert_eq!(
        root.at_path(&[outer])
            .unwrap()
            .clip(inner)
            .unwrap()
            .duration,
        Time::from_seconds(3.75)
    );
    assert_eq!(
        media_clips(root.at_path(&[outer, inner]).unwrap(), media),
        1
    );
    assert_eq!(
        app.state.selection,
        [outer],
        "completion never replaces another tab's selection with a child ID"
    );
    app.doc.editor.undo();
    assert_eq!(app.root_project(), &before);
}
