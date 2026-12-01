//! Real Client/MCP format edits preserve timeline clocks and focused read meanings.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, Inspection};
use ct_model::{Clip, ClipId, ClipSource, FrameRate, Group, Timeline};
fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
) -> Reply {
    send.send(lines(&[call(100, req)])).unwrap();
    typed(&answer(f, replies))
}
fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn inspect(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> Inspection {
    let req = next(
        sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(page) = exchange(f, send, replies, &req).result.unwrap() else {
        panic!("inspect")
    };
    page
}
fn set(canvas: [u32; 2], num: u32, den: u32) -> Edit {
    Edit::SetProjectFormat {
        canvas,
        frame_rate_num: num,
        frame_rate_den: den,
    }
}
fn changed() -> Edit {
    set([96, 64], 60000, 2002)
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn frame(project: &ct_model::Project) {
    let [w, h] = project.settings.canvas;
    let pixels = ct_engine::export::render_frame(project, Time::ZERO, [w, h], None).unwrap();
    assert_eq!(pixels.len(), w as usize * h as usize * 4);
    for (x, y, expected) in [
        (2, 2, project.settings.background),
        (w as usize / 2, h as usize / 2, [255, 0, 0, 255]),
    ] {
        let at = (y * w as usize + x) * 4;
        assert!(
            pixels[at..at + 4]
                .iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 1)
        );
    }
}
#[test]
fn actual_mcp_project_format_exact_rate_ticks_dimensions_retry_undo_reopen_and_guards() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let mut group = None;
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [64, 48];
        project.settings.frame_rate = FrameRate::FPS_30;
        project.settings.background = [7, 19, 31, 255];
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.source = ClipSource::Color([255, 0, 0, 255]);
        clip.transform.scale.value = 0.5;
        clip.transform.position.set_at(Time(17), [0.0, 0.0], true);
        project.timeline.captions.add(
            Time::from_millis(100) + Time(3),
            Time::from_millis(500) + Time(7),
            "Unretimed caption".into(),
        );
        let mut child = Timeline::with_tracks(1);
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([0, 255, 0, 255]),
            Time::ZERO,
            None,
        );
        clip.id = ClipId(701);
        child.insert_clip(0, clip).unwrap();
        let mut saved_group = Group::new(child);
        saved_group.canvas = Some([32, 24]);
        project.timeline.add_track(1);
        group = Some(
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(saved_group)),
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
                    ),
                )
                .unwrap(),
        );
        project.timeline.tracks[1].hidden = true;
        project.timeline.add_track(2);
    });
    let group = group.unwrap();
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time(17);
    f.app.state.timeline.range = Some((Time(1), Time(111)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
    frame(&original);
    assert_eq!(
        original.settings.frame_rate.frame_duration().ticks(),
        23520000
    );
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
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    let change = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![changed()],
        },
    );
    let receipt = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = receipt.result.as_ref().unwrap()
    else {
        panic!("format edit")
    };
    let document = document.clone();
    assert_eq!(operations, &vec![EditResult::SetProjectFormat {}]);
    let mut expected = original.clone();
    expected.settings.canvas = [96, 64];
    expected.settings.frame_rate = FrameRate {
        num: 60000,
        den: 2002,
    };
    assert_eq!(f.app.root_project(), &expected);
    frame(f.app.root_project());
    assert_eq!(
        f.app
            .root_project()
            .settings
            .frame_rate
            .frame_duration()
            .ticks(),
        23543520
    );
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .transform
            .position
            .keyframes[0]
            .time,
        Time(17)
    );
    assert_eq!(
        f.app.root_project().timeline.tracks[0].clips[0]
            .duration
            .ticks(),
        1411200000
    );
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(read.canvas, [96, 64]);
    let rate = read.frame_rate.unwrap();
    assert_eq!((rate.num, rate.den), (U64(60000), U64(2002)));
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), receipt);
    assert_eq!(history(&f), h);
    for operations in [vec![changed()], vec![set([64, 48], 30, 1), changed()]] {
        let req = next(
            &mut sequence,
            Some(&document),
            Command::EditBatch { operations },
        );
        assert!(matches!(
            exchange(&mut f, &send, &replies, &req).result,
            Ok(Outcome::Edited { changed: false, .. })
        ));
        assert_eq!(history(&f), h);
        assert_eq!(f.app.root_project(), &expected);
    }
    let rollback = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                set([80, 60], 24, 1),
                Edit::RenameClip {
                    clip: U64(u64::MAX),
                    name: None,
                },
            ],
        },
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &expected);
    let stale = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![changed()],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let saved = f.path("project-format.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    frame(reopened.root_project());
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    frame(f.app.root_project());
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), receipt);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &original);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.settings, settings);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let noop = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![changed()],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    let mixed = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![
                Edit::SetCanvasBackground { rgba: [1, 2, 3, 4] },
                set([64, 48], 30, 1),
                changed(),
                Edit::SetCanvasBackground {
                    rgba: expected.settings.background,
                },
            ],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &mixed).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    f.app
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].clips[0].audio.volume.value = 1.0);
    assert_eq!(f.app.root_project(), &expected);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[2].locked = true);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![changed()],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &equal)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(history(&f), h);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[2].locked = false);
    let draft = crate::project_format::FormatDraft::from_project(f.app.root_project());
    f.app.state.project_format.draft = Some(draft);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![changed()],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &equal)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert_eq!(history(&f), h);
    assert_eq!(f.app.state.project_format.draft, Some(draft));
    f.app.state.project_format.draft = None;
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![changed()],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &equal)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert_eq!(history(&f), h);
    assert_eq!(f.app.state.pending, Some(crate::app::Pending::Quit));
    f.app.state.pending = None;
    let id = f.app.doc.editor.undo_id();
    assert!(id.is_some());
    f.app.reopen_live_edit(id, "Human project format");
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![changed()],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &equal)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert!(f.app.has_open_live_edit());
    assert_eq!(history(&f), h);
    f.app.finish_live_edit();
    assert!(f.app.doc.editor.focus(vec![group]));
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(read.canvas, [32, 24]);
    assert_eq!(read.frame_rate.unwrap().num, U64(60000));
    let h = history(&f);
    let before = f.app.root_project().clone();
    let focus = f.app.doc.editor.path().to_vec();
    let equal = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![changed()],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &equal)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.path(), focus);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}

#[test]
fn actual_mcp_project_format_batch_order_uses_the_current_grid_and_one_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    use crate::automation::edits::clip_speed_api_tests::{DECLARED_BYTES, install};
    use ct_model::Speed;
    let mut lengths = Vec::new();
    for format_first in [true, false] {
        let mut f = Fixture::new();
        let source = f.path("declared-format-order.bin");
        let (first, partner, _) = install(&mut f.app, &source);
        f.app
            .doc
            .editor
            .apply_untracked(|p| p.settings.canvas = [64, 48]);
        let original = f.app.root_project().clone();
        let ui = (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range,
        );
        let expected_rate = if format_first {
            FrameRate { num: 1, den: 1 }
        } else {
            FrameRate::FPS_30
        };
        let mut expected = original.clone();
        expected
            .timeline
            .set_speed(
                &[first, partner],
                Speed::from_ppm(1_300_000),
                Some(expected_rate),
            )
            .unwrap();
        expected.settings.frame_rate = FrameRate { num: 1, den: 1 };
        let expected_ticks = if format_first {
            1_411_200_000
        } else {
            1_081_920_000
        };
        assert_eq!(
            expected.timeline.clip(first).unwrap().duration.ticks(),
            expected_ticks
        );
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
        let initial = inspect(&mut f, &send, &replies, &mut sequence);
        let format = set([64, 48], 1, 1);
        let speed = Edit::SetClipSpeed {
            clip: U64(first.0),
            speed_ppm: U64(1_300_000),
        };
        let operations = if format_first {
            vec![format, speed]
        } else {
            vec![speed, format]
        };
        let req = next(
            &mut sequence,
            Some(&initial.document),
            Command::EditBatch { operations },
        );
        let receipt = exchange(&mut f, &send, &replies, &req);
        let Outcome::Edited {
            document,
            changed: true,
            ..
        } = receipt.result.as_ref().unwrap()
        else {
            panic!("ordered batch")
        };
        let document = document.clone();
        assert_eq!(f.app.root_project(), &expected);
        let actual_ticks = f
            .app
            .root_project()
            .timeline
            .clip(first)
            .unwrap()
            .duration
            .ticks();
        assert_eq!(actual_ticks, expected_ticks);
        lengths.push(actual_ticks);
        let h = history(&f);
        assert_eq!(exchange(&mut f, &send, &replies, &req), receipt);
        assert_eq!(history(&f), h);
        let undo = next(&mut sequence, Some(&document), Command::Undo {});
        let Outcome::History {
            document,
            changed: true,
            ..
        } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
        else {
            panic!("one Undo")
        };
        assert_eq!(f.app.root_project(), &original);
        let redo = next(&mut sequence, Some(&document), Command::Redo {});
        assert!(matches!(
            exchange(&mut f, &send, &replies, &redo).result,
            Ok(Outcome::History { changed: true, .. })
        ));
        assert_eq!(f.app.root_project(), &expected);
        let saved = f.path("ordered-format.ctproj");
        f.app.doc.save_as(&saved).unwrap();
        assert_eq!(
            crate::document::Document::open(&saved)
                .unwrap()
                .root_project(),
            &expected
        );
        assert_eq!(std::fs::read(&source).unwrap(), DECLARED_BYTES);
        assert_eq!(
            (
                f.app.state.selection.clone(),
                f.app.state.playhead,
                f.app.state.timeline.range
            ),
            ui
        );
        drop(send);
        f.pump(|| completion.try_recv().ok()).unwrap();
        f.join_worker();
        f.close();
    }
    assert_eq!(lengths, [1_411_200_000, 1_081_920_000]);
}
