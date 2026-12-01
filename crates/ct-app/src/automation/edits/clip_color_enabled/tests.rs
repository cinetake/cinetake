use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{Clip, ClipSource, Group, Project, Time, custom_color::CustomColorPackage};
use egui::Context;
use serde_json::json;

fn effect_clip() -> Clip {
    let package = CustomColorPackage::parse(br#"{"version":1,"profile":"clip-color-v1","name":"Generated enable fixture","author":"Generated test","license":"Generated fixture only","expression":"vec3f(rgb.r+p.x,rgb.g,rgb.b)","parameters":[{"id":"bias","label":"Bias","min":-1,"default":0,"max":1}],"required_capabilities":["clip-color"]}"#).unwrap();
    let mut effect = package.defaults();
    effect.values[0] = -0.0;
    effect.validate().unwrap();
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([200, 80, 40, 255]),
        Time::ZERO,
        None,
    );
    clip.effects.custom_color = Some(effect);
    clip
}
fn op(clip: ClipId, enabled: bool) -> Edit {
    Edit::SetClipColorEnabled {
        clip: U64(clip.0),
        enabled,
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
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
}
fn request(session: &Session, app: &EditorApp, sequence: u64, command: Command) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command,
    }
}
fn dispatch(
    session: &mut Session,
    app: &mut EditorApp,
    ctx: &Context,
    sequence: u64,
    command: Command,
) -> Reply {
    let request = request(session, app, sequence, command);
    session.dispatch(app, ctx, request)
}

#[test]
fn color_enable_strict_slot_admission_noop_bits_atomic_undo_and_focused_guards() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let wire = json!({"edit":"set_clip_color_enabled","clip":"9007199254740993","enabled":false});
    let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), wire);
    for key in ["clip", "enabled"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert!(serde_json::from_value::<Edit>(missing).is_err());
    }
    for value in [json!(0), json!("false"), json!(null), json!({})] {
        let mut bad = wire.clone();
        bad["enabled"] = value;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let mut extra = wire;
    extra["value"] = json!("0");
    assert!(serde_json::from_value::<Edit>(extra).is_err());
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|entry| entry == "set_clip_color_enabled")
    );
    let result = EditResult::SetClipColorEnabled {
        clip: U64(7),
        enabled: false,
    };
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        json!({"edit":"set_clip_color_enabled","clip":"7","enabled":false})
    );

    let mut local = Timeline::with_tracks(2);
    let target = local.insert_clip(0, effect_clip()).unwrap();
    let original = local.clone();
    for enabled in [true, false, false, true] {
        set(&mut local, target, enabled).unwrap();
        let mut expected = original.clone();
        expected.tracks[0].clips[0]
            .effects
            .custom_color
            .as_mut()
            .unwrap()
            .enabled = enabled;
        assert_eq!(local, expected, "only enabled changes");
        assert_eq!(
            local.tracks[0].clips[0]
                .effects
                .custom_color
                .as_ref()
                .unwrap()
                .values[0]
                .to_bits(),
            (-0.0f32).to_bits()
        );
    }
    for reason in 0..6 {
        let mut bad = original.clone();
        // Admission is required even for an equality request on a disabled slot.
        bad.tracks[0].clips[0]
            .effects
            .custom_color
            .as_mut()
            .unwrap()
            .enabled = false;
        match reason {
            0 => bad.tracks[0].clips[0].effects.custom_color = None,
            1 => {
                bad.tracks[0].clips[0].source = ClipSource::Media {
                    media: ct_model::MediaId(7),
                    video_stream: None,
                    audio_stream: Some(3),
                }
            }
            2 => {
                bad.tracks[0].clips[0]
                    .effects
                    .custom_color
                    .as_mut()
                    .unwrap()
                    .package
                    .license = "bad\0license".into()
            }
            3 => bad.tracks[0].clips[0]
                .effects
                .custom_color
                .as_mut()
                .unwrap()
                .values
                .clear(),
            4 => bad.tracks[0].locked = true,
            _ => {
                let duplicate = bad.tracks[0].clips[0].clone();
                bad.tracks[1].clips.push(duplicate);
            }
        }
        let before = bad.clone();
        assert!(set(&mut bad, target, false).is_err(), "reason {reason}");
        assert_eq!(bad, before);
    }
    assert_eq!(
        set(&mut local, ClipId(u64::MAX), false),
        Err(EditError::NotFound)
    );
    assert_eq!(local, original);

    let mut project = Project::default();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(1000),
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(original))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project, None);
    crate::ui::groups::open(&mut app, group);
    app.set_selection(vec![target]);
    app.state.playhead = Time(19);
    app.state.timeline.range = Some((Time(5), Time(17)));
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let original = app.root_project().clone();
    let initial_history = history(&app);
    let mut session = Session::new(&app, "existing-color-enable-test".into()).unwrap();
    assert!(matches!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            1,
            batch(vec![op(target, true)])
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), initial_history);
    let failed = dispatch(
        &mut session,
        &mut app,
        &ctx,
        2,
        batch(vec![
            op(target, false),
            Edit::RenameClip {
                clip: U64(u64::MAX),
                name: None,
            },
        ]),
    )
    .result
    .unwrap_err();
    assert_eq!((failed.code, failed.operation), (Code::NotFound, Some(1)));
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), initial_history);

    let change = request(&session, &app, 3, batch(vec![op(target, false)]));
    let changed = session.dispatch(&mut app, &ctx, change.clone());
    assert!(matches!(
        &changed.result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    let mut expected = original.clone();
    expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
        .effects
        .custom_color
        .as_mut()
        .unwrap()
        .enabled = false;
    assert_eq!(app.root_project(), &expected);
    let changed_history = history(&app);
    assert_eq!(session.dispatch(&mut app, &ctx, change), changed);
    assert_eq!(history(&app), changed_history);
    assert!(matches!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            4,
            batch(vec![op(target, false)])
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), changed_history);
    dispatch(&mut session, &mut app, &ctx, 5, Command::Undo {})
        .result
        .unwrap();
    assert_eq!(app.root_project(), &original);
    assert_eq!(app.doc.editor.undo_id(), initial_history.1);
    assert_eq!(
        app.project()
            .timeline
            .clip(target)
            .unwrap()
            .effects
            .custom_color
            .as_ref()
            .unwrap()
            .values[0]
            .to_bits(),
        (-0.0f32).to_bits()
    );
    dispatch(&mut session, &mut app, &ctx, 6, Command::Redo {})
        .result
        .unwrap();
    assert_eq!(app.root_project(), &expected);
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range,
        ),
        ui
    );
    app.doc
        .editor
        .apply_root_untracked(|root| root.timeline.tracks[0].locked = true);
    let locked = app.root_project().clone();
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            7,
            batch(vec![op(target, false)])
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &locked);
    app.doc.editor.apply_root_untracked(|root| {
        root.timeline.tracks[0].locked = false;
        let wrapper = &mut root.timeline.tracks[0].clips[0];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(Time::from_millis(3000));
    });
    let stale_root = app.root_project().clone();
    assert_eq!(
        edits::apply(&mut app, &[op(target, false)], "Stale wrapper")
            .err()
            .unwrap()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &stale_root);
}
