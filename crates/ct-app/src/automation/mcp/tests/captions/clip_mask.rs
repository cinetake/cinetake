//! Existing rectangle/inverse mask through actual MCP and fixed interior probes.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    ClipMask, ClipMaskShape, DocumentRef, Edit, EditResult, I64, Inspection,
};
use ct_model::{
    ClipSource, Project,
    effects::{ColorAdjust, Mask, MaskShape},
};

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
    assert_eq!(history(f), old_history, "raw mask read is inert");
    page
}
fn setting(clip: U64, invert: bool) -> Command {
    Command::EditBatch {
        operations: vec![Edit::SetClipMask {
            clip,
            shape: ClipMaskShape::Rectangle,
            left_ppm: I64(250_000),
            top_ppm: I64(250_000),
            width_ppm: U64(500_000),
            height_ppm: U64(500_000),
            radius_millipixels: U64(0),
            feather_millipixels: U64(0),
            invert,
        }],
    }
}
fn clearing(clip: U64) -> Command {
    Command::EditBatch {
        operations: vec![Edit::ClearClipMask { clip }],
    }
}
fn edited(reply: &Reply, changed: bool, result: EditResult) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual mask edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &vec![result]);
    document.clone()
}
fn stored(page: &Inspection, clip: U64, expected: Option<bool>) {
    let value = page
        .clips
        .iter()
        .find(|row| row.id == clip)
        .unwrap()
        .mask
        .as_ref()
        .unwrap();
    if let Some(expected) = expected {
        let ClipMask::Finite {
            shape,
            left,
            top,
            width,
            height,
            radius,
            feather,
            invert,
        } = value
        else {
            panic!("saved finite mask expected");
        };
        assert_eq!(*shape, ClipMaskShape::Rectangle);
        assert_eq!(
            [
                left.as_str(),
                top.as_str(),
                width.as_str(),
                height.as_str(),
                radius.as_str(),
                feather.as_str()
            ],
            ["0.25", "0.25", "0.5", "0.5", "0", "0"]
        );
        assert_eq!(*invert, expected);
    } else {
        assert_eq!(value, &ClipMask::None {});
    }
}
fn render(project: &Project) -> Vec<u8> {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(500), [64, 48], None).unwrap();
    assert_eq!(frame.len(), 64 * 48 * 4);
    frame
}
fn pixels(frame: &[u8], mask: Option<bool>) {
    // Frozen before execution: unitLTWH[.25,.25,.5,.5] gives rectangle
    // [16,12]..[48,36] on64x48. Probes are at least5.5pixels from its edge;
    // radius/feather0 uses the ordinary signed-distance mask,not an AA fringe.
    for (x, y, inside) in [
        (32usize, 24usize, true),
        (8, 24, false),
        (32, 6, false),
        (56, 24, false),
    ] {
        let kept = mask.is_none_or(|invert| inside != invert);
        let expected = if kept { SOURCE } else { BACKGROUND };
        let offset = (y * 64 + x) * 4;
        let actual = &frame[offset..offset + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "rectangle mask({x},{y}):{actual:?} versus{expected:?}"
        );
    }
}

#[test]
fn actual_mcp_rectangle_mask_inverse_read_retry_clear_undo_reopen_and_literal_pixels() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app
        .edit("Generated rectangle-mask picture", |project| {
            project.settings.canvas = [64, 48];
            project.settings.background = BACKGROUND;
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.source = ClipSource::Color(SOURCE);
            clip.duration = Time::from_millis(1000);
            clip.name = Some("Saved mask picture metadata".into());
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
    pixels(&baseline_frame, None);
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
    let mut sequence = 1;
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&initial, clip, None);
    assert_eq!(history(&f), before_history);
    let rectangle = next(&mut sequence, Some(&initial.document), setting(clip, false));
    let wire = call(100, &rectangle);
    assert_eq!(
        wire["params"]["arguments"]["command"]["operations"][0]["shape"],
        "rectangle"
    );
    assert_eq!(
        wire["params"]["arguments"]["command"]["operations"][0]["invert"],
        false
    );
    let rectangle_reply = exchange(&mut f, &send, &replies, &rectangle);
    let document = edited(&rectangle_reply, true, EditResult::SetClipMask { clip });
    let mut expected = before.clone();
    expected.timeline.tracks[0].clips[0].effects.mask = Some(Mask {
        shape: MaskShape::Rectangle,
        rect: [0.25, 0.25, 0.5, 0.5],
        radius: 0.0,
        feather: 0.0,
        invert: false,
    });
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only the mask slot changes"
    );
    let rectangle_history = history(&f);
    assert_eq!(
        exchange(&mut f, &send, &replies, &rectangle),
        rectangle_reply
    );
    let noop = next(&mut sequence, Some(&document), setting(clip, false));
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::SetClipMask { clip },
    );
    assert_eq!(history(&f), rectangle_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some(false));
    let rectangle_frame = render(f.app.root_project());
    pixels(&rectangle_frame, Some(false));
    let inverse = next(&mut sequence, Some(&page.document), setting(clip, true));
    let inverse_reply = exchange(&mut f, &send, &replies, &inverse);
    let document = edited(&inverse_reply, true, EditResult::SetClipMask { clip });
    expected.timeline.tracks[0].clips[0]
        .effects
        .mask
        .as_mut()
        .unwrap()
        .invert = true;
    assert_eq!(
        f.app.root_project(),
        &expected,
        "inverse retains every stored rectangle parameter"
    );
    let inverse_history = history(&f);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some(true));
    assert_eq!(page.document, document);
    let inverse_frame = render(f.app.root_project());
    pixels(&inverse_frame, Some(true));
    let clear = next(&mut sequence, Some(&page.document), clearing(clip));
    let clear_reply = exchange(&mut f, &send, &replies, &clear);
    let document = edited(&clear_reply, true, EditResult::ClearClipMask { clip });
    assert_eq!(f.app.root_project(), &before);
    let clear_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &clear), clear_reply);
    let noop = next(&mut sequence, Some(&document), clearing(clip));
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::ClearClipMask { clip },
    );
    assert_eq!(history(&f), clear_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, None);
    assert_eq!(render(f.app.root_project()), baseline_frame);
    let undo = next(&mut sequence, Some(&page.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one Clear Undo expected");
    };
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.doc.editor.undo_id(), inverse_history.1);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("Clear Redo expected");
    };
    assert_eq!(f.app.root_project(), &before);
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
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
    let saved = f.path("rectangle-mask.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert_eq!(render(reopened.root_project()), inverse_frame);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
