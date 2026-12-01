use super::*;
use ct_model::{
    Clip, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem, Time, media::VideoStreamInfo,
};
fn fixture() -> (Project, ClipId) {
    let mut p = Project::default();
    p.media.push(MediaItem {
        id: MediaId(17),
        path: "unopened.bin".into(),
        name: "Declared screen".into(),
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
    clip.cursor.highlight = Some(ct_model::cursor_effects::CursorHighlight::default());
    clip.cursor.click_sound = Some(ct_model::cursor_effects::ClickSound { volume: 0.25 });
    clip.transform.position.set_at(Time(7), [12.0, 24.0], true);
    let id = p.timeline.insert_clip(0, clip).unwrap();
    (p, id)
}
#[test]
fn click_feedback_named_slot_default_duration_preservation_recovery_and_nan_noop_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (original, id) = fixture();
    let mut p = original.clone();
    assert!(!clear(&mut p, id).unwrap());
    assert_eq!(p, original);
    assert!(
        set(
            &mut p,
            id,
            ClipCursorClickStyle::Target,
            [1, 2, 3, 0],
            [4, 5, 6, 255],
            10000
        )
        .unwrap()
    );
    let mut expected = original.clone();
    expected.timeline.tracks[0].clips[0].cursor.clicks = Some(ClickRings {
        style: ct_model::cursor_effects::ClickStyle::Target,
        left: [1, 2, 3, 0],
        right: [4, 5, 6, 255],
        radius: 10.0,
        ..ClickRings::default()
    });
    assert_eq!(p, expected);
    assert_eq!(
        p.timeline.tracks[0].clips[0]
            .cursor
            .clicks
            .unwrap()
            .duration
            .to_bits(),
        0.45f32.to_bits()
    );
    p.timeline.tracks[0].clips[0]
        .cursor
        .clicks
        .as_mut()
        .unwrap()
        .duration = 2.75;
    let mut expected = p.clone();
    expected.timeline.tracks[0].clips[0]
        .cursor
        .clicks
        .as_mut()
        .unwrap()
        .style = ct_model::cursor_effects::ClickStyle::Rings;
    assert!(
        set(
            &mut p,
            id,
            ClipCursorClickStyle::Rings,
            [1, 2, 3, 0],
            [4, 5, 6, 255],
            10000
        )
        .unwrap()
    );
    assert_eq!(p, expected);
    assert!(
        !set(
            &mut p,
            id,
            ClipCursorClickStyle::Rings,
            [1, 2, 3, 0],
            [4, 5, 6, 255],
            10000
        )
        .unwrap()
    );
    p.timeline.tracks[0].clips[0]
        .cursor
        .clicks
        .as_mut()
        .unwrap()
        .radius = f32::NAN;
    assert!(
        set(
            &mut p,
            id,
            ClipCursorClickStyle::Rings,
            [1, 2, 3, 0],
            [4, 5, 6, 255],
            150000
        )
        .unwrap()
    );
    assert_eq!(
        p.timeline.tracks[0].clips[0]
            .cursor
            .clicks
            .unwrap()
            .duration,
        2.75
    );
    for duration in [-0.01, 10.001, f32::MAX, f32::INFINITY, f32::NAN] {
        let mut bad = p.clone();
        bad.timeline.tracks[0].clips[0]
            .cursor
            .clicks
            .as_mut()
            .unwrap()
            .duration = duration;
        let before = bad.clone();
        assert!(
            set(
                &mut bad,
                id,
                ClipCursorClickStyle::Target,
                [0; 4],
                [0; 4],
                10000
            )
            .is_err()
        );
        assert!(same_feedback(&before, &bad));
        assert_eq!(
            serde_json::to_vec(&bad).unwrap(),
            serde_json::to_vec(&before).unwrap()
        );
        assert!(clear(&mut bad, id).unwrap());
        assert!(bad.timeline.tracks[0].clips[0].cursor.clicks.is_none());
    }
    for duration in [-0.0, 0.0, 10.0] {
        let mut valid = p.clone();
        valid.timeline.tracks[0].clips[0]
            .cursor
            .clicks
            .as_mut()
            .unwrap()
            .duration = duration;
        assert!(
            set(
                &mut valid,
                id,
                ClipCursorClickStyle::Target,
                [0; 4],
                [0; 4],
                10000
            )
            .unwrap()
        );
        assert_eq!(
            valid.timeline.tracks[0].clips[0]
                .cursor
                .clicks
                .unwrap()
                .duration
                .to_bits(),
            duration.to_bits()
        );
    }
    let mut locked = p.clone();
    locked.timeline.tracks[0].locked = true;
    let before = locked.clone();
    assert!(
        set(
            &mut locked,
            id,
            ClipCursorClickStyle::Rings,
            [1, 2, 3, 0],
            [4, 5, 6, 255],
            150000
        )
        .is_err()
    );
    assert!(clear(&mut locked, id).is_err());
    assert_eq!(locked, before);
    let before = p.clone();
    for radius in [9999, 150001] {
        assert!(
            set(
                &mut p,
                id,
                ClipCursorClickStyle::Rings,
                [0; 4],
                [0; 4],
                radius
            )
            .is_err()
        );
    }
    assert_eq!(p, before);
    let mut legacy = p;
    let c = &mut legacy.timeline.tracks[0].clips[0];
    c.cursor.clicks.as_mut().unwrap().duration = -0.0;
    c.cursor.highlight.as_mut().unwrap().radius = f32::NAN;
    c.transform.position.value[0] = f32::NAN;
    let ctx = egui::Context::default();
    let mut app = crate::EditorApp::new_without_playback(
        &ctx,
        crate::settings::Settings::default(),
        None,
        None,
    );
    app.doc = crate::document::Document::new(legacy, None);
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
    );
    let edit = crate::automation::protocol::Edit::SetClipCursorClickFeedback {
        clip: crate::automation::protocol::U64(id.0),
        click_style: ClipCursorClickStyle::Rings,
        left_color: [1, 2, 3, 0],
        right_color: [4, 5, 6, 255],
        cursor_radius_millipixels: crate::automation::protocol::U64(150000),
    };
    assert!(
        !super::super::apply(&mut app, &[edit], "Equal visual click feedback")
            .unwrap()
            .changed
    );
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id()
        ),
        history
    );
    let c = &app.project().timeline.tracks[0].clips[0];
    assert!(c.cursor.highlight.unwrap().radius.is_nan());
    assert!(c.transform.position.value[0].is_nan());
    assert_eq!(
        c.cursor.clicks.unwrap().duration.to_bits(),
        (-0.0f32).to_bits()
    );
}
