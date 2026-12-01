//! Whole-record ordering only, plus the ordinary authenticated batch and Root's narrow no-op seam.
use super::*;
use crate::{
    EditorApp,
    automation::{protocol::*, session::Session},
    document::Document,
    settings::Settings,
};
use ct_model::{
    Clip, ClipId, ClipSource, Group, Time, Timeline,
    training::{Hotspot, Question},
};
use egui::Context;

fn fixture() -> (Project, ClipId) {
    let mut p = Project::default();
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([40, 80, 120, 255]),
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
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    p.training.pass_percent = 67;
    p.training.questions = [7, 9, 11]
        .map(|id| Question {
            id,
            time: Time::from_millis(id as i64 * 10_000),
            prompt: format!("Saved question {id}"),
            choices: vec!["First".into(), "Second".into()],
            correct: 1,
            correct_feedback: "Correct".into(),
            incorrect_feedback: "Try again".into(),
            kind: ct_model::training::QuestionKind::SingleChoice,
            correct_choices: Vec::new(),
            weight: 1,
        })
        .into();
    p.training.hotspots = [8, 10, 12]
        .map(|id| Hotspot {
            id,
            label: format!("Saved hotspot {id}"),
            start: Time::from_millis(70_000),
            end: Time::from_millis(71_000),
            target: Time::from_millis(1000),
            rect: [0.125, 0.25, 0.5, 0.5],
        })
        .into();
    (p, group)
}
fn ids(p: &Project) -> (Vec<u64>, Vec<u64>) {
    (
        p.training.questions.iter().map(|q| q.id).collect(),
        p.training.hotspots.iter().map(|h| h.id).collect(),
    )
}
#[test]
fn training_order_moves_whole_records_relative_without_content_validation_and_refuses_identity_or_kind_errors()
 {
    let (mut original, _) = fixture();
    original.training.questions[0].time = Time(-7);
    original.training.questions[0].prompt = "raw\0question".into();
    original.training.questions[0].correct = 99;
    original.training.hotspots[0].rect = [-0.0, 2.0, -0.5, 0.0];
    let mut actual = original.clone();
    let mut expected = original.clone();
    expected.training.questions = vec![
        original.training.questions[2].clone(),
        original.training.questions[0].clone(),
        original.training.questions[1].clone(),
    ];
    move_relative(&mut actual, U64(11), U64(7), TrainingSide::Before).unwrap();
    assert_eq!(actual, expected);
    let bytes = serde_json::to_vec(&actual).unwrap();
    move_relative(&mut actual, U64(11), U64(7), TrainingSide::Before).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    expected.training.hotspots = vec![
        original.training.hotspots[1].clone(),
        original.training.hotspots[2].clone(),
        original.training.hotspots[0].clone(),
    ];
    move_relative(&mut actual, U64(8), U64(12), TrainingSide::After).unwrap();
    assert_eq!(actual, expected);
    assert_eq!(ids(&actual), (vec![11, 7, 9], vec![10, 12, 8]));
    assert_eq!(
        actual.training.hotspots[2].rect[0].to_bits(),
        (-0.0_f64).to_bits()
    );
    for (item, anchor) in [(0, 9), (7, 7), (999, 9), (7, 999), (7, 8)] {
        let mut bad = original.clone();
        assert!(move_relative(&mut bad, U64(item), U64(anchor), TrainingSide::Before).is_err());
        assert_eq!(bad, original);
    }
    for reason in 0..3 {
        let mut bad = original.clone();
        match reason {
            0 => bad.training.hotspots[0].id = 7,
            1 => bad.training.hotspots[1].id = 0,
            2 => bad.timeline.tracks[1].locked = true,
            _ => {}
        }
        let before = bad.clone();
        assert!(move_relative(&mut bad, U64(7), U64(9), TrainingSide::Before).is_err());
        assert_eq!(bad, before);
    }
}
fn op(item: u64, anchor: u64, side: TrainingSide) -> Edit {
    Edit::MoveTrainingItem {
        item: U64(item),
        anchor: U64(anchor),
        side,
    }
}
fn req(s: &Session, a: &EditorApp, seq: u64, operations: Vec<Edit>) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(seq),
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
fn training_order_actual_session_mixed_lists_one_undo_atomic_rollback_retired_item_anchor_and_root_locks()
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
    let mut s = Session::new(&app, "training-order-root-authority".into()).unwrap();
    let request = req(
        &s,
        &app,
        1,
        vec![
            op(11, 7, TrainingSide::Before),
            op(8, 12, TrainingSide::After),
        ],
    );
    let reply = s.dispatch(&mut app, &ctx, request.clone());
    let Outcome::Edited {
        changed: true,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("mixed record reorder")
    };
    assert_eq!(
        operations,
        &[
            EditResult::MoveTrainingItem {
                item: U64(11),
                anchor: U64(7),
                side: TrainingSide::Before
            },
            EditResult::MoveTrainingItem {
                item: U64(8),
                anchor: U64(12),
                side: TrainingSide::After
            }
        ]
    );
    let mut expected = original.clone();
    expected.training.questions = vec![
        original.training.questions[2].clone(),
        original.training.questions[0].clone(),
        original.training.questions[1].clone(),
    ];
    expected.training.hotspots = vec![
        original.training.hotspots[1].clone(),
        original.training.hotspots[2].clone(),
        original.training.hotspots[0].clone(),
    ];
    assert_eq!(app.root_project(), &expected);
    let changed_history = history(&app);
    assert_eq!(s.dispatch(&mut app, &ctx, request), reply);
    assert_eq!(history(&app), changed_history);
    let request = req(
        &s,
        &app,
        2,
        vec![
            op(11, 7, TrainingSide::Before),
            op(8, 12, TrainingSide::After),
        ],
    );
    assert!(matches!(
        s.dispatch(&mut app, &ctx, request).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), changed_history);
    let request = req(
        &s,
        &app,
        3,
        vec![
            op(9, 11, TrainingSide::Before),
            op(7, 8, TrainingSide::Before),
        ],
    );
    let failure = s.dispatch(&mut app, &ctx, request).result.unwrap_err();
    assert_eq!(
        (failure.code, failure.operation),
        (Code::InvalidEdit, Some(1))
    );
    assert_eq!(app.root_project(), &expected);
    assert_eq!(history(&app), changed_history);
    for (sequence, operations) in [
        (
            4,
            vec![
                Edit::RemoveTrainingHotspot { hotspot: U64(8) },
                op(8, 10, TrainingSide::Before),
            ],
        ),
        (
            5,
            vec![
                Edit::RemoveTrainingQuestion { question: U64(9) },
                op(11, 9, TrainingSide::Before),
            ],
        ),
    ] {
        let request = req(&s, &app, sequence, operations);
        let failure = s.dispatch(&mut app, &ctx, request).result.unwrap_err();
        assert_eq!(
            (failure.code, failure.operation),
            (Code::InvalidEdit, Some(1))
        );
        assert_eq!(app.root_project(), &expected);
        assert_eq!(history(&app), changed_history);
    }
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
    let request = req(&s, &app, 6, vec![op(11, 7, TrainingSide::Before)]);
    assert_eq!(
        s.dispatch(&mut app, &ctx, request).result.unwrap_err().code,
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
    let request = req(&s, &app, 7, vec![op(11, 7, TrainingSide::Before)]);
    assert_eq!(
        s.dispatch(&mut app, &ctx, request).result.unwrap_err().code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &child);
    assert_eq!(history(&app), child_history);
}
#[test]
fn training_order_all_move_noop_with_legacy_nan_does_not_create_history_or_rewrite_payload_bits() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (mut project, _) = fixture();
    let payload = 0x7ff8_0000_0000_1234_u64;
    project.training.hotspots[0].rect[0] = f64::from_bits(payload);
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project, None);
    let mut s = Session::new(&app, "training-order-legacy-noop-authority".into()).unwrap();
    let saved = serde_json::to_vec(app.root_project()).unwrap();
    let before = history(&app);
    let order = ids(app.root_project());
    for (sequence, operations) in [
        (1, vec![op(8, 10, TrainingSide::Before)]),
        (
            2,
            vec![
                op(8, 10, TrainingSide::After),
                op(8, 10, TrainingSide::Before),
            ],
        ),
    ] {
        let request = req(&s, &app, sequence, operations);
        assert!(matches!(
            s.dispatch(&mut app, &ctx, request).result,
            Ok(Outcome::Edited { changed: false, .. })
        ));
        assert_eq!(history(&app), before);
        assert_eq!(ids(app.root_project()), order);
        assert_eq!(
            app.root_project().training.hotspots[0].rect[0].to_bits(),
            payload
        );
        assert_eq!(serde_json::to_vec(app.root_project()).unwrap(), saved);
    }
}
