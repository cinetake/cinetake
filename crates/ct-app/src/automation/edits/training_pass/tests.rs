//! The existing scalar through the ordinary root-scoped atomic actor.
use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{Clip, ClipSource, Group, Time, Timeline};
use egui::Context;
use serde_json::json;

fn op(percent: u8) -> Edit {
    Edit::SetTrainingPassPercent { percent }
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

#[test]
fn training_pass_strict_integer_root_locks_noop_atomic_undo_and_metadata_preservation() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for percent in [0, 100] {
        let wire = json!({"edit":"set_training_pass_percent","percent":percent});
        let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
        let result = EditResult::SetTrainingPassPercent { percent };
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
    }
    for invalid in [
        json!({"edit":"set_training_pass_percent"}),
        json!({"edit":"set_training_pass_percent","percent":"50"}),
        json!({"edit":"set_training_pass_percent","percent":50.0}),
        json!({"edit":"set_training_pass_percent","percent":-1}),
        json!({"edit":"set_training_pass_percent","percent":256}),
        json!({"edit":"set_training_pass_percent","percent":50,"extra":true}),
    ] {
        assert!(
            serde_json::from_value::<Edit>(invalid.clone()).is_err(),
            "{invalid}"
        );
    }
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|name| name == "set_training_pass_percent")
    );

    let mut project = Project::default();
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([1, 2, 3, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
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
    project.timeline.captions.add(
        Time::ZERO,
        Time::from_millis(500),
        "Keep manual caption".into(),
    );
    project
        .training
        .questions
        .push(ct_model::training::Question {
            id: 7,
            time: Time::from_millis(50_000),
            prompt: "Saved literal question".into(),
            choices: vec!["First".into(), "Second".into()],
            correct: 1,
            correct_feedback: "Correct".into(),
            incorrect_feedback: "Try another attempt".into(),
            kind: ct_model::training::QuestionKind::SingleChoice,
            correct_choices: Vec::new(),
            weight: 1,
        });
    project.training.hotspots.push(ct_model::training::Hotspot {
        id: 8,
        label: "Saved hotspot".into(),
        start: Time::from_millis(70_000),
        end: Time::from_millis(71_000),
        target: Time::from_millis(1000),
        rect: [0.1, 0.2, 0.3, 0.4],
    });
    let original = project.clone();
    assert_eq!(set(&mut project, 101), Err(EditError::InvalidTime));
    assert_eq!(project, original);
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project, None);
    app.set_selection(vec![group]);
    app.state.playhead = Time(19);
    app.state.timeline.range = Some((Time(5), Time(17)));
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let initial_history = history(&app);
    let mut session = Session::new(&app, "training-pass-scalar-test".into()).unwrap();
    let noop = dispatch(
        &mut session,
        &mut app,
        &ctx,
        1,
        Command::EditBatch {
            operations: vec![op(80)],
        },
    );
    assert!(matches!(
        noop.result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), initial_history);
    let changed_request = request(
        &session,
        &app,
        2,
        Command::EditBatch {
            operations: vec![op(0), op(100)],
        },
    );
    let changed = session.dispatch(&mut app, &ctx, changed_request.clone());
    let Outcome::Edited {
        changed: true,
        operations,
        ..
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one atomic root threshold change")
    };
    assert_eq!(
        operations,
        &[
            EditResult::SetTrainingPassPercent { percent: 0 },
            EditResult::SetTrainingPassPercent { percent: 100 }
        ]
    );
    let mut expected = original.clone();
    expected.training.pass_percent = 100;
    assert_eq!(
        app.root_project(),
        &expected,
        "only the threshold changes, including out-of-content training preservation"
    );
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        ui
    );
    let changed_history = history(&app);
    let failure = dispatch(
        &mut session,
        &mut app,
        &ctx,
        3,
        Command::EditBatch {
            operations: vec![
                op(0),
                Edit::RenameClip {
                    clip: U64(u64::MAX),
                    name: None,
                },
            ],
        },
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(app.root_project(), &expected);
    assert_eq!(history(&app), changed_history);
    dispatch(&mut session, &mut app, &ctx, 4, Command::Undo {})
        .result
        .unwrap();
    assert_eq!(
        app.root_project(),
        &original,
        "one Undo reverses the whole two-operation batch"
    );
    assert_eq!(app.doc.editor.undo_id(), initial_history.1);
    dispatch(&mut session, &mut app, &ctx, 5, Command::Redo {})
        .result
        .unwrap();
    assert_eq!(app.root_project(), &expected);
    let before_retry = history(&app);
    assert_eq!(session.dispatch(&mut app, &ctx, changed_request), changed);
    assert_eq!(history(&app), before_retry);
    assert_eq!(app.root_project(), &expected);
    for (sequence, percent) in [(6, 101), (7, 255)] {
        let invalid = request(
            &session,
            &app,
            sequence,
            Command::EditBatch {
                operations: vec![op(percent)],
            },
        );
        assert_eq!(invalid.validate().unwrap_err().code, Code::InvalidEdit);
        assert_eq!(
            session
                .dispatch(&mut app, &ctx, invalid)
                .result
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(history(&app), before_retry);
        assert_eq!(app.root_project(), &expected);
    }

    crate::ui::groups::open(&mut app, group);
    assert_eq!(app.doc.editor.path(), &[group]);
    let child_before = app.root_project().clone();
    let child_history = history(&app);
    let child = dispatch(
        &mut session,
        &mut app,
        &ctx,
        8,
        Command::EditBatch {
            operations: vec![op(100)],
        },
    )
    .result
    .unwrap_err();
    assert_eq!(
        child.code,
        Code::InvalidEdit,
        "child focus refuses even equal root threshold"
    );
    assert_eq!(app.root_project(), &child_before);
    assert_eq!(history(&app), child_history);
    crate::ui::groups::navigate(&mut app, Vec::new());
    assert!(app.doc.editor.path().is_empty());
    app.doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[1].locked = true);
    assert!(app.root_project().timeline.tracks[1].clips.is_empty());
    let locked_before = app.root_project().clone();
    let locked_history = history(&app);
    let locked = dispatch(
        &mut session,
        &mut app,
        &ctx,
        9,
        Command::EditBatch {
            operations: vec![op(100)],
        },
    )
    .result
    .unwrap_err();
    assert_eq!(
        locked.code,
        Code::Locked,
        "even an empty root track lock forbids equality"
    );
    assert_eq!(app.root_project(), &locked_before);
    assert_eq!(history(&app), locked_history);
    app.doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[1].locked = false);
    let idle_before = app.root_project().clone();
    let idle_history = history(&app);
    // Start an unchanged gesture; None deliberately folds all earlier Undo steps.
    app.reopen_live_edit(
        app.doc.editor.undo_id(),
        "Human typing cannot be finished by a threshold no-op",
    );
    let busy = dispatch(
        &mut session,
        &mut app,
        &ctx,
        10,
        Command::EditBatch {
            operations: vec![op(100)],
        },
    )
    .result
    .unwrap_err();
    assert_eq!(busy.code, Code::Busy);
    assert!(app.has_open_live_edit());
    assert_eq!(app.root_project(), &idle_before);
    assert_eq!(history(&app), idle_history);
    app.finish_live_edit();
    let mut stale = request(
        &session,
        &app,
        11,
        Command::EditBatch {
            operations: vec![op(100)],
        },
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
    assert_eq!(app.root_project(), &idle_before);
    assert_eq!(history(&app), idle_history);
}
