//! Literal saved training metadata and actual authenticated atomic Session dispatch.
use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{
    Clip, ClipId, ClipSource, Group, Timeline,
    training::{Hotspot, QuestionKind},
};
use egui::Context;

fn input(id: u64) -> TrainingQuestionInput {
    TrainingQuestionInput {
        id: U64(id),
        time: I64(Time::from_millis(50_000).ticks()),
        prompt: " <b>Literal & quote</b>\n\u{754c} ".into(),
        choices: vec![" First ".into(), "Second & <literal>".into()],
        correct: 1,
        correct_feedback: " Correct\n\u{754c} ".into(),
        incorrect_feedback: "Try again & keep <text>".into(),
    }
}
fn model(value: &TrainingQuestionInput) -> Question {
    Question {
        id: value.id.0,
        time: Time(value.time.0),
        prompt: value.prompt.clone(),
        choices: value.choices.clone(),
        correct: usize::from(value.correct),
        correct_feedback: value.correct_feedback.clone(),
        incorrect_feedback: value.incorrect_feedback.clone(),
        kind: ct_model::training::QuestionKind::SingleChoice,
        correct_choices: Vec::new(),
        weight: 1,
    }
}
fn fixture() -> (Project, ClipId) {
    let mut p = Project::default();
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([10, 30, 50, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([50, 30, 10, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let group = p
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(3000),
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    p.timeline.captions.add(
        Time::ZERO,
        Time::from_millis(500),
        "Retained caption".into(),
    );
    p.timeline
        .add_marker(Time::from_millis(750), "Retained marker");
    p.training.pass_percent = 67;
    p.training.questions = vec![model(&input(7)), model(&input(9))];
    p.training.hotspots.push(Hotspot {
        id: 8,
        label: "Saved hotspot".into(),
        start: Time::from_millis(70_000),
        end: Time::from_millis(71_000),
        target: Time::from_millis(1000),
        rect: [0.1, 0.2, 0.3, 0.4],
    });
    (p, group)
}
#[test]
fn questions_upsert_is_literal_in_place_or_append_noop_order_and_remove_preserve_other_metadata() {
    let (original, _) = fixture();
    let mut actual = original.clone();
    let mut value = input(7);
    value.time = I64(i64::MAX);
    value.prompt = "  <p>Replacement</p>\n\u{754c}  ".into();
    upsert(&mut actual, &value).unwrap();
    let mut expected = original.clone();
    expected.training.questions[0] = model(&value);
    assert_eq!(actual, expected);
    assert_eq!(
        actual
            .training
            .questions
            .iter()
            .map(|q| q.id)
            .collect::<Vec<_>>(),
        vec![7, 9]
    );
    let bytes = serde_json::to_vec(&actual).unwrap();
    upsert(&mut actual, &value).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    let mut added = input(11);
    added.time = I64(0);
    upsert(&mut actual, &added).unwrap();
    expected.training.questions.push(model(&added));
    assert_eq!(actual, expected);
    assert_eq!(
        actual
            .training
            .questions
            .iter()
            .map(|q| q.id)
            .collect::<Vec<_>>(),
        vec![7, 9, 11]
    );
    remove(&mut actual, U64(7)).unwrap();
    expected.training.questions.remove(0);
    assert_eq!(actual, expected);
    assert_eq!(
        actual
            .training
            .questions
            .iter()
            .map(|q| q.id)
            .collect::<Vec<_>>(),
        vec![9, 11]
    );
    assert_eq!(actual.training.pass_percent, original.training.pass_percent);
    assert_eq!(actual.training.hotspots, original.training.hotspots);
    assert_eq!(actual.timeline, original.timeline);
    assert_eq!(actual.settings, original.settings);
}
#[test]
fn question_inputs_nul_global_id_collision_and_full_candidate_validation_refuse_atomically() {
    let (original, _) = fixture();
    let mut actual = original.clone();
    assert!(upsert(&mut actual, &input(8)).is_err());
    assert_eq!(actual, original);
    for field in 0..4 {
        let mut actual = original.clone();
        let mut value = input(7);
        match field {
            0 => value.prompt.push('\0'),
            1 => value.choices[0].push('\0'),
            2 => value.correct_feedback.push('\0'),
            3 => value.incorrect_feedback.push('\0'),
            _ => {}
        }
        assert!(upsert(&mut actual, &value).is_err());
        assert_eq!(actual, original);
    }
    for collision in 0..2 {
        let mut bad = original.clone();
        if collision == 0 {
            bad.training
                .questions
                .push(bad.training.questions[0].clone());
        } else {
            bad.training.hotspots[0].id = 7;
        }
        let before = bad.clone();
        assert!(upsert(&mut bad, &input(7)).is_err());
        assert!(remove(&mut bad, U64(7)).is_err());
        assert_eq!(bad, before);
    }
    let mut actual = original.clone();
    assert_eq!(remove(&mut actual, U64(999)), Err(EditError::NotFound));
    assert!(remove(&mut actual, U64(0)).is_err());
    assert_eq!(actual, original);
    let mut bad = original.clone();
    bad.training.questions[1].choices.clear();
    let before = bad.clone();
    assert!(remove(&mut bad, U64(7)).is_err());
    assert_eq!(bad, before);
    remove(&mut bad, U64(9)).unwrap();
    let mut expected = original.clone();
    expected.training.questions.remove(1);
    assert_eq!(bad, expected);
}
/// Question 7 gets multiple answers worth 3 points, or question 9 becomes
/// true/false or a 2-point single-choice question.
fn typed_fixture(variant: usize) -> (Project, u64) {
    let (mut project, _) = fixture();
    let id = match variant {
        0 => {
            let q = &mut project.training.questions[0];
            q.choices.push("Third".into());
            q.kind = QuestionKind::MultipleAnswers;
            q.correct_choices = vec![0, 2];
            q.correct = 0;
            q.weight = 3;
            7
        }
        1 => {
            project.training.questions[1].kind = QuestionKind::TrueFalse;
            9
        }
        _ => {
            project.training.questions[1].weight = 2;
            9
        }
    };
    project.training.validate().unwrap();
    (project, id)
}
#[test]
fn typed_or_weighted_questions_refuse_replacement_but_stay_removable() {
    for variant in 0..3 {
        let (original, id) = typed_fixture(variant);
        let typed = original
            .training
            .questions
            .iter()
            .find(|q| q.id == id)
            .unwrap()
            .clone();
        assert!(typed.uses_type_or_weight());
        // Replaying the inspected values, with or without a prompt fix, would
        // otherwise turn the question into a 1-point single-choice question.
        let mut inspected = input(id);
        inspected.choices = typed.choices.clone();
        inspected.correct = u8::try_from(typed.correct).unwrap();
        let mut fixed = inspected.clone();
        fixed.prompt = "Typo fixed".into();
        for value in [inspected, fixed] {
            let mut actual = original.clone();
            let error = upsert(&mut actual, &value).unwrap_err();
            assert!(
                matches!(&error, EditError::UnsupportedGroup(message) if message.contains("Training editor")),
                "{error:?}"
            );
            assert_eq!(actual, original);
        }
        // Other questions stay editable and appending still works.
        let other = if id == 7 { 9 } else { 7 };
        let mut actual = original.clone();
        let mut value = input(other);
        value.prompt = "Other question".into();
        upsert(&mut actual, &value).unwrap();
        upsert(&mut actual, &input(11)).unwrap();
        assert_eq!(
            actual.training.questions.iter().find(|q| q.id == id),
            Some(&typed)
        );
        assert_eq!(actual.training.questions.len(), 3);
        // Explicit removal is still possible.
        remove(&mut actual, U64(id)).unwrap();
        assert!(actual.training.questions.iter().all(|q| q.id != id));
    }
}
#[test]
fn typed_question_upsert_refuses_through_session_without_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (project, id) = typed_fixture(0);
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project, None);
    let original = app.root_project().clone();
    let before = history(&app);
    let mut session = Session::new(&app, "training-questions-typed".into()).unwrap();
    let mut value = input(id);
    value.prompt = "Typo fixed".into();
    let req = request(
        &session,
        &app,
        1,
        vec![
            Edit::UpsertTrainingQuestion {
                question: input(11),
            },
            Edit::UpsertTrainingQuestion { question: value },
        ],
    );
    let failure = session.dispatch(&mut app, &ctx, req).result.unwrap_err();
    assert_eq!(
        (failure.code, failure.operation),
        (Code::InvalidEdit, Some(1))
    );
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), before);
}
fn request(s: &Session, a: &EditorApp, sequence: u64, operations: Vec<Edit>) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(s.document_ref(a)),
        command: Command::EditBatch { operations },
    }
}
fn history(a: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        a.doc.editor.revision(),
        a.doc.editor.undo_id(),
        a.doc.editor.redo_id(),
        a.doc.is_dirty(),
    )
}
#[test]
fn questions_actual_session_create_update_undo_atomic_removed_id_root_and_empty_track_lock_guards()
{
    if crate::isolated_ui_test::run() {
        return;
    }
    let (project, group) = fixture();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project, None);
    app.state.selection = vec![group];
    app.state.playhead = Time(19);
    app.state.timeline.range = Some((Time(5), Time(17)));
    let original = app.root_project().clone();
    let before = history(&app);
    let view = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let mut session = Session::new(&app, "training-questions-root-authority".into()).unwrap();
    let created = input(11);
    let mut updated = created.clone();
    updated.prompt = " Updated literal\n\u{754c} ".into();
    updated.correct = 0;
    let changed_request = request(
        &session,
        &app,
        1,
        vec![
            Edit::UpsertTrainingQuestion { question: created },
            Edit::UpsertTrainingQuestion {
                question: updated.clone(),
            },
        ],
    );
    let changed = session.dispatch(&mut app, &ctx, changed_request.clone());
    let Outcome::Edited {
        changed: true,
        operations,
        ..
    } = changed.result.as_ref().unwrap()
    else {
        panic!("atomic create/update")
    };
    assert_eq!(
        operations,
        &[
            EditResult::UpsertTrainingQuestion { question: U64(11) },
            EditResult::UpsertTrainingQuestion { question: U64(11) }
        ]
    );
    let mut expected = original.clone();
    expected.training.questions.push(model(&updated));
    assert_eq!(app.root_project(), &expected);
    let changed_history = history(&app);
    assert_eq!(session.dispatch(&mut app, &ctx, changed_request), changed);
    assert_eq!(history(&app), changed_history);
    let noop = request(
        &session,
        &app,
        2,
        vec![Edit::UpsertTrainingQuestion {
            question: updated.clone(),
        }],
    );
    assert!(matches!(
        session.dispatch(&mut app, &ctx, noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), changed_history);
    let mut changed_existing = input(7);
    changed_existing.prompt = "Must roll back this changed literal".into();
    let failed = request(
        &session,
        &app,
        3,
        vec![
            Edit::UpsertTrainingQuestion {
                question: changed_existing,
            },
            Edit::RemoveTrainingQuestion { question: U64(999) },
        ],
    );
    let failure = session.dispatch(&mut app, &ctx, failed).result.unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(app.root_project(), &expected);
    assert_eq!(history(&app), changed_history);
    let removed_reuse = request(
        &session,
        &app,
        4,
        vec![
            Edit::RemoveTrainingQuestion { question: U64(11) },
            Edit::UpsertTrainingQuestion {
                question: updated.clone(),
            },
        ],
    );
    let failure = session
        .dispatch(&mut app, &ctx, removed_reuse)
        .result
        .unwrap_err();
    assert_eq!(
        (failure.code, failure.operation),
        (Code::InvalidEdit, Some(1))
    );
    assert_eq!(app.root_project(), &expected);
    assert_eq!(history(&app), changed_history);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert_eq!(app.doc.editor.undo_id(), before.1);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        view
    );
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[1].locked = true);
    assert!(app.root_project().timeline.tracks[1].clips.is_empty());
    let locked = app.root_project().clone();
    let locked_history = history(&app);
    let req = request(
        &session,
        &app,
        5,
        vec![Edit::UpsertTrainingQuestion { question: updated }],
    );
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &locked);
    assert_eq!(history(&app), locked_history);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[1].locked = false);
    assert!(app.doc.editor.focus(vec![group]));
    let child = app.root_project().clone();
    let child_history = history(&app);
    let req = request(
        &session,
        &app,
        6,
        vec![Edit::RemoveTrainingQuestion { question: U64(7) }],
    );
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &child);
    assert_eq!(history(&app), child_history);
}
