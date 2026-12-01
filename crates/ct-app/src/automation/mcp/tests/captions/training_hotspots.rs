//! Explicit hotspot identities/PPM geometry through MCP and real HTML delivery.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    DocumentRef, Edit, EditResult, I64, TrainingHotspotInput, TrainingInspection, TrainingRect,
};
use ct_model::{
    FrameRate, Project,
    training::{Hotspot, Question},
};

fn lesson(f: &mut Fixture) {
    f.app
        .edit("Generated lesson with retained training", |project| {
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
                label: "Retained hotspot".into(),
                start: Time::from_millis(100),
                end: Time::from_millis(200),
                target: Time::ZERO,
                rect: [0.0, 0.0, 0.125, 0.125],
            });
            Ok(())
        })
        .unwrap();
}
fn input(updated: bool) -> TrainingHotspotInput {
    TrainingHotspotInput {
        id: U64(91),
        label: if updated {
            "Updated <jump> & Grüße"
        } else {
            "Literal <jump> & \"x\"\nПривет"
        }
        .into(),
        start: I64(Time::from_millis(if updated { 500 } else { 250 }).0),
        end: I64(Time::from_millis(if updated { 1750 } else { 1500 }).0),
        target: I64(Time::from_millis(if updated { 1500 } else { 500 }).0),
        rect_ppm: if updated {
            [U64(250_000), U64(125_000), U64(500_000), U64(250_000)]
        } else {
            [U64(125_000), U64(250_000), U64(500_000), U64(500_000)]
        },
    }
}
fn model(value: &TrainingHotspotInput, updated: bool) -> Hotspot {
    Hotspot {
        id: value.id.0,
        label: value.label.clone(),
        start: Time(value.start.0),
        end: Time(value.end.0),
        target: Time(value.target.0),
        rect: if updated {
            [0.25, 0.125, 0.5, 0.25]
        } else {
            [0.125, 0.25, 0.5, 0.5]
        },
    }
}
fn client<T>(
    f: &mut Fixture,
    run: impl FnOnce(&mut Fixture, &mpsc::SyncSender<Vec<u8>>, &mpsc::Receiver<Vec<u8>>) -> T,
) -> T {
    let (pipe, token) = f.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    f.own_worker(thread::spawn(move || {
        let result = (|| -> io::Result<()> {
            let mut connection = Client::connect(&pipe, &token)?;
            serve(
                Input {
                    lines: input,
                    current: Cursor::new(Vec::new()),
                },
                Output {
                    line: Vec::new(),
                    replies: output,
                },
                |request| connection.exchange(request),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let result = run(f, &send, &replies);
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
fn req(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn upsert(hotspot: TrainingHotspotInput) -> Command {
    Command::EditBatch {
        operations: vec![Edit::UpsertTrainingHotspot { hotspot }],
    }
}
fn changed(reply: &Reply, result: EditResult, changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("hotspot edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &vec![result]);
    document.clone()
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    document: &DocumentRef,
    value: &TrainingHotspotInput,
) -> TrainingInspection {
    let before = f.app.root_project().clone();
    let old_history = history(f);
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
        panic!("root training page expected");
    };
    assert_eq!(page.pass_percent, 75);
    assert_eq!((page.question_count, page.hotspot_count), (U64(1), U64(2)));
    let row = page.hotspots.iter().find(|row| row.id == value.id).unwrap();
    assert_eq!(row.index, U64(1));
    assert_eq!(row.label.text, value.label);
    assert!(!row.label.truncated);
    assert_eq!(
        (row.start, row.end, row.target),
        (value.start, value.end, value.target)
    );
    let TrainingRect::Finite { value: rect } = &row.rect else {
        panic!("saved finite hotspot rect expected");
    };
    assert_eq!(
        rect.each_ref().map(|v| v.as_str()),
        if value.start == I64(Time::from_millis(500).0) {
            ["0.25", "0.125", "0.5", "0.25"]
        } else {
            ["0.125", "0.25", "0.5", "0.5"]
        }
    );
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(f), old_history);
    page
}

#[test]
fn actual_mcp_training_hotspot_explicit_id_dyadic_rect_update_remove_retry_undo_save() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    lesson(&mut f);
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(1500)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    client(&mut f, |f, send, replies| {
        let mut sequence = 1;
        let initial = fresh(f, send, replies, sequence);
        sequence += 1;
        let first = input(false);
        let create = req(
            &mut sequence,
            Some(&initial.document),
            upsert(first.clone()),
        );
        let document = changed(
            &exchange(f, send, replies, &create),
            EditResult::UpsertTrainingHotspot { hotspot: U64(91) },
            true,
        );
        let mut added = before.clone();
        added.training.hotspots.push(model(&first, false));
        assert_eq!(f.app.root_project(), &added);
        let page = inspect(f, send, replies, &mut sequence, &document, &first);
        let updated = input(true);
        let update = req(&mut sequence, Some(&page.document), upsert(updated.clone()));
        let reply = exchange(f, send, replies, &update);
        let document = changed(
            &reply,
            EditResult::UpsertTrainingHotspot { hotspot: U64(91) },
            true,
        );
        let mut expected = added.clone();
        expected.training.hotspots[1] = model(&updated, true);
        assert_eq!(
            f.app.root_project(),
            &expected,
            "update replaces exactly the explicit hotspot in place"
        );
        let updated_history = history(f);
        assert_eq!(exchange(f, send, replies, &update), reply);
        let noop = req(&mut sequence, Some(&document), upsert(updated.clone()));
        changed(
            &exchange(f, send, replies, &noop),
            EditResult::UpsertTrainingHotspot { hotspot: U64(91) },
            false,
        );
        assert_eq!(history(f), updated_history);
        let page = inspect(f, send, replies, &mut sequence, &document, &updated);
        let remove = req(
            &mut sequence,
            Some(&page.document),
            Command::EditBatch {
                operations: vec![Edit::RemoveTrainingHotspot { hotspot: U64(91) }],
            },
        );
        let document = changed(
            &exchange(f, send, replies, &remove),
            EditResult::RemoveTrainingHotspot { hotspot: U64(91) },
            true,
        );
        assert_eq!(f.app.root_project(), &before);
        let undo = req(&mut sequence, Some(&document), Command::Undo {});
        let Outcome::History {
            document,
            changed: true,
            ..
        } = exchange(f, send, replies, &undo).result.unwrap()
        else {
            panic!("Remove Undo expected");
        };
        assert_eq!(f.app.root_project(), &expected);
        let undo = req(&mut sequence, Some(&document), Command::Undo {});
        let Outcome::History {
            document,
            changed: true,
            ..
        } = exchange(f, send, replies, &undo).result.unwrap()
        else {
            panic!("update Undo expected");
        };
        assert_eq!(f.app.root_project(), &added);
        let redo = req(&mut sequence, Some(&document), Command::Redo {});
        let Outcome::History {
            document,
            changed: true,
            ..
        } = exchange(f, send, replies, &redo).result.unwrap()
        else {
            panic!("update Redo expected");
        };
        assert_eq!(f.app.root_project(), &expected);
        let destination = f.path("authored-hotspot.ctproj");
        crate::automation::grant_save(&mut f.app, destination.clone());
        let grants = req(&mut sequence, None, Command::Grants {});
        let Outcome::Grants {
            save: Some(grant), ..
        } = exchange(f, send, replies, &grants).result.unwrap()
        else {
            panic!("explicit owned save grant expected");
        };
        let save = req(&mut sequence, Some(&document), Command::SaveAs { grant });
        assert!(matches!(
            exchange(f, send, replies, &save).result,
            Ok(Outcome::Saved { .. })
        ));
        assert_eq!(Project::load(&destination).unwrap(), expected);
        assert!(!f.app.doc.is_dirty());
    });
    assert_eq!(
        f.app.root_project().training.questions,
        before.training.questions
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
fn actual_mcp_training_hotspot_reaches_real_ten_frame_html_geometry_and_target() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    lesson(&mut f);
    client(&mut f, |f, send, replies| {
        let mut sequence = 1;
        let initial = fresh(f, send, replies, sequence);
        sequence += 1;
        let value = input(true);
        let create = req(
            &mut sequence,
            Some(&initial.document),
            upsert(value.clone()),
        );
        let document = changed(
            &exchange(f, send, replies, &create),
            EditResult::UpsertTrainingHotspot { hotspot: U64(91) },
            true,
        );
        inspect(f, send, replies, &mut sequence, &document, &value);
    });
    let before = f.app.root_project().clone();
    let old_history = history(&f);
    let destination = f.path("authored-hotspots.zip");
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
        "Generated hotspot",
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
    assert!(html.contains("data-hotspot-id=\"91\" data-hotspot-start=\"0.5\" data-hotspot-end=\"1.75\" data-hotspot-target=\"1.5\" data-x=\"0.25\" data-y=\"0.125\" data-width=\"0.5\" data-height=\"0.25\">Updated &lt;jump&gt; &amp; Grüße</button>"));
    assert!(!html.contains("Updated <jump>"));
    assert!(html.contains("data-hotspot-link=\"91\""));
    assert!(html.contains("data-pass-percent=\"75\""));
    let video = f.path("observed-hotspot-video.mp4");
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
