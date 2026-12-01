use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{Group, MediaId, MediaInfo, MediaItem, VideoStreamInfo};
use egui::Context;

fn value() -> Parameters {
    Parameters {
        shape: ClipMaskShape::Rectangle,
        left_ppm: 0,
        top_ppm: 0,
        width_ppm: 500000,
        height_ppm: 1000000,
        radius_millipixels: 0,
        feather_millipixels: 0,
        frame: 0,
    }
}
fn fixture() -> (Project, ClipId) {
    let mut project = Project::default();
    project.media.push(MediaItem {
        id: MediaId(7),
        path: "generated-not-opened.mkv".into(),
        name: "Generated video metadata".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_millis(1500),
            container: "matroska".into(),
            video: vec![VideoStreamInfo {
                index: 2,
                width: 32,
                height: 24,
                frame_rate: None,
                codec: "ffv1".into(),
                pixel_format: "bgra".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
            audio: vec![],
            file_size: 1,
            is_still_image: false,
        },
        provenance: None,
    });
    let mut clip = Clip::new(
        Time::from_millis(2000),
        Time::from_millis(500),
        ClipSource::Media {
            media: MediaId(7),
            video_stream: Some(2),
            audio_stream: None,
        },
        Time::from_millis(500),
        Some(Time::from_millis(1500)),
    );
    clip.speed = ct_model::Speed::from_factor(2.0);
    clip.name = Some("Retained original source".into());
    let id = project.timeline.insert_clip(0, clip).unwrap();
    project.timeline.captions.add(
        Time::ZERO,
        Time::from_millis(100),
        "Retained caption".into(),
    );
    project
        .timeline
        .add_marker(Time::from_millis(100), "Retained marker");
    (project, id)
}
#[test]
fn freeze_region_original_source_frame_exact_slot_noop_and_guard_failures() {
    let (original, id) = fixture();
    let mut project = original.clone();
    set(&mut project, id, value()).unwrap();
    let region = project.timeline.tracks[0].clips[0].effects.freeze.unwrap();
    assert_eq!(
        region.frame,
        Time::ZERO,
        "source frame is not adjusted by trim/speed"
    );
    assert_eq!(region.rect, [0.0, 0.0, 0.5, 1.0]);
    let mut expected = original.clone();
    expected.timeline.tracks[0].clips[0].effects.freeze = Some(region);
    assert_eq!(project, expected);
    project.timeline.tracks[0].clips[0]
        .effects
        .freeze
        .as_mut()
        .unwrap()
        .radius = -0.0;
    let bytes = serde_json::to_vec(&project).unwrap();
    set(&mut project, id, value()).unwrap();
    assert_eq!(serde_json::to_vec(&project).unwrap(), bytes);
    clear(&mut project, id).unwrap();
    assert_eq!(project, original);
    for reason in 0..9 {
        let mut bad = original.clone();
        match reason {
            0 => bad.timeline.tracks[0].locked = true,
            1 => bad.media[0].info.is_still_image = true,
            2 => bad.media.push(bad.media[0].clone()),
            3 => {
                let duplicate = bad.media[0].info.video[0].clone();
                bad.media[0].info.video.push(duplicate);
            }
            4 => bad.media[0].info.video[0].index = 0,
            5 => bad.timeline.tracks[0].clips[0].source_len = None,
            6 => bad.timeline.tracks[0].clips[0].source = ClipSource::Color([1; 4]),
            7 => bad.media[0].info.duration = Time::ZERO,
            _ => bad.media[0].info.video[0].width = 0,
        }
        let before = bad.clone();
        assert!(set(&mut bad, id, value()).is_err(), "guard{reason}");
        assert_eq!(bad, before);
    }
    for frame in [-1, Time::from_millis(1500).ticks(), i64::MAX] {
        let mut bad = original.clone();
        assert!(set(&mut bad, id, Parameters { frame, ..value() }).is_err());
        assert_eq!(bad, original);
    }
    let mut bad = original.clone();
    bad.timeline.tracks[0].clips[0].effects.freeze = Some(FreezeRegion {
        rect: [f32::NAN, 0.0, 1.0, 1.0],
        frame: Time(-1),
        ..FreezeRegion::default()
    });
    clear(&mut bad, id).unwrap();
    assert_eq!(bad, original, "malformed saved slot can be removed");
}
fn operation(id: ClipId) -> Edit {
    Edit::SetClipFreezeRegion {
        clip: U64(id.0),
        shape: ClipMaskShape::Rectangle,
        left_ppm: U64(0),
        top_ppm: U64(0),
        width_ppm: U64(500000),
        height_ppm: U64(1000000),
        radius_millipixels: U64(0),
        feather_millipixels: U64(0),
        frame: I64(0),
    }
}
#[test]
fn freeze_region_focused_atomic_undo_noop_and_stale_parent_refusal() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (mut project, id) = fixture();
    let child = std::mem::replace(&mut project.timeline, ct_model::Timeline::with_tracks(1));
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2500),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2500)),
            ),
        )
        .unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(project, None);
    assert!(app.doc.editor.focus(vec![group]));
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(
        edits::apply(&mut app, &[operation(id)], "Freeze source region")
            .unwrap()
            .changed
    );
    let changed = app.root_project().clone();
    let revision = app.doc.editor.revision();
    assert!(
        !edits::apply(&mut app, &[operation(id)], "Noop")
            .unwrap()
            .changed
    );
    assert_eq!(app.doc.editor.revision(), revision);
    assert!(
        edits::apply(
            &mut app,
            &[
                Edit::ClearClipFreezeRegion { clip: U64(id.0) },
                Edit::ClearClipFreezeRegion {
                    clip: U64(u64::MAX)
                }
            ],
            "Refused batch"
        )
        .is_err()
    );
    assert_eq!(app.root_project(), &changed);
    assert_eq!(app.doc.editor.revision(), revision);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &changed);
    app.doc.editor.apply_root_untracked(|p| {
        let c = &mut p.timeline.tracks[0].clips[0];
        c.duration = Time::from_millis(3000);
        c.source_len = Some(c.duration);
    });
    let stale = app.root_project().clone();
    assert!(edits::apply(&mut app, &[operation(id)], "Stale wrapper").is_err());
    assert_eq!(app.root_project(), &stale);
}
