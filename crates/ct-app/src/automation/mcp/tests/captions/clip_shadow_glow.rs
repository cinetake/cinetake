//! Existing shadow/glow through authenticated MCP, visible controls and shared frames.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    ClipGlow, ClipShadow, DocumentRef, Edit, EditResult, I64, Inspection,
};
use ct_model::{
    ClipSource, Project,
    effects::{ColorAdjust, DropShadow, Glow},
};

const SOURCE: [u8; 4] = [40, 80, 120, 255];
const BACKGROUND: [u8; 4] = [192, 16, 32, 255];
const SHADOW: [u8; 4] = [0, 0, 0, 255];
const GLOW: [u8; 4] = [0, 255, 0, 255];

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
    assert_eq!(history(f), old_history, "raw underlay read is inert");
    page
}
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
}
fn setting(clip: U64) -> Command {
    batch(vec![
        Edit::SetClipShadow {
            clip,
            color: SHADOW,
            offset_x_millipixels: I64(16_000),
            offset_y_millipixels: I64(0),
            blur_millipixels: U64(0),
        },
        Edit::SetClipGlow {
            clip,
            color: GLOW,
            radius_millipixels: U64(12_000),
            intensity_ppm: U64(1_000_000),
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
        panic!("actual shadow/glow edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &expected);
    document.clone()
}
fn set_results(clip: U64) -> Vec<EditResult> {
    vec![
        EditResult::SetClipShadow { clip },
        EditResult::SetClipGlow { clip },
    ]
}
fn clear_results(clip: U64) -> Vec<EditResult> {
    vec![
        EditResult::ClearClipShadow { clip },
        EditResult::ClearClipGlow { clip },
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
fn stored(page: &Inspection, clip: U64, shadow: bool, glow: bool) {
    let frame = page
        .clips
        .iter()
        .find(|row| row.id == clip)
        .unwrap()
        .shadow_glow
        .as_ref()
        .unwrap();
    if shadow {
        let ClipShadow::Finite {
            color,
            offset_x,
            offset_y,
            blur,
        } = &frame.shadow
        else {
            panic!("saved finite shadow expected");
        };
        assert_eq!(*color, SHADOW);
        assert_eq!(
            [offset_x.as_str(), offset_y.as_str(), blur.as_str()],
            ["16", "0", "0"]
        );
    } else {
        assert_eq!(frame.shadow, ClipShadow::None {});
    }
    if glow {
        let ClipGlow::Finite {
            color,
            radius,
            intensity,
        } = &frame.glow
        else {
            panic!("saved finite glow expected");
        };
        assert_eq!(*color, GLOW);
        assert_eq!([radius.as_str(), intensity.as_str()], ["12", "1"]);
    } else {
        assert_eq!(frame.glow, ClipGlow::None {});
    }
}
fn render(project: &Project) -> Vec<u8> {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 48], None).unwrap();
    assert_eq!(frame.len(), 64 * 48 * 4);
    frame
}
fn pixel(frame: &[u8], x: usize, y: usize) -> &[u8] {
    let at = (y * 64 + x) * 4;
    &frame[at..at + 4]
}
fn literal(frame: &[u8], x: usize, y: usize, expected: [u8; 4]) {
    let actual = pixel(frame, x, y);
    assert!(
        actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
        "underlay({x},{y}):{actual:?} versus{expected:?}"
    );
}
fn visible_glow(frame: &[u8], baseline: &[u8]) {
    // Fixed before execution: left(14,24) is outside the source quad[16,12]..
    // [48,36] and outside right-shifted shadow. Radius12*scale.5=>sigma2;
    // green halo must raise G by32 and lower R by16. This is a presence control,
    // not an exact Gaussian-edge/quality oracle or a threshold search.
    let old = pixel(baseline, 14, 24);
    let halo = pixel(frame, 14, 24);
    assert!(
        halo[1].saturating_sub(old[1]) >= 32,
        "visible green halo:{halo:?} versus{old:?}"
    );
    assert!(
        old[0].saturating_sub(halo[0]) >= 16,
        "halo replaces red background:{halo:?} versus{old:?}"
    );
    literal(frame, 32, 24, SOURCE);
}

#[test]
fn actual_mcp_shadow_glow_read_retry_independent_clear_undo_reopen_and_visible_underlays() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app
        .edit("Generated underlay picture", |project| {
            project.settings.canvas = [64, 48];
            project.settings.background = BACKGROUND;
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Color(SOURCE);
            clip.duration = Time::from_millis(1000);
            clip.transform.scale.value = 0.5;
            clip.name = Some("Saved underlay picture metadata".into());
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
    let baseline_frame = render(&before);
    literal(&baseline_frame, 32, 24, SOURCE);
    literal(&baseline_frame, 14, 24, BACKGROUND);
    literal(&baseline_frame, 51, 24, BACKGROUND);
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
        "set_clip_shadow",
        "clear_clip_shadow",
        "set_clip_glow",
        "clear_clip_glow",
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
    stored(&initial, clip, false, false);
    assert_eq!(history(&f), before_history);
    let set_request = next(&mut sequence, Some(&initial.document), setting(clip));
    let set_reply = exchange(&mut f, &send, &replies, &set_request);
    let document = edited(&set_reply, true, set_results(clip));
    let mut styled = before.clone();
    styled.timeline.tracks[0].clips[0].effects.shadow = Some(DropShadow {
        color: SHADOW,
        offset: [16.0, 0.0],
        blur: 0.0,
    });
    styled.timeline.tracks[0].clips[0].effects.glow = Some(Glow {
        color: GLOW,
        radius: 12.0,
        intensity: 1.0,
    });
    assert_eq!(
        f.app.root_project(),
        &styled,
        "only the two explicit underlay slots change"
    );
    let styled_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set_request), set_reply);
    let noop = next(&mut sequence, Some(&document), setting(clip));
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        set_results(clip),
    );
    assert_eq!(history(&f), styled_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, true, true);
    let styled_frame = render(f.app.root_project());
    assert_eq!(
        styled_frame,
        render(&styled),
        "secondary parity with an explicitly authored model reference"
    );
    visible_glow(&styled_frame, &baseline_frame);
    let rollback = next(
        &mut sequence,
        Some(&page.document),
        batch(vec![
            Edit::ClearClipShadow { clip },
            Edit::ClearClipGlow {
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
    let stale = next(
        &mut sequence,
        Some(&initial.document),
        batch(vec![Edit::ClearClipShadow { clip }]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(f.app.root_project(), &styled);
    assert_eq!(history(&f), styled_history);
    let clear_glow = next(
        &mut sequence,
        Some(&page.document),
        batch(vec![Edit::ClearClipGlow { clip }]),
    );
    let document = edited(
        &exchange(&mut f, &send, &replies, &clear_glow),
        true,
        vec![EditResult::ClearClipGlow { clip }],
    );
    let mut shadow_only = styled.clone();
    shadow_only.timeline.tracks[0].clips[0].effects.glow = None;
    assert_eq!(f.app.root_project(), &shadow_only);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, true, false);
    assert_eq!(page.document, document);
    let shadow_frame = render(f.app.root_project());
    // Sigma remains.5 even atblur0,with2taps each side. Offset16*scale.5=>8;
    // (51.5,24.5) is4.5pixels inside shifted shadow and outside source,fully
    // opaque across every tap. This is not a soft-edge sample.
    literal(&shadow_frame, 51, 24, SHADOW);
    literal(&shadow_frame, 14, 24, BACKGROUND);
    literal(&shadow_frame, 32, 24, SOURCE);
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
    let clear_shadow = next(
        &mut sequence,
        Some(&document),
        batch(vec![Edit::ClearClipShadow { clip }]),
    );
    let document = edited(
        &exchange(&mut f, &send, &replies, &clear_shadow),
        true,
        vec![EditResult::ClearClipShadow { clip }],
    );
    let mut glow_only = styled.clone();
    glow_only.timeline.tracks[0].clips[0].effects.shadow = None;
    assert_eq!(f.app.root_project(), &glow_only);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, false, true);
    assert_eq!(page.document, document);
    visible_glow(&render(f.app.root_project()), &baseline_frame);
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
            Edit::ClearClipShadow { clip },
            Edit::ClearClipGlow { clip },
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
            Edit::ClearClipShadow { clip },
            Edit::ClearClipGlow { clip },
        ]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        clear_results(clip),
    );
    assert_eq!(history(&f), clear_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, false, false);
    assert_eq!(render(f.app.root_project()), baseline_frame);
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
    let saved = f.path("shadow-glow.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &styled);
    assert_eq!(render(reopened.root_project()), styled_frame);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
