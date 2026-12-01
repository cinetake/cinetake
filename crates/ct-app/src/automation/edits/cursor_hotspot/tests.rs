use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Clip, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem, Time, Timeline,
    cursor_edit::{BuiltInCursor, CursorPointEdit},
    media::VideoStreamInfo,
};

fn fixture() -> (Project, ClipId) {
    let mut p = Project::default();
    p.timeline = Timeline::with_tracks(2);
    p.media.push(MediaItem {
        id: MediaId(901),
        path: "never-open-recorded-screen.bin".into(),
        name: "Declared screen".into(),
        cursor: Some("never-open-declared.ctcursor".into()),
        info: MediaInfo {
            duration: Time::from_millis(2000),
            container: "declared metadata only".into(),
            video: vec![VideoStreamInfo {
                index: 3,
                width: 64,
                height: 64,
                frame_rate: Some(FrameRate::FPS_30),
                codec: "declared".into(),
                pixel_format: "declared".into(),
                rotation: 0,
                bit_rate: None,
                title: Some(ct_model::media::stream_title::SCREEN.into()),
            }],
            audio: Vec::new(),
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
    clip.cursor.replacement = Some(CursorReplacement::Custom {
        path: "unopened-exact-custom.png".into(),
        hotspot: [-0.0, 0.25],
    });
    clip.cursor.smoothing = -0.0;
    clip.cursor.path.points.push(CursorPointEdit {
        time: Time(17),
        position: Some([0.25, 0.5]),
    });
    clip.audio.volume.set_at(Time(19), 0.25, true);
    clip.transform.rotation.set_at(Time(23), -0.0, true);
    let id = p.timeline.insert_clip(0, clip.clone()).unwrap();
    p.timeline.insert_clip(1, clip).unwrap();
    p.timeline.add_marker(Time(29), "Retained marker");
    (p, id)
}
fn op(id: ClipId, x: u64, y: u64) -> Edit {
    Edit::SetClipCursorHotspot {
        clip: U64(id.0),
        cursor_hotspot_x_ppm: U64(x),
        cursor_hotspot_y_ppm: U64(y),
    }
}
fn saved_hotspot(project: &Project) -> [f32; 2] {
    let Some(CursorReplacement::Custom { hotspot, .. }) =
        &project.timeline.tracks[0].clips[0].cursor.replacement
    else {
        unreachable!()
    };
    *hotspot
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
fn cursor_hotspot_preserves_exact_path_axis_bits_repairs_only_pair_and_reuses_complete_guarded_family()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (original, id) = fixture();
    let mut p = original.clone();
    set(&mut p, id, 0, 250000).unwrap();
    assert_eq!(saved_hotspot(&p)[0].to_bits(), (-0.0_f32).to_bits());
    assert_eq!(p, original);
    set(&mut p, id, 0, 750000).unwrap();
    let mut expected = original.clone();
    let Some(CursorReplacement::Custom { hotspot, .. }) =
        &mut expected.timeline.tracks[0].clips[0].cursor.replacement
    else {
        unreachable!()
    };
    hotspot[1] = 0.75;
    assert_eq!(p, expected);
    assert_eq!(saved_hotspot(&p)[0].to_bits(), (-0.0_f32).to_bits());
    let Some(CursorReplacement::Custom { hotspot, .. }) =
        &mut p.timeline.tracks[0].clips[0].cursor.replacement
    else {
        unreachable!()
    };
    *hotspot = [f32::from_bits(0x7fc00029), f32::NEG_INFINITY];
    set(&mut p, id, 333333, 666667).unwrap();
    let Some(CursorReplacement::Custom { path, hotspot }) =
        &p.timeline.tracks[0].clips[0].cursor.replacement
    else {
        unreachable!()
    };
    assert_eq!(path, std::path::Path::new("unopened-exact-custom.png"));
    assert_eq!(*hotspot, [333333_f32 / 1000000.0, 666667_f32 / 1000000.0]);
    for replacement in [None, Some(CursorReplacement::BuiltIn(BuiltInCursor::Ring))] {
        let mut p = original.clone();
        p.timeline.tracks[0].clips[0].cursor.replacement = replacement;
        let before = p.clone();
        assert!(set(&mut p, id, 0, 0).is_err());
        assert_eq!(p, before);
    }
    for (reason, code) in [
        (0, Code::Locked),
        (1, Code::InvalidEdit),
        (2, Code::NotFound),
        (3, Code::InvalidEdit),
        (4, Code::InvalidEdit),
        (5, Code::InvalidEdit),
    ] {
        let mut p = original.clone();
        match reason {
            0 => p.timeline.tracks[0].locked = true,
            1 => p.timeline.tracks[1].clips[0].id = id,
            2 => p.media.clear(),
            3 => p.media[0].cursor = None,
            4 => p.media[0].info.video[0].width = 0,
            _ => p.timeline.tracks[0].clips[0].source = ClipSource::Color([1; 4]),
        };
        let before = p.clone();
        let error = set(&mut p, id, 0, 250000).unwrap_err();
        let actual = match error {
            EditError::Locked => Code::Locked,
            EditError::NotFound => Code::NotFound,
            _ => Code::InvalidEdit,
        };
        assert_eq!(actual, code);
        assert_eq!(p, before);
    }
    assert!(set(&mut p, id, 1000001, 0).is_err());
    assert!(set(&mut p, id, 0, u64::MAX).is_err());
    assert!(set(&mut p, ClipId(u64::MAX), 0, 0).is_err());
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let mut p = original.clone();
    p.timeline.tracks[0].clips[0].cursor.scale = f32::from_bits(0x7fc00017);
    app.doc = Document::new(p, None);
    let h = history(&app);
    let before = format!("{:?}", app.root_project());
    assert!(
        !edits::apply(
            &mut app,
            &[op(id, 0, 500000), op(id, 0, 250000)],
            "Hotspot net no-op with unrelated NaN"
        )
        .unwrap()
        .changed
    );
    assert_eq!(history(&app), h);
    assert_eq!(format!("{:?}", app.root_project()), before);
    assert_eq!(
        saved_hotspot(app.project())[0].to_bits(),
        (-0.0_f32).to_bits()
    );
    let error = edits::apply(
        &mut app,
        &[
            Edit::SetClipCursorBuiltin {
                clip: U64(id.0),
                cursor_shape: CursorBuiltinShape::Arrow,
            },
            op(id, 0, 250000),
        ],
        "Ordered builtin then hotspot refuses",
    )
    .err()
    .unwrap();
    assert_eq!((error.code, error.operation), (Code::InvalidEdit, Some(1)));
    assert_eq!(history(&app), h);
    assert_eq!(format!("{:?}", app.root_project()), before);
    app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].cursor.replacement = None
    });
    let before = format!("{:?}", app.root_project());
    let h = history(&app);
    assert!(
        !edits::apply(
            &mut app,
            &[
                Edit::SetClipCursorBuiltin {
                    clip: U64(id.0),
                    cursor_shape: CursorBuiltinShape::Ring
                },
                Edit::ClearClipCursorReplacement { clip: U64(id.0) }
            ],
            "Complete mixed family no-op despite unrelated NaN"
        )
        .unwrap()
        .changed
    );
    assert_eq!(history(&app), h);
    assert_eq!(format!("{:?}", app.root_project()), before);
}
