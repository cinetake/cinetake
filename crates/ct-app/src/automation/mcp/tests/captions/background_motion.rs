//! Stored background motion through authenticated MCP; no new shader/render claim.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{Code, DocumentRef, Edit, EditResult};
use ct_model::{Background, BackgroundKind, Clip, ClipSource, Project};
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn req(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut r = request(*sequence);
    *sequence += 1;
    r.document = document.cloned();
    r.command = command;
    r
}
fn edit(clip: U64) -> Edit {
    Edit::SetBackgroundMotion {
        clip,
        speed_ppm: U64(1_500_000),
        scale_ppm: U64(750_000),
        angle_millidegrees: U64(360_000),
    }
}
fn set(clip: U64) -> Command {
    Command::EditBatch {
        operations: vec![edit(clip)],
    }
}
fn edited(reply: &Reply, clip: U64, changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual background motion result expected")
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &vec![EditResult::SetBackgroundMotion { clip }]);
    document.clone()
}
fn history_document(reply: Reply) -> DocumentRef {
    let Outcome::History {
        document,
        changed: true,
        ..
    } = reply.result.unwrap()
    else {
        panic!("one ordinary history step expected")
    };
    document
}
#[test]
fn actual_mcp_background_motion_raw_read_set_noop_retry_rollback_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let other = f
        .app
        .edit("Generated procedural background", |project| {
            project.timeline.add_track(1);
            let c = &mut project.timeline.tracks[0].clips[0];
            // Raw legacy values outside the input UI domain are still literal observations.
            c.source = ClipSource::Background(Background {
                kind: BackgroundKind::Flow,
                speed: 7.5,
                scale: 0.125,
                angle: -0.0,
                ..Background::default()
            });
            c.transform
                .position
                .set_at(Time::from_millis(77), [4.0, 8.0], true);
            c.audio.volume.set_at(Time::from_millis(90), 0.5, true);
            project.timeline.captions.add(
                Time::from_millis(100),
                Time::from_millis(900),
                "Retained literal <caption>".into(),
            );
            project
                .timeline
                .add_marker(Time::from_millis(500), "Retained marker");
            project.timeline.insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([40, 80, 120, 255]),
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    f.app.set_selection(vec![f.clip]);
    let position = Time::from_millis(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(1800)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    let mut expected = before.clone();
    let ClipSource::Background(background) = &mut expected.timeline.tracks[0].clips[0].source
    else {
        unreachable!()
    };
    background.speed = 1.5;
    background.scale = 0.75;
    background.angle = 360.0;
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
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let tools = answer(&mut f, &replies);
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 1);
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    let conditions = schema["allOf"].as_array().unwrap();
    let rule = conditions
        .iter()
        .find(|r| r["if"]["properties"]["edit"]["const"] == "set_background_motion")
        .unwrap();
    assert_eq!(
        rule["then"]["required"],
        json!([
            "edit",
            "clip",
            "motion_speed_ppm",
            "scale_ppm",
            "angle_millidegrees"
        ])
    );
    assert_eq!(rule["then"]["additionalProperties"], false);
    let old_speed = conditions
        .iter()
        .find(|r| r["if"]["properties"]["edit"]["const"] == "set_clip_speed")
        .unwrap();
    assert_eq!(
        old_speed["then"]["properties"]["speed_ppm"]["pattern"],
        "^(?:[1-9][0-9]{5,6}|10000000)$"
    );
    let old_scale = conditions
        .iter()
        .find(|r| r["if"]["properties"]["edit"]["const"] == "set_clip_scale")
        .unwrap();
    assert_eq!(
        schema["properties"]["scale_ppm"],
        old_scale["then"]["properties"]["scale_ppm"]
    );
    let mut sequence = 1;
    let initial = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let row = initial
        .clips
        .iter()
        .find(|c| c.id == U64(f.clip.0))
        .unwrap();
    assert_eq!(
        serde_json::to_value(&row.background_motion).unwrap(),
        json!({"state":"saved","speed":"7.5","scale":"0.125","angle":"-0"})
    );
    let row = initial.clips.iter().find(|c| c.id == U64(other.0)).unwrap();
    assert_eq!(
        serde_json::to_value(&row.background_motion).unwrap(),
        json!({"state":"none"})
    );
    assert_eq!(history(&f), before_history);
    let change = req(&mut sequence, Some(&initial.document), set(U64(f.clip.0)));
    let reply = exchange(&mut f, &send, &replies, &change);
    let document = edited(&reply, U64(f.clip.0), true);
    assert_eq!(f.app.root_project(), &expected);
    let changed_history = history(&f);
    let page = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let row = page.clips.iter().find(|c| c.id == U64(f.clip.0)).unwrap();
    assert_eq!(
        serde_json::to_value(&row.background_motion).unwrap(),
        json!({"state":"saved","speed":"1.5","scale":"0.75","angle":"360"})
    );
    let noop = req(&mut sequence, Some(&document), set(U64(f.clip.0)));
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        U64(f.clip.0),
        false,
    );
    assert_eq!(history(&f), changed_history);
    let rollback = req(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                Edit::SetBackgroundMotion {
                    clip: U64(f.clip.0),
                    speed_ppm: U64(0),
                    scale_ppm: U64(250_000),
                    angle_millidegrees: U64(0),
                },
                Edit::DeleteClips {
                    clips: vec![U64(u64::MAX)],
                },
            ],
        },
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!(failure.code, Code::NotFound);
    assert_eq!(failure.operation, Some(1));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), changed_history);
    let unsupported = req(&mut sequence, Some(&document), set(U64(other.0)));
    assert_eq!(
        exchange(&mut f, &send, &replies, &unsupported)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    let undo = req(&mut sequence, Some(&document), Command::Undo {});
    let document = history_document(exchange(&mut f, &send, &replies, &undo));
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    let undone_history = history(&f);
    assert_eq!(
        exchange(&mut f, &send, &replies, &change),
        reply,
        "old retry cannot reapply motion after Undo"
    );
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), undone_history);
    let redo = req(&mut sequence, Some(&document), Command::Redo {});
    let document = history_document(exchange(&mut f, &send, &replies, &redo));
    assert_eq!(f.app.root_project(), &expected);
    let path = f.path("background-motion.ctproj");
    crate::automation::grant_save(&mut f.app, path.clone());
    let grants = req(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        save: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &grants).result.unwrap()
    else {
        panic!("owned save grant expected")
    };
    let save = req(&mut sequence, Some(&document), Command::SaveAs { grant });
    assert!(matches!(
        exchange(&mut f, &send, &replies, &save).result,
        Ok(Outcome::Saved { .. })
    ));
    assert_eq!(Project::load(&path).unwrap(), expected);
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(f.app.settings, settings);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
