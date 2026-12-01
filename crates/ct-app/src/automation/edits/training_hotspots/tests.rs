//! Literal navigation metadata and real authenticated atomic Session dispatch; no learner/browser I/O.
use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{Clip, ClipId, ClipSource, Group, Timeline, training::Question};
use egui::Context;

fn input(id: u64) -> TrainingHotspotInput {
    TrainingHotspotInput {
        id: U64(id),
        label: "  <b>Literal hotspot</b>\n\u{754c}  ".into(),
        start: I64(Time::from_millis(70_000).ticks()),
        end: I64(Time::from_millis(71_000).ticks()),
        target: I64(Time::from_millis(100_000).ticks()),
        rect_ppm: [U64(125_000), U64(250_000), U64(500_000), U64(500_000)],
    }
}
fn model(value: &TrainingHotspotInput) -> Hotspot {
    Hotspot {
        id: value.id.0,
        label: value.label.clone(),
        start: Time(value.start.0),
        end: Time(value.end.0),
        target: Time(value.target.0),
        rect: value.rect_ppm.map(|v| v.0 as f64 / 1_000_000.0),
    }
}
fn question(id: u64) -> TrainingQuestionInput {
    TrainingQuestionInput {
        id: U64(id),
        time: I64(1),
        prompt: "Question after retired hotspot".into(),
        choices: vec!["First".into(), "Second".into()],
        correct: 0,
        correct_feedback: String::new(),
        incorrect_feedback: String::new(),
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
    p.training.questions.push(Question {
        id: 7,
        time: Time::from_millis(50_000),
        prompt: "Retained question".into(),
        choices: vec!["First".into(), "Second".into()],
        correct: 1,
        correct_feedback: "Correct".into(),
        incorrect_feedback: String::new(),
        kind: ct_model::training::QuestionKind::SingleChoice,
        correct_choices: Vec::new(),
        weight: 1,
    });
    p.training.hotspots = vec![model(&input(8)), model(&input(10))];
    (p, group)
}
#[test]
fn hotspots_upsert_retains_literal_label_rect_order_out_of_content_times_and_unrelated_metadata() {
    let (original, _) = fixture();
    let mut actual = original.clone();
    let mut value = input(8);
    value.label = " Updated literal <a>\n\u{754c} ".into();
    value.end = I64(i64::MAX);
    value.target = I64(i64::MAX);
    upsert(&mut actual, &value).unwrap();
    let mut expected = original.clone();
    expected.training.hotspots[0] = Hotspot {
        id: 8,
        label: value.label.clone(),
        start: Time(value.start.0),
        end: Time(i64::MAX),
        target: Time(i64::MAX),
        rect: [0.125, 0.25, 0.5, 0.5],
    };
    assert_eq!(actual, expected);
    let bytes = serde_json::to_vec(&actual).unwrap();
    upsert(&mut actual, &value).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    let mut added = input(12);
    added.start = I64(0);
    added.end = I64(1);
    added.target = I64(0);
    added.rect_ppm = [U64(0), U64(0), U64(1_000_000), U64(1_000_000)];
    upsert(&mut actual, &added).unwrap();
    expected.training.hotspots.push(Hotspot {
        id: 12,
        label: added.label.clone(),
        start: Time::ZERO,
        end: Time(1),
        target: Time::ZERO,
        rect: [0.0, 0.0, 1.0, 1.0],
    });
    assert_eq!(actual, expected);
    assert_eq!(
        actual
            .training
            .hotspots
            .iter()
            .map(|h| h.id)
            .collect::<Vec<_>>(),
        vec![8, 10, 12]
    );
    remove(&mut actual, U64(8)).unwrap();
    expected.training.hotspots.remove(0);
    assert_eq!(actual, expected);
    assert_eq!(actual.training.questions, original.training.questions);
    assert_eq!(actual.training.pass_percent, original.training.pass_percent);
    assert_eq!(actual.timeline, original.timeline);
    assert_eq!(actual.settings, original.settings);
}
#[test]
fn hotspots_checked_ppm_label_global_ids_and_full_candidate_validation_refuse_atomically() {
    let (original, _) = fixture();
    let mut actual = original.clone();
    assert!(upsert(&mut actual, &input(7)).is_err());
    assert_eq!(actual, original);
    for reason in 0..6 {
        let mut actual = original.clone();
        let mut value = input(8);
        match reason {
            0 => value.rect_ppm[0] = U64(1_000_000),
            1 => value.rect_ppm[2] = U64(0),
            2 => value.rect_ppm[2] = U64(900_000),
            3 => value.rect_ppm[2] = U64(u64::MAX),
            4 => value.label.push('\0'),
            5 => value.end = value.start,
            _ => {}
        }
        assert!(upsert(&mut actual, &value).is_err());
        assert_eq!(actual, original, "guard{reason}");
    }
    for collision in 0..2 {
        let mut bad = original.clone();
        if collision == 0 {
            bad.training.hotspots.push(bad.training.hotspots[0].clone());
        } else {
            bad.training.questions[0].id = 8;
        }
        let before = bad.clone();
        assert!(upsert(&mut bad, &input(8)).is_err());
        assert!(remove(&mut bad, U64(8)).is_err());
        assert_eq!(bad, before);
    }
    let mut actual = original.clone();
    assert_eq!(remove(&mut actual, U64(999)), Err(EditError::NotFound));
    assert!(remove(&mut actual, U64(0)).is_err());
    assert_eq!(actual, original);
    let mut bad = original.clone();
    bad.training.hotspots[1].rect[2] = 0.0;
    let before = bad.clone();
    assert!(remove(&mut bad, U64(8)).is_err());
    assert_eq!(bad, before);
    remove(&mut bad, U64(10)).unwrap();
    let mut expected = original.clone();
    expected.training.hotspots.remove(1);
    assert_eq!(bad, expected);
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
fn hotspots_actual_session_create_update_undo_cross_kind_retired_id_rollback_root_and_empty_locks()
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
    let mut session = Session::new(&app, "training-hotspots-root-authority".into()).unwrap();
    let created = input(12);
    let mut updated = created.clone();
    updated.label = " Updated literal\n\u{754c} ".into();
    updated.rect_ppm = [U64(250_000), U64(125_000), U64(500_000), U64(500_000)];
    let changed_request = request(
        &session,
        &app,
        1,
        vec![
            Edit::UpsertTrainingHotspot { hotspot: created },
            Edit::UpsertTrainingHotspot {
                hotspot: updated.clone(),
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
            EditResult::UpsertTrainingHotspot { hotspot: U64(12) },
            EditResult::UpsertTrainingHotspot { hotspot: U64(12) }
        ]
    );
    let mut expected = original.clone();
    expected.training.hotspots.push(model(&updated));
    assert_eq!(app.root_project(), &expected);
    let changed_history = history(&app);
    assert_eq!(session.dispatch(&mut app, &ctx, changed_request), changed);
    assert_eq!(history(&app), changed_history);
    let noop = request(
        &session,
        &app,
        2,
        vec![Edit::UpsertTrainingHotspot {
            hotspot: updated.clone(),
        }],
    );
    assert!(matches!(
        session.dispatch(&mut app, &ctx, noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), changed_history);
    let mut changed_existing = input(8);
    changed_existing.label = "Must roll back this changed literal".into();
    let failed = request(
        &session,
        &app,
        3,
        vec![
            Edit::UpsertTrainingHotspot {
                hotspot: changed_existing,
            },
            Edit::RemoveTrainingHotspot { hotspot: U64(999) },
        ],
    );
    let failure = session.dispatch(&mut app, &ctx, failed).result.unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(app.root_project(), &expected);
    assert_eq!(history(&app), changed_history);
    let retired = request(
        &session,
        &app,
        4,
        vec![
            Edit::RemoveTrainingHotspot { hotspot: U64(12) },
            Edit::UpsertTrainingQuestion {
                question: question(12),
            },
        ],
    );
    let failure = session
        .dispatch(&mut app, &ctx, retired)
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
        vec![Edit::UpsertTrainingHotspot { hotspot: updated }],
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
        vec![Edit::RemoveTrainingHotspot { hotspot: U64(8) }],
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
