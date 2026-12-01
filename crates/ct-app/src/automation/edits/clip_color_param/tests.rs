//! Existing validated package values only; no shader/device/native work.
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

fn value(number: f32) -> ClipPoseValue {
    ClipPoseValue::from_saved(number).unwrap()
}
fn effect_clip() -> Clip {
    let package = CustomColorPackage::parse(br#"{"version":1,"profile":"clip-color-v1","name":"Generated parameters","author":"Generated test","license":"Generated fixture only","expression":"vec3f(rgb.r*p.x,rgb.g+p.y,rgb.b)","parameters":[{"id":"strength","label":"Strength","min":-1,"default":0,"max":1},{"id":"bias","label":"Bias","min":-2,"default":0.25,"max":2}],"required_capabilities":["clip-color"]}"#).unwrap();
    let mut effect = package.defaults();
    effect.enabled = false;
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
fn op(clip: ClipId, parameter: &str, number: f32) -> Edit {
    Edit::SetClipColorParameter {
        clip: U64(clip.0),
        parameter: parameter.into(),
        value: value(number),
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
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
}

#[test]
fn color_parameter_existing_slot_domains_source_owner_noop_atomic_undo_and_fixedpoint_are_exact() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let wire = json!({"edit":"set_clip_color_parameter","clip":"9007199254740993","parameter":"strength","value":"0.5"});
    let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), wire);
    for key in ["clip", "parameter", "value"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert!(serde_json::from_value::<Edit>(missing).is_err());
    }
    for bad_value in [json!(0.5), json!("0.50"), json!("NaN"), json!(null)] {
        let mut bad = wire.clone();
        bad["value"] = bad_value;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let mut extra = wire.clone();
    extra["enabled"] = json!(true);
    assert!(serde_json::from_value::<Edit>(extra).is_err());
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|entry| entry == "set_clip_color_parameter")
    );
    let result = EditResult::SetClipColorParameter {
        clip: U64(7),
        parameter: "strength".into(),
    };
    assert_eq!(
        serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
        result
    );

    let mut local = Timeline::with_tracks(2);
    let target = local.insert_clip(0, effect_clip()).unwrap();
    local.insert_clip(1, effect_clip()).unwrap();
    let original = local.clone();
    set(&mut local, target, "strength", &value(0.0)).unwrap();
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
    for number in [-1.0, 0.5, 1.0] {
        set(&mut local, target, "strength", &value(number)).unwrap();
        let mut expected = original.clone();
        expected.tracks[0].clips[0]
            .effects
            .custom_color
            .as_mut()
            .unwrap()
            .values[0] = number;
        assert_eq!(
            local, expected,
            "only one values entry changes; disabled/package/source/other fields remain"
        );
    }
    let req = |operation| Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command: batch(vec![operation]),
    };
    for parameter in ["", "0", "p.x", " strength", "a/b", "ä", "x\0y"] {
        let before = local.clone();
        assert_eq!(
            req(op(target, parameter, 0.0)).validate().unwrap_err().code,
            Code::InvalidEdit
        );
        assert!(set(&mut local, target, parameter, &value(0.0)).is_err());
        assert_eq!(local, before);
    }
    assert!(!valid_clip_color_parameter_id(&"a".repeat(33)));
    assert!(valid_clip_color_parameter_id(&"_".repeat(32)));
    for number in [f32::MAX, -f32::MAX, 2.0000002] {
        let before = local.clone();
        assert_eq!(
            req(op(target, "strength", number))
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
        assert!(set(&mut local, target, "strength", &value(number)).is_err());
        assert_eq!(local, before);
    }
    for number in [-2.0, 2.0] {
        let before = local.clone();
        assert!(req(op(target, "strength", number)).validate().is_ok());
        assert!(
            set(&mut local, target, "strength", &value(number)).is_err(),
            "current declaration range remains authoritative"
        );
        assert_eq!(local, before);
    }
    for reason in 0..10 {
        let mut bad = original.clone();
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
            3 => {
                bad.tracks[0].clips[0]
                    .effects
                    .custom_color
                    .as_mut()
                    .unwrap()
                    .package
                    .parameters[1]
                    .id = "strength".into()
            }
            4 => {
                bad.tracks[0].clips[0]
                    .effects
                    .custom_color
                    .as_mut()
                    .unwrap()
                    .values
                    .pop();
            }
            5 => {
                bad.tracks[0].clips[0]
                    .effects
                    .custom_color
                    .as_mut()
                    .unwrap()
                    .values[1] = f32::INFINITY
            }
            6 => {
                bad.tracks[0].clips[0]
                    .effects
                    .custom_color
                    .as_mut()
                    .unwrap()
                    .values[0] = 1.5
            }
            7 => {
                bad.tracks[0].clips[0].source =
                    ClipSource::Group(Box::new(Group::new(Timeline::with_tracks(1))))
            }
            8 => bad.tracks[0].locked = true,
            _ => {
                let duplicate = bad.tracks[0].clips[0].clone();
                bad.tracks[1].clips.push(duplicate);
            }
        }
        let before = bad.clone();
        assert!(
            set(&mut bad, target, "strength", &value(0.0)).is_err(),
            "reason {reason}: validate source/whole slot/identity/lock before equality"
        );
        assert_eq!(bad, before);
    }
    assert_eq!(
        set(&mut local, target, "Strength", &value(0.0)),
        Err(EditError::NotFound)
    );
    assert_eq!(
        set(&mut local, ClipId(u64::MAX), "strength", &value(0.0)),
        Err(EditError::NotFound)
    );

    let mut child = Timeline::with_tracks(1);
    let selected = child.insert_clip(0, effect_clip()).unwrap();
    let mut project = Project::default();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(1000),
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project, None);
    crate::ui::groups::open(&mut app, group);
    app.set_selection(vec![selected]);
    app.state.playhead = Time(19);
    app.state.timeline.range = Some((Time(5), Time(17)));
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let original = app.root_project().clone();
    let initial_history = history(&app);
    let mut session = Session::new(&app, "existing-color-parameter-test".into()).unwrap();
    let noop = dispatch(
        &mut session,
        &mut app,
        &ctx,
        1,
        batch(vec![op(selected, "strength", 0.0)]),
    );
    assert!(matches!(
        noop.result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), initial_history);
    assert_eq!(
        app.project()
            .timeline
            .clip(selected)
            .unwrap()
            .effects
            .custom_color
            .as_ref()
            .unwrap()
            .values[0]
            .to_bits(),
        (-0.0f32).to_bits()
    );
    let changed_request = request(
        &session,
        &app,
        2,
        batch(vec![op(selected, "strength", 0.5)]),
    );
    let changed = session.dispatch(&mut app, &ctx, changed_request.clone());
    assert!(matches!(
        &changed.result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    let mut expected = original.clone();
    let timeline = expected.timeline.at_path_mut(&[group]).unwrap();
    let at = timeline.find(selected).unwrap();
    timeline.tracks[at.track].clips[at.index]
        .effects
        .custom_color
        .as_mut()
        .unwrap()
        .values[0] = 0.5;
    assert_eq!(app.root_project(), &expected);
    let changed_history = history(&app);
    let failure = dispatch(
        &mut session,
        &mut app,
        &ctx,
        3,
        batch(vec![
            op(selected, "strength", 0.75),
            Edit::RenameClip {
                clip: U64(u64::MAX),
                name: None,
            },
        ]),
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(app.root_project(), &expected);
    assert_eq!(history(&app), changed_history);
    dispatch(&mut session, &mut app, &ctx, 4, Command::Undo {})
        .result
        .unwrap();
    assert_eq!(app.root_project(), &original);
    assert_eq!(app.doc.editor.undo_id(), initial_history.1);
    dispatch(&mut session, &mut app, &ctx, 5, Command::Redo {})
        .result
        .unwrap();
    assert_eq!(app.root_project(), &expected);
    let after_history = history(&app);
    assert_eq!(session.dispatch(&mut app, &ctx, changed_request), changed);
    let noop = dispatch(
        &mut session,
        &mut app,
        &ctx,
        6,
        batch(vec![op(selected, "strength", 0.5)]),
    );
    assert!(matches!(
        noop.result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), after_history);
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        ui
    );
    app.doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].locked = true);
    let locked = app.root_project().clone();
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            7,
            batch(vec![op(selected, "strength", 0.5)])
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &locked);
    app.doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].locked = false);
    app.doc
        .editor
        .apply_root_untracked(|root| root.timeline.tracks[0].locked = true);
    let locked = app.root_project().clone();
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            8,
            batch(vec![op(selected, "strength", 0.5)])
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
        edits::apply(&mut app, &[op(selected, "strength", 0.5)], "Stale wrapper")
            .err()
            .unwrap()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &stale_root);
    app.doc.editor.apply_root_untracked(|root| {
        let wrapper = &mut root.timeline.tracks[0].clips[0];
        wrapper.duration = Time::from_millis(2000);
        wrapper.source_len = Some(Time::from_millis(2000));
    });
    let idle = app.root_project().clone();
    let idle_history = history(&app);
    app.reopen_live_edit(app.doc.editor.undo_id(), "Keep the existing gesture open");
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            9,
            batch(vec![op(selected, "strength", 0.5)])
        )
        .result
        .unwrap_err()
        .code,
        Code::Busy
    );
    assert!(app.has_open_live_edit());
    assert_eq!(app.root_project(), &idle);
    assert_eq!(history(&app), idle_history);
    app.finish_live_edit();
    let mut stale = request(
        &session,
        &app,
        10,
        batch(vec![op(selected, "strength", 0.5)]),
    );
    stale.document.as_mut().unwrap().epoch.0 += 1;
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(app.root_project(), &idle);
    assert_eq!(history(&app), idle_history);
    let replacement = app.doc.editor.clone();
    let old = std::mem::replace(&mut app.doc.editor, replacement);
    assert!(!session.observe(&app));
    app.doc.editor = old;
    assert_eq!(
        dispatch(
            &mut session,
            &mut app,
            &ctx,
            11,
            batch(vec![op(selected, "strength", 0.5)])
        )
        .result
        .unwrap_err()
        .code,
        Code::Revoked
    );
    assert_eq!(app.root_project(), &idle);
}
