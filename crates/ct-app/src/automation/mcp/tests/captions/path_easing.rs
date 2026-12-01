//! Actual path easing and mixed point-family no-ops on linked generated Color.
use super::*;
use crate::automation::protocol::{
    ClipMotionPathInfo, DocumentRef, Edit, EditResult, I64, Inspection, TransitionEasing,
};
use ct_model::{
    Animatable, Clip, ClipSource, Easing, Group, Keyframe, Timeline, motion::MotionPath,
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
        panic!("path metadata")
    };
    page
}
fn set(clip: U64, easing: TransitionEasing) -> Edit {
    Edit::SetClipMotionPathEasing { clip, easing }
}
fn mixed(clip: U64) -> Vec<Edit> {
    vec![
        set(clip, TransitionEasing::EaseIn),
        Edit::InsertClipMotionPoint {
            clip,
            index: U64(1),
            x_millipixels: I64(100000),
            y_millipixels: I64(0),
        },
        set(clip, TransitionEasing::Hold),
        Edit::RemoveClipMotionPoint {
            clip,
            index: U64(1),
        },
        set(clip, TransitionEasing::EaseIn),
        Edit::SetClipMotionPoint {
            clip,
            index: U64(0),
            x_millipixels: I64(0),
            y_millipixels: I64(0),
        },
    ]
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

#[test]
fn actual_mcp_path_easing_all_keys_mixed_noop_rollback_one_undo_retry_reopen_and_guards() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let first = f.clip;
    let mut partner = None;
    let mut group = None;
    let owner = f.app.doc.editor.owner();
    f.app.doc.editor.apply_untracked(|p| {
        let clip = &mut p.timeline.tracks[0].clips[0];
        clip.transform.motion_path = Some(MotionPath {
            points: vec![[-0.0, 0.0], [200.0, 0.0], [400.0, 0.0]],
            progress: Animatable {
                value: -0.0,
                keyframes: vec![
                    Keyframe {
                        time: Time::ZERO,
                        value: -0.0,
                        easing: Easing::Linear,
                    },
                    Keyframe {
                        time: Time::from_millis(1000),
                        value: 0.25,
                        easing: Easing::Hold,
                    },
                    Keyframe {
                        time: clip.duration + Time(1),
                        value: 1.0,
                        easing: Easing::EaseOut,
                    },
                ],
            },
        });
        clip.source_in = Time(7);
        clip.transform.position.set_at(Time(11), [17.0, 23.0], true);
        clip.transform.rotation.set_at(Time(19), 12.5, true);
        clip.transform.crop.set_at(Time(29), [0.125; 4], true);
        clip.audio.volume.set_at(Time(31), 0.25, true);
        p.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(500),
            "Retained manual caption".into(),
        );
        p.timeline.add_marker(Time(37), "Retained marker");
        p.timeline.add_track(1);
        let other = p
            .timeline
            .insert_clip(1, p.timeline.tracks[0].clips[0].clone())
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
    crate::ui::groups::open(&mut f.app, group);
    f.app.set_selection(vec![first, partner.unwrap()]);
    let position = Time::from_millis(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((Time(7), Time::from_millis(1900)));
    let saved_ui = ui(&f);
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
    let clip = U64(first.0);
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
    let change = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![set(clip, TransitionEasing::EaseIn)],
        },
    );
    let reply = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("one path easing edit")
    };
    assert_eq!(
        operations,
        &vec![EditResult::SetClipMotionPathEasing { clip }]
    );
    let document = document.clone();
    let mut expected = original.clone();
    let timeline = expected.timeline.at_path_mut(&[group]).unwrap();
    let at = timeline.find(first).unwrap();
    timeline.tracks[at.track].clips[at.index]
        .transform
        .motion_path
        .as_mut()
        .unwrap()
        .set_easing(Easing::EaseIn);
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only easing changes; geometry, keys, partner and all other content stay exact"
    );
    let progress = &f
        .app
        .project()
        .timeline
        .clip(first)
        .unwrap()
        .transform
        .motion_path
        .as_ref()
        .unwrap()
        .progress;
    assert_eq!(progress.at(Time::from_millis(500)), 0.03125);
    assert_eq!(progress.value.to_bits(), (-0.0_f32).to_bits());
    assert_eq!(progress.keyframes[0].value.to_bits(), (-0.0_f32).to_bits());
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: mixed(clip),
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &req).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                set(clip, TransitionEasing::Hold),
                Edit::RemoveClipMotionPoint {
                    clip,
                    index: U64(u64::MAX),
                },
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
            operations: vec![set(clip, TransitionEasing::Hold)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &req)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let ClipMotionPathInfo::Saved { progress, .. } = read.clips[0].motion_path.as_ref().unwrap()
    else {
        panic!("existing raw path summary")
    };
    assert_eq!(progress.key_count, U64(3));
    assert!(
        progress
            .keys
            .iter()
            .all(|key| key.easing == TransitionEasing::EaseIn)
    );
    assert_eq!(
        progress.keys[2].time,
        I64((Time::from_millis(2000) + Time(1)).ticks())
    );
    let file = f.path("path-easing.ctproj");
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
    let clean_path = f
        .app
        .project()
        .timeline
        .clip(first)
        .unwrap()
        .transform
        .motion_path
        .clone();
    // Empty-key Some(empty path), absent path and attached layout remain distinct.
    for reason in 0..3 {
        f.app.doc.editor.apply_untracked(|p| {
            let at = p.timeline.find(first).unwrap();
            let clip = &mut p.timeline.tracks[at.track].clips[at.index];
            match reason {
                0 => {
                    let path = clip.transform.motion_path.as_mut().unwrap();
                    path.points.clear();
                    path.progress.keyframes.clear();
                }
                1 => clip.transform.motion_path = None,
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
                operations: vec![set(clip, TransitionEasing::Hold)],
            },
        );
        let result = exchange(&mut f, &send, &replies, &req).result;
        if reason == 0 {
            assert!(matches!(result, Ok(Outcome::Edited { changed: false, .. })));
        } else {
            assert_eq!(
                result.unwrap_err().code,
                if reason == 1 {
                    Code::NotFound
                } else {
                    Code::InvalidEdit
                }
            );
        }
        assert_eq!(format!("{:?}", f.app.root_project()), before);
        assert_eq!(history(&f), h);
        f.app.doc.editor.apply_untracked(|p| {
            let at = p.timeline.find(first).unwrap();
            let clip = &mut p.timeline.tracks[at.track].clips[at.index];
            clip.transform.motion_path = clean_path.clone();
            clip.timed_layout = None;
        });
    }
    let undo_id = f.app.doc.editor.undo_id();
    f.app.reopen_live_edit(undo_id, "Human path easing gesture");
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(clip, TransitionEasing::EaseIn)],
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
            operations: vec![set(clip, TransitionEasing::EaseIn)],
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
    // Observe legacy NaN only after the manual gesture has finished.
    f.app.doc.editor.apply_untracked(|p| {
        let at = p.timeline.find(first).unwrap();
        let clip = &mut p.timeline.tracks[at.track].clips[at.index];
        clip.audio.volume.value = f32::NAN;
        let path = clip.transform.motion_path.as_mut().unwrap();
        path.progress.value = f32::from_bits(0x7fc00023);
        path.progress.keyframes[1].value = f32::from_bits(0x7fc00029);
        path.points[2][0] = f32::INFINITY;
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let epoch = f.app.doc.editor.identity_epoch();
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: mixed(clip),
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &req).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.identity_epoch(), epoch);
    assert_eq!(
        f.app
            .project()
            .timeline
            .clip(first)
            .unwrap()
            .transform
            .motion_path
            .as_ref()
            .unwrap()
            .progress
            .keyframes[1]
            .value
            .to_bits(),
        0x7fc00029
    );
    f.app.doc.editor.apply_root_untracked(|p| {
        let at = p.timeline.find(group).unwrap();
        p.timeline.tracks[at.track].locked = true;
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(clip, TransitionEasing::EaseIn)],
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
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(wrapper.duration);
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch {
            operations: vec![set(clip, TransitionEasing::EaseIn)],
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
