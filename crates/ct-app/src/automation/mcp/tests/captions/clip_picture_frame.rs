//! Existing corners/border through actual MCP and literal interior/edge pixels.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    ClipBorder, ClipCorners, DocumentRef, Edit, EditResult, Inspection,
};
use ct_model::{
    ClipSource, Project,
    effects::{Border, ColorAdjust, RoundedCorners},
};

const BORDER: [u8; 4] = [0, 255, 0, 255];
const SOURCE: [u8; 4] = [40, 80, 120, 255];
const BACKGROUND: [u8; 4] = [192, 16, 32, 255];

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> Inspection {
    let before = f.app.root_project().clone();
    let old_history = history(f);
    let page = fresh(f, send, replies, *sequence);
    *sequence += 1;
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(f), old_history, "raw frame-style read is inert");
    page
}
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
}
fn setting(clip: U64, zero: bool) -> Command {
    batch(vec![
        Edit::SetClipCorners {
            clip,
            radius_millipixels: U64(if zero { 0 } else { 8000 }),
        },
        Edit::SetClipBorder {
            clip,
            color: BORDER,
            width_millipixels: U64(if zero { 0 } else { 6000 }),
        },
    ])
}
fn edited(reply: &Reply, changed: bool, expected: Vec<EditResult>) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual picture-frame edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &expected);
    document.clone()
}
fn set_results(clip: U64) -> Vec<EditResult> {
    vec![
        EditResult::SetClipCorners { clip },
        EditResult::SetClipBorder { clip },
    ]
}
fn clear_results(clip: U64) -> Vec<EditResult> {
    vec![
        EditResult::ClearClipCorners { clip },
        EditResult::ClearClipBorder { clip },
    ]
}
fn change_history(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    document: &DocumentRef,
    command: Command,
) -> DocumentRef {
    let req = next(sequence, Some(document), command);
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(f, send, replies, &req).result.unwrap()
    else {
        panic!("one ordinary history step expected");
    };
    document
}
fn stored(page: &Inspection, clip: U64, corners: Option<&str>, border: Option<&str>) {
    let frame = page
        .clips
        .iter()
        .find(|row| row.id == clip)
        .unwrap()
        .picture_frame
        .as_ref()
        .unwrap();
    if let Some(expected) = corners {
        let ClipCorners::Finite { radius } = &frame.corners else {
            panic!("saved finite corners expected");
        };
        assert_eq!(radius.as_str(), expected);
    } else {
        assert_eq!(frame.corners, ClipCorners::None {});
    }
    if let Some(expected) = border {
        let ClipBorder::Finite { color, width } = &frame.border else {
            panic!("saved finite border expected");
        };
        assert_eq!(*color, BORDER);
        assert_eq!(width.as_str(), expected);
    } else {
        assert_eq!(frame.border, ClipBorder::None {});
    }
}
fn pixels(project: &Project, corners: bool, border: bool) {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 48], None).unwrap();
    assert_eq!(frame.len(), 64 * 48 * 4);
    // Frozen geometry: canvas64x48,scale.5 =>quad[16,12]..[48,36].
    // Authored radius8/width6 become radius4/border3. Corner pixel centre
    // (.5,.5) has rounded distance sqrt(3.5²+3.5²)-4≈.95:fully outside
    // coverage,not an AA fringe. Left/top probes are fully in the border.
    let edge = if border { BORDER } else { SOURCE };
    let corner = if corners { BACKGROUND } else { edge };
    for (x, y, expected) in [
        (32usize, 24usize, SOURCE),
        (17, 24, edge),
        (32, 13, edge),
        (16, 12, corner),
        (8, 8, BACKGROUND),
    ] {
        let offset = (y * 64 + x) * 4;
        let actual = &frame[offset..offset + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "frame style({x},{y}):{actual:?} versus{expected:?}"
        );
    }
}

#[test]
fn actual_mcp_picture_frame_some_zero_independent_clear_retry_undo_reopen_and_literal_pixels() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app
        .edit("Generated inset picture", |project| {
            project.settings.canvas = [64, 48];
            project.settings.background = BACKGROUND;
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Color(SOURCE);
            clip.duration = Time::from_millis(1000);
            clip.transform.scale.value = 0.5;
            clip.name = Some("Saved inset picture metadata".into());
            clip.effects.color = Some(ColorAdjust::NEUTRAL);
            clip.audio.volume.set_at(Time::from_millis(250), 0.75, true);
            clip.audio.fade_in = Time::from_millis(100);
            project.timeline.captions.add(
                Time::ZERO,
                Time::from_millis(100),
                "Outside sampled frame".into(),
            );
            project
                .timeline
                .add_marker(Time::from_millis(200), "Saved marker");
            Ok(())
        })
        .unwrap();
    f.app.set_selection(vec![id]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    pixels(&before, false, false);
    let clip = U64(id.0);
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
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    for name in [
        "set_clip_corners",
        "clear_clip_corners",
        "set_clip_border",
        "clear_clip_border",
    ] {
        assert!(
            schema["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!(name))
        );
        let rule = schema["allOf"]
            .as_array()
            .unwrap()
            .iter()
            .find(|rule| rule["if"]["properties"]["edit"]["const"] == name)
            .unwrap();
        assert_eq!(rule["then"]["additionalProperties"], false);
    }
    let mut sequence = 1;
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&initial, clip, None, None);
    assert_eq!(history(&f), before_history);
    let zero = next(&mut sequence, Some(&initial.document), setting(clip, true));
    let document = edited(
        &exchange(&mut f, &send, &replies, &zero),
        true,
        set_results(clip),
    );
    let mut zeros = before.clone();
    zeros.timeline.tracks[0].clips[0].effects.corners = Some(RoundedCorners { radius: 0.0 });
    zeros.timeline.tracks[0].clips[0].effects.border = Some(Border {
        color: BORDER,
        width: 0.0,
    });
    assert_eq!(
        f.app.root_project(),
        &zeros,
        "Some0 is explicit saved state,not None"
    );
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some("0"), Some("0"));
    assert_eq!(page.document, document);
    let set_request = next(&mut sequence, Some(&page.document), setting(clip, false));
    let set_reply = exchange(&mut f, &send, &replies, &set_request);
    let document = edited(&set_reply, true, set_results(clip));
    let mut styled = before.clone();
    styled.timeline.tracks[0].clips[0].effects.corners = Some(RoundedCorners { radius: 8.0 });
    styled.timeline.tracks[0].clips[0].effects.border = Some(Border {
        color: BORDER,
        width: 6.0,
    });
    assert_eq!(
        f.app.root_project(),
        &styled,
        "only the two explicit style slots change"
    );
    let styled_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set_request), set_reply);
    let noop = next(&mut sequence, Some(&document), setting(clip, false));
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        set_results(clip),
    );
    assert_eq!(history(&f), styled_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some("8"), Some("6"));
    pixels(f.app.root_project(), true, true);
    let rollback = next(
        &mut sequence,
        Some(&page.document),
        batch(vec![
            Edit::ClearClipCorners { clip },
            Edit::ClearClipBorder {
                clip: U64(u64::MAX),
            },
        ]),
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &styled);
    assert_eq!(history(&f), styled_history);
    let stale = next(&mut sequence, Some(&initial.document), setting(clip, true));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(f.app.root_project(), &styled);
    assert_eq!(history(&f), styled_history);
    let clear_border = next(
        &mut sequence,
        Some(&page.document),
        batch(vec![Edit::ClearClipBorder { clip }]),
    );
    let document = edited(
        &exchange(&mut f, &send, &replies, &clear_border),
        true,
        vec![EditResult::ClearClipBorder { clip }],
    );
    let mut corners_only = styled.clone();
    corners_only.timeline.tracks[0].clips[0].effects.border = None;
    assert_eq!(f.app.root_project(), &corners_only);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some("8"), None);
    assert_eq!(page.document, document);
    pixels(f.app.root_project(), true, false);
    let document = change_history(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &page.document,
        Command::Undo {},
    );
    assert_eq!(f.app.root_project(), &styled);
    assert_eq!(f.app.doc.editor.undo_id(), styled_history.1);
    let clear_corners = next(
        &mut sequence,
        Some(&document),
        batch(vec![Edit::ClearClipCorners { clip }]),
    );
    let document = edited(
        &exchange(&mut f, &send, &replies, &clear_corners),
        true,
        vec![EditResult::ClearClipCorners { clip }],
    );
    let mut border_only = styled.clone();
    border_only.timeline.tracks[0].clips[0].effects.corners = None;
    assert_eq!(f.app.root_project(), &border_only);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, None, Some("6"));
    assert_eq!(page.document, document);
    pixels(f.app.root_project(), false, true);
    let document = change_history(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &page.document,
        Command::Undo {},
    );
    assert_eq!(f.app.root_project(), &styled);
    let clear = next(
        &mut sequence,
        Some(&document),
        batch(vec![
            Edit::ClearClipCorners { clip },
            Edit::ClearClipBorder { clip },
        ]),
    );
    let clear_reply = exchange(&mut f, &send, &replies, &clear);
    let document = edited(&clear_reply, true, clear_results(clip));
    assert_eq!(f.app.root_project(), &before);
    let clear_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &clear), clear_reply);
    let noop = next(
        &mut sequence,
        Some(&document),
        batch(vec![
            Edit::ClearClipCorners { clip },
            Edit::ClearClipBorder { clip },
        ]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        clear_results(clip),
    );
    assert_eq!(history(&f), clear_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, None, None);
    pixels(f.app.root_project(), false, false);
    let document = change_history(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &page.document,
        Command::Undo {},
    );
    assert_eq!(f.app.root_project(), &styled);
    let document = change_history(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &document,
        Command::Redo {},
    );
    assert_eq!(f.app.root_project(), &before);
    change_history(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &document,
        Command::Undo {},
    );
    assert_eq!(f.app.root_project(), &styled);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("picture-frame.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &styled);
    pixels(reopened.root_project(), true, true);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
