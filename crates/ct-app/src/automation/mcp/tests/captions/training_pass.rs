//! One authenticated MCP threshold edit of accepted saved training metadata.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, Inspection, TrainingInspection};
use ct_model::training::{Hotspot, Question};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
) -> Reply {
    send.send(lines(&[call(100, req)])).unwrap();
    typed(&answer(f, replies))
}

fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> Inspection {
    let req = next(
        sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(page) = exchange(f, send, replies, &req).result.unwrap() else {
        panic!("fresh training edit reference expected")
    };
    page
}

fn training(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    document: &DocumentRef,
) -> TrainingInspection {
    let req = next(
        sequence,
        Some(document),
        Command::InspectTraining {
            question_offset: U64(0),
            hotspot_offset: U64(0),
            limit: 16,
        },
    );
    let Outcome::TrainingInspection(page) = exchange(f, send, replies, &req).result.unwrap() else {
        panic!("saved root training page expected")
    };
    page
}

fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}

fn threshold(percent: u8) -> Command {
    Command::EditBatch {
        operations: vec![Edit::SetTrainingPassPercent { percent }],
    }
}

#[test]
fn actual_mcp_training_threshold_strict_integer_retry_undo_and_saved_metadata() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app
        .edit("Accepted generated training", |project| {
            project.training.questions.push(Question {
                id: 1,
                time: Time::from_millis(400) + Time(3),
                prompt: "Literal <threshold> & \"question\"".into(),
                choices: vec!["First".into(), "Second".into()],
                correct: 1,
                correct_feedback: "Correct <literal>".into(),
                incorrect_feedback: "Try again".into(),
                kind: ct_model::training::QuestionKind::SingleChoice,
                correct_choices: Vec::new(),
                weight: 1,
            });
            project.training.hotspots.push(Hotspot {
                id: 2,
                label: "Literal <jump>".into(),
                start: Time::from_millis(1000),
                end: Time::from_millis(1500),
                target: Time::from_millis(1800) + Time(7),
                rect: [0.125, 0.25, 0.5, 0.5],
            });
            project
                .training
                .validate_for_duration(Time::from_millis(2000))
                .unwrap();
            Ok(())
        })
        .unwrap();
    let accepted = f.path("accepted-training.ctproj");
    f.app.doc.save_as_new(&accepted).unwrap();
    let before = f.app.root_project().clone();
    assert_eq!(before.training.pass_percent, 80);
    assert_eq!(
        crate::document::Document::open(&accepted)
            .unwrap()
            .root_project(),
        &before
    );
    let before_history = history(&f);
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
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
                |req| client.exchange(req),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let tools = answer(&mut f, &replies);
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 1);
    let edit_schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    assert!(
        edit_schema["properties"]["edit"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("set_training_pass_percent"))
    );
    let rule = edit_schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["edit"]["const"] == "set_training_pass_percent")
        .unwrap();
    assert_eq!(rule["then"]["required"], json!(["edit", "percent"]));
    assert_eq!(rule["then"]["additionalProperties"], false);
    assert_eq!(
        rule["then"]["properties"]["percent"],
        json!({"type":"integer","minimum":0,"maximum":100})
    );
    let mut sequence = 1;
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    let initial_training = training(&mut f, &send, &replies, &mut sequence, &initial.document);
    assert_eq!(initial_training.pass_percent, 80);
    assert_eq!(initial_training.question_count, U64(1));
    assert_eq!(initial_training.hotspot_count, U64(1));
    let mut probe = request(sequence);
    probe.document = Some(initial.document.clone());
    probe.command = threshold(75);
    for edit in [
        json!({"edit":"set_training_pass_percent"}),
        json!({"edit":"set_training_pass_percent","percent":"75"}),
        json!({"edit":"set_training_pass_percent","percent":75.0}),
        json!({"edit":"set_training_pass_percent","percent":75,"extra":false}),
    ] {
        let mut raw = call(101, &probe);
        raw["params"]["arguments"]["command"]["operations"][0] = edit;
        send.send(lines(&[raw])).unwrap();
        assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
        assert_eq!(f.app.root_project(), &before);
        assert_eq!(history(&f), before_history);
    }
    let change = next(&mut sequence, Some(&initial.document), threshold(75));
    let changed = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
        ..
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one accepted training threshold edit expected")
    };
    assert_eq!(
        operations,
        &vec![EditResult::SetTrainingPassPercent { percent: 75 }]
    );
    let document = document.clone();
    let mut expected = before.clone();
    expected.training.pass_percent = 75;
    assert_eq!(f.app.root_project(), &expected, "only pass_percent changes");
    let changed_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), changed);
    assert_eq!(history(&f), changed_history);
    let noop = next(&mut sequence, Some(&document), threshold(75));
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), changed_history);
    let page = training(&mut f, &send, &replies, &mut sequence, &document);
    let mut expected_page = initial_training;
    expected_page.document = document;
    expected_page.pass_percent = 75;
    assert_eq!(page, expected_page, "the same raw metadata now exposes75");
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), changed_history);
    let undo = next(&mut sequence, Some(&page.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one threshold Undo expected")
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("updated-training.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
