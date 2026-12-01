//! Explicit-ID training authoring through authenticated MCP and existing HTML delivery.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    DocumentRef, Edit, EditResult, I64, TrainingInspection, TrainingQuestionInput,
};
use ct_model::{
    FrameRate, Project,
    training::{Hotspot, Question},
};

fn setup(f: &mut Fixture) {
    f.app
        .edit("Generated existing lesson metadata", |project| {
            project.settings.canvas = [32, 24];
            project.settings.frame_rate = FrameRate::new(5, 1);
            project.training.pass_percent = 75;
            project.training.questions.push(Question {
                id: 11,
                time: Time::from_millis(100),
                prompt: "Retained question".into(),
                choices: vec!["One".into(), "Two".into()],
                correct: 0,
                correct_feedback: "Kept".into(),
                incorrect_feedback: "Again".into(),
                kind: ct_model::training::QuestionKind::SingleChoice,
                correct_choices: Vec::new(),
                weight: 1,
            });
            project.training.hotspots.push(Hotspot {
                id: 12,
                label: "Retained <hotspot>".into(),
                start: Time::from_millis(200),
                end: Time::from_millis(1800),
                target: Time::from_millis(300),
                rect: [0.125, 0.25, 0.25, 0.25],
            });
            Ok(())
        })
        .unwrap();
}
fn input(updated: bool) -> TrainingQuestionInput {
    TrainingQuestionInput {
        id: U64(71),
        time: I64((Time::from_millis(if updated { 750 } else { 500 })
            + Time(if updated { 11 } else { 7 }))
        .0),
        prompt: if updated {
            "Updated </template><script>x()</script> & Grüße"
        } else {
            "Literal <b>& \"x\"\nПривет"
        }
        .into(),
        choices: if updated {
            vec!["First".into(), "Second &".into(), "Third <&>".into()]
        } else {
            vec!["Wrong <&>".into(), "Richtig ✓".into()]
        },
        correct: if updated { 2 } else { 1 },
        correct_feedback: "Correct <literal>".into(),
        incorrect_feedback: "Try \"again\"".into(),
    }
}
fn saved(q: &TrainingQuestionInput) -> Question {
    Question {
        id: q.id.0,
        time: Time(q.time.0),
        prompt: q.prompt.clone(),
        choices: q.choices.clone(),
        correct: q.correct as usize,
        correct_feedback: q.correct_feedback.clone(),
        incorrect_feedback: q.incorrect_feedback.clone(),
        kind: ct_model::training::QuestionKind::SingleChoice,
        correct_choices: Vec::new(),
        weight: 1,
    }
}
fn with_client<T>(
    f: &mut Fixture,
    action: impl FnOnce(&mut Fixture, &mpsc::SyncSender<Vec<u8>>, &mpsc::Receiver<Vec<u8>>) -> T,
) -> T {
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
        answer(f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let result = action(f, &send, &replies);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    result
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn upsert(question: TrainingQuestionInput) -> Command {
    Command::EditBatch {
        operations: vec![Edit::UpsertTrainingQuestion { question }],
    }
}
fn edited(reply: &Reply, result: EditResult, changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("training authoring edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &vec![result]);
    document.clone()
}
fn training(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    document: &DocumentRef,
    q: &TrainingQuestionInput,
) -> TrainingInspection {
    let model = f.app.root_project().clone();
    let state = history(f);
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
        panic!("root training page expected");
    };
    assert_eq!(page.pass_percent, 75);
    assert_eq!((page.question_count, page.hotspot_count), (U64(2), U64(1)));
    let row = page.questions.iter().find(|row| row.id == q.id).unwrap();
    assert_eq!(row.index, U64(1));
    assert_eq!(row.time, q.time);
    assert_eq!(row.prompt.text, q.prompt);
    assert!(!row.prompt.truncated);
    assert_eq!(
        row.choices
            .iter()
            .map(|v| v.text.as_str())
            .collect::<Vec<_>>(),
        q.choices.iter().map(String::as_str).collect::<Vec<_>>()
    );
    assert!(row.choices.iter().all(|v| !v.truncated));
    assert_eq!(row.choice_count, U64(q.choices.len() as u64));
    assert!(!row.choices_truncated);
    assert_eq!(row.correct, U64(q.correct as u64));
    assert_eq!(row.correct_feedback.text, q.correct_feedback);
    assert_eq!(row.incorrect_feedback.text, q.incorrect_feedback);
    assert!(!row.correct_feedback.truncated && !row.incorrect_feedback.truncated);
    assert_eq!(f.app.root_project(), &model);
    assert_eq!(history(f), state);
    page
}

#[test]
fn actual_mcp_training_question_explicit_id_literal_update_remove_noop_retry_undo_save() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    setup(&mut f);
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(1500)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    with_client(&mut f, |f, send, replies| {
        let mut sequence = 1;
        let initial = fresh(f, send, replies, sequence);
        sequence += 1;
        let first = input(false);
        let create = next(
            &mut sequence,
            Some(&initial.document),
            upsert(first.clone()),
        );
        let document = edited(
            &exchange(f, send, replies, &create),
            EditResult::UpsertTrainingQuestion { question: U64(71) },
            true,
        );
        let mut added = before.clone();
        added.training.questions.push(saved(&first));
        assert_eq!(f.app.root_project(), &added);
        let page = training(f, send, replies, &mut sequence, &document, &first);
        let updated = input(true);
        let update = next(&mut sequence, Some(&page.document), upsert(updated.clone()));
        let reply = exchange(f, send, replies, &update);
        let document = edited(
            &reply,
            EditResult::UpsertTrainingQuestion { question: U64(71) },
            true,
        );
        let mut expected = added.clone();
        expected.training.questions[1] = saved(&updated);
        assert_eq!(
            f.app.root_project(),
            &expected,
            "explicit existing ID updates in place without touching hotspots/pass/other model"
        );
        let updated_history = history(f);
        assert_eq!(exchange(f, send, replies, &update), reply);
        let noop = next(&mut sequence, Some(&document), upsert(updated.clone()));
        edited(
            &exchange(f, send, replies, &noop),
            EditResult::UpsertTrainingQuestion { question: U64(71) },
            false,
        );
        assert_eq!(history(f), updated_history);
        let page = training(f, send, replies, &mut sequence, &document, &updated);
        let remove = next(
            &mut sequence,
            Some(&page.document),
            Command::EditBatch {
                operations: vec![Edit::RemoveTrainingQuestion { question: U64(71) }],
            },
        );
        let document = edited(
            &exchange(f, send, replies, &remove),
            EditResult::RemoveTrainingQuestion { question: U64(71) },
            true,
        );
        assert_eq!(f.app.root_project(), &before);
        let undo = next(&mut sequence, Some(&document), Command::Undo {});
        let Outcome::History {
            document,
            changed: true,
            ..
        } = exchange(f, send, replies, &undo).result.unwrap()
        else {
            panic!("Remove Undo expected");
        };
        assert_eq!(f.app.root_project(), &expected);
        let undo = next(&mut sequence, Some(&document), Command::Undo {});
        let Outcome::History {
            document,
            changed: true,
            ..
        } = exchange(f, send, replies, &undo).result.unwrap()
        else {
            panic!("update has its own Undo");
        };
        assert_eq!(f.app.root_project(), &added);
        let redo = next(&mut sequence, Some(&document), Command::Redo {});
        let Outcome::History {
            document,
            changed: true,
            ..
        } = exchange(f, send, replies, &redo).result.unwrap()
        else {
            panic!("update Redo expected");
        };
        assert_eq!(f.app.root_project(), &expected);
        let destination = f.path("authored-question.ctproj");
        crate::automation::grant_save(&mut f.app, destination.clone());
        let grants = next(&mut sequence, None, Command::Grants {});
        let Outcome::Grants {
            save: Some(grant), ..
        } = exchange(f, send, replies, &grants).result.unwrap()
        else {
            panic!("explicit owned save grant expected");
        };
        let save = next(&mut sequence, Some(&document), Command::SaveAs { grant });
        assert!(matches!(
            exchange(f, send, replies, &save).result,
            Ok(Outcome::Saved { .. })
        ));
        assert_eq!(Project::load(&destination).unwrap(), expected);
        assert!(!f.app.doc.is_dirty());
    });
    assert_eq!(
        f.app.root_project().training.hotspots,
        before.training.hotspots
    );
    assert_eq!(f.app.root_project().training.pass_percent, 75);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    f.close();
}

#[test]
fn actual_mcp_training_question_reaches_real_ten_frame_html_artifact() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    setup(&mut f);
    with_client(&mut f, |f, send, replies| {
        let mut sequence = 1;
        let initial = fresh(f, send, replies, sequence);
        sequence += 1;
        let q = input(true);
        let create = next(&mut sequence, Some(&initial.document), upsert(q.clone()));
        let document = edited(
            &exchange(f, send, replies, &create),
            EditResult::UpsertTrainingQuestion { question: U64(71) },
            true,
        );
        training(f, send, replies, &mut sequence, &document, &q);
    });
    let before = f.app.root_project().clone();
    let old_history = history(&f);
    let destination = f.path("authored-questions.zip");
    let mut options = crate::export_presets::ExportOptions {
        hardware: false,
        exact_size: Some([32, 24]),
        frame_rate: Some(FrameRate::new(5, 1)),
        chapters: false,
        captions: ct_engine::captions::CaptionExport::Off,
        ..Default::default()
    };
    options.customize();
    options.custom.audio = None;
    let job = crate::html_export::build_job(
        &before,
        &options,
        destination.clone(),
        "Generated questions",
        ct_i18n::Language::English,
    )
    .unwrap();
    crate::html_export::export_new_file(
        &before,
        &job,
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&destination).unwrap()).unwrap();
    let mut html = String::new();
    archive
        .by_name("index.html")
        .unwrap()
        .read_to_string(&mut html)
        .unwrap();
    assert!(html.contains("data-question-id=\"71\""));
    assert!(html.contains("Updated &lt;/template&gt;&lt;script&gt;x()&lt;/script&gt; &amp; Grüße"));
    assert!(html.contains("Third &lt;&amp;&gt;"));
    assert!(html.contains("data-pass-percent=\"75\""));
    assert!(!html.contains("<script>x()</script>"));
    assert!(archive.by_name("training.js").is_ok());
    let video = f.path("observed-authored-video.mp4");
    std::io::copy(
        &mut archive.by_name("video.mp4").unwrap(),
        &mut std::fs::File::create(&video).unwrap(),
    )
    .unwrap();
    drop(archive);
    let mut decoder = ct_media::VideoDecoder::open(&video, None).unwrap();
    let mut frames = 0;
    while let Some(frame) = decoder.next_frame().unwrap() {
        assert_eq!([frame.width, frame.height], [32, 24]);
        assert_eq!(frame.pts, Time::from_millis(frames * 200));
        frames += 1;
        assert!(frames <= 10);
    }
    assert_eq!(frames, 10);
    drop(decoder);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), old_history);
    f.close();
}
