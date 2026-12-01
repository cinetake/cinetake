//! Authenticated root metadata reads; no watermark image/file/renderer access.
use super::*;
use crate::automation::protocol::{DocumentRef, Inspection, WatermarkInfo};
use ct_model::{
    Clip, ClipId, ClipSource, FrameRate, Group, Timeline,
    project::{Anchor, Watermark},
};
use std::path::PathBuf;

fn next(sequence: &mut u64, document: Option<&DocumentRef>) -> Request {
    let mut result = request(*sequence);
    *sequence += 1;
    result.document = document.cloned();
    result.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    result
}

fn page(reply: &Reply) -> &Inspection {
    let Outcome::Inspection(inspection) = reply.result.as_ref().unwrap() else {
        panic!("Inspect response expected")
    };
    inspection
}

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: &Request,
) -> Reply {
    let project = serde_json::to_vec(f.app.root_project()).unwrap();
    let history = (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
        f.app.doc.editor.identity_epoch(),
    );
    let ui = (
        f.app.doc.editor.path().to_vec(),
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
        f.app.has_open_live_edit(),
        f.app.state.pending.is_some(),
    );
    send.send(lines(&[call(100, request)])).unwrap();
    let reply = typed(&answer(f, replies));
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), project);
    assert_eq!(
        (
            f.app.doc.editor.revision(),
            f.app.doc.editor.undo_id(),
            f.app.doc.editor.redo_id(),
            f.app.doc.is_dirty(),
            f.app.doc.editor.identity_epoch()
        ),
        history
    );
    assert_eq!(
        (
            f.app.doc.editor.path().to_vec(),
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range,
            f.app.has_open_live_edit(),
            f.app.state.pending.is_some()
        ),
        ui
    );
    reply
}

#[test]
fn actual_mcp_watermark_inspect_root_and_child_raw_absence_history_refs_busy_locks_and_retry() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let root_clip = f.clip;
    let child_clip = ClipId(701);
    let mut group = None;
    f.app.doc.editor.apply_root_untracked(|project| {
        project.settings.canvas = [640, 360];
        project.settings.frame_rate = FrameRate { num: 25, den: 1 };
        project.settings.background = [1, 2, 3, 4];
        let mut child = Timeline::with_tracks(1);
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([20, 40, 60, 255]),
            Time::ZERO,
            None,
        );
        clip.id = child_clip;
        child.insert_clip(0, clip).unwrap();
        child.tracks[0].locked = true;
        let mut value = Group::new(child);
        value.canvas = Some([320, 180]);
        project.timeline.add_track(1);
        group = Some(
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(value)),
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
                    ),
                )
                .unwrap(),
        );
        project.timeline.tracks[1].locked = true;
    });
    let group = group.unwrap();
    f.app.set_selection(vec![root_clip]);
    f.app.state.playhead = Time(17);
    f.app.player.seek(Time(17));
    f.app.state.timeline.range = Some((Time(3), Time(31)));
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
    let tool = answer(&mut f, &replies);
    assert_eq!(tool["result"]["tools"].as_array().unwrap().len(), 1);
    let help = tool["result"]["tools"][0]["inputSchema"]["properties"]["command"]["description"]
        .as_str()
        .unwrap();
    assert!(help.contains("path_present means ONLY the saved path string is nonempty"));
    let mut sequence = 1;
    let initial_request = next(&mut sequence, None);
    let initial = exchange(&mut f, &send, &replies, &initial_request);
    assert_eq!(page(&initial).watermark, Some(WatermarkInfo::None {}));
    assert_eq!(page(&initial).canvas, [640, 360]);
    let root_ref = page(&initial).document.clone();
    let mut old = serde_json::to_value(page(&initial)).unwrap();
    old.as_object_mut().unwrap().remove("watermark");
    assert_eq!(
        serde_json::from_value::<Inspection>(old).unwrap().watermark,
        None
    );
    f.app.doc.editor.apply_root_untracked(|project| {
        project.settings.watermark = Some(Watermark {
            enabled: false,
            path: PathBuf::from("private-unread-watermark-image.png"),
            anchor: Anchor::TopLeft,
            size: -0.0,
            opacity: f32::from_bits(0x7fc00029),
            margin: -7.25,
        });
    });
    let stale = next(&mut sequence, Some(&root_ref));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let saved_request = next(&mut sequence, None);
    let saved = exchange(&mut f, &send, &replies, &saved_request);
    let expected = json!({"kind":"saved","enabled":false,"anchor":"top_left","size":"-0","opacity":null,"margin":"-7.25","path_present":true});
    assert_eq!(
        serde_json::to_value(&page(&saved).watermark).unwrap(),
        expected
    );
    assert!(
        !serde_json::to_string(&page(&saved).watermark)
            .unwrap()
            .contains("private-unread-watermark-image")
    );
    let same = next(&mut sequence, Some(&page(&saved).document));
    let same = exchange(&mut f, &send, &replies, &same);
    assert_eq!(page(&same).watermark, page(&saved).watermark);
    assert_eq!(page(&same).document, page(&saved).document);
    assert_eq!(exchange(&mut f, &send, &replies, &saved_request), saved);
    assert!(f.app.doc.editor.focus(vec![group]));
    let undo_id = f.app.doc.editor.undo_id();
    f.app
        .reopen_live_edit(undo_id, "Watermark read cannot finish this human edit");
    f.app.state.pending = Some(crate::app::Pending::Quit);
    f.app.state.selection = vec![child_clip];
    let stale = next(&mut sequence, Some(&page(&saved).document));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let child_request = next(&mut sequence, None);
    let child = exchange(&mut f, &send, &replies, &child_request);
    assert!(page(&child).scope_locked && page(&child).busy);
    assert_eq!(page(&child).document.focus, vec![U64(group.0)]);
    assert_eq!(
        serde_json::to_value(&page(&child).watermark).unwrap(),
        expected
    );
    assert_eq!(
        page(&child).canvas,
        [320, 180],
        "canvas retains current-focus meaning"
    );
    assert_eq!(page(&child).canvas_background, Some([1, 2, 3, 4]));
    assert_eq!(page(&child).frame_rate, page(&saved).frame_rate);
    f.app.doc.editor.apply_root_untracked(|project| {
        project.settings.watermark = Some(Watermark {
            enabled: true,
            path: PathBuf::new(),
            anchor: Anchor::Center,
            size: f32::INFINITY,
            opacity: -0.0,
            margin: f32::from_bits(0x7fc00041),
        });
    });
    let stale = next(&mut sequence, Some(&page(&child).document));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let changed = next(&mut sequence, None);
    let changed = exchange(&mut f, &send, &replies, &changed);
    assert_eq!(
        serde_json::to_value(&page(&changed).watermark).unwrap(),
        json!({"kind":"saved","enabled":true,"anchor":"center","size":null,"opacity":"-0","margin":null,"path_present":false})
    );
    let raw = f.app.root_project().settings.watermark.as_ref().unwrap();
    assert_eq!(raw.opacity.to_bits(), (-0.0_f32).to_bits());
    assert_eq!(raw.margin.to_bits(), 0x7fc00041);
    assert!(raw.path.as_os_str().is_empty());
    assert_eq!(
        exchange(&mut f, &send, &replies, &initial_request),
        initial,
        "exact retry keeps its original absent-slot snapshot in later child focus"
    );
    assert!(f.app.has_open_live_edit() && f.app.state.pending.is_some());
    f.app.state.pending = None;
    f.app.finish_live_edit();
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
