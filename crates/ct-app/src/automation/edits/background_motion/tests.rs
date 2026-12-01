use super::*;
use crate::automation::{
    edits,
    protocol::{Edit, U64},
};
use crate::{EditorApp, document::Document};
use ct_model::{Background, BackgroundKind, Clip, Project, Time};
fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(2);
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Background(Background {
            kind: BackgroundKind::Flow,
            speed: 0.75,
            scale: 1.5,
            angle: -0.0,
            ..Background::default()
        }),
        Time::ZERO,
        None,
    );
    clip.transform
        .position
        .set_at(Time::from_millis(77), [4.0, 8.0], true);
    clip.audio.volume.set_at(Time::from_millis(90), 0.5, true);
    clip.effects.shadow = Some(ct_model::effects::DropShadow::default());
    let id = timeline.insert_clip(0, clip.clone()).unwrap();
    let other = timeline.insert_clip(1, clip).unwrap();
    timeline.link_clips(&[id, other]).unwrap();
    timeline.captions.add(
        Time::ZERO,
        Time::from_millis(1000),
        "Retained caption".into(),
    );
    timeline.add_marker(Time::from_millis(500), "Retained marker");
    (timeline, id)
}
#[test]
fn background_motion_replaces_only_three_scalars_and_refuses_bad_targets_or_bounds() {
    let (before, id) = fixture();
    let mut actual = before.clone();
    let mut expected = before.clone();
    let ClipSource::Background(background) = &mut expected.tracks[0].clips[0].source else {
        unreachable!()
    };
    background.speed = 1.5;
    background.scale = 0.75;
    background.angle = 360.0;
    set(&mut actual, id, 1_500_000, 750_000, 360_000).unwrap();
    assert_eq!(actual, expected);
    let bytes = serde_json::to_vec(&actual).unwrap();
    set(&mut actual, id, 1_500_000, 750_000, 360_000).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    for reason in 0..4 {
        let mut actual = before.clone();
        let target = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => actual.tracks[0].locked = true,
            2 => actual.tracks[1].clips[0].id = id,
            3 => actual.tracks[0].clips[0].source = ClipSource::Color([1, 2, 3, 4]),
            _ => {}
        }
        let snapshot = actual.clone();
        // Equal requested values still refuse the original locked track.
        assert!(set(&mut actual, target, 750_000, 1_500_000, 0).is_err());
        assert_eq!(actual, snapshot);
    }
    for (speed, scale, angle) in [
        (3_000_001, 250_000, 0),
        (0, 249_999, 0),
        (0, 4_000_001, 0),
        (0, 250_000, 360_001),
    ] {
        let mut actual = before.clone();
        assert!(set(&mut actual, id, speed, scale, angle).is_err());
        assert_eq!(actual, before);
    }
}
#[test]
fn equal_complete_background_motion_preserves_negative_zero_and_unrelated_legacy_nan_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (mut timeline, id) = fixture();
    let ClipSource::Background(background) = &mut timeline.tracks[0].clips[0].source else {
        unreachable!()
    };
    background.speed = -0.0;
    background.scale = 1.0;
    background.angle = 360.0;
    let ClipSource::Background(other) = &mut timeline.tracks[1].clips[0].source else {
        unreachable!()
    };
    other.speed = f32::from_bits(0x7fc00123);
    let mut project = Project::default();
    project.timeline = timeline;
    let ctx = egui::Context::default();
    let mut app =
        EditorApp::new_without_playback(&ctx, crate::settings::Settings::default(), None, None);
    app.doc = Document::new(project, None);
    let before = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.is_dirty(),
    );
    let edit = Edit::SetBackgroundMotion {
        clip: U64(id.0),
        speed_ppm: U64(0),
        scale_ppm: U64(1_000_000),
        angle_millidegrees: U64(360_000),
    };
    assert!(
        !edits::apply(&mut app, std::slice::from_ref(&edit), "Equal motion")
            .unwrap()
            .changed
    );
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.is_dirty()
        ),
        before
    );
    let ClipSource::Background(background) = &app.project().timeline.tracks[0].clips[0].source
    else {
        unreachable!()
    };
    assert_eq!(background.speed.to_bits(), (-0.0f32).to_bits());
    let ClipSource::Background(other) = &app.project().timeline.tracks[1].clips[0].source else {
        unreachable!()
    };
    assert_eq!(other.speed.to_bits(), 0x7fc00123);
    let later = Edit::SetBackgroundMotion {
        clip: U64(u64::MAX),
        speed_ppm: U64(0),
        scale_ppm: U64(1_000_000),
        angle_millidegrees: U64(0),
    };
    assert!(edits::apply(&mut app, &[edit, later], "Refused motion batch").is_err());
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.is_dirty()
        ),
        before
    );
}
