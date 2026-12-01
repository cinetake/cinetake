//! Existing behavior UI easing through the authenticated Client/MCP service.
use super::*;
use crate::automation::protocol::{
    ClipBehaviorKind, ClipBehaviorPhase, DocumentRef, Edit, EditResult, Inspection,
    TransitionEasing,
};
use ct_model::{
    Animatable, Clip, ClipSource, Easing, Group, Timeline,
    behavior::{Behavior, BehaviorKind, BehaviorPhase},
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
        panic!("behavior metadata")
    };
    page
}
fn set(clip: U64, index: u64, easing: TransitionEasing) -> Edit {
    Edit::SetClipBehaviorEasing {
        clip,
        index: U64(index),
        easing,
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

#[test]
fn actual_mcp_behavior_easing_all_keys_empty_and_family_noop_rollback_retry_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let first = f.clip;
    let mut partner = None;
    let mut group = None;
    let owner = f.app.doc.editor.owner();
    f.app.doc.editor.apply_untracked(|project| {
        let clip = &mut project.timeline.tracks[0].clips[0];
        let mut row = Behavior::new(BehaviorKind::Fade, BehaviorPhase::Entry, clip.duration);
        row.amount = -0.0;
        row.cycles = 7.25;
        row.progress = Animatable::constant(-0.0);
        row.progress.set_at(Time::ZERO, -0.0, true);
        row.progress.set_at(Time::from_millis(1000), 0.25, true);
        row.progress.set_at(clip.duration, 1.0, true);
        row.progress.keyframes[0].easing = Easing::Linear;
        row.progress.keyframes[1].easing = Easing::Hold;
        row.progress.keyframes[2].easing = Easing::EaseOut;
        let mut empty = row.clone();
        empty.amount = 0.75;
        empty.progress = Animatable::constant(-0.0);
        clip.transform.behaviors = vec![
            row,
            empty,
            Behavior::new(BehaviorKind::Slide, BehaviorPhase::Exit, clip.duration),
        ];
        clip.source_in = Time(7);
        clip.transform.position.set_at(Time(11), [17.0, 23.0], true);
        clip.transform.rotation.set_at(Time(19), 12.5, true);
        clip.transform.crop.value = [-0.0, 0.125, 0.25, 0.375];
        clip.audio.volume.set_at(Time(31), 0.25, true);
        clip.timed_layout = Some(recipe(clip));
        project.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(500),
            "Retained manual caption".into(),
        );
        project.timeline.add_marker(Time(29), "Retained marker");
        project.timeline.add_track(1);
        let other = project
            .timeline
            .insert_clip(1, project.timeline.tracks[0].clips[0].clone())
            .unwrap();
        project.timeline.link_clips(&[first, other]).unwrap();
        partner = Some(other);
        let child = project.timeline.clone();
        let duration = child.end();
        project.timeline = Timeline::with_tracks(1);
        group = Some(
            project
                .timeline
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
    let rows = &initial.clips[0].behaviors.as_ref().unwrap().behaviors;
    assert_eq!(rows[0].progress.key_count, U64(3));
    assert_eq!(rows[1].progress.key_count, U64(0));
    let changes = vec![
        set(clip, 0, TransitionEasing::EaseIn),
        set(clip, 1, TransitionEasing::Hold),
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
        panic!("one easing transaction")
    };
    assert_eq!(
        operations,
        &vec![
            EditResult::SetClipBehaviorEasing {
                clip,
                index: U64(0)
            },
            EditResult::SetClipBehaviorEasing {
                clip,
                index: U64(1)
            }
        ]
    );
    let document = document.clone();
    let mut expected = original.clone();
    let timeline = expected.timeline.at_path_mut(&[group]).unwrap();
    let at = timeline.find(first).unwrap();
    for key in &mut timeline.tracks[at.track].clips[at.index]
        .transform
        .behaviors[0]
        .progress
        .keyframes
    {
        key.easing = Easing::EaseIn;
    }
    assert_eq!(
        f.app.root_project(),
        &expected,
        "recipe, empty row, linked partner, clocks and all other content remain exact"
    );
    let row = &f
        .app
        .project()
        .timeline
        .clip(first)
        .unwrap()
        .transform
        .behaviors[0];
    assert_eq!(row.sample(Time::from_millis(500)).opacity, 0.03125);
    assert_eq!(
        row.progress.keyframes[0].value.to_bits(),
        (-0.0_f32).to_bits()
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
                set(clip, 0, TransitionEasing::Hold),
                set(clip, 99, TransitionEasing::Linear),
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
    let path = f.path("behavior-easing.ctproj");
    f.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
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
    let undo_id = f.app.doc.editor.undo_id();
    f.app.reopen_live_edit(undo_id, "Human behavior gesture");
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
    f.app.doc.editor.apply_untracked(|p| {
        let at = p.timeline.find(first).unwrap();
        let clip = &mut p.timeline.tracks[at.track].clips[at.index];
        clip.audio.volume.value = f32::NAN;
        clip.transform.behaviors[0].amount = f32::from_bits(0x7fc00023);
        clip.transform.behaviors[0].progress.value = f32::NAN;
    });
    let read = inspect(&mut f, &send, &replies, &mut sequence);
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let epoch = f.app.doc.editor.identity_epoch();
    let mut family = changes.clone();
    family.extend([
        Edit::AddClipBehavior {
            clip,
            behavior_kind: ClipBehaviorKind::Fade,
            behavior_phase: ClipBehaviorPhase::Entry,
        },
        Edit::SetClipBehaviorParameters {
            clip,
            index: U64(3),
            behavior_amount_ppm: U64(700000),
            behavior_cycles_ppm: U64(4500000),
        },
        set(clip, 3, TransitionEasing::Hold),
        Edit::RemoveClipBehavior {
            clip,
            index: U64(3),
        },
    ]);
    let req = next(
        &mut sequence,
        Some(&read.document),
        Command::EditBatch { operations: family },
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
