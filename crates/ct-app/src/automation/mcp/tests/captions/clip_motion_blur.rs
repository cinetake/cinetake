//! Existing transform exposure through actual MCP and the retained literal tile path.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{ClipMotionBlur, DocumentRef, Edit, EditResult, I64, Inspection};
use ct_model::{
    ClipSource, Easing, Project,
    effects::{ColorAdjust, MotionBlur},
};

const EXPOSURE: i64 = 635_040_000; // Existing900ms,exact ticks,not a frame/FPS conversion.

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
    assert_eq!(history(f), old_history, "saved exposure read is inert");
    page
}
fn setting(clip: U64, exposure: i64, include_camera: bool) -> Command {
    Command::EditBatch {
        operations: vec![Edit::SetClipMotionBlur {
            clip,
            exposure: I64(exposure),
            include_camera,
            include_content: false,
        }],
    }
}
fn clearing(clip: U64) -> Command {
    Command::EditBatch {
        operations: vec![Edit::ClearClipMotionBlur { clip }],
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
        panic!("actual motion-blur edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, &vec![result]);
    document.clone()
}
fn stored(page: &Inspection, clip: U64, expected: Option<(i64, bool)>) {
    let value = page
        .clips
        .iter()
        .find(|row| row.id == clip)
        .unwrap()
        .motion_blur
        .as_ref()
        .unwrap();
    if let Some((exposure, include_camera)) = expected {
        assert_eq!(
            value,
            &ClipMotionBlur::Saved {
                exposure: I64(exposure),
                include_camera,
                include_content: false
            }
        );
    } else {
        assert_eq!(value, &ClipMotionBlur::None {});
    }
}
fn render(project: &Project) -> Vec<u8> {
    let frame =
        ct_engine::export::render_frame(project, Time::from_millis(2500), [192, 96], None).unwrap();
    assert_eq!(frame.len(), 192 * 96 * 4);
    frame
}
fn literal(frame: &[u8], x: usize, expected: [u8; 4]) {
    let offset = (48 * 192 + x) * 4;
    let actual = &frame[offset..offset + 4];
    assert!(
        actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
        "transform exposure({x},48):{actual:?} versus{expected:?}"
    );
}

#[test]
fn actual_mcp_motion_blur_exact_ticks_some_zero_read_retry_clear_undo_reopen_and_literal_trail() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app
        .edit("Generated retained moving-color tile", |project| {
            project.settings.canvas = [192, 96];
            project.settings.background = [0; 4];
            let clip = &mut project.timeline.tracks[0].clips[0];
            assert_eq!(clip.id, id);
            clip.start = Time::from_millis(2000);
            clip.duration = Time::from_millis(1000);
            clip.source = ClipSource::Color([255, 0, 0, 255]);
            clip.transform.scale.value = 1.0 / 24.0;
            clip.transform
                .position
                .set_at(Time::ZERO, [-80.0, 0.0], true);
            clip.transform
                .position
                .set_at(Time::from_millis(1000), [80.0, 0.0], true);
            for key in &mut clip.transform.position.keyframes {
                key.easing = Easing::Linear;
            }
            clip.name = Some("Saved moving-color metadata".into());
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
                .add_marker(Time::from_millis(2200), "Saved marker");
            Ok(())
        })
        .unwrap();
    f.app.set_selection(vec![id]);
    f.app.state.playhead = Time::from_millis(2333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(2100), Time::from_millis(2900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    assert!(before.timeline.camera.is_none());
    let baseline_frame = render(&before);
    literal(&baseline_frame, 96, [255, 0, 0, 255]);
    literal(&baseline_frame, 32, [0; 4]);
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
    let zero = next(
        &mut sequence,
        Some(&initial.document),
        setting(clip, 0, false),
    );
    let document = edited(
        &exchange(&mut f, &send, &replies, &zero),
        true,
        EditResult::SetClipMotionBlur { clip },
    );
    let mut zero_model = before.clone();
    zero_model.timeline.tracks[0].clips[0].effects.motion_blur = Some(MotionBlur {
        exposure: Time::ZERO,
        include_camera: false,
        include_content: false,
    });
    assert_eq!(
        f.app.root_project(),
        &zero_model,
        "Some0 remains explicit saved state"
    );
    assert_eq!(render(f.app.root_project()), baseline_frame);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some((0, false)));
    assert_eq!(page.document, document);
    let set_request = next(
        &mut sequence,
        Some(&page.document),
        setting(clip, EXPOSURE, true),
    );
    let set_reply = exchange(&mut f, &send, &replies, &set_request);
    let document = edited(&set_reply, true, EditResult::SetClipMotionBlur { clip });
    let mut reference = before.clone();
    reference.timeline.tracks[0].clips[0].effects.motion_blur = Some(MotionBlur {
        exposure: Time::from_ticks(EXPOSURE),
        include_camera: true,
        include_content: false,
    });
    assert_eq!(
        f.app.root_project(),
        &reference,
        "only exact exposure and camera opt-in metadata change"
    );
    let blurred_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &set_request), set_reply);
    let noop = next(
        &mut sequence,
        Some(&document),
        setting(clip, EXPOSURE, true),
    );
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::SetClipMotionBlur { clip },
    );
    assert_eq!(history(&f), blurred_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    stored(&page, clip, Some((EXPOSURE, true)));
    let blurred_frame = render(f.app.root_project());
    // Existing engine moving/direct literal domain:900ms around2500ms gives
    // sample centres32,48,...160 for an8x4 red tile. One of9 equal weights
    // is28premultipliedRGBA8. The gap40 stays transparent. No sampler oracle,
    // FPS mapping, source-video motion or multi-camera acceptance is asserted.
    literal(&blurred_frame, 32, [28, 0, 0, 28]);
    literal(&blurred_frame, 96, [28, 0, 0, 28]);
    literal(&blurred_frame, 40, [0; 4]);
    assert_ne!(
        blurred_frame, baseline_frame,
        "the trajectory must visibly extend outside the centre picture"
    );
    assert_eq!(
        blurred_frame,
        render(&reference),
        "secondary existing-renderer model-reference parity"
    );
    let clear = next(&mut sequence, Some(&page.document), clearing(clip));
    let clear_reply = exchange(&mut f, &send, &replies, &clear);
    let document = edited(&clear_reply, true, EditResult::ClearClipMotionBlur { clip });
    assert_eq!(f.app.root_project(), &before);
    let clear_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &clear), clear_reply);
    let noop = next(&mut sequence, Some(&document), clearing(clip));
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        EditResult::ClearClipMotionBlur { clip },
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
    assert_eq!(f.app.root_project(), &reference);
    assert_eq!(f.app.doc.editor.undo_id(), blurred_history.1);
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
    assert_eq!(f.app.root_project(), &reference);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("moving-color-exposure.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &reference);
    assert_eq!(render(reopened.root_project()), blurred_frame);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
