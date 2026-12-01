//! One authenticated MCP read of accepted saved layout/training, without authoring.
use super::*;
use crate::automation::protocol::{
    ClipLayoutInfo, DocumentRef, I64, Inspection, LayoutRole, TrainingInspection,
};
use ct_model::{
    Clip, ClipId, ClipSource, Easing, Group, MediaId, Timeline,
    timed_layout::{
        Channels, Guard, Options, Preset, Recipe, Role as SavedRole, Segment, Sequence,
    },
    training::{Hotspot, Question},
};

fn recipe(clip: &Clip, role: SavedRole) -> Recipe {
    let segments = match role {
        SavedRole::Screen => vec![
            Segment {
                start: Time::ZERO,
                preset: Preset::ScreenOnly,
                transition: Time::ZERO,
                easing: Easing::Hold,
            },
            Segment {
                start: Time::from_millis(500),
                preset: Preset::PictureInPicture,
                transition: Time::from_millis(100),
                easing: Easing::Linear,
            },
        ],
        SavedRole::Camera => vec![Segment {
            start: Time::ZERO,
            preset: Preset::CameraOnly,
            transition: Time::ZERO,
            easing: Easing::Hold,
        }],
    };
    let value = Recipe {
        role,
        sequence: Sequence {
            duration: Time::from_millis(1000),
            segments,
            options: Options::default(),
        },
        local_start: Time::from_millis(250) + Time(7),
        baseline: Channels::capture(clip),
        expected: Channels::capture(clip),
        guard: Guard::capture(clip, [1920, 1080], [1280, 720]).unwrap(),
    };
    value.validate().unwrap();
    value
}

fn generated(f: &mut Fixture) -> (ClipId, ClipId) {
    let mut group_id = None;
    f.app.doc.editor.apply_untracked(|project| {
        // Accepted saved metadata only: a Guard observes a saved binding. No media
        // table/path, Ready status, renderer or import permission is invented here.
        let first = &mut project.timeline.tracks[0].clips[0];
        first.source = ClipSource::Media {
            media: MediaId(71),
            video_stream: Some(2),
            audio_stream: None,
        };
        first.source_len = Some(first.duration);
        first.timed_layout = Some(recipe(first, SavedRole::Screen));
        let mut child = Timeline::with_tracks(1);
        let mut camera = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Media {
                media: MediaId(72),
                video_stream: Some(4),
                audio_stream: None,
            },
            Time::ZERO,
            Some(Time::from_millis(2000)),
        );
        camera.timed_layout = Some(recipe(&camera, SavedRole::Camera));
        child.insert_clip(0, camera).unwrap();
        project.timeline.add_track(1);
        group_id = Some(
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::from_millis(3000),
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(Group::new(child))),
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
                    ),
                )
                .unwrap(),
        );
        project.timeline.tracks[1].locked = true;
        let training = &mut project.training;
        training.pass_percent = 75;
        let id = training.next_id().unwrap();
        training.questions.push(Question {
            id,
            time: Time::from_millis(400) + Time(3),
            prompt: "Literal <q> & \"quoted\"\ntext".into(),
            choices: vec!["First".into(), "Second".into()],
            correct: 1,
            correct_feedback: "Correct <literal>".into(),
            incorrect_feedback: "Try \"again\"".into(),
            kind: ct_model::training::QuestionKind::SingleChoice,
            correct_choices: Vec::new(),
            weight: 1,
        });
        let id = training.next_id().unwrap();
        training.questions.push(Question {
            id,
            time: Time::from_millis(1300) + Time(7),
            prompt: format!("{}猫", "é".repeat(256)),
            choices: std::iter::once("😀".repeat(129))
                .chain((1..8).map(|n| format!("Choice{n}")))
                .collect(),
            correct: 7,
            correct_feedback: "Done".into(),
            incorrect_feedback: "Again".into(),
            kind: ct_model::training::QuestionKind::SingleChoice,
            correct_choices: Vec::new(),
            weight: 1,
        });
        let id = training.next_id().unwrap();
        training.hotspots.push(Hotspot {
            id,
            label: "Literal <jump>".into(),
            start: Time::from_millis(1000),
            end: Time::from_millis(1500),
            target: Time::from_millis(1800),
            rect: [-0.0, 0.125, 0.25, 0.5],
        });
        let id = training.next_id().unwrap();
        training.hotspots.push(Hotspot {
            id,
            label: "界".repeat(171),
            start: Time::from_millis(2000),
            end: Time::from_millis(2500),
            target: Time::from_millis(500),
            rect: [0.25, 0.5, 0.5, 0.25],
        });
        training
            .validate_for_duration(Time::from_millis(5000))
            .unwrap();
    });
    let group = group_id.unwrap();
    let ClipSource::Group(child) = &f.app.root_project().timeline.clip(group).unwrap().source
    else {
        panic!()
    };
    let camera = child.timeline.tracks[0].clips[0].id;
    let saved = f.path("accepted-workflow-metadata.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        f.app.root_project()
    );
    (group, camera)
}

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
    let project = f.app.root_project().clone();
    let owner = f.app.doc.editor.owner();
    let history = (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    );
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
        f.app.doc.editor.path().to_vec(),
    );
    let operations = (
        f.app.has_open_live_edit(),
        f.app.automation.is_busy(),
        f.app.transcription_review.is_busy(),
    );
    let rects: Vec<_> = f
        .app
        .root_project()
        .training
        .hotspots
        .iter()
        .map(|h| h.rect.map(f64::to_bits))
        .collect();
    send.send(lines(&[call(100, req)])).unwrap();
    let reply = typed(&answer(f, replies));
    assert_eq!(f.app.root_project(), &project);
    assert_eq!(f.app.doc.editor.owner(), owner);
    assert_eq!(
        (
            f.app.doc.editor.revision(),
            f.app.doc.editor.undo_id(),
            f.app.doc.editor.redo_id(),
            f.app.doc.is_dirty()
        ),
        history
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range,
            f.app.doc.editor.path().to_vec()
        ),
        ui
    );
    assert_eq!(
        (
            f.app.has_open_live_edit(),
            f.app.automation.is_busy(),
            f.app.transcription_review.is_busy()
        ),
        operations
    );
    assert_eq!(
        f.app
            .root_project()
            .training
            .hotspots
            .iter()
            .map(|h| h.rect.map(f64::to_bits))
            .collect::<Vec<_>>(),
        rects
    );
    reply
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
        panic!("ordinary layout inspection expected")
    };
    page
}

fn training(reply: &Reply) -> &TrainingInspection {
    let Outcome::TrainingInspection(page) = reply.result.as_ref().unwrap() else {
        panic!("root training page expected")
    };
    page
}

fn page(question: u64, hotspot: u64) -> Command {
    Command::InspectTraining {
        question_offset: U64(question),
        hotspot_offset: U64(hotspot),
        limit: 1,
    }
}

#[test]
fn actual_mcp_saved_layout_training_pages_focus_busy_retry_owner_and_history_readonly() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let root_clip = f.clip;
    let (group, camera) = generated(&mut f);
    let accepted = f.app.root_project().clone();
    f.app.set_selection(vec![root_clip]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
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
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"];
    assert!(
        schema["properties"]["command"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("inspect_training"))
    );
    assert_eq!(schema["properties"]["limit"]["maximum"], protocol::MAX_PAGE);
    let rule = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["command"]["const"] == "inspect_training")
        .unwrap();
    assert_eq!(
        rule["then"]["required"],
        json!(["command", "question_offset", "hotspot_offset", "limit"])
    );
    assert_eq!(rule["then"]["additionalProperties"], false);
    assert_eq!(rule["then"]["properties"]["limit"]["maximum"], 16);
    let mut sequence = 1;
    let root = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(
        root.clips
            .iter()
            .find(|row| row.id == U64(root_clip.0))
            .unwrap()
            .timed_layout,
        Some(ClipLayoutInfo::Recipe {
            role: LayoutRole::Screen,
            local_start: I64((Time::from_millis(250) + Time(7)).ticks()),
            duration: I64(Time::from_millis(1000).ticks()),
            segment_count: U64(2)
        })
    );
    assert_eq!(
        root.clips
            .iter()
            .find(|row| row.id == U64(group.0))
            .unwrap()
            .timed_layout,
        Some(ClipLayoutInfo::None {})
    );
    let mut malformed = request(sequence);
    malformed.document = Some(root.document.clone());
    malformed.command = page(0, 0);
    let mut raw = call(101, &malformed);
    assert!(
        raw["params"]["arguments"]["command"]
            .as_object_mut()
            .unwrap()
            .remove("hotspot_offset")
            .is_some()
    );
    send.send(lines(&[raw])).unwrap();
    assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
    let first_req = next(&mut sequence, Some(&root.document), page(0, 0));
    let first = exchange(&mut f, &send, &replies, &first_req);
    let first_page = training(&first);
    assert_eq!(
        (
            first_page.pass_percent,
            first_page.question_count,
            first_page.hotspot_count
        ),
        (75, U64(2), U64(2))
    );
    assert_eq!(
        (first_page.questions.len(), first_page.hotspots.len()),
        (1, 1)
    );
    assert_eq!(
        (
            first_page.next_question_offset,
            first_page.next_hotspot_offset
        ),
        (Some(U64(1)), Some(U64(1)))
    );
    let question = &first_page.questions[0];
    assert_eq!(
        (question.id, question.index, question.time),
        (
            U64(1),
            U64(0),
            I64((Time::from_millis(400) + Time(3)).ticks())
        )
    );
    assert_eq!(question.prompt.text, "Literal <q> & \"quoted\"\ntext");
    assert!(!question.prompt.truncated);
    assert_eq!(
        (
            question.choice_count,
            question.correct,
            question.choices_truncated
        ),
        (U64(2), U64(1), false)
    );
    assert_eq!(question.correct_feedback.text, "Correct <literal>");
    assert_eq!(
        serde_json::to_value(&first_page.hotspots[0].rect).unwrap(),
        json!({"state":"finite","value":["-0","0.125","0.25","0.5"]})
    );
    assert_eq!(exchange(&mut f, &send, &replies, &first_req), first);
    let second_req = next(&mut sequence, Some(&first_page.document), page(1, 1));
    let second = exchange(&mut f, &send, &replies, &second_req);
    let second_page = training(&second);
    assert_eq!(
        (
            second_page.next_question_offset,
            second_page.next_hotspot_offset
        ),
        (None, None)
    );
    assert_eq!(second_page.questions[0].prompt.text, "é".repeat(256));
    assert!(second_page.questions[0].prompt.truncated);
    assert_eq!(second_page.questions[0].choices[0].text, "😀".repeat(128));
    assert!(second_page.questions[0].choices[0].truncated);
    assert_eq!(
        (
            second_page.questions[0].choice_count,
            second_page.questions[0].choices.len(),
            second_page.questions[0].choices_truncated
        ),
        (U64(8), 8, false)
    );
    assert_eq!(second_page.hotspots[0].label.text, "界".repeat(170));
    assert!(second_page.hotspots[0].label.truncated);
    // Normal local view navigation is outside the read; it keeps model/history,
    // while the following pure reads report the resulting locked current focus.
    crate::ui::groups::open(&mut f.app, group);
    assert_eq!(f.app.doc.editor.path(), &[group]);
    let undo = f.app.doc.editor.undo_id();
    f.app.reopen_live_edit(
        undo,
        "Generated held operation must stay open during readonly metadata",
    );
    let child = inspect(&mut f, &send, &replies, &mut sequence);
    assert!(child.scope_locked && child.busy);
    assert_eq!(child.document.focus, vec![U64(group.0)]);
    assert_eq!(child.clips[0].id, U64(camera.0));
    assert_eq!(
        child.clips[0].timed_layout,
        Some(ClipLayoutInfo::Recipe {
            role: LayoutRole::Camera,
            local_start: I64((Time::from_millis(250) + Time(7)).ticks()),
            duration: I64(Time::from_millis(1000).ticks()),
            segment_count: U64(1),
        })
    );
    let stale = next(&mut sequence, Some(&root.document), page(0, 0));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let current_req = next(&mut sequence, Some(&child.document), page(0, 0));
    let current = exchange(&mut f, &send, &replies, &current_req);
    assert_eq!(training(&current).document.focus, vec![U64(group.0)]);
    assert_eq!(
        training(&current).questions,
        first_page.questions,
        "training stays Root-time even in child focus"
    );
    assert_eq!(training(&current).hotspots, first_page.hotspots);
    assert_eq!(
        exchange(&mut f, &send, &replies, &first_req),
        first,
        "retry retains the old Root receipt without re-reading current focus"
    );
    let empty = next(
        &mut sequence,
        Some(&child.document),
        page(u64::MAX, u64::MAX),
    );
    let empty = exchange(&mut f, &send, &replies, &empty);
    assert!(training(&empty).questions.is_empty() && training(&empty).hotspots.is_empty());
    assert_eq!(
        (
            training(&empty).next_question_offset,
            training(&empty).next_hotspot_offset
        ),
        (None, None)
    );
    assert!(f.app.has_open_live_edit());
    assert_eq!(f.app.root_project(), &accepted);
    f.app.finish_live_edit(); // Explicit fixture teardown, never a read side effect.
    let project = f.app.root_project().clone();
    let counters = (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
    );
    let owner = f.app.doc.editor.owner();
    let replacement = f.app.doc.editor.clone();
    f.app.doc.editor = replacement;
    assert_ne!(f.app.doc.editor.owner(), owner);
    assert_eq!(
        (
            f.app.doc.editor.revision(),
            f.app.doc.editor.undo_id(),
            f.app.doc.editor.redo_id()
        ),
        counters
    );
    // Even identical public counters and an old cached read do not revive approval
    // after a true editor-owner replacement. The actual pipe closes before replay.
    send.send(lines(&[call(100, &first_req)])).unwrap();
    let refused = answer(&mut f, &replies);
    assert_eq!(refused["result"]["isError"], true);
    assert!(refused["result"].get("structuredContent").is_none());
    assert!(!f.app.automation.view().enabled);
    assert_eq!(f.app.root_project(), &project);
    assert_eq!(
        (
            f.app.doc.editor.revision(),
            f.app.doc.editor.undo_id(),
            f.app.doc.editor.redo_id()
        ),
        counters
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
