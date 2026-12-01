//! Actual Client/MCP SVG stop colors, generated pixels, one Undo and persistence.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, SvgGradientStopsInspection};
use ct_model::{
    Clip, ClipId, ClipSource, Group, Project, Timeline,
    svg::{
        SvgArtwork, SvgCap, SvgCommand, SvgFill, SvgGradientSpread, SvgGradientStop, SvgJoin,
        SvgLinearGradient, SvgPaint, SvgRadialGradient, SvgShape, SvgStroke,
    },
};
use std::sync::Arc;

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn current(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> DocumentRef {
    let result = fresh(f, send, replies, *sequence).document;
    *sequence += 1;
    result
}
fn set(clip: U64, stroke: bool, stop: u64, color: [u8; 4]) -> Edit {
    Edit::SetSvgGradientStopColor {
        clip,
        shape_index: U64(0),
        stroke,
        stop_index: U64(stop),
        color,
    }
}
fn reset(clip: U64, stroke: bool, stop: u64) -> Edit {
    Edit::ResetSvgGradientStopColor {
        clip,
        shape_index: U64(0),
        stroke,
        stop_index: U64(stop),
    }
}
fn batch(edits: Vec<Edit>) -> Command {
    Command::EditBatch { operations: edits }
}
fn read(clip: U64, stroke: bool, offset: u64, limit: u32) -> Command {
    Command::InspectSvgGradientStops {
        clip,
        shape_index: U64(0),
        stroke,
        offset: U64(offset),
        limit,
    }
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
fn edited(reply: &Reply, changed: bool, expected: &[EditResult]) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("gradient edit")
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, expected);
    document.clone()
}
fn result(clip: U64, stroke: bool, stop: u64, setting: bool) -> EditResult {
    if setting {
        EditResult::SetSvgGradientStopColor {
            clip,
            shape_index: U64(0),
            stroke,
            stop_index: U64(stop),
        }
    } else {
        EditResult::ResetSvgGradientStopColor {
            clip,
            shape_index: U64(0),
            stroke,
            stop_index: U64(stop),
        }
    }
}
fn page(reply: &Reply) -> &SvgGradientStopsInspection {
    let Outcome::SvgGradientStopsInfo { inspection } = reply.result.as_ref().unwrap() else {
        panic!("raw gradient stops")
    };
    inspection
}
fn readonly(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
) -> Reply {
    let model = format!("{:?}", f.app.root_project());
    let h = history(f);
    let owner = f.app.doc.editor.owner();
    let ui = (
        f.app.doc.editor.path().to_vec(),
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
        f.app.has_open_live_edit(),
        f.app.state.pending.is_some(),
    );
    let reply = exchange(f, send, replies, req);
    assert_eq!(format!("{:?}", f.app.root_project()), model);
    assert_eq!(history(f), h);
    assert_eq!(f.app.doc.editor.owner(), owner);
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
fn artwork() -> Arc<SvgArtwork> {
    let stop = SvgGradientStop {
        offset: 0.0,
        original: [255, 0, 0, 255],
        override_color: None,
        opacity: Some(1.0),
    };
    let paint = |gradient| SvgPaint {
        original: [255; 4],
        override_color: None,
        opacity: 1.0,
        gradient: Some(gradient),
    };
    let artwork = SvgArtwork {
        name: "Generated gradient fixture".into(),
        viewport: [64, 48],
        shapes: vec![SvgShape {
            path: vec![
                SvgCommand::Move([0.0, 0.0]),
                SvgCommand::Line([64.0, 0.0]),
                SvgCommand::Line([64.0, 48.0]),
                SvgCommand::Line([0.0, 48.0]),
                SvgCommand::Close,
            ],
            transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            fill: Some(SvgFill {
                paint: paint(0),
                even_odd: false,
            }),
            stroke: Some(SvgStroke {
                paint: paint(1),
                width: 1.0,
                cap: SvgCap::Butt,
                join: SvgJoin::Miter,
                miter_limit: 4.0,
                dash: None,
            }),
        }],
        clip_rects: Vec::new(),
        opacity_groups: Vec::new(),
        gradients: vec![
            SvgLinearGradient {
                start: [0.0, 0.0],
                end: [64.0, 0.0],
                spread: SvgGradientSpread::Reflect,
                stops: vec![
                    stop,
                    SvgGradientStop {
                        offset: 1.0,
                        ..stop
                    },
                ],
            }
            .into(),
            SvgRadialGradient {
                center: [32.0, 24.0],
                radius: 30.0,
                focal: Some([32.0, 24.0]),
                spread: SvgGradientSpread::Repeat,
                stops: vec![
                    stop,
                    SvgGradientStop {
                        offset: 1.0,
                        ..stop
                    },
                ],
            }
            .into(),
        ],
    };
    artwork.validate().unwrap();
    Arc::new(artwork)
}
fn frame(project: &Project, expected: [u8; 4]) {
    let rgba = ct_engine::export::render_frame(project, Time::ZERO, [64, 48], None).unwrap();
    assert_eq!(rgba.len(), 64 * 48 * 4);
    for (x, y) in [(16_usize, 12_usize), (32, 24), (48, 36)] {
        let pixel = &rgba[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        assert!(
            pixel
                .iter()
                .zip(expected)
                .all(|(actual, expected)| actual.abs_diff(expected) <= 1),
            "generated gradient ({x},{y}): {pixel:?}"
        );
    }
}
fn overrides(project: &mut Project, green: bool) {
    let ClipSource::Svg(art) = &mut project.timeline.tracks[0].clips[0].source else {
        unreachable!()
    };
    for stop in Arc::make_mut(art).gradients[0].stops_mut() {
        stop.override_color = green.then_some([0, 255, 0, 255]);
    }
}

#[test]
fn actual_mcp_svg_gradient_colors_pixels_undo_retry_reset_atomic_reopen_nested_guards_and_owner() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let clip = U64(f.clip.0);
    let child = ClipId(701);
    let mut group = None;
    let art = artwork();
    let owner = f.app.doc.editor.owner();
    f.app.doc.editor.apply_root_untracked(|project| {
        project.settings.canvas = [64, 48];
        let target = &mut project.timeline.tracks[0].clips[0];
        target.source = ClipSource::Svg(art.clone());
        target.name = Some("Retained name".into());
        target.audio.volume.set_at(Time(31), 0.25, true);
        project.timeline.add_track(1);
        let mut nested = Timeline::with_tracks(1);
        let mut target = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Svg(art.clone()),
            Time::ZERO,
            None,
        );
        target.id = child;
        nested.insert_clip(0, target).unwrap();
        group = Some(
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(Group::new(nested))),
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
                    ),
                )
                .unwrap(),
        );
        project.timeline.tracks[1].hidden = true;
        project.timeline.add_marker(Time(29), "Retained marker");
        project.timeline.captions.add(
            Time::from_millis(500),
            Time::from_millis(1000),
            "Retained caption".into(),
        );
    });
    let group = group.unwrap();
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time(17);
    f.app.player.seek(Time(17));
    f.app.state.timeline.range = Some((Time(3), Time(31)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    );
    let original = f.app.root_project().clone();
    let settings = f.app.settings.clone();
    frame(&original, [255, 0, 0, 255]);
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
    let initial = current(&mut f, &send, &replies, &mut sequence);
    let missing = next(&mut sequence, None, read(clip, false, 0, 64));
    assert_eq!(
        readonly(&mut f, &send, &replies, &missing)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let initial_read = next(&mut sequence, Some(&initial), read(clip, false, 0, 1));
    let before = readonly(&mut f, &send, &replies, &initial_read);
    assert_eq!(page(&before).total_count, U64(2));
    assert_eq!(page(&before).next_offset, Some(U64(1)));
    assert_eq!(page(&before).stops[0].override_color, None);
    let h = history(&f);
    let change = next(
        &mut sequence,
        Some(&initial),
        batch(vec![
            set(clip, false, 0, [0, 255, 0, 255]),
            set(clip, false, 1, [0, 255, 0, 255]),
        ]),
    );
    let changed = exchange(&mut f, &send, &replies, &change);
    let mut document = edited(
        &changed,
        true,
        &[result(clip, false, 0, true), result(clip, false, 1, true)],
    );
    let mut expected = original.clone();
    overrides(&mut expected, true);
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f).0, h.0 + 1);
    frame(f.app.root_project(), [0, 255, 0, 255]);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), changed);
    assert_eq!(history(&f), h);
    let read_req = next(&mut sequence, Some(&document), read(clip, false, 1, 64));
    let read_reply = readonly(&mut f, &send, &replies, &read_req);
    assert_eq!(page(&read_reply).stops[0].stop_index, U64(1));
    assert_eq!(
        page(&read_reply).stops[0].override_color,
        Some([0, 255, 0, 255])
    );
    assert!(page(&read_reply).next_offset.is_none());
    assert_eq!(readonly(&mut f, &send, &replies, &read_req), read_reply);
    for operations in [
        vec![set(clip, false, 0, [0, 255, 0, 255])],
        vec![reset(clip, false, 0), set(clip, false, 0, [0, 255, 0, 255])],
    ] {
        let results: Vec<_> = operations
            .iter()
            .map(|edit| match edit {
                Edit::SetSvgGradientStopColor { .. } => result(clip, false, 0, true),
                _ => result(clip, false, 0, false),
            })
            .collect();
        let equal = next(&mut sequence, Some(&document), batch(operations));
        edited(&exchange(&mut f, &send, &replies, &equal), false, &results);
        assert_eq!(history(&f), h);
    }
    let rollback = next(
        &mut sequence,
        Some(&document),
        batch(vec![
            set(clip, false, 0, [0, 0, 255, 255]),
            reset(clip, false, u64::MAX),
        ]),
    );
    let error = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!((error.code, error.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let stale = next(
        &mut sequence,
        Some(&initial),
        batch(vec![reset(clip, false, 0)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let path = f.path("generated-svg-gradient-green.ctproj");
    f.app.doc.save_as(&path).unwrap();
    let reopened = crate::document::Document::open(&path).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert_eq!(Project::load(&path).unwrap(), expected);
    frame(reopened.root_project(), [0, 255, 0, 255]);
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document: after,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one Undo")
    };
    document = after;
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    frame(f.app.root_project(), [255, 0, 0, 255]);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), changed);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &original);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    let Outcome::History {
        document: after,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("one Redo")
    };
    document = after;
    assert_eq!(f.app.root_project(), &expected);
    let stroke_set = next(
        &mut sequence,
        Some(&document),
        batch(vec![set(clip, true, 0, [0, 0, 255, 255])]),
    );
    document = edited(
        &exchange(&mut f, &send, &replies, &stroke_set),
        true,
        &[result(clip, true, 0, true)],
    );
    let ClipSource::Svg(art) = &mut expected.timeline.tracks[0].clips[0].source else {
        unreachable!()
    };
    Arc::make_mut(art).gradients[1].stops_mut()[0].override_color = Some([0, 0, 255, 255]);
    assert_eq!(f.app.root_project(), &expected);
    let normalization = next(
        &mut sequence,
        Some(&document),
        batch(vec![
            set(clip, true, 0, [255, 0, 0, 255]),
            reset(clip, false, 0),
            reset(clip, false, 1),
        ]),
    );
    document = edited(
        &exchange(&mut f, &send, &replies, &normalization),
        true,
        &[
            result(clip, true, 0, true),
            result(clip, false, 0, false),
            result(clip, false, 1, false),
        ],
    );
    assert_eq!(f.app.root_project(), &original);
    frame(f.app.root_project(), [255, 0, 0, 255]);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&document),
        batch(vec![
            reset(clip, false, 0),
            set(clip, true, 0, [255, 0, 0, 255]),
        ]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &equal),
        false,
        &[result(clip, false, 0, false), result(clip, true, 0, true)],
    );
    assert_eq!(history(&f), h);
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
    assert_eq!(f.app.doc.editor.owner(), owner);

    // Only a pure-family no-op is tested with legacy unrelated NaN geometry.
    f.app.doc.editor.apply_root_untracked(|project| {
        let ClipSource::Svg(art) = &mut project.timeline.tracks[0].clips[0].source else {
            unreachable!()
        };
        Arc::make_mut(art).shapes[0].transform[0] = f64::from_bits(0x7ff8000000000029);
    });
    document = current(&mut f, &send, &replies, &mut sequence);
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let net = next(
        &mut sequence,
        Some(&document),
        batch(vec![
            set(clip, false, 0, [0, 0, 255, 255]),
            reset(clip, false, 0),
        ]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &net),
        false,
        &[result(clip, false, 0, true), result(clip, false, 0, false)],
    );
    assert_eq!(history(&f), h);
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    f.app.doc.editor.apply_root_untracked(|project| {
        let ClipSource::Svg(art) = &mut project.timeline.tracks[0].clips[0].source else {
            unreachable!()
        };
        Arc::make_mut(art).shapes[0].transform[0] = 1.0;
    });
    document = current(&mut f, &send, &replies, &mut sequence);
    for live in [false, true] {
        if live {
            let undo = f.app.doc.editor.undo_id();
            f.app
                .reopen_live_edit(undo, "SVG read cannot finish human edit");
        } else {
            f.app.state.pending = Some(crate::app::Pending::Quit);
        }
        let h = history(&f);
        let equal = next(
            &mut sequence,
            Some(&document),
            batch(vec![reset(clip, false, 0)]),
        );
        assert_eq!(
            exchange(&mut f, &send, &replies, &equal)
                .result
                .unwrap_err()
                .code,
            Code::Busy
        );
        let read_req = next(&mut sequence, Some(&document), read(clip, false, 0, 64));
        assert_eq!(
            page(&readonly(&mut f, &send, &replies, &read_req)).total_count,
            U64(2)
        );
        assert_eq!(history(&f), h);
        if live {
            assert!(f.app.has_open_live_edit());
            f.app.finish_live_edit();
        } else {
            assert!(f.app.state.pending.is_some());
            f.app.state.pending = None;
        }
    }
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = true);
    document = current(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&document),
        batch(vec![reset(clip, false, 0)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &equal)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    let read_req = next(&mut sequence, Some(&document), read(clip, false, 0, 64));
    assert_eq!(
        page(&readonly(&mut f, &send, &replies, &read_req)).total_count,
        U64(2)
    );
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = false);
    document = current(&mut f, &send, &replies, &mut sequence);
    let hidden = next(
        &mut sequence,
        Some(&document),
        read(U64(child.0), false, 0, 64),
    );
    assert_eq!(
        readonly(&mut f, &send, &replies, &hidden)
            .result
            .unwrap_err()
            .code,
        Code::NotFound
    );
    let root_document = document.clone();
    assert!(f.app.doc.editor.focus(vec![group]));
    f.app.state.selection = vec![child];
    document = current(&mut f, &send, &replies, &mut sequence);
    let child_id = U64(child.0);
    let stale = next(
        &mut sequence,
        Some(&root_document),
        read(child_id, false, 0, 64),
    );
    assert_eq!(
        readonly(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let ancestor = next(&mut sequence, Some(&document), read(clip, false, 0, 64));
    assert_eq!(
        readonly(&mut f, &send, &replies, &ancestor)
            .result
            .unwrap_err()
            .code,
        Code::NotFound
    );
    let equal = next(
        &mut sequence,
        Some(&document),
        batch(vec![reset(child_id, false, 0)]),
    );
    edited(
        &exchange(&mut f, &send, &replies, &equal),
        false,
        &[result(child_id, false, 0, false)],
    );
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[1].clips[0].duration = Time::from_millis(3000);
        project.timeline.tracks[1].clips[0].source_len = Some(Time::from_millis(3000));
    });
    document = current(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&document),
        batch(vec![reset(child_id, false, 0)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &equal)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(history(&f), h);
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[1].clips[0].duration = Time::from_millis(2000);
        project.timeline.tracks[1].clips[0].source_len = Some(Time::from_millis(2000));
        project.timeline.tracks[1].locked = true;
    });
    document = current(&mut f, &send, &replies, &mut sequence);
    let equal = next(
        &mut sequence,
        Some(&document),
        batch(vec![reset(child_id, false, 0)]),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &equal)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let read_req = next(&mut sequence, Some(&document), read(child_id, true, 0, 64));
    let receipt = readonly(&mut f, &send, &replies, &read_req);
    assert_eq!(page(&receipt).total_count, U64(2));
    assert_eq!(page(&receipt).stops[0].override_color, None);
    assert_eq!(readonly(&mut f, &send, &replies, &read_req), receipt);
    f.app.state.pending = None;
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(&f);
    let replacement = f.app.doc.editor.clone();
    f.app.doc.editor = replacement;
    assert_ne!(f.app.doc.editor.owner(), owner);
    send.send(lines(&[call(100, &read_req)])).unwrap();
    let refused = answer(&mut f, &replies);
    assert_eq!(refused["result"]["isError"], true);
    assert!(refused["result"].get("structuredContent").is_none());
    assert!(!f.app.automation.view().enabled);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    assert_eq!(history(&f), h);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
