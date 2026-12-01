//! Both checked progress timing routes through an authenticated Client/MCP session.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, I64, Inspection};
use ct_model::{
    Animatable, Clip, ClipSource, Easing, Group, Timeline,
    behavior::{Behavior, BehaviorKind, BehaviorPhase},
    motion::MotionPath,
    timed_layout,
};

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
        panic!("progress metadata")
    };
    page
}
fn behavior(clip: U64, start: Time, duration: Time) -> Edit {
    Edit::SetClipBehaviorTiming {
        clip,
        index: U64(0),
        start: I64(start.ticks()),
        duration: I64(duration.ticks()),
    }
}
fn path(clip: U64, duration: Time) -> Edit {
    Edit::SetClipMotionPathDuration {
        clip,
        duration: I64(duration.ticks()),
    }
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn ui(f: &Fixture) -> (Vec<ct_model::ClipId>, Time, Time, Option<(Time, Time)>) {
    (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    )
}
fn recipe(clip: &Clip) -> timed_layout::Recipe {
    let channels = timed_layout::Channels::capture(clip);
    timed_layout::Recipe {
        role: timed_layout::Role::Screen,
        local_start: Time::ZERO,
        sequence: timed_layout::Sequence {
            duration: clip.duration,
            options: timed_layout::Options::default(),
            segments: vec![timed_layout::Segment {
                start: Time::ZERO,
                preset: timed_layout::Preset::ScreenOnly,
                transition: Time::ZERO,
                easing: Easing::Linear,
            }],
        },
        baseline: channels.clone(),
        expected: channels,
        guard: timed_layout::Guard {
            source: timed_layout::Source {
                media: ct_model::MediaId(7),
                video_stream: Some(0),
                audio_stream: None,
            },
            source_in: clip.source_in,
            source_len: clip.source_len,
            duration: clip.duration,
            speed: clip.speed,
            canvas: [640, 360],
            natural_size: [640, 360],
            rotation: clip.transform.rotation.clone(),
        },
    }
}
fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

#[test]
fn actual_mcp_behavior_and_path_timing_anchoring_noop_atomic_retry_one_undo_reopen_and_guards() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let first = f.clip;
    let mut path_id = None;
    let mut partner = None;
    let mut group = None;
    let owner = f.app.doc.editor.owner();
    f.app.doc.editor.apply_untracked(|p| {
        let clip = &mut p.timeline.tracks[0].clips[0];
        let mut row = Behavior::new(BehaviorKind::Fade, BehaviorPhase::Entry, clip.duration);
        row.amount = -0.0;
        row.cycles = 7.25;
        row.progress = Animatable::constant(-0.0);
        for (time, value, easing) in [
            (-200, -0.0, Easing::Linear),
            (200, 0.25, Easing::Hold),
            (600, 1.0, Easing::EaseOut),
        ] {
            row.progress.set_at(ms(time), value, true);
            row.progress.keyframes.last_mut().unwrap().easing = easing;
        }
        clip.transform.behaviors = vec![
            row,
            Behavior::new(BehaviorKind::Slide, BehaviorPhase::Exit, clip.duration),
        ];
        clip.source_in = Time(7);
        clip.transform.position.set_at(Time(11), [17.0, 23.0], true);
        clip.audio.volume.set_at(Time(31), 0.25, true);
        clip.timed_layout = Some(recipe(clip));
        p.timeline
            .captions
            .add(Time::ZERO, ms(500), "Retained manual caption".into());
        p.timeline.add_marker(Time(29), "Retained marker");
        p.timeline.add_track(1);
        p.timeline.add_track(2);
        let mut clip = Clip::new(
            Time::ZERO,
            ms(2000),
            ClipSource::Color([60, 80, 100, 255]),
            Time(17),
            None,
        );
        let mut motion =
            MotionPath::new(vec![[-3.0, 4.0], [9.0, 12.0], [17.0, 23.0]], clip.duration);
        motion.progress = Animatable::constant(-0.0);
        for (time, value, easing) in [
            (-500, -0.0, Easing::EaseIn),
            (-250, 0.25, Easing::Linear),
            (500, 1.0, Easing::Hold),
        ] {
            motion.progress.set_at(ms(time), value, true);
            motion.progress.keyframes.last_mut().unwrap().easing = easing;
        }
        clip.transform.motion_path = Some(motion);
        clip.transform.rotation.set_at(Time(19), 12.5, true);
        path_id = Some(p.timeline.insert_clip(1, clip).unwrap());
        let other = p
            .timeline
            .insert_clip(2, p.timeline.tracks[0].clips[0].clone())
            .unwrap();
        p.timeline.link_clips(&[first, other]).unwrap();
        partner = Some(other);
        let child = p.timeline.clone();
        let duration = child.end();
        p.timeline = Timeline::with_tracks(1);
        group = Some(
            p.timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        duration,
                        ClipSource::Group(Box::new(Group::new(child))),
                        Time::ZERO,
                        Some(duration),
                    ),
                )
                .unwrap(),
        );
    });
    let group = group.unwrap();
    let path_id = path_id.unwrap();
    let path_clip = U64(path_id.0);
    let clip = U64(first.0);
    crate::ui::groups::open(&mut f.app, group);
    f.app.set_selection(vec![first, partner.unwrap()]);
    let position = ms(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((Time(7), ms(1900)));
    let saved_ui = ui(&f);
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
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
    let changes = vec![
        behavior(clip, ms(-1000), ms(4000)),
        path(path_clip, ms(4000)),
    ];
    let change = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: changes.clone(),
        },
    );
    let reply = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("one progress timing transaction")
    };
    assert_eq!(
        operations,
        &vec![
            EditResult::SetClipBehaviorTiming {
                clip,
                index: U64(0)
            },
            EditResult::SetClipMotionPathDuration { clip: path_clip }
        ]
    );
    let document = document.clone();
    let mut expected = original.clone();
    let timeline = expected.timeline.at_path_mut(&[group]).unwrap();
    let at = timeline.find(first).unwrap();
    for (key, time) in timeline.tracks[at.track].clips[at.index]
        .transform
        .behaviors[0]
        .progress
        .keyframes
        .iter_mut()
        .zip([-1000, 1000, 3000])
    {
        key.time = ms(time);
    }
    let at = timeline.find(path_id).unwrap();
    for (key, time) in timeline.tracks[at.track].clips[at.index]
        .transform
        .motion_path
        .as_mut()
        .unwrap()
        .progress
        .keyframes
        .iter_mut()
        .zip([-500, 500, 3500])
    {
        key.time = ms(time);
    }
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only clocks change; behavior recipe, values/easing, points, linked partner and source clocks stay exact"
    );
    assert_eq!(
        f.app
            .project()
            .timeline
            .clip(first)
            .unwrap()
            .transform
            .behaviors[0]
            .progress
            .at(Time::ZERO),
        0.125
    );
    assert_eq!(
        f.app
            .project()
            .timeline
            .clip(path_id)
            .unwrap()
            .transform
            .motion_path
            .as_ref()
            .unwrap()
            .progress
            .at(Time::ZERO),
        0.03125
    );
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: changes.clone(),
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &req).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                behavior(clip, ms(-2000), ms(2000)),
                path(U64(u64::MAX), ms(4000)),
            ],
        },
    );
    let error = exchange(&mut f, &send, &replies, &req).result.unwrap_err();
    assert_eq!((error.code, error.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: changes.clone(),
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let file = f.path("progress-timing.ctproj");
    f.app.doc.save_as(&file).unwrap();
    assert_eq!(
        crate::document::Document::open(&file)
            .unwrap()
            .root_project(),
        &expected
    );
    assert_eq!(ui(&f), saved_ui);
    let req = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("one Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    assert_eq!(ui(&f), saved_ui);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.root_project(), &original);
    let req = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &req).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(ui(&f), saved_ui);
    assert_eq!(f.app.settings, settings);
    // Malformed and layout-owned paths refuse before equality and are restored
    // explicitly as fixture observations, without replacing this editor owner.
    let clean_path = f
        .app
        .project()
        .timeline
        .clip(path_id)
        .unwrap()
        .transform
        .motion_path
        .clone();
    for reason in 0..3 {
        f.app.doc.editor.apply_untracked(|p| {
            let at = p.timeline.find(path_id).unwrap();
            let clip = &mut p.timeline.tracks[at.track].clips[at.index];
            match reason {
                0 => clip.transform.motion_path = None,
                1 => {
                    clip.transform.motion_path.as_mut().unwrap().progress =
                        Animatable::constant(0.5)
                }
                2 => clip.timed_layout = Some(recipe(clip)),
                _ => unreachable!(),
            }
        });
        let read = inspect(&mut f, &send, &replies, &mut sequence);
        let before = format!("{:?}", f.app.root_project());
        let h = history(&f);
        let req = next(
            &mut sequence,
            Some(&read.document),
            Command::EditBatch {
                operations: vec![path(path_clip, ms(4000))],
            },
        );
        assert_eq!(
            exchange(&mut f, &send, &replies, &req)
                .result
                .unwrap_err()
                .code,
            if reason == 0 {
                Code::NotFound
            } else {
                Code::InvalidEdit
            }
        );
        assert_eq!(format!("{:?}", f.app.root_project()), before);
        assert_eq!(history(&f), h);
        f.app.doc.editor.apply_untracked(|p| {
            let at = p.timeline.find(path_id).unwrap();
            let clip = &mut p.timeline.tracks[at.track].clips[at.index];
            clip.transform.motion_path = clean_path.clone();
            clip.timed_layout = None;
        });
    }
    let undo_id = f.app.doc.editor.undo_id();
    f.app.reopen_live_edit(undo_id, "Human progress gesture");
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: changes.clone(),
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    f.app.finish_live_edit();
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: changes.clone(),
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    f.app.state.pending = None;
    // Legacy NaN observation comes only after the manual gesture is finished.
    f.app.doc.editor.apply_untracked(|p| {
        let at = p.timeline.find(first).unwrap();
        p.timeline.tracks[at.track].clips[at.index]
            .transform
            .behaviors[1]
            .amount = f32::NAN;
        let at = p.timeline.find(path_id).unwrap();
        p.timeline.tracks[at.track].clips[at.index]
            .transform
            .motion_path
            .as_mut()
            .unwrap()
            .points[0][0] = f32::from_bits(0x7fc00023);
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let epoch = f.app.doc.editor.identity_epoch();
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: changes.clone(),
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &req).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.identity_epoch(), epoch);
    // Mixed path-point and behavior/path timing no-ops own the same two slots.
    let mut mixed = changes.clone();
    mixed.push(Edit::InsertClipMotionPoint {
        clip: U64(path_id.0),
        index: U64(0),
        x_millipixels: I64(1000),
        y_millipixels: I64(-2000),
    });
    mixed.push(Edit::RemoveClipMotionPoint {
        clip: U64(path_id.0),
        index: U64(0),
    });
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch { operations: mixed },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &req).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.identity_epoch(), epoch);
    f.app.doc.editor.apply_root_untracked(|p| {
        let at = p.timeline.find(group).unwrap();
        p.timeline.tracks[at.track].locked = true;
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: changes.clone(),
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    f.app.doc.editor.apply_root_untracked(|p| {
        let at = p.timeline.find(group).unwrap();
        p.timeline.tracks[at.track].locked = false;
        let wrapper = &mut p.timeline.tracks[at.track].clips[at.index];
        wrapper.duration = ms(3000);
        wrapper.source_len = Some(wrapper.duration);
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: changes,
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.owner(), owner);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
