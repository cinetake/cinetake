use super::*;
use crate::automation::{
    edits,
    protocol::{Edit, U64},
};
use crate::{EditorApp, document::Document};
use ct_model::{Background, BackgroundKind, Clip, Project, Time};
const COLORS: [[u8; 4]; 3] = [[9, 8, 7, 0], [6, 5, 4, 128], [3, 2, 1, 255]];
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
fn palette_only_field_and_guards_preserve_every_other_saved_field() {
    let (before, id) = fixture();
    let mut actual = before.clone();
    let mut expected = before.clone();
    let ClipSource::Background(background) = &mut expected.tracks[0].clips[0].source else {
        unreachable!()
    };
    background.colors = COLORS;
    set(&mut actual, id, COLORS).unwrap();
    assert_eq!(actual, expected);
    let encoded = serde_json::to_vec(&actual).unwrap();
    set(&mut actual, id, COLORS).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), encoded);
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
        let requested = if reason == 1 {
            let ClipSource::Background(background) = before.tracks[0].clips[0].source else {
                unreachable!()
            };
            background.colors
        } else {
            COLORS
        };
        assert!(set(&mut actual, target, requested).is_err());
        assert_eq!(actual, snapshot);
    }
}
#[test]
fn guarded_palette_equality_ignores_unrelated_nan_without_skipping_later_mixed_validation() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (mut timeline, id) = fixture();
    let ClipSource::Background(background) = &mut timeline.tracks[0].clips[0].source else {
        unreachable!()
    };
    background.speed = f32::from_bits(0x7fc00123);
    let palette = background.colors;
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
    let edit = Edit::SetBackgroundColors {
        clip: U64(id.0),
        colors: palette,
    };
    assert!(
        !edits::apply(&mut app, std::slice::from_ref(&edit), "Equal palette")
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
    let ClipSource::Background(background) = &app.project().timeline.clip(id).unwrap().source
    else {
        unreachable!()
    };
    assert_eq!(background.speed.to_bits(), 0x7fc00123);
    assert_eq!(background.angle.to_bits(), (-0.0f32).to_bits());
    let later = Edit::SetBackgroundColors {
        clip: U64(u64::MAX),
        colors: COLORS,
    };
    assert!(edits::apply(&mut app, &[edit, later], "Refused palette batch").is_err());
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.is_dirty()
        ),
        before
    );
}
