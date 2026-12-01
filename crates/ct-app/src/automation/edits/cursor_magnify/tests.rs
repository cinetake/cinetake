use super::*;
use crate::automation::{
    edits,
    protocol::{Edit, U64},
};
use crate::{EditorApp, document::Document};
use ct_model::{
    Clip, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem, Time,
    cursor_effects::{ClickRings, ClickSound, CursorHighlight, CursorSpotlight},
    media::VideoStreamInfo,
};
use std::path::PathBuf;
fn fixture() -> (Project, ClipId) {
    let mut project = Project::default();
    project.media.push(MediaItem {
        id: MediaId(17),
        path: PathBuf::from("unopened-screen.bin"),
        name: "Declared screen".into(),
        cursor: Some(PathBuf::from("absent-cursor.ctcursor")),
        info: MediaInfo {
            duration: Time::from_millis(2000),
            container: "declared metadata".into(),
            file_size: 0,
            is_still_image: false,
            audio: vec![],
            video: vec![VideoStreamInfo {
                index: 3,
                width: 32,
                height: 24,
                frame_rate: Some(FrameRate::FPS_30),
                codec: "not decoded".into(),
                pixel_format: "not decoded".into(),
                rotation: 0,
                bit_rate: None,
                title: Some(ct_model::media::stream_title::SCREEN.into()),
            }],
        },
        provenance: None,
    });
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Media {
            media: MediaId(17),
            video_stream: Some(3),
            audio_stream: None,
        },
        Time::ZERO,
        Some(Time::from_millis(2000)),
    );
    clip.cursor.smoothing = -0.0;
    clip.cursor.highlight = Some(CursorHighlight::default());
    clip.cursor.spotlight = Some(CursorSpotlight::default());
    clip.cursor.clicks = Some(ClickRings::default());
    clip.cursor.click_sound = Some(ClickSound::default());
    clip.cursor
        .path
        .points
        .push(ct_model::cursor_edit::CursorPointEdit {
            time: Time(7),
            position: Some([0.25, 0.5]),
        });
    clip.transform.position.set_at(Time(3), [10.0, 20.0], true);
    let id = project.timeline.insert_clip(0, clip).unwrap();
    project.timeline.captions.add(
        Time::ZERO,
        Time::from_millis(500),
        "Retained caption".into(),
    );
    (project, id)
}
#[test]
fn cursor_magnify_changes_only_named_slot_repairs_it_and_keeps_target_and_bound_guards() {
    let (before, id) = fixture();
    let mut actual = before.clone();
    assert!(!clear(&mut actual, id).unwrap());
    let mut expected = before.clone();
    expected.timeline.tracks[0].clips[0].cursor.magnify = Some(CursorMagnify {
        radius: 75.0,
        zoom: 2.5,
    });
    assert!(set(&mut actual, id, 75_000, 2_500_000).unwrap());
    assert_eq!(actual, expected);
    assert!(!set(&mut actual, id, 75_000, 2_500_000).unwrap());
    actual.timeline.tracks[0].clips[0].cursor.magnify = Some(CursorMagnify {
        radius: f32::NAN,
        zoom: f32::INFINITY,
    });
    assert!(set(&mut actual, id, 75_000, 2_500_000).unwrap());
    assert_eq!(actual, expected);
    actual.timeline.tracks[0].clips[0].cursor.magnify = Some(CursorMagnify {
        radius: f32::NAN,
        zoom: f32::INFINITY,
    });
    assert!(clear(&mut actual, id).unwrap());
    assert_eq!(actual, before);
    for reason in 0..5 {
        let mut actual = before.clone();
        match reason {
            0 => actual.timeline.tracks[0].locked = true,
            1 => actual.media[0].cursor = None,
            2 => {
                let duplicate = actual.timeline.tracks[0].clips[0].clone();
                actual.timeline.tracks[1].clips.push(duplicate);
            }
            3 => actual.timeline.tracks[0].clips[0].source = ClipSource::Color([0, 0, 0, 255]),
            4 => actual.timeline.tracks[0].clips[0].cursor.scale = f32::NAN,
            _ => unreachable!(),
        }
        let bytes = serde_json::to_vec(&actual).unwrap();
        assert!(set(&mut actual, id, 75_000, 2_500_000).is_err());
        assert!(clear(&mut actual, id).is_err());
        assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    }
    let mut actual = before.clone();
    for (radius, zoom) in [
        (19999, 1_200_000),
        (400001, 1_200_000),
        (20000, 1_199_999),
        (20000, 6_000_001),
    ] {
        assert!(set(&mut actual, id, radius, zoom).is_err());
    }
    assert_eq!(actual, before);
}
#[test]
fn cursor_magnify_and_existing_scalar_noops_use_bitwise_slot_without_unrelated_nan_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (mut project, id) = fixture();
    let cursor = &mut project.timeline.tracks[0].clips[0].cursor;
    cursor.magnify = Some(CursorMagnify {
        radius: 75.0,
        zoom: 2.5,
    });
    cursor.highlight.as_mut().unwrap().radius = f32::from_bits(0x7fc00123);
    let ctx = egui::Context::default();
    let mut app =
        EditorApp::new_without_playback(&ctx, crate::settings::Settings::default(), None, None);
    app.doc = Document::new(project, None);
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.is_dirty(),
    );
    let set = Edit::SetClipCursorMagnify {
        clip: U64(id.0),
        cursor_radius_millipixels: U64(75_000),
        zoom_ppm: U64(2_500_000),
    };
    assert!(
        !edits::apply(
            &mut app,
            &[
                Edit::SetClipCursorScale {
                    clip: U64(id.0),
                    scale_ppm: U64(1_000_000)
                },
                set.clone()
            ],
            "Equal cursor slots"
        )
        .unwrap()
        .changed
    );
    assert!(
        !edits::apply(
            &mut app,
            &[Edit::ClearClipCursorMagnify { clip: U64(id.0) }, set],
            "Same final slot"
        )
        .unwrap()
        .changed
    );
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.is_dirty()
        ),
        history
    );
    let cursor = &app.project().timeline.tracks[0].clips[0].cursor;
    assert_eq!(cursor.smoothing.to_bits(), (-0.0f32).to_bits());
    assert_eq!(cursor.highlight.unwrap().radius.to_bits(), 0x7fc00123);
    let later = Edit::ClearClipCursorMagnify {
        clip: U64(u64::MAX),
    };
    assert!(edits::apply(&mut app, &[later], "Missing cursor").is_err());
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.is_dirty()
        ),
        history
    );
}
