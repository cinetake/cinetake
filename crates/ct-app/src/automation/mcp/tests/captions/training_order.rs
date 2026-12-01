//! Saved authoring-list order through actual MCP, independent of publication sorting.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    DocumentRef, Edit, EditResult, TrainingInspection, TrainingSide,
};
use ct_model::{
    Project,
    training::{Hotspot, Question},
};

fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn req(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn reorder() -> Command {
    Command::EditBatch {
        operations: vec![
            Edit::MoveTrainingItem {
                item: U64(13),
                anchor: U64(11),
                side: TrainingSide::Before,
            },
            Edit::MoveTrainingItem {
                item: U64(21),
                anchor: U64(23),
                side: TrainingSide::After,
            },
        ],
    }
}
fn edited(reply: &Reply, changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("training reorder expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(
        operations,
        &vec![
            EditResult::MoveTrainingItem {
                item: U64(13),
                anchor: U64(11),
                side: TrainingSide::Before
            },
            EditResult::MoveTrainingItem {
                item: U64(21),
                anchor: U64(23),
                side: TrainingSide::After
            }
        ]
    );
    document.clone()
}
fn page(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    document: &DocumentRef,
    moved: bool,
) -> TrainingInspection {
    let project = f.app.root_project().clone();
    let state = history(f);
    let request = req(
        sequence,
        Some(document),
        Command::InspectTraining {
            question_offset: U64(0),
            hotspot_offset: U64(0),
            limit: 16,
        },
    );
    let Outcome::TrainingInspection(page) = exchange(f, send, replies, &request).result.unwrap()
    else {
        panic!("saved training order page expected");
    };
    assert_eq!(
        (page.question_count, page.hotspot_count, page.pass_percent),
        (U64(3), U64(3), 75)
    );
    assert_eq!(
        page.questions.iter().map(|q| q.id).collect::<Vec<_>>(),
        if moved {
            vec![U64(13), U64(11), U64(12)]
        } else {
            vec![U64(11), U64(12), U64(13)]
        }
    );
    assert_eq!(
        page.hotspots.iter().map(|h| h.id).collect::<Vec<_>>(),
        if moved {
            vec![U64(22), U64(23), U64(21)]
        } else {
            vec![U64(21), U64(22), U64(23)]
        }
    );
    assert_eq!(
        page.questions.iter().map(|q| q.index).collect::<Vec<_>>(),
        vec![U64(0), U64(1), U64(2)]
    );
    assert_eq!(
        page.hotspots.iter().map(|h| h.index).collect::<Vec<_>>(),
        vec![U64(0), U64(1), U64(2)]
    );
    assert_eq!(f.app.root_project(), &project);
    assert_eq!(history(f), state);
    page
}

#[test]
fn actual_mcp_training_order_both_lists_ties_noop_retry_atomic_undo_and_save() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app
        .edit("Generated simultaneous training items", |project| {
            project.training.pass_percent = 75;
            for id in [11, 12, 13] {
                project.training.questions.push(Question {
                    id,
                    time: Time::from_millis(500),
                    prompt: format!("Question {id} <literal> & α"),
                    choices: vec!["First".into(), "Second".into()],
                    correct: 1,
                    correct_feedback: format!("Correct {id}"),
                    incorrect_feedback: format!("Again {id}"),
                    kind: ct_model::training::QuestionKind::SingleChoice,
                    correct_choices: Vec::new(),
                    weight: 1,
                });
            }
            for id in [21, 22, 23] {
                project.training.hotspots.push(Hotspot {
                    id,
                    label: format!("Hotspot {id} <literal>"),
                    start: Time::from_millis(500),
                    end: Time::from_millis(1500),
                    target: Time::from_millis(750),
                    rect: [0.125, 0.25, 0.5, 0.5],
                });
            }
            project
                .timeline
                .add_marker(Time::from_millis(300), "Retained marker");
            Ok(())
        })
        .unwrap();
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(1500)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    let mut expected = before.clone();
    expected.training.questions = vec![
        before.training.questions[2].clone(),
        before.training.questions[0].clone(),
        before.training.questions[1].clone(),
    ];
    expected.training.hotspots = vec![
        before.training.hotspots[1].clone(),
        before.training.hotspots[2].clone(),
        before.training.hotspots[0].clone(),
    ];
    let (pipe, token) = f.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    f.own_worker(thread::spawn(move || {
        let result = (|| -> io::Result<()> {
            let mut client = Client::connect(&pipe, &token)?;
            serve(
                Input {
                    lines: input,
                    current: Cursor::new(Vec::new()),
                },
                Output {
                    line: Vec::new(),
                    replies: output,
                },
                |request| client.exchange(request),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let mut sequence = 1;
    let initial = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let initial = page(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &initial.document,
        false,
    );
    let move_request = req(&mut sequence, Some(&initial.document), reorder());
    let wire = serde_json::to_value(&move_request).unwrap();
    assert_eq!(wire["command"]["operations"][0]["placement"], "before");
    assert!(wire["command"]["operations"][0].get("side").is_none());
    let move_reply = exchange(&mut f, &send, &replies, &move_request);
    let document = edited(&move_reply, true);
    assert_eq!(
        f.app.root_project(),
        &expected,
        "complete metadata differs only in saved list order"
    );
    let moved_history = history(&f);
    let noop = req(&mut sequence, Some(&document), reorder());
    edited(&exchange(&mut f, &send, &replies, &noop), false);
    assert_eq!(history(&f), moved_history);
    let moved = page(&mut f, &send, &replies, &mut sequence, &document, true);
    let undo = req(&mut sequence, Some(&moved.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one atomic two-list Undo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    let undone_history = history(&f);
    assert_eq!(
        exchange(&mut f, &send, &replies, &move_request),
        move_reply,
        "exact retry returns its old receipt without moving the restored lists"
    );
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), undone_history);
    let restored = page(&mut f, &send, &replies, &mut sequence, &document, false);
    let redo = req(&mut sequence, Some(&restored.document), Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("atomic reorder Redo expected");
    };
    assert_eq!(f.app.root_project(), &expected);
    page(&mut f, &send, &replies, &mut sequence, &document, true);
    let destination = f.path("training-order.ctproj");
    crate::automation::grant_save(&mut f.app, destination.clone());
    let grants = req(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        save: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &grants).result.unwrap()
    else {
        panic!("explicit owned save grant expected");
    };
    let save = req(&mut sequence, Some(&document), Command::SaveAs { grant });
    assert!(matches!(
        exchange(&mut f, &send, &replies, &save).result,
        Ok(Outcome::Saved { .. })
    ));
    assert_eq!(Project::load(&destination).unwrap(), expected);
    assert!(!f.app.doc.is_dirty());
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
