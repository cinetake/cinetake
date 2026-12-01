//! Focused public-DTO/atomic-actor safety for the normal clip-speed connector.
use super::*;
use crate::{automation::protocol::*, document::Document};
use ct_model::{MediaId, MediaItem, Project, Speed};
use egui::Context;
use serde_json::json;
use std::path::Path;

pub(crate) const DECLARED_BYTES: &[u8] =
    b"Generated saved-media controller fixture; no decode or source probe is claimed.";

/// Shared generated declared-metadata fixture. No decoder/source probe is needed.
pub(crate) fn install(app: &mut EditorApp, path: &Path) -> (ClipId, ClipId, ClipId) {
    std::fs::write(path, DECLARED_BYTES).unwrap();
    let media = MediaId(9_007_199_254_740_993);
    let mut project = Project::default();
    project.settings.frame_rate = ct_model::FrameRate::FPS_30;
    project.timeline = Timeline::with_tracks(3);
    for track in &mut project.timeline.tracks {
        track.magnetic = false;
    }
    project.media.push(MediaItem {
        id: media,
        path: path.to_owned(),
        name: "Declared speed source".into(),
        cursor: None,
        info: ct_model::MediaInfo {
            duration: Time::from_millis(4000),
            container: "generated declared-only controller metadata".into(),
            video: Vec::new(),
            audio: vec![ct_model::media::AudioStreamInfo {
                index: 7,
                sample_rate: 48_000,
                channels: 1,
                codec: "declared-only".into(),
                bit_rate: None,
                title: None,
            }],
            file_size: DECLARED_BYTES.len() as u64,
            is_still_image: false,
        },
        provenance: None,
    });
    let media_clip = || {
        Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Media {
                media,
                video_stream: None,
                audio_stream: Some(7),
            },
            Time::from_millis(400),
            Some(Time::from_millis(4000)),
        )
    };
    let first = project.timeline.insert_clip(0, media_clip()).unwrap();
    let partner = project.timeline.insert_clip(1, media_clip()).unwrap();
    let selected = project
        .timeline
        .insert_clip(
            2,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.link_clips(&[first, partner]).unwrap();
    let sync = project.timeline.new_sync_group_id();
    for id in [first, partner] {
        let at = project.timeline.find(id).unwrap();
        let clip = &mut project.timeline.tracks[at.track].clips[at.index];
        clip.sync_group = Some(sync);
        clip.name = Some("Preserved linked member".into());
        clip.transform
            .rotation
            .set_at(Time::from_millis(1000), 30.0, true);
    }
    project.timeline.captions.add(
        Time::from_millis(250),
        Time::from_millis(1750),
        "Manual caption".into(),
    );
    app.doc.editor.apply_untracked(|current| *current = project);
    app.state.selection = vec![selected]; // The wire target is not the UI selection.
    app.state.playhead = Time::from_millis(700);
    app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(1500)));
    (first, partner, selected)
}
fn set(id: ClipId, ppm: u64) -> Edit {
    Edit::SetClipSpeed {
        clip: U64(id.0),
        speed_ppm: U64(ppm),
    }
}
fn request(operations: Vec<Edit>) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command: Command::EditBatch { operations },
    }
}
fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}

#[test]
fn clip_speed_wire_is_required_canonical_and_bounded() {
    for ppm in ["100000", "1000000", "2000000", "10000000"] {
        let value = json!({"edit":"set_clip_speed","clip":"18446744073709551615","speed_ppm":ppm});
        let edit: Edit = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), value);
        assert!(request(vec![edit]).validate().is_ok());
    }
    for value in [
        json!({"edit":"set_clip_speed","clip":"1"}),
        json!({"edit":"set_clip_speed","speed_ppm":"2000000"}),
        json!({"edit":"set_clip_speed","clip":1,"speed_ppm":"2000000"}),
        json!({"edit":"set_clip_speed","clip":"01","speed_ppm":"2000000"}),
        json!({"edit":"set_clip_speed","clip":"1","speed_ppm":2000000}),
        json!({"edit":"set_clip_speed","clip":"1","speed_ppm":2.0}),
        json!({"edit":"set_clip_speed","clip":"1","speed_ppm":null}),
        json!({"edit":"set_clip_speed","clip":"1","speed_ppm":"02000000"}),
        json!({"edit":"set_clip_speed","clip":"1","speed_ppm":"2e6"}),
        json!({"edit":"set_clip_speed","clip":"1","speed_ppm":"2000000.0"}),
        json!({"edit":"set_clip_speed","clip":"1","speed_ppm":"-2000000"}),
        json!({"edit":"set_clip_speed","clip":"1","speed_ppm":"2000000","source_in":"0"}),
        json!({"edit":"set_clip_speed","clip":"1","speed_ppm":"2000000","clips":["1"]}),
    ] {
        assert!(serde_json::from_value::<Edit>(value).is_err());
    }
    for ppm in [0, 99_999, 10_000_001, u64::MAX] {
        assert_eq!(
            request(vec![set(ClipId(1), ppm)])
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
    }
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|edit| edit == "set_clip_speed")
    );
}

#[test]
fn clip_speed_actor_rolls_back_then_matches_ui_with_one_undo_and_reopen() {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("declared-speed.bin");
    let (first, partner, selected) = install(&mut app, &source);
    let original = app.root_project().clone();
    let h = history(&app);
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    assert!(
        !apply(&mut app, &[set(first, 1_000_000)], "Same complete speed")
            .unwrap()
            .changed
    );
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), h);
    for operations in [
        vec![
            set(first, 2_000_000),
            Edit::RenameClip {
                clip: U64(u64::MAX),
                name: Some("must roll back".into()),
            },
        ],
        vec![
            Edit::RenameClip {
                clip: U64(first.0),
                name: Some("tentative".into()),
            },
            set(selected, 2_000_000),
        ],
    ] {
        let error = apply(&mut app, &operations, "Atomic refused speed")
            .err()
            .unwrap();
        assert_eq!(error.operation, Some(1));
        assert!(matches!(error.code, Code::NotFound | Code::InvalidEdit));
        assert_eq!(app.root_project(), &original);
        assert_eq!(history(&app), h);
    }
    app.doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[1].locked = true);
    let locked = app.root_project().clone();
    let h_locked = history(&app);
    for ppm in [1_000_000, 2_000_000] {
        assert_eq!(
            apply(&mut app, &[set(first, ppm)], "Locked partner")
                .err()
                .unwrap()
                .code,
            Code::Locked
        );
        assert_eq!(app.root_project(), &locked);
        assert_eq!(history(&app), h_locked);
    }
    app.doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[1].locked = false);
    assert_eq!(app.root_project(), &original);
    let mut expected = original.clone();
    let rate = app.frame_rate();
    let group = crate::ui::speed::with_partners(&expected.timeline, &[first]);
    expected
        .timeline
        .set_speed(&group, Speed::from_ppm(2_000_000), Some(rate))
        .unwrap();
    let result = apply(&mut app, &[set(first, 2_000_000)], "Set complete speed").unwrap();
    assert!(result.changed);
    let [
        EditResult::SetClipSpeed {
            clip,
            speed_clips,
            speed_ppm,
        },
    ] = result.operations.as_slice()
    else {
        panic!("one speed result expected")
    };
    assert_eq!((*clip, *speed_ppm), (U64(first.0), U64(2_000_000)));
    assert_eq!(speed_clips.len(), 2);
    assert!(speed_clips.contains(&U64(first.0)) && speed_clips.contains(&U64(partner.0)));
    assert_eq!(
        app.root_project(),
        &expected,
        "same ordinary with_partners/model speed path and frame rate"
    );
    for id in [first, partner] {
        let clip = app.project().timeline.clip(id).unwrap();
        assert_eq!(clip.duration, Time::from_millis(1000));
        assert_eq!(clip.source_in, Time::from_millis(400));
        assert_eq!(clip.source_len, Some(Time::from_millis(4000)));
        assert_eq!(clip.speed.ppm(), 2_000_000);
    }
    let current = history(&app);
    assert!(
        !apply(&mut app, &[set(first, 2_000_000)], "Same complete speed")
            .unwrap()
            .changed
    );
    assert_eq!(app.root_project(), &expected);
    assert_eq!(history(&app), current);
    let saved = directory.path().join("speed.ctproj");
    app.doc.save_as(&saved).unwrap();
    assert_eq!(Document::open(&saved).unwrap().root_project(), &expected);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        ui
    );
    assert_eq!(std::fs::read(source).unwrap(), DECLARED_BYTES);
}
