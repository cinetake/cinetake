//! One actual authoring batch drives the existing frame renderer and persistence.
use super::focus_root::exchange;
use super::*;
use crate::automation::protocol::{Edit, I64, TransitionEasing};
use ct_model::animation::Easing;

fn check_frame(project: &ct_model::Project, at: Time, probes: &[(usize, usize, bool)]) {
    let frame = ct_engine::export::render_frame(project, at, [64, 48], None).unwrap();
    assert_eq!(frame.len(), 64 * 48 * 4);
    for &(x, y, red) in probes {
        let pixel = &frame[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        let expected = if red {
            [255, 0, 0, 255]
        } else {
            [0, 0, 0, 255]
        };
        assert!(
            pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "literal transform pixel ({x},{y}) at {at:?}: {pixel:?}"
        );
    }
}

#[test]
fn actual_mcp_transform_keys_joint_render_one_undo_retry_and_saved_frames() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app.doc.editor.apply_untracked(|p| {
        p.settings.canvas = [64, 48];
        p.settings.background = [0, 0, 0, 255];
        let c = &mut p.timeline.tracks[0].clips[0];
        c.source = ct_model::ClipSource::Color([255, 0, 0, 255]);
        c.duration = Time::from_millis(2000);
    });
    let original = f.app.root_project().clone();
    let settings = f.app.settings.clone();
    let id = U64(f.clip.0);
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
                |r| client.exchange(r),
            )
        })();
        let _ = done.send(result);
    }));
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let mut first = request(1);
    first.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let Outcome::Inspection(initial) = exchange(&mut f, &send, &replies, &first).result.unwrap()
    else {
        panic!("joint initial ref")
    };
    let t = I64(Time::from_millis(1000).ticks());
    let mut change = request(2);
    change.document = Some(initial.document);
    change.command = Command::EditBatch {
        operations: vec![
            Edit::UpsertClipPositionKey {
                clip: id,
                time: I64(0),
                x_millipixels: I64(-8000),
                y_millipixels: I64(0),
            },
            Edit::UpsertClipPositionKey {
                clip: id,
                time: t,
                x_millipixels: I64(8000),
                y_millipixels: I64(0),
            },
            Edit::SetClipPositionKeyEasing {
                clip: id,
                time: I64(0),
                easing: TransitionEasing::Linear,
            },
            Edit::UpsertClipScaleKey {
                clip: id,
                time: I64(0),
                scale_ppm: U64(500000),
            },
            Edit::UpsertClipScaleKey {
                clip: id,
                time: t,
                scale_ppm: U64(1000000),
            },
            Edit::SetClipScaleKeyEasing {
                clip: id,
                time: I64(0),
                easing: TransitionEasing::Linear,
            },
            Edit::UpsertClipRotationKey {
                clip: id,
                time: I64(0),
                millidegrees: I64(0),
            },
            Edit::UpsertClipRotationKey {
                clip: id,
                time: t,
                millidegrees: I64(180000),
            },
            Edit::SetClipRotationKeyEasing {
                clip: id,
                time: I64(0),
                easing: TransitionEasing::Linear,
            },
        ],
    };
    let receipt = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        ref operations,
    } = receipt.result.clone().unwrap()
    else {
        panic!("one joint batch")
    };
    assert_eq!(operations.len(), 9);
    let mut expected = original.clone();
    let c = &mut expected.timeline.tracks[0].clips[0];
    c.transform.position.set_at(Time::ZERO, [-8.0, 0.0], true);
    c.transform
        .position
        .set_at(Time::from_millis(1000), [8.0, 0.0], true);
    c.transform.position.keyframes[0].easing = Easing::Linear;
    c.transform.scale.set_at(Time::ZERO, 0.5, true);
    c.transform.scale.set_at(Time::from_millis(1000), 1.0, true);
    c.transform.scale.keyframes[0].easing = Easing::Linear;
    c.transform.rotation.set_at(Time::ZERO, 0.0, true);
    c.transform
        .rotation
        .set_at(Time::from_millis(1000), 180.0, true);
    c.transform.rotation.keyframes[0].easing = Easing::Linear;
    assert_eq!(f.app.root_project(), &expected);
    // Literal geometry: source64x48. At0, a32x24 rectangle is centered24/24.
    // At.5s, linear keys give center32/24, scale.75 and90deg: x14..50/y0..48.
    // At1s, center40/24, scale1 and180deg leaves x<8 outside the red rectangle.
    check_frame(
        f.app.root_project(),
        Time::ZERO,
        &[(12, 16, true), (44, 24, false)],
    );
    check_frame(
        f.app.root_project(),
        Time::from_millis(500),
        &[(16, 2, true), (10, 24, false), (52, 24, false)],
    );
    check_frame(
        f.app.root_project(),
        Time::from_millis(1000),
        &[(12, 2, true), (4, 24, false), (60, 40, true)],
    );
    let mut undo = request(3);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one joint Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    check_frame(
        f.app.root_project(),
        Time::from_millis(500),
        &[(10, 24, true), (52, 24, true)],
    );
    let history = (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
    );
    assert_eq!(exchange(&mut f, &send, &replies, &change), receipt);
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(
        (
            f.app.doc.editor.revision(),
            f.app.doc.editor.undo_id(),
            f.app.doc.editor.redo_id()
        ),
        history
    );
    let mut redo = request(4);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    let saved = f.path("joint-transform-keys.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    check_frame(
        reopened.root_project(),
        Time::from_millis(500),
        &[(16, 2, true), (10, 24, false), (52, 24, false)],
    );
    assert_eq!(f.app.settings, settings);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
