//! Recovery removal preserves exact damaged slot data in ordinary Undo history.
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
    let package = CustomColorPackage::parse(br#"{"version":1,"profile":"clip-color-v1","name":"Generated recovery","author":"Generated test","license":"Generated only","expression":"vec3f(rgb.r*p.x,rgb.g+p.y,rgb.b)","parameters":[{"id":"strength","label":"Strength","min":-1,"default":0,"max":1},{"id":"bias","label":"Bias","min":-2,"default":0.25,"max":2}],"required_capabilities":["clip-color"]}"#).unwrap();
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([200, 80, 40, 255]),
        Time::ZERO,
        None,
    );
    let mut effect = package.defaults();
    effect.enabled = false;
    effect.values[0] = -0.0;
    clip.effects.custom_color = Some(effect);
    clip
}
fn op(id: ClipId) -> Edit {
    Edit::RemoveClipColorEffect { clip: U64(id.0) }
}
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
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
fn restored(app: &EditorApp, expected: &Project, target: ClipId) {
    let actual = app
        .root_project()
        .timeline
        .clip(target)
        .unwrap()
        .effects
        .custom_color
        .as_ref()
        .unwrap();
    let saved = expected
        .timeline
        .clip(target)
        .unwrap()
        .effects
        .custom_color
        .as_ref()
        .unwrap();
    assert_eq!(actual.package, saved.package);
    assert_eq!(actual.enabled, saved.enabled);
    assert_eq!(
        actual
            .values
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        saved.values.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
    );
    // NaN is not reflexively PartialEq. Compare every other Project field after
    // removing exactly this already-bit-compared slot from both fixture copies.
    let mut actual_without = app.root_project().clone();
    let at = actual_without.timeline.find(target).unwrap();
    actual_without.timeline.tracks[at.track].clips[at.index]
        .effects
        .custom_color = None;
    let mut expected_without = expected.clone();
    let at = expected_without.timeline.find(target).unwrap();
    expected_without.timeline.tracks[at.track].clips[at.index]
        .effects
        .custom_color = None;
    assert_eq!(actual_without, expected_without);
}

#[test]
fn remove_color_effect_recovers_invalid_slot_exact_undo_noop_atomic_lock_source_and_focus_guards() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let wire = json!({"edit":"remove_clip_color_effect","clip":"9007199254740993"});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<Edit>(wire.clone()).unwrap()).unwrap(),
        wire
    );
    for bad in [
        json!({"edit":"remove_clip_color_effect"}),
        json!({"edit":"remove_clip_color_effect","clip":1}),
        json!({"edit":"remove_clip_color_effect","clip":"01"}),
        json!({"edit":"remove_clip_color_effect","clip":"1","path":"x"}),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|name| name == "remove_clip_color_effect")
    );
    let result = EditResult::RemoveClipColorEffect { clip: U64(7) };
    assert_eq!(
        serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
        result
    );
    let mut local = Timeline::with_tracks(2);
    let target = local.insert_clip(0, effect_clip()).unwrap();
    let original = local.clone();
    remove(&mut local, target).unwrap();
    let mut expected = original.clone();
    expected.tracks[0].clips[0].effects.custom_color = None;
    assert_eq!(local, expected);
    remove(&mut local, target).unwrap();
    assert_eq!(local, expected);
    for reason in 0..4 {
        let mut refused = expected.clone();
        match reason {
            0 => refused.tracks[0].locked = true,
            1 => {
                refused.tracks[0].clips[0].source = ClipSource::Media {
                    media: ct_model::MediaId(9),
                    video_stream: None,
                    audio_stream: Some(4),
                }
            }
            2 => {
                refused.tracks[0].clips[0].source =
                    ClipSource::Group(Box::new(Group::new(Timeline::with_tracks(1))))
            }
            _ => {
                let duplicate = refused.tracks[0].clips[0].clone();
                refused.tracks[1].clips.push(duplicate);
            }
        }
        let before = refused.clone();
        assert!(remove(&mut refused, target).is_err());
        assert_eq!(refused, before);
    }
    assert_eq!(
        remove(&mut local, ClipId(u64::MAX)),
        Err(EditError::NotFound)
    );
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    project.timeline = original;
    let damaged = project.timeline.tracks[0].clips[0]
        .effects
        .custom_color
        .as_mut()
        .unwrap();
    damaged.package.license = "Retain invalid\0license".into();
    damaged.values[1] = f32::from_bits(0x7fc0_1234);
    assert!(damaged.validate().is_err());
    app.doc = Document::new(project, None);
    app.set_selection(vec![target]);
    app.state.playhead = Time(19);
    app.state.timeline.range = Some((Time(5), Time(17)));
    let original = app.root_project().clone();
    let initial_history = history(&app);
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    assert!(
        original.to_json(None).is_err(),
        "invalid saved data still refuses persistence"
    );
    let mut session = Session::new(&app, "remove-color-recovery-test".into()).unwrap();
    let failure = dispatch(
        &mut session,
        &mut app,
        &ctx,
        1,
        batch(vec![
            op(target),
            Edit::RenameClip {
                clip: U64(u64::MAX),
                name: None,
            },
        ]),
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    restored(&app, &original, target);
    assert_eq!(history(&app), initial_history);
    let changed_request = request(&session, &app, 2, batch(vec![op(target)]));
    let changed = session.dispatch(&mut app, &ctx, changed_request.clone());
    assert!(matches!(
        &changed.result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    let mut cleaned = original.clone();
    cleaned.timeline.tracks[0].clips[0].effects.custom_color = None;
    assert_eq!(app.root_project(), &cleaned);
    assert!(cleaned.to_json(None).is_ok());
    let cleaned_history = history(&app);
    assert_eq!(session.dispatch(&mut app, &ctx, changed_request), changed);
    assert_eq!(history(&app), cleaned_history);
    let noop = dispatch(&mut session, &mut app, &ctx, 3, batch(vec![op(target)]));
    assert!(matches!(
        noop.result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), cleaned_history);
    dispatch(&mut session, &mut app, &ctx, 4, Command::Undo {})
        .result
        .unwrap();
    restored(&app, &original, target);
    assert_eq!(app.doc.editor.undo_id(), initial_history.1);
    assert!(
        app.root_project().to_json(None).is_err(),
        "Undo restores damaged data, not a repaired substitute"
    );
    dispatch(&mut session, &mut app, &ctx, 5, Command::Redo {})
        .result
        .unwrap();
    assert_eq!(app.root_project(), &cleaned);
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
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
    let locked = app.root_project().clone();
    let locked_history = history(&app);
    assert_eq!(
        dispatch(&mut session, &mut app, &ctx, 6, batch(vec![op(target)]))
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &locked);
    assert_eq!(history(&app), locked_history);
    let mut nested = Project::default();
    let mut child = Timeline::with_tracks(1);
    let selected = child.insert_clip(0, effect_clip()).unwrap();
    let group = nested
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
    app.doc = Document::new(nested, None);
    crate::ui::groups::open(&mut app, group);
    app.doc.editor.apply_root_untracked(|root| {
        root.timeline.tracks[0].clips[0].duration = Time::from_millis(3000);
        root.timeline.tracks[0].clips[0].source_len = Some(Time::from_millis(3000));
    });
    let stale = app.root_project().clone();
    let stale_history = history(&app);
    assert_eq!(
        edits::apply(&mut app, &[op(selected)], "Refuse stale wrapper")
            .err()
            .unwrap()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &stale);
    assert_eq!(history(&app), stale_history);
}
