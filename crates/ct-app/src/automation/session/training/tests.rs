//! One bounded root-read/ownership case; no files, native work or learner state.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{Clip, ClipSource, Group, Project, Time, Timeline};
use serde_json::json;

fn request(
    session: &Session,
    app: &EditorApp,
    sequence: u64,
    question_offset: u64,
    hotspot_offset: u64,
    limit: u32,
) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::InspectTraining {
            question_offset: U64(question_offset),
            hotspot_offset: U64(hotspot_offset),
            limit,
        },
    }
}

fn page(reply: &Reply) -> &TrainingInspection {
    let Outcome::TrainingInspection(inspection) = reply.result.as_ref().unwrap() else {
        panic!("accepted root training page expected")
    };
    inspection
}

#[test]
fn inspect_training_raw_root_paging_escaped_budget_and_sticky_owner_are_read_only() {
    if crate::isolated_ui_test::run() {
        return;
    }
    assert!(
        Capabilities::default()
            .commands
            .iter()
            .any(|command| command == "inspect_training")
    );
    for value in [
        -0.0,
        f64::MAX,
        f64::MIN,
        f64::from_bits(1),
        -f64::from_bits(1),
        1.5,
    ] {
        let value = TrainingFloat::from_saved(value).unwrap();
        assert!(value.as_str().len() <= MAX_TRAINING_FLOAT_BYTES);
        let wire = serde_json::to_string(&value).unwrap();
        assert_eq!(serde_json::from_str::<TrainingFloat>(&wire).unwrap(), value);
    }
    for bad in [
        json!(0),
        json!(""),
        json!("NaN"),
        json!("inf"),
        json!("1.0"),
        json!("01"),
        json!("1e-300"),
        json!("0".repeat(MAX_TRAINING_FLOAT_BYTES + 1)),
    ] {
        assert!(
            serde_json::from_value::<TrainingFloat>(bad.clone()).is_err(),
            "{bad}"
        );
    }
    assert_eq!(rect([f64::NAN, 0.0, 1.0, 1.0]), TrainingRect::Invalid {});
    for bad in [
        json!({"state":"finite","value":["0","0","1"]}),
        json!({"state":"finite","value":["0","0","1","1"],"extra":0}),
        json!({"state":"invalid","value":["0","0","1","1"]}),
    ] {
        assert!(serde_json::from_value::<TrainingRect>(bad).is_err());
    }
    assert!(
        serde_json::from_value::<TrainingText>(json!({"text":"x","truncated":false,"extra":0}))
            .is_err()
    );
    assert_eq!(text("<b>literal</b>\"\\").text, "<b>literal</b>\"\\");
    for command in [
        json!({"command":"inspect_training","question_offset":"0","limit":1}),
        json!({"command":"inspect_training","hotspot_offset":"0","limit":1}),
        json!({"command":"inspect_training","question_offset":"0","hotspot_offset":"0"}),
        json!({"command":"inspect_training","question_offset":0,"hotspot_offset":"0","limit":1}),
        json!({"command":"inspect_training","question_offset":"01","hotspot_offset":"0","limit":1}),
        json!({"command":"inspect_training","question_offset":"0","hotspot_offset":"-1","limit":1}),
        json!({"command":"inspect_training","question_offset":"0","hotspot_offset":"0","limit":1,"path":"forbidden"}),
    ] {
        assert!(
            serde_json::from_value::<Command>(command.clone()).is_err(),
            "{command}"
        );
    }

    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    let mut child = Timeline::with_tracks(1);
    let child_clip = child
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
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    project.training.pass_percent = 255;
    let escaped = "\u{0001}".repeat(600);
    project.training.questions = (0..17)
        .map(|index| ct_model::training::Question {
            id: u64::MAX,
            time: Time(i64::MIN + index),
            prompt: if index == 0 {
                format!("{}x", "界".repeat(171))
            } else {
                escaped.clone()
            },
            choices: vec![escaped.clone(); 9],
            correct: usize::MAX,
            correct_feedback: escaped.clone(),
            incorrect_feedback: escaped.clone(),
            kind: ct_model::training::QuestionKind::SingleChoice,
            correct_choices: Vec::new(),
            weight: 1,
        })
        .collect();
    project.training.hotspots = (0..18)
        .map(|index| ct_model::training::Hotspot {
            id: 0,
            label: escaped.clone(),
            start: Time(i64::MAX - index),
            end: Time(i64::MIN + index),
            target: Time(-7),
            rect: if index == 1 {
                [0.0, f64::INFINITY, 1.0, 1.0]
            } else {
                [-0.0, 1.5, -1.0, f64::from_bits(1)]
            },
        })
        .collect();
    app.doc = Document::new(project, None);
    crate::ui::groups::open(&mut app, group);
    assert_eq!(app.doc.editor.path(), &[group]);
    app.doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = true);
    app.set_selection(vec![child_clip]);
    app.state.playhead = Time(19);
    app.state.timeline.range = Some((Time(5), Time(17)));
    let mut session = Session::new(&app, "training-root-read-test".into()).unwrap();
    app.reopen_live_edit(
        None,
        "Keep accepted-training read separate from human typing",
    );
    app.state.show_about = true;
    assert!(app.is_focused_scope_locked());
    assert!(mutation_ready(&app).is_err());
    let before = app.root_project().clone();
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let selection = app.state.selection.clone();
    let mut missing = request(&session, &app, 1, 0, 0, 16);
    missing.document = None;
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, missing)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let first = request(&session, &app, 2, 0, 0, 16);
    let initial = session.dispatch(&mut app, &ctx, first.clone());
    let info = page(&initial);
    assert_eq!(info.document.focus, vec![U64(group.0)]);
    assert_eq!(info.pass_percent, 255);
    assert_eq!(info.question_count, U64(17));
    assert_eq!(info.hotspot_count, U64(18));
    assert_eq!(info.questions.len(), 16);
    assert_eq!(info.hotspots.len(), 16);
    assert_eq!(info.next_question_offset, Some(U64(16)));
    assert_eq!(info.next_hotspot_offset, Some(U64(16)));
    let question = &info.questions[0];
    assert_eq!(question.id, U64(u64::MAX));
    assert_eq!(question.index, U64(0));
    assert_eq!(question.time, I64(i64::MIN));
    assert_eq!(question.prompt.text, "界".repeat(170));
    assert_eq!(question.prompt.text.len(), 510);
    assert!(question.prompt.truncated);
    assert_eq!(question.choices.len(), 8);
    assert_eq!(question.choice_count, U64(9));
    assert!(question.choices_truncated);
    assert_eq!(question.correct, U64(usize::MAX as u64));
    assert_eq!(
        info.questions[1].id, question.id,
        "duplicate saved IDs are not collapsed"
    );
    let hotspot = &info.hotspots[0];
    assert_eq!(
        (hotspot.start, hotspot.end, hotspot.target),
        (I64(i64::MAX), I64(i64::MIN), I64(-7))
    );
    let TrainingRect::Finite { value } = &hotspot.rect else {
        panic!("raw finite coordinates expected")
    };
    assert_eq!(value[0].as_str(), "-0");
    assert_eq!(value[1].as_str(), "1.5");
    assert_eq!(value[2].as_str(), "-1");
    assert_eq!(value[3].as_str(), f64::from_bits(1).to_string());
    assert_eq!(info.hotspots[1].rect, TrainingRect::Invalid {});

    // All16 questions now have the worst six-byte JSON escaping for every
    // retained512-byte prompt/feedback/choice, plus16 worst-case hotspot labels.
    let budget = request(&session, &app, 3, 1, 0, 16);
    let budget = session.dispatch(&mut app, &ctx, budget);
    assert_eq!(page(&budget).questions.len(), 16);
    assert_eq!(page(&budget).hotspots.len(), 16);
    let wire = encode_reply(&budget).unwrap();
    assert!(
        wire.len() > 500_000 && wire.len() < MAX_REPLY_BYTES,
        "escaped size={}",
        wire.len()
    );
    assert_eq!(serde_json::from_slice::<Reply>(&wire).unwrap(), budget);
    assert_eq!(
        serde_json::to_value(&budget).unwrap()["result"]["Ok"]["kind"],
        "training_inspection"
    );
    for row in &page(&budget).questions {
        for text in std::iter::once(&row.prompt)
            .chain(&row.choices)
            .chain([&row.correct_feedback, &row.incorrect_feedback])
        {
            assert_eq!(text.text.len(), MAX_TRAINING_TEXT_BYTES);
            assert!(text.truncated);
        }
    }
    let tail = request(&session, &app, 4, 16, 17, 16);
    let tail = session.dispatch(&mut app, &ctx, tail);
    assert_eq!(page(&tail).questions[0].index, U64(16));
    assert_eq!(page(&tail).hotspots[0].index, U64(17));
    assert_eq!(page(&tail).questions.len(), 1);
    assert_eq!(page(&tail).hotspots.len(), 1);
    assert_eq!(
        (
            page(&tail).next_question_offset,
            page(&tail).next_hotspot_offset
        ),
        (None, None)
    );
    let empty = request(&session, &app, 5, u64::MAX, u64::MAX, 16);
    let empty = session.dispatch(&mut app, &ctx, empty);
    assert!(page(&empty).questions.is_empty() && page(&empty).hotspots.is_empty());
    assert_eq!(
        (
            page(&empty).next_question_offset,
            page(&empty).next_hotspot_offset
        ),
        (None, None)
    );
    let independent = request(&session, &app, 6, 0, u64::MAX, 1);
    let independent = session.dispatch(&mut app, &ctx, independent);
    assert_eq!(page(&independent).questions.len(), 1);
    assert!(page(&independent).hotspots.is_empty());
    assert_eq!(page(&independent).next_question_offset, Some(U64(1)));
    for (sequence, limit) in [(7, 0), (8, 17)] {
        let invalid = request(&session, &app, sequence, 0, 0, limit);
        assert_eq!(
            session
                .dispatch(&mut app, &ctx, invalid)
                .result
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    let mut stale = request(&session, &app, 9, 0, 0, 1);
    stale.document.as_mut().unwrap().focus.clear();
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(
        session.dispatch(&mut app, &ctx, first),
        initial,
        "exact retry retains its original bounded root page"
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty()
        ),
        history
    );
    assert_eq!(app.state.selection, selection);
    assert_eq!(app.state.playhead, Time(19));
    assert_eq!(app.state.timeline.range, Some((Time(5), Time(17))));
    assert!(
        app.has_open_live_edit(),
        "read must not finish human typing"
    );
    assert!(app.state.show_about);

    app.finish_live_edit();
    app.state.show_about = false;
    let replacement = app.doc.editor.clone();
    let old = std::mem::replace(&mut app.doc.editor, replacement);
    assert!(!session.observe(&app));
    app.doc.editor = old;
    let refused = request(&session, &app, 10, 0, 0, 1);
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, refused)
            .result
            .unwrap_err()
            .code,
        Code::Revoked
    );
    assert_eq!(
        app.root_project(),
        &before,
        "returning old numeric history cannot revive read authority"
    );
}
