//! Generated embedded artwork through actual Client/MCP and shared rendering.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult};
use ct_model::{
    Clip, ClipSource, FrameRate, Project,
    lottie::{
        LottieArtwork, LottieEase, LottieKey, LottieLayer, LottiePaintTrack, LottieTrack,
        LottieTransform,
    },
    svg::{SvgArtwork, SvgCap, SvgCommand, SvgFill, SvgJoin, SvgPaint, SvgShape, SvgStroke},
};
use std::sync::Arc;

fn paint(color: [u8; 4]) -> SvgPaint {
    SvgPaint {
        original: color,
        override_color: None,
        opacity: 1.0,
        gradient: None,
    }
}
fn rect() -> SvgShape {
    SvgShape {
        path: vec![
            SvgCommand::Move([8.0, 8.0]),
            SvgCommand::Line([56.0, 8.0]),
            SvgCommand::Line([56.0, 40.0]),
            SvgCommand::Line([8.0, 40.0]),
            SvgCommand::Close,
        ],
        transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        fill: Some(SvgFill {
            paint: paint([255, 0, 0, 255]),
            even_odd: false,
        }),
        stroke: Some(SvgStroke {
            paint: paint([0, 0, 255, 255]),
            width: 4.0,
            cap: SvgCap::Butt,
            join: SvgJoin::Miter,
            miter_limit: 4.0,
            dash: None,
        }),
    }
}
fn svg() -> SvgArtwork {
    SvgArtwork {
        name: "Generated retained SVG".into(),
        viewport: [64, 48],
        shapes: vec![rect()],
        clip_rects: vec![],
        opacity_groups: vec![],
        gradients: vec![],
    }
}
fn lottie() -> LottieArtwork {
    let layer = LottieLayer {
        in_frame: 0.0,
        out_frame: 60.0,
        transform: LottieTransform::default(),
        opacity: LottieTrack::Static(100.0),
        shapes: vec![rect()],
        paint_tracks: vec![],
        paint_opacity_tracks: vec![],
        opacity_groups: vec![],
        transform_groups: vec![],
    };
    let mut back = layer.clone();
    back.shapes[0].transform[4] = 100.0; // Retained separate layer outside both probes.
    let mut front = layer;
    front.paint_tracks.push(LottiePaintTrack {
        shape: 0,
        stroke: false,
        color: LottieTrack::Keyframes(vec![
            LottieKey {
                frame: 0.0,
                value: [1.0, 0.0, 0.0],
                easing: LottieEase::Linear,
            },
            LottieKey {
                frame: 30.0,
                value: [0.0, 0.0, 1.0],
                easing: LottieEase::Hold,
            },
        ]),
    });
    LottieArtwork {
        name: "Generated retained RGB animation".into(),
        viewport: [64, 48],
        frame_rate: FrameRate::FPS_30,
        in_frame: 0,
        out_frame: 60,
        layers: vec![back, front],
    }
}
fn set(clip: U64, layer: u64, stroke: bool, color: [u8; 4]) -> Edit {
    Edit::SetArtworkPaint {
        clip,
        layer_index: U64(layer),
        shape_index: U64(0),
        stroke,
        color,
    }
}
fn reset(clip: U64, layer: u64, stroke: bool) -> Edit {
    Edit::ResetArtworkPaint {
        clip,
        layer_index: U64(layer),
        shape_index: U64(0),
        stroke,
    }
}
fn batch(operations: Vec<Edit>) -> Command {
    Command::EditBatch { operations }
}
fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn edited(reply: &Reply, changed: bool, results: &[EditResult]) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("artwork paint edit")
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, results);
    document.clone()
}
fn history_document(reply: Reply) -> DocumentRef {
    let Outcome::History {
        document,
        changed: true,
        ..
    } = reply.result.unwrap()
    else {
        panic!("one history step")
    };
    document
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool, u64) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
        f.app.doc.editor.identity_epoch(),
    )
}
fn pixels(project: &Project, overridden: bool) {
    for (time, authored) in [
        (Time::from_millis(500), [255, 0, 0, 255]),
        (Time::from_millis(1500), [128, 0, 128, 255]),
    ] {
        let rgba = ct_engine::export::render_frame(project, time, [64, 48], None).unwrap();
        assert_eq!(rgba.len(), 64 * 48 * 4);
        // Fixed before execution: SVG red; Lottie local500ms/frame15 is the
        // ordinary midpoint between authored red/blue; the solid stroke is blue.
        for (x, y, color) in [
            (
                32usize,
                24usize,
                if overridden {
                    [0, 255, 0, 255]
                } else {
                    authored
                },
            ),
            (
                8,
                24,
                if overridden {
                    [255; 4]
                } else {
                    [0, 0, 255, 255]
                },
            ),
            (2, 2, [0, 0, 0, 255]),
        ] {
            let actual = &rgba[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
            assert!(
                actual.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 1),
                "{time:?} ({x},{y}): {actual:?} versus{color:?}"
            );
        }
    }
}

#[test]
fn actual_mcp_svg_lottie_solid_paints_render_normalize_reset_retry_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let first = f.clip;
    let owner = f.app.doc.editor.owner();
    let mut animation = None;
    let mut partner = None;
    let svg = svg();
    svg.validate().unwrap();
    let lottie = lottie();
    lottie.validate().unwrap();
    f.app.doc.editor.apply_untracked(|p| {
        p.settings.canvas = [64, 48];
        p.settings.background = [0, 0, 0, 255];
        let clip = &mut p.timeline.tracks[0].clips[0];
        clip.source = ClipSource::Svg(Arc::new(svg));
        clip.duration = Time::from_millis(1000);
        clip.name = Some("Retained SVG receiver".into());
        clip.audio.volume.set_at(Time(17), 0.25, true);
        p.timeline.add_track(1);
        let other = p
            .timeline
            .insert_clip(1, p.timeline.tracks[0].clips[0].clone())
            .unwrap();
        p.timeline.link_clips(&[first, other]).unwrap();
        partner = Some(other);
        p.timeline.tracks[1].hidden = true;
        let mut clip = Clip::new(
            Time::from_millis(1000),
            Time::from_millis(2000),
            ClipSource::Lottie(Arc::new(lottie)),
            Time::ZERO,
            Some(Time::from_millis(2000)),
        );
        clip.audio.volume.set_at(Time(19), 0.5, true);
        animation = Some(p.timeline.insert_clip(0, clip).unwrap());
        p.timeline.add_marker(Time(23), "Retained marker");
        p.timeline.captions.add(
            Time::from_millis(2500),
            Time::from_millis(2800),
            "Outside sampled frames".into(),
        );
    });
    let clips = [U64(first.0), U64(animation.unwrap().0)];
    f.app.set_selection(vec![first, partner.unwrap()]);
    let position = Time::from_millis(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((Time(7), Time::from_millis(2900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
    pixels(&original, false);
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
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    for tag in ["set_artwork_paint", "reset_artwork_paint"] {
        assert!(
            schema["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!(tag))
        );
    }
    let mut sequence = 1;
    let initial = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    for id in clips {
        assert!(initial.clips.iter().any(|row| row.id == id));
    }
    let operations = vec![
        set(clips[0], 0, false, [0, 255, 0, 255]),
        set(clips[0], 0, true, [255; 4]),
        set(clips[1], 1, false, [0, 255, 0, 255]),
        set(clips[1], 1, true, [255; 4]),
    ];
    let results = vec![
        EditResult::SetArtworkPaint { clip: clips[0] },
        EditResult::SetArtworkPaint { clip: clips[0] },
        EditResult::SetArtworkPaint { clip: clips[1] },
        EditResult::SetArtworkPaint { clip: clips[1] },
    ];
    let change = next(
        &mut sequence,
        Some(&initial.document),
        batch(operations.clone()),
    );
    let reply = exchange(&mut f, &send, &replies, &change);
    let mut document = edited(&reply, true, &results);
    let mut expected = original.clone();
    if let ClipSource::Svg(art) = &mut expected.timeline.tracks[0].clips[0].source {
        let shape = &mut Arc::make_mut(art).shapes[0];
        shape.fill.as_mut().unwrap().paint.override_color = Some([0, 255, 0, 255]);
        shape.stroke.as_mut().unwrap().paint.override_color = Some([255; 4]);
    } else {
        panic!("saved SVG")
    }
    if let ClipSource::Lottie(art) = &mut expected.timeline.tracks[0].clips[1].source {
        let shape = &mut Arc::make_mut(art).layers[1].shapes[0];
        shape.fill.as_mut().unwrap().paint.override_color = Some([0, 255, 0, 255]);
        shape.stroke.as_mut().unwrap().paint.override_color = Some([255; 4]);
    } else {
        panic!("saved Lottie")
    }
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only addressed solid overrides change, never linked partners or animation"
    );
    pixels(f.app.root_project(), true);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    let req = next(&mut sequence, Some(&document), batch(operations.clone()));
    edited(&exchange(&mut f, &send, &replies, &req), false, &results);
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&document),
        batch(vec![
            reset(clips[0], 0, false),
            set(clips[0], 0, false, [0, 255, 0, 255]),
        ]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &req),
        false,
        &[
            EditResult::ResetArtworkPaint { clip: clips[0] },
            EditResult::SetArtworkPaint { clip: clips[0] },
        ],
    );
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&document),
        batch(vec![
            reset(clips[0], 0, false),
            set(clips[1], 1, false, [7, 8, 9, 255]),
            Edit::ResetArtworkPaint {
                clip: clips[1],
                layer_index: U64(2),
                shape_index: U64(0),
                stroke: false,
            },
        ]),
    );
    let error = exchange(&mut f, &send, &replies, &req).result.unwrap_err();
    assert_eq!((error.code, error.operation), (Code::NotFound, Some(2)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&initial.document),
        batch(vec![reset(clips[0], 0, false)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert!(read.clips.iter().any(|row| row.id == clips[1]));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let saved = f.path("embedded-paints.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    pixels(reopened.root_project(), true);
    let req = next(&mut sequence, Some(&document), Command::Undo {});
    document = history_document(exchange(&mut f, &send, &replies, &req));
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    pixels(f.app.root_project(), false);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &original);
    let req = next(&mut sequence, Some(&document), Command::Redo {});
    document = history_document(exchange(&mut f, &send, &replies, &req));
    assert_eq!(f.app.root_project(), &expected);
    pixels(f.app.root_project(), true);
    let restore = vec![
        set(clips[0], 0, false, [255, 0, 0, 255]),
        reset(clips[0], 0, true),
        set(clips[1], 1, false, [255, 0, 0, 255]),
        reset(clips[1], 1, true),
    ];
    let restore_results = vec![
        EditResult::SetArtworkPaint { clip: clips[0] },
        EditResult::ResetArtworkPaint { clip: clips[0] },
        EditResult::SetArtworkPaint { clip: clips[1] },
        EditResult::ResetArtworkPaint { clip: clips[1] },
    ];
    let req = next(&mut sequence, Some(&document), batch(restore));
    document = edited(
        &exchange(&mut f, &send, &replies, &req),
        true,
        &restore_results,
    );
    assert_eq!(
        f.app.root_project(),
        &original,
        "original-color set resumes Lottie RGB animation without erasing tracks"
    );
    pixels(f.app.root_project(), false);
    let saved = f.path("embedded-paints-reset.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &original);
    pixels(reopened.root_project(), false);
    let h = history(&f);
    let req = next(
        &mut sequence,
        Some(&document),
        batch(vec![reset(clips[1], 1, false)]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &req),
        false,
        &[EditResult::ResetArtworkPaint { clip: clips[1] }],
    );
    assert_eq!(history(&f), h);
    let undo_id = f.app.doc.editor.undo_id();
    f.app.reopen_live_edit(undo_id, "Human artwork gesture");
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let req = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![reset(clips[1], 1, false)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    f.app.finish_live_edit();
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let req = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![reset(clips[1], 1, false)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    f.app.state.pending = None;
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
    // Observe unrelated legacy floats only after the manual gesture finishes.
    f.app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].clips[0].audio.volume.value = f32::from_bits(0x7fc00023)
    });
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let held = match &f.app.project().timeline.tracks[0].clips[0].source {
        ClipSource::Svg(art) => Arc::clone(art),
        _ => unreachable!(),
    };
    let req = next(
        &mut sequence,
        Some(&read.document),
        batch(vec![
            set(clips[0], 0, false, [7, 8, 9, 255]),
            reset(clips[0], 0, false),
        ]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &req),
        false,
        &[
            EditResult::SetArtworkPaint { clip: clips[0] },
            EditResult::ResetArtworkPaint { clip: clips[0] },
        ],
    );
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(history(&f), h);
    assert_eq!(
        f.app.project().timeline.tracks[0].clips[0]
            .audio
            .volume
            .value
            .to_bits(),
        0x7fc00023
    );
    let ClipSource::Svg(current) = &f.app.project().timeline.tracks[0].clips[0].source else {
        unreachable!()
    };
    assert!(Arc::ptr_eq(&held, current));
    assert_eq!(f.app.doc.editor.owner(), owner);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
