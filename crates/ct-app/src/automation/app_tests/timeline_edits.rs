//! Actual authenticated service calls on generated, device-free timelines.
use super::*;
use ct_model::animation::{Easing, Keyframe};

fn clip_mut(timeline: &mut Timeline, id: ClipId) -> &mut Clip {
    let at = timeline.find(id).unwrap();
    &mut timeline.tracks[at.track].clips[at.index]
}

fn color(start: Time, duration: Time) -> Clip {
    Clip::new(
        start,
        duration,
        ClipSource::Color([30, 90, 160, 255]),
        Time::ZERO,
        None,
    )
}

fn batch(f: &mut Fixture, sequence: u64, operations: Vec<Edit>) -> Reply {
    let reference = f
        .app
        .automation
        .session
        .as_ref()
        .unwrap()
        .document_ref(&f.app);
    f.rpc(request(
        sequence,
        Some(reference),
        Command::EditBatch { operations },
    ))
}

#[test]
fn actual_pipe_move_split_delete_preserves_sync_captions_selection_and_one_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let first = f.clip;
    let mut partner = first;
    let mut untouched = first;
    f.app.doc.editor.apply_untracked(|project| {
        let timeline = &mut project.timeline;
        timeline.add_track(1);
        timeline.add_track(2);
        partner = timeline
            .insert_clip(1, color(Time::ZERO, Time::from_millis(2000)))
            .unwrap();
        untouched = timeline
            .insert_clip(2, color(Time::ZERO, Time::from_millis(2000)))
            .unwrap();
        let group = timeline.new_sync_group_id();
        for id in [first, partner] {
            clip_mut(timeline, id).sync_group = Some(group);
        }
        timeline.link_clips(&[first, partner]).unwrap();
        clip_mut(timeline, first)
            .transform
            .rotation
            .set_at(Time::from_millis(1000), 30.0, true);
        timeline.captions.add(
            Time::from_millis(250),
            Time::from_millis(1750),
            "owned caption".into(),
        );
    });
    f.app.set_selection(vec![first, untouched]);
    f.connect();
    let original = f.app.root_project().clone();
    let undo = f.app.doc.editor.undo_id();
    let reference = inspect(&mut f, 1).document;
    let request = request(
        2,
        Some(reference),
        Command::EditBatch {
            operations: vec![
                Edit::MoveClips {
                    clips: vec![U64(first.0)],
                    delta: I64(Time::from_millis(500).ticks()),
                },
                Edit::SplitClip {
                    clip: U64(first.0),
                    time: I64(Time::from_millis(1500).ticks()),
                },
                Edit::DeleteClips {
                    clips: vec![U64(first.0)],
                },
            ],
        },
    );
    let reply = f.rpc(request.clone());
    let Outcome::Edited {
        changed: true,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("{reply:?}")
    };
    let EditResult::SplitClip { created, .. } = &operations[1] else {
        panic!("missing split receipt")
    };
    assert_eq!(created.len(), 2);
    let timeline = &f.app.project().timeline;
    assert!(timeline.clip(first).is_none() && timeline.clip(partner).is_none());
    let rights: Vec<_> = created
        .iter()
        .map(|id| timeline.clip(ClipId(id.0)).unwrap())
        .collect();
    for right in &rights {
        assert_eq!(
            (right.start, right.end(), right.source_in),
            (
                Time::from_millis(1500),
                Time::from_millis(2500),
                Time::from_millis(1000)
            )
        );
    }
    assert_eq!(rights[0].sync_group, rights[1].sync_group);
    assert!(rights[0].sync_group.is_some());
    assert_eq!(rights[0].edit_link, rights[1].edit_link);
    assert_eq!(rights[0].transform.rotation.keyframes[0].time, Time::ZERO);
    assert_eq!(timeline.captions.cues.len(), 1);
    assert_eq!(
        (
            timeline.captions.cues[0].start,
            timeline.captions.cues[0].end
        ),
        (Time::from_millis(1500), Time::from_millis(2250))
    );
    assert_eq!(f.app.state.selection, vec![untouched]);
    let edited = f.app.root_project().clone();
    let revision = f.app.doc.editor.revision();
    let history = f.app.doc.editor.undo_id();
    assert_eq!(f.rpc(request), reply);
    assert_eq!(
        (f.app.doc.editor.revision(), f.app.doc.editor.undo_id()),
        (revision, history)
    );
    let undone = f.rpc(super::request(3, Some(document(&reply)), Command::Undo {}));
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(f.app.doc.editor.undo_id(), undo);
    assert!(
        !f.app.doc.editor.can_undo(),
        "the entire batch is one history entry"
    );
    f.rpc(super::request(4, Some(document(&undone)), Command::Redo {}))
        .result
        .unwrap();
    assert_eq!(f.app.root_project(), &edited);
    f.close();
}

#[test]
fn actual_pipe_refusals_roll_back_prefixes_and_keep_saved_partner_locks() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for explicit in [false, true] {
        let mut f = Fixture::new();
        let first = f.clip;
        f.app.doc.editor.apply_untracked(|project| {
            let timeline = &mut project.timeline;
            timeline.add_track(1);
            let partner = timeline
                .insert_clip(1, color(Time::ZERO, Time::from_millis(2000)))
                .unwrap();
            if explicit {
                timeline.link_clips(&[first, partner]).unwrap();
            } else {
                let group = timeline.new_sync_group_id();
                for id in [first, partner] {
                    clip_mut(timeline, id).sync_group = Some(group);
                }
            }
            timeline.tracks[1].locked = true;
        });
        f.app.set_selection(vec![first]);
        f.connect();
        let original = f.app.root_project().clone();
        let history = f.app.doc.editor.undo_id();
        let revision = f.app.doc.editor.revision();
        for (index, edit) in [
            Edit::MoveClips {
                clips: vec![U64(first.0)],
                delta: I64(Time::from_millis(500).ticks()),
            },
            Edit::SplitClip {
                clip: U64(first.0),
                time: I64(Time::from_millis(1000).ticks()),
            },
            Edit::DeleteClips {
                clips: vec![U64(first.0)],
            },
        ]
        .into_iter()
        .enumerate()
        {
            let reply = batch(
                &mut f,
                index as u64 + 1,
                vec![
                    Edit::RenameClip {
                        clip: U64(first.0),
                        name: Some("must roll back".into()),
                    },
                    edit,
                ],
            );
            let failure = reply.result.unwrap_err();
            assert_eq!((failure.code, failure.operation), (Code::Locked, Some(1)));
            assert_eq!(f.app.root_project(), &original);
            assert_eq!(
                (f.app.doc.editor.undo_id(), f.app.doc.editor.revision()),
                (history, revision)
            );
            assert_eq!(f.app.state.selection, vec![first]);
        }
        f.close();
    }
}

#[test]
fn actual_pipe_checked_time_bounds_reject_overflow_but_admit_exact_large_times() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let id = U64(f.clip.0);
    f.connect();
    let original = f.app.root_project().clone();
    let history = f.app.doc.editor.undo_id();
    let revision = f.app.doc.editor.revision();
    for (index, edit) in [
        Edit::MoveClips {
            clips: vec![id],
            delta: I64(i64::MAX),
        },
        Edit::MoveClips {
            clips: vec![id],
            delta: I64(i64::MIN),
        },
        Edit::SplitClip {
            clip: id,
            time: I64(i64::MAX),
        },
        Edit::SplitClip {
            clip: id,
            time: I64(0),
        },
        Edit::DeleteClips {
            clips: vec![id, U64(u64::MAX)],
        },
    ]
    .into_iter()
    .enumerate()
    {
        let reply = batch(
            &mut f,
            index as u64 + 1,
            vec![
                Edit::RenameClip {
                    clip: id,
                    name: Some("must roll back".into()),
                },
                edit,
            ],
        );
        let failure = reply.result.unwrap_err();
        assert_eq!(failure.operation, Some(1));
        assert!(matches!(failure.code, Code::InvalidEdit | Code::NotFound));
        assert_eq!(f.app.root_project(), &original);
        assert_eq!(
            (f.app.doc.editor.undo_id(), f.app.doc.editor.revision()),
            (history, revision)
        );
    }
    let noop = batch(
        &mut f,
        6,
        vec![Edit::MoveClips {
            clips: vec![id],
            delta: I64(0),
        }],
    );
    assert!(matches!(
        noop.result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    let reply = batch(
        &mut f,
        7,
        vec![Edit::MoveClips {
            clips: vec![id],
            delta: I64(i64::MAX - Time::from_millis(2000).ticks()),
        }],
    );
    assert!(matches!(
        reply.result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    assert_eq!(
        f.app.project().timeline.clip(f.clip).unwrap().end(),
        Time::MAX
    );
    f.close();
}

#[test]
fn actual_pipe_split_rebase_and_scoped_parent_end_are_checked_before_model_math() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for ancestor_locked in [false, true] {
        let mut f = Fixture::new();
        let child = f.clip;
        let mut parent = child;
        f.app.doc.editor.apply_untracked(|project| {
            let child_timeline = std::mem::replace(&mut project.timeline, Timeline::with_tracks(1));
            parent = project
                .timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::from_millis(1000),
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(ct_model::Group::new(child_timeline))),
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
                    ),
                )
                .unwrap();
            project.timeline.tracks[0].locked = ancestor_locked;
        });
        assert!(f.app.doc.editor.focus(vec![parent]));
        f.connect();
        let original = f.app.root_project().clone();
        let history = f.app.doc.editor.undo_id();
        let reply = batch(
            &mut f,
            1,
            vec![Edit::MoveClips {
                clips: vec![U64(child.0)],
                delta: I64(i64::MAX - Time::from_millis(2000).ticks()),
            }],
        );
        assert_eq!(
            reply.result.unwrap_err().code,
            if ancestor_locked {
                Code::Locked
            } else {
                Code::InvalidEdit
            }
        );
        assert_eq!(f.app.root_project(), &original);
        assert_eq!(f.app.doc.editor.undo_id(), history);
        f.close();
    }
    let mut f = Fixture::new();
    let id = f.clip;
    f.app.doc.editor.apply_untracked(|project| {
        clip_mut(&mut project.timeline, id)
            .transform
            .rotation
            .keyframes
            .push(Keyframe {
                time: Time(i64::MIN),
                value: 2.0,
                easing: Easing::Linear,
            });
    });
    f.connect();
    let original = f.app.root_project().clone();
    let reply = batch(
        &mut f,
        1,
        vec![Edit::SplitClip {
            clip: U64(id.0),
            time: I64(Time::from_millis(1000).ticks()),
        }],
    );
    assert_eq!(reply.result.unwrap_err().code, Code::InvalidEdit);
    assert_eq!(f.app.root_project(), &original);
    f.close();
}

#[test]
fn actual_pipe_magnetic_move_refuses_an_overflowing_longer_sync_follower() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for duration in [Time::MAX, Time::from_millis(4000)] {
        let mut f = Fixture::new();
        let mut moving = f.clip;
        let mut following = f.clip;
        f.app.doc.editor.apply_untracked(|project| {
            let timeline = &mut project.timeline;
            timeline.add_track(1);
            let first = timeline.tracks[0].clips[0].id;
            moving = timeline
                .insert_clip(0, color(Time::from_millis(2000), Time::from_millis(1000)))
                .unwrap();
            let follower = timeline
                .insert_clip(1, color(Time::ZERO, duration))
                .unwrap();
            following = follower;
            let group = timeline.new_sync_group_id();
            for id in [first, follower] {
                clip_mut(timeline, id).sync_group = Some(group);
            }
            timeline.tracks[0].magnetic = true;
        });
        f.app.project().timeline.validate().unwrap();
        f.connect();
        let original = f.app.root_project().clone();
        let history = f.app.doc.editor.undo_id();
        let reply = batch(
            &mut f,
            1,
            vec![Edit::MoveClips {
                clips: vec![U64(moving.0)],
                delta: I64(-Time::from_millis(2000).ticks()),
            }],
        );
        if duration == Time::MAX {
            assert_eq!(reply.result.unwrap_err().code, Code::InvalidEdit);
        } else {
            assert!(matches!(
                reply.result,
                Ok(Outcome::Edited { changed: true, .. })
            ));
            assert_eq!(
                f.app.project().timeline.clip(moving).unwrap().start,
                Time::ZERO
            );
            assert_eq!(
                f.app.project().timeline.clip(following).unwrap().start,
                Time::from_millis(1000)
            );
            f.rpc(request(2, Some(document(&reply)), Command::Undo {}))
                .result
                .unwrap();
        }
        assert_eq!(f.app.root_project(), &original);
        assert_eq!(f.app.doc.editor.undo_id(), history);
        f.close();
    }
}
