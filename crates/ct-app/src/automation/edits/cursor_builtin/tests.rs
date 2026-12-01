//! Saved source declaration only, exact replacement recovery and guarded Noops.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Clip, FrameRate, Group, MediaId, MediaInfo, MediaItem, Time, Timeline,
    cursor_edit::CursorPointEdit, media::VideoStreamInfo,
};

fn fixture() -> (Project, ClipId) {
    let mut p = Project::default();
    p.timeline = Timeline::with_tracks(2);
    let video = |index, title| VideoStreamInfo {
        index,
        width: 64,
        height: 64,
        frame_rate: Some(FrameRate::FPS_30),
        codec: "declared only".into(),
        pixel_format: "declared only".into(),
        rotation: 0,
        bit_rate: None,
        title: Some(title),
    };
    p.media.push(MediaItem {
        id: MediaId(901),
        path: "unopened-screen.bin".into(),
        name: "Declared recorded source".into(),
        cursor: Some("absent-but-declared.ctcursor".into()),
        info: MediaInfo {
            duration: Time::from_millis(2000),
            container: "metadata only".into(),
            video: vec![
                video(3, ct_model::media::stream_title::SCREEN.into()),
                video(7, ct_model::media::stream_title::WEBCAM.into()),
            ],
            audio: vec![],
            file_size: 0,
            is_still_image: false,
        },
        provenance: None,
    });
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Media {
            media: MediaId(901),
            video_stream: Some(3),
            audio_stream: None,
        },
        Time(7),
        Some(Time::from_millis(3000)),
    );
    clip.cursor.smoothing = -0.0;
    clip.cursor.path.points.push(CursorPointEdit {
        time: Time(17),
        position: Some([0.25, 0.5]),
    });
    clip.audio.volume.set_at(Time(19), 0.25, true);
    clip.transform.rotation.set_at(Time(23), -0.0, true);
    let id = p.timeline.insert_clip(0, clip.clone()).unwrap();
    let partner = p.timeline.insert_clip(1, clip).unwrap();
    p.timeline.link_clips(&[id, partner]).unwrap();
    p.timeline.add_marker(Time(29), "Retained marker");
    (p, id)
}
fn op(id: ClipId, cursor_shape: CursorBuiltinShape) -> Edit {
    Edit::SetClipCursorBuiltin {
        clip: U64(id.0),
        cursor_shape,
    }
}
fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool, u64) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
        app.doc.editor.identity_epoch(),
    )
}

#[test]
fn builtin_set_clear_preserve_other_fields_recover_custom_and_keep_source_and_noop_guards() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (original, id) = fixture();
    for shape in [
        CursorBuiltinShape::Arrow,
        CursorBuiltinShape::Ring,
        CursorBuiltinShape::Crosshair,
    ] {
        let mut actual = original.clone();
        let mut expected = original.clone();
        expected.timeline.tracks[0].clips[0].cursor.replacement =
            Some(CursorReplacement::BuiltIn(shape.into()));
        set(&mut actual, id, shape).unwrap();
        assert_eq!(actual, expected);
        set(&mut actual, id, shape).unwrap();
        assert_eq!(actual, expected);
        clear(&mut actual, id).unwrap();
        assert_eq!(actual, original);
    }
    let mut actual = original.clone();
    actual.timeline.tracks[0].clips[0].cursor.replacement = Some(CursorReplacement::Custom {
        path: "".into(),
        hotspot: [f32::from_bits(0x7fc00023), f32::INFINITY],
    });
    clear(&mut actual, id).unwrap();
    assert_eq!(
        actual, original,
        "clear repairs invalid custom data without opening/validating it"
    );
    actual.timeline.tracks[0].clips[0].cursor.scale = f32::from_bits(0x7fc00017);
    set(&mut actual, id, CursorBuiltinShape::Arrow).unwrap();
    clear(&mut actual, id).unwrap();
    assert_eq!(
        actual.timeline.tracks[0].clips[0].cursor.scale.to_bits(),
        0x7fc00017
    );
    for reason in 0..13 {
        let mut actual = original.clone();
        let target_id = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => actual.timeline.tracks[0].locked = true,
            2 => actual.timeline.tracks[1].clips[0].id = id,
            3 => actual.media.clear(),
            4 => actual.media.push(actual.media[0].clone()),
            5 => actual.media[0].cursor = None,
            6 => actual.media[0].cursor = Some("".into()),
            7 => {
                actual.timeline.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(901),
                    video_stream: Some(7),
                    audio_stream: None,
                }
            }
            8 => {
                actual.media[0].info.video[1].index = 3;
            }
            9 => actual.media[0].info.video[0].width = 0,
            10 => actual.media[0]
                .info
                .audio
                .push(ct_model::media::AudioStreamInfo {
                    index: 3,
                    sample_rate: 16000,
                    channels: 1,
                    codec: "declared".into(),
                    bit_rate: None,
                    title: None,
                }),
            11 => {
                actual.timeline.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(901),
                    video_stream: Some(99),
                    audio_stream: None,
                }
            }
            12 => actual.timeline.tracks[0].clips[0].source = ClipSource::Color([255; 4]),
            _ => {}
        }
        let before = actual.clone();
        assert!(
            set(&mut actual, target_id, CursorBuiltinShape::Arrow).is_err(),
            "guard{reason}"
        );
        assert!(
            clear(&mut actual, target_id).is_err(),
            "clear guard{reason}"
        );
        assert_eq!(actual, before);
    }
    let mut p = original.clone();
    let child = p.timeline.clone();
    p.timeline = Timeline::with_tracks(1);
    let group = p
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(p, None);
    assert!(app.doc.editor.focus(vec![group]));
    let h = history(&app);
    assert!(
        !edits::apply(
            &mut app,
            &[
                op(id, CursorBuiltinShape::Arrow),
                Edit::ClearClipCursorReplacement { clip: U64(id.0) }
            ],
            "Net Original no-op"
        )
        .unwrap()
        .changed
    );
    assert_eq!(history(&app), h);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
    let before = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        edits::apply(
            &mut app,
            &[Edit::ClearClipCursorReplacement { clip: U64(id.0) }],
            "Ancestor lock before Original equality"
        )
        .err()
        .unwrap()
        .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(history(&app), h);
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].locked = false;
        p.timeline.tracks[0].clips[0].duration = Time::from_millis(3000);
        p.timeline.tracks[0].clips[0].source_len = Some(Time::from_millis(3000));
    });
    let h = history(&app);
    assert_eq!(
        edits::apply(
            &mut app,
            &[Edit::ClearClipCursorReplacement { clip: U64(id.0) }],
            "Wrapper fixed point before equality"
        )
        .err()
        .unwrap()
        .code,
        Code::InvalidEdit
    );
    assert_eq!(history(&app), h);
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].clips[0].duration = Time::from_millis(2000);
        p.timeline.tracks[0].clips[0].source_len = Some(Time::from_millis(2000));
        let child = p.timeline.at_path_mut(&[group]).unwrap();
        child.tracks[0].clips[0].cursor.scale = f32::from_bits(0x7fc00017);
        child.tracks[1].clips[0].cursor.replacement = Some(CursorReplacement::Custom {
            path: "never-open-legacy.png".into(),
            hotspot: [f32::from_bits(0x7fc00023), -0.0],
        });
    });
    let before = format!("{:?}", app.root_project());
    let h = history(&app);
    assert!(
        !edits::apply(
            &mut app,
            &[
                op(id, CursorBuiltinShape::Ring),
                Edit::ClearClipCursorReplacement { clip: U64(id.0) }
            ],
            "Noop with unrelated legacy NaN"
        )
        .unwrap()
        .changed
    );
    assert_eq!(format!("{:?}", app.root_project()), before);
    assert_eq!(history(&app), h);
    assert_eq!(
        app.project().timeline.tracks[0].clips[0]
            .cursor
            .scale
            .to_bits(),
        0x7fc00017
    );
    let before = app.project().clone();
    let mut changed = before.clone();
    if let Some(CursorReplacement::Custom { hotspot, .. }) =
        &mut changed.timeline.tracks[1].clips[0].cursor.replacement
    {
        hotspot[1] = 0.0;
    }
    assert!(
        !same(&before, &changed),
        "owned custom slot comparison retains signed-zero bits"
    );
    assert!(
        original.timeline.tracks[0].clips[0]
            .cursor
            .replacement
            .is_none()
    );
}
