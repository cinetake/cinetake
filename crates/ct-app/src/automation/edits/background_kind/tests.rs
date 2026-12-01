use super::*;
use crate::automation::{edits, protocol::*};
use crate::{EditorApp, document::Document};
use ct_model::{Background, Clip, Project, Time};
use serde_json::json;
fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(2);
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Background(Background {
            kind: BackgroundKind::Flow,
            colors: [[9, 8, 7, 0], [6, 5, 4, 128], [3, 2, 1, 255]],
            speed: 0.75,
            scale: 1.5,
            angle: -0.0,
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
fn background_kind_wire_reuses_strict_six_kind_input_and_requires_only_saved_clip() {
    for name in ["gradient", "radial", "flow", "waves", "stripes", "bokeh"] {
        let wire = json!({"edit":"set_background_kind","clip":"1","kind":name});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        let request = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![edit],
            },
        };
        assert!(request.validate().is_ok());
    }
    let wire = json!({"edit":"set_background_kind","clip":"1","kind":"flow"});
    for field in ["clip", "kind"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(missing).is_err());
    }
    for (field, value) in [
        ("kind", json!("Flow")),
        ("kind", json!({"flow":null})),
        ("kind", json!(null)),
        ("kind", json!("laptop")),
        ("clip", json!(1)),
        ("clip", json!("01")),
        ("colors", json!([[0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]])),
        ("speed_ppm", json!("1")),
    ] {
        let mut bad = wire.clone();
        bad[field] = value;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let request = Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command: Command::EditBatch {
            operations: vec![Edit::SetBackgroundKind {
                clip: U64(0),
                kind: BackgroundCreateKind::Flow,
            }],
        },
    };
    assert_eq!(request.validate().unwrap_err().code, Code::InvalidRequest);
}
#[test]
fn background_kind_changes_only_kind_without_gallery_defaults_and_refuses_locked_equality() {
    let (before, id) = fixture();
    let mut actual = before.clone();
    let mut expected = before.clone();
    let ClipSource::Background(background) = &mut expected.tracks[0].clips[0].source else {
        unreachable!()
    };
    background.kind = BackgroundKind::Radial;
    set(&mut actual, id, BackgroundCreateKind::Radial).unwrap();
    assert_eq!(actual, expected);
    let bytes = serde_json::to_vec(&actual).unwrap();
    set(&mut actual, id, BackgroundCreateKind::Radial).unwrap();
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
        assert!(set(&mut actual, target, BackgroundCreateKind::Flow).is_err());
        assert_eq!(actual, snapshot);
    }
}
#[test]
fn guarded_equal_background_kind_keeps_legacy_nan_and_history_and_checks_later_targets() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (mut timeline, id) = fixture();
    let ClipSource::Background(background) = &mut timeline.tracks[0].clips[0].source else {
        unreachable!()
    };
    background.speed = f32::from_bits(0x7fc00123);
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
    let edit = Edit::SetBackgroundKind {
        clip: U64(id.0),
        kind: BackgroundCreateKind::Flow,
    };
    assert!(
        !edits::apply(&mut app, std::slice::from_ref(&edit), "Equal kind")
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
    let later = Edit::SetBackgroundKind {
        clip: U64(u64::MAX),
        kind: BackgroundCreateKind::Bokeh,
    };
    assert!(edits::apply(&mut app, &[edit, later], "Refused kind batch").is_err());
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.is_dirty()
        ),
        before
    );
}
