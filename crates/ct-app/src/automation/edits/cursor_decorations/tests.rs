use super::*;
use ct_model::{
    Clip, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem, Time, media::VideoStreamInfo,
};
fn fixture() -> (Project, ClipId) {
    let mut p = Project::default();
    p.media.push(MediaItem {
        id: MediaId(17),
        path: "unopened.bin".into(),
        name: "Declared primary cursor".into(),
        cursor: Some("absent.ctcursor".into()),
        info: MediaInfo {
            duration: Time::from_millis(2000),
            container: "declared".into(),
            file_size: 0,
            is_still_image: false,
            audio: vec![],
            video: vec![VideoStreamInfo {
                index: 3,
                width: 32,
                height: 24,
                frame_rate: Some(FrameRate::FPS_30),
                codec: "unopened".into(),
                pixel_format: "unopened".into(),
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
    clip.cursor.highlight = Some(CursorHighlight {
        color: [1, 2, 3, 0],
        radius: 10.0,
    });
    clip.cursor.spotlight = Some(CursorSpotlight {
        radius: 120.0,
        dim: -0.0,
    });
    clip.cursor.magnify = Some(ct_model::cursor_effects::CursorMagnify::default());
    let id = p.timeline.insert_clip(0, clip).unwrap();
    (p, id)
}
#[test]
fn decoration_slots_preserve_other_fields_repair_named_invalid_values_and_noop_nan_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (original, id) = fixture();
    let mut p = original.clone();
    assert!(!highlight(&mut p, id, [1, 2, 3, 0], 10000).unwrap());
    assert!(!spotlight(&mut p, id, 120000, 0).unwrap());
    assert_eq!(
        p.timeline.tracks[0].clips[0]
            .cursor
            .spotlight
            .unwrap()
            .dim
            .to_bits(),
        (-0.0f32).to_bits()
    );
    assert_eq!(p, original);
    assert!(highlight(&mut p, id, [9; 4], 200000).unwrap());
    let mut expected = original.clone();
    expected.timeline.tracks[0].clips[0].cursor.highlight = Some(CursorHighlight {
        color: [9; 4],
        radius: 200.0,
    });
    assert_eq!(p, expected);
    assert!(clear(&mut p, id, true).unwrap());
    assert!(!clear(&mut p, id, true).unwrap());
    assert_eq!(
        p.timeline.tracks[0].clips[0].cursor.spotlight,
        original.timeline.tracks[0].clips[0].cursor.spotlight
    );
    p.timeline.tracks[0].clips[0].cursor.highlight = Some(CursorHighlight {
        color: [1; 4],
        radius: f32::NAN,
    });
    assert!(highlight(&mut p, id, [2; 4], 8000).unwrap());
    p.timeline.tracks[0].clips[0].cursor.spotlight = Some(CursorSpotlight {
        radius: f32::NAN,
        dim: f32::INFINITY,
    });
    assert!(spotlight(&mut p, id, 20000, 1000000).unwrap());
    assert_eq!(
        p.timeline.tracks[0].clips[0].cursor.spotlight,
        Some(CursorSpotlight {
            radius: 20.0,
            dim: 1.0
        })
    );
    for reason in 0..4 {
        let mut p = original.clone();
        match reason {
            0 => p.timeline.tracks[0].locked = true,
            1 => p.media[0].cursor = None,
            2 => p.timeline.tracks[0].clips[0].source = ClipSource::Color([0; 4]),
            3 => p.media.push(p.media[0].clone()),
            _ => unreachable!(),
        };
        let before = p.clone();
        assert!(highlight(&mut p, id, [1, 2, 3, 0], 10000).is_err());
        assert!(clear(&mut p, id, false).is_err());
        assert_eq!(p, before);
    }
    let ctx = egui::Context::default();
    let mut app = crate::EditorApp::new_without_playback(
        &ctx,
        crate::settings::Settings::default(),
        None,
        None,
    );
    let mut legacy = original;
    legacy.timeline.tracks[0].clips[0].transform.position.value[0] = f32::NAN;
    legacy.timeline.tracks[0].clips[0]
        .cursor
        .magnify
        .as_mut()
        .unwrap()
        .radius = f32::NAN;
    legacy.timeline.tracks[0].clips[0].cursor.highlight = None;
    app.doc = crate::document::Document::new(legacy, None);
    let h = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
    );
    let noops = [
        Edit::ClearClipCursorHighlight {
            clip: super::super::super::protocol::U64(id.0),
        },
        Edit::SetClipCursorSpotlight {
            clip: super::super::super::protocol::U64(id.0),
            cursor_radius_millipixels: super::super::super::protocol::U64(120000),
            dim_ppm: super::super::super::protocol::U64(0),
        },
    ];
    let result = super::super::apply(&mut app, &noops, "Equal decoration batch").unwrap();
    assert!(!result.changed);
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id()
        ),
        h
    );
    assert!(
        app.project().timeline.tracks[0].clips[0]
            .transform
            .position
            .value[0]
            .is_nan()
    );
    assert!(
        app.project().timeline.tracks[0].clips[0]
            .cursor
            .magnify
            .unwrap()
            .radius
            .is_nan()
    );
    assert_eq!(
        app.project().timeline.tracks[0].clips[0]
            .cursor
            .spotlight
            .unwrap()
            .dim
            .to_bits(),
        (-0.0f32).to_bits()
    );
}
