//! Actual authenticated read pages over generated embedded artwork metadata.
use super::focus_root::fresh;
use super::*;
use crate::automation::protocol::{ArtworkShapesInspection, DocumentRef};
use ct_model::{
    Clip, ClipId, ClipSource, FrameRate, Group, Timeline,
    lottie::{LottieArtwork, LottieLayer, LottiePaintTrack, LottieTrack, LottieTransform},
    svg::{SvgArtwork, SvgCap, SvgFill, SvgJoin, SvgPaint, SvgShape, SvgStroke},
};
use std::sync::Arc;

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut result = request(*sequence);
    *sequence += 1;
    result.document = document.cloned();
    result.command = command;
    result
}
fn command(clip: ClipId, layer: u64, offset: u64, limit: u32) -> Command {
    Command::InspectArtworkShapes {
        clip: U64(clip.0),
        layer_index: U64(layer),
        offset: U64(offset),
        limit,
    }
}
fn page(reply: &Reply) -> &ArtworkShapesInspection {
    let Outcome::ArtworkShapesInfo { inspection } = reply.result.as_ref().unwrap() else {
        panic!("raw artwork page expected")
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
        f.app.doc.editor.owner(),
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
            f.app.doc.editor.identity_epoch(),
            f.app.doc.editor.owner()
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
fn shape(index: usize) -> SvgShape {
    let paint = SvgPaint {
        original: [index as u8, 2, 3, 4],
        override_color: index.is_multiple_of(3).then_some([9, 8, 7, 6]),
        opacity: 0.25,
        gradient: (index % 3 == 1).then_some(usize::MAX),
    };
    SvgShape {
        path: Vec::new(),
        transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        fill: (!index.is_multiple_of(4)).then_some(SvgFill {
            paint,
            even_odd: false,
        }),
        stroke: index.is_multiple_of(2).then_some(SvgStroke {
            paint,
            width: 2.0,
            cap: SvgCap::Butt,
            join: SvgJoin::Miter,
            miter_limit: 4.0,
            dash: None,
        }),
    }
}
fn layer(shapes: Vec<SvgShape>) -> LottieLayer {
    LottieLayer {
        in_frame: 0.0,
        out_frame: 60.0,
        transform: LottieTransform::default(),
        opacity: LottieTrack::Static(50.0),
        shapes,
        paint_tracks: vec![LottiePaintTrack {
            shape: 1,
            stroke: false,
            color: LottieTrack::Static([0.0, 1.0, 0.0]),
        }],
        paint_opacity_tracks: Vec::new(),
        opacity_groups: Vec::new(),
        transform_groups: Vec::new(),
    }
}

#[test]
fn actual_mcp_artwork_pages_read_nested137_slots_refs_busy_locks_retry_and_observed_owner_without_changes()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let root_clip = f.clip;
    let child_clip = ClipId(701);
    let mut group = None;
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].source = ClipSource::Svg(Arc::new(SvgArtwork {
            name: "Private root name".into(),
            viewport: [16, 8],
            shapes: (0..2).map(shape).collect(),
            clip_rects: Vec::new(),
            opacity_groups: Vec::new(),
            gradients: Vec::new(),
        }));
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
        let clip = &mut child.tracks[0].clips[0];
        clip.source = ClipSource::Lottie(Arc::new(LottieArtwork {
            name: "Private child name".into(),
            viewport: [16, 8],
            frame_rate: FrameRate::FPS_30,
            in_frame: 0,
            out_frame: 60,
            layers: vec![layer(Vec::new()), layer((0..137).map(shape).collect())],
        }));
        clip.source_in = Time(-99);
        child.tracks[0].locked = true;
        project.timeline.add_track(1);
        group = Some(
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(Group::new(child))),
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
                    ),
                )
                .unwrap(),
        );
        project.timeline.tracks[1].locked = true;
        project
            .timeline
            .captions
            .add(Time(5), Time::from_millis(1000), "Retained caption".into());
        project.timeline.add_marker(Time(29), "Retained marker");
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
    let mut sequence = 1;
    let root = fresh(&mut f, &send, &replies, sequence).document;
    sequence += 1;
    let missing = next(&mut sequence, None, command(root_clip, 0, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &missing)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let root_request = next(&mut sequence, Some(&root), command(root_clip, 0, 0, 64));
    let root_reply = exchange(&mut f, &send, &replies, &root_request);
    assert_eq!(page(&root_reply).layer_count, U64(1));
    assert_eq!(page(&root_reply).shape_count, U64(2));
    assert_eq!(page(&root_reply).shapes.len(), 2);
    assert!(
        page(&root_reply).shapes[1]
            .fill
            .as_ref()
            .unwrap()
            .has_gradient
    );
    for (clip, layer_index) in [(root_clip, 1), (child_clip, 1), (group, 0)] {
        let invalid = next(
            &mut sequence,
            Some(&root),
            command(clip, layer_index, 0, 64),
        );
        assert_eq!(
            exchange(&mut f, &send, &replies, &invalid)
                .result
                .unwrap_err()
                .code,
            Code::NotFound
        );
    }
    assert!(f.app.doc.editor.focus(vec![group]));
    let undo = f.app.doc.editor.undo_id();
    f.app
        .reopen_live_edit(undo, "Artwork read cannot finish this human edit");
    f.app.state.pending = Some(crate::app::Pending::Quit);
    f.app.state.selection = vec![child_clip];
    f.app.state.playhead = Time(23);
    f.app.player.seek(Time(23));
    f.app.state.timeline.range = Some((Time(7), Time(47)));
    let stale = next(&mut sequence, Some(&root), command(child_clip, 1, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let focused = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert!(focused.scope_locked && focused.busy);
    let legacy = serde_json::to_vec(&focused.clips).unwrap();
    let current = focused.document;
    for index in 0..5 {
        let mut wrong = current.clone();
        match index {
            0 => wrong.token.push('x'),
            1 => wrong.instance.0 += 1,
            2 => wrong.epoch.0 += 1,
            3 => wrong.revision.0 += 1,
            _ => wrong.focus.clear(),
        }
        let invalid = next(&mut sequence, Some(&wrong), command(child_clip, 1, 0, 64));
        assert_eq!(
            exchange(&mut f, &send, &replies, &invalid)
                .result
                .unwrap_err()
                .code,
            Code::StaleDocument
        );
    }
    for (clip, layer_index) in [(root_clip, 0), (child_clip, 2), (child_clip, u64::MAX)] {
        let invalid = next(
            &mut sequence,
            Some(&current),
            command(clip, layer_index, 0, 64),
        );
        assert_eq!(
            exchange(&mut f, &send, &replies, &invalid)
                .result
                .unwrap_err()
                .code,
            Code::NotFound
        );
    }
    let empty = next(&mut sequence, Some(&current), command(child_clip, 0, 0, 64));
    let empty = exchange(&mut f, &send, &replies, &empty);
    assert_eq!(page(&empty).layer_count, U64(2));
    assert_eq!(page(&empty).shape_count, U64(0));
    assert!(page(&empty).shapes.is_empty() && page(&empty).next_offset.is_none());
    let first_request = next(&mut sequence, Some(&current), command(child_clip, 1, 0, 64));
    let first = exchange(&mut f, &send, &replies, &first_request);
    assert_eq!(page(&first).shapes.len(), 64);
    assert_eq!(page(&first).next_offset, Some(U64(64)));
    assert_eq!(exchange(&mut f, &send, &replies, &first_request), first);
    let mut all = page(&first).shapes.clone();
    for (offset, count, next_offset) in [(64, 64, Some(U64(128))), (128, 9, None)] {
        let request = next(
            &mut sequence,
            Some(&current),
            command(child_clip, 1, offset, 64),
        );
        let reply = exchange(&mut f, &send, &replies, &request);
        assert_eq!(page(&reply).document, current);
        assert_eq!(page(&reply).clip, U64(child_clip.0));
        assert_eq!(page(&reply).layer_count, U64(2));
        assert_eq!(page(&reply).layer_index, U64(1));
        assert_eq!(page(&reply).shape_count, U64(137));
        assert_eq!(page(&reply).shapes.len(), count);
        assert_eq!(page(&reply).next_offset, next_offset);
        all.extend(page(&reply).shapes.clone());
    }
    assert_eq!(all.len(), 137);
    for (index, row) in all.iter().enumerate() {
        assert_eq!(row.shape_index, U64(index as u64));
        assert_eq!(row.fill.is_some(), index % 4 != 0);
        assert_eq!(row.stroke.is_some(), index % 2 == 0);
        for paint in [&row.fill, &row.stroke].into_iter().flatten() {
            assert_eq!(paint.original, [index as u8, 2, 3, 4]);
            assert_eq!(
                paint.override_color,
                index.is_multiple_of(3).then_some([9, 8, 7, 6])
            );
            assert_eq!(paint.has_gradient, index % 3 == 1);
        }
    }
    assert_eq!(
        all[1].fill.as_ref().unwrap().original,
        [1, 2, 3, 4],
        "saved default, not green Lottie authored track or sampled opacity"
    );
    for offset in [137, u64::MAX] {
        let request = next(
            &mut sequence,
            Some(&current),
            command(child_clip, 1, offset, 64),
        );
        let reply = exchange(&mut f, &send, &replies, &request);
        assert_eq!(page(&reply).shape_count, U64(137));
        assert!(page(&reply).shapes.is_empty() && page(&reply).next_offset.is_none());
    }
    for limit in [0, 65] {
        let invalid = next(
            &mut sequence,
            Some(&current),
            command(child_clip, 1, 0, limit),
        );
        assert_eq!(
            exchange(&mut f, &send, &replies, &invalid)
                .result
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(serde_json::to_vec(&read.clips).unwrap(), legacy);
    assert!(f.app.has_open_live_edit() && f.app.state.pending.is_some());
    f.app.state.pending = None;
    f.app.finish_live_edit();
    assert!(f.app.doc.editor.focus(Vec::new()));
    let stale = next(&mut sequence, Some(&current), command(child_clip, 1, 0, 64));
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &first_request),
        first,
        "exact retry retains old focused page after observed focus change"
    );
    let model = serde_json::to_vec(f.app.root_project()).unwrap();
    let counters = (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
    );
    let owner = f.app.doc.editor.owner();
    let replacement = f.app.doc.editor.clone();
    f.app.doc.editor = replacement;
    assert_ne!(f.app.doc.editor.owner(), owner);
    send.send(lines(&[call(100, &first_request)])).unwrap();
    let refused = answer(&mut f, &replies);
    assert_eq!(refused["result"]["isError"], true);
    assert!(refused["result"].get("structuredContent").is_none());
    assert!(!f.app.automation.view().enabled);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), model);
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
