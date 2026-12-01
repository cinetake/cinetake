//! Existing single-edge and adjacent paired Fade through actual MCP/app edits.
use super::*;
use crate::automation::protocol::{
    ClipTransition, ClipTransitionKind, ClipTransitions, ClipTrimEdge, Edit, EditResult, I64,
    Inspection, TransitionEasing,
};
use ct_model::{
    Clip, ClipId, ClipSource, Edge, Project,
    animation::Easing,
    transition::{Transition, TransitionKind},
};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}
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
    let req = next(
        sequence,
        None,
        Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::Inspection(page) = exchange(f, send, replies, req).result.unwrap() else {
        panic!("fresh transition inspection expected")
    };
    page
}
fn raw(page: &Inspection, clip: ClipId) -> &ClipTransitions {
    page.clips
        .iter()
        .find(|row| row.id == U64(clip.0))
        .unwrap()
        .transitions
        .as_ref()
        .unwrap()
}
fn fade(duration: Time, easing: Option<TransitionEasing>) -> ClipTransition {
    ClipTransition {
        kind: ClipTransitionKind::Fade {},
        duration: I64(duration.ticks()),
        easing,
    }
}
fn set(clip: ClipId, edge: ClipTrimEdge, transition: ClipTransition) -> Edit {
    Edit::SetClipTransition {
        clip: U64(clip.0),
        edge,
        transition,
    }
}
fn clear(clip: ClipId, edge: ClipTrimEdge) -> Edit {
    Edit::ClearClipTransition {
        clip: U64(clip.0),
        edge,
    }
}
fn picture(project: &Project, at: Time, wanted: [u8; 4]) -> Vec<u8> {
    let frame = ct_engine::export::render_frame(project, at, [64, 36], None).unwrap();
    let offset = (18 * 64 + 32) * 4;
    assert!(
        frame[offset..offset + 4]
            .iter()
            .zip(wanted)
            .all(|(a, b)| a.abs_diff(b) <= 1),
        "literal Fade interior at{at:?}"
    );
    frame
}

#[test]
fn actual_mcp_single_and_paired_transition_read_retry_exact_fit_clear_history_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let left = f.clip;
    let mut right = None;
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [64, 36];
        project.settings.background = [0, 0, 0, 255];
        let at = project.timeline.find(left).unwrap();
        project.timeline.tracks[at.track].clips[at.index].source =
            ClipSource::Color([200, 40, 20, 255]);
        right = Some(
            project
                .timeline
                .insert_clip(
                    0,
                    Clip::new(
                        ms(2000),
                        ms(2000),
                        ClipSource::Color([20, 40, 200, 255]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap(),
        );
        project.timeline.add_track(1);
        project.timeline.tracks[1].locked = true;
        project
            .timeline
            .captions
            .add(ms(3000), ms(3500), "Unchanged manual caption".into());
        project.timeline.add_marker(ms(2250), "Unchanged chapter");
    });
    let right = right.unwrap();
    let locked_track = U64(f.app.root_project().timeline.tracks[1].id.0);
    f.app.set_selection(vec![left, right]);
    f.app.state.playhead = ms(1750) + Time(7);
    f.app.state.timeline.range = Some((ms(1000), ms(3000)));
    f.app.state.clipboard = Some(f.app.root_project().timeline.copy_clips(&[left]));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
        f.app.state.clipboard.clone(),
    );
    let original = f.app.root_project().clone();
    let original_start = picture(&original, ms(250), [200, 40, 20, 255]);
    let original_cut = picture(&original, ms(2000), [20, 40, 200, 255]);
    let single_wire = fade(ms(500), Some(TransitionEasing::Linear));
    let pair_wire = fade(ms(1000), None);
    let mut single = original.clone();
    single
        .timeline
        .set_transition(
            left,
            Edge::Start,
            Some(Transition {
                kind: TransitionKind::Fade,
                duration: ms(500),
                easing: Some(Easing::Linear),
            }),
        )
        .unwrap();
    let mut paired = single.clone();
    paired
        .timeline
        .set_transition(
            left,
            Edge::End,
            Some(Transition {
                kind: TransitionKind::Fade,
                duration: ms(1000),
                easing: None,
            }),
        )
        .unwrap();
    assert_eq!(
        paired.timeline.clip(left).unwrap().transitions.end,
        paired.timeline.clip(right).unwrap().transitions.start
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
    assert!(raw(&initial, left).start.is_none() && raw(&initial, left).end.is_none());
    let start_req = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![set(left, ClipTrimEdge::Start, single_wire)],
        },
    );
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = exchange(&mut f, &send, &replies, start_req).result.unwrap()
    else {
        panic!("single Start Fade expected")
    };
    assert_eq!(
        operations,
        vec![EditResult::SetClipTransition {
            clip: U64(left.0),
            edge: ClipTrimEdge::Start
        }]
    );
    assert_eq!(f.app.root_project(), &single);
    let single_history = history(&f);
    picture(f.app.root_project(), ms(250), [100, 20, 10, 255]);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(raw(&page, left).start, Some(single_wire));
    assert!(raw(&page, right).start.is_none());
    let pair_req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![set(left, ClipTrimEdge::End, pair_wire)],
        },
    );
    let pair_reply = exchange(&mut f, &send, &replies, pair_req.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = pair_reply.result.as_ref().unwrap()
    else {
        panic!("shared-cut Fade expected")
    };
    let document = document.clone();
    assert_eq!(
        operations,
        &vec![EditResult::SetClipTransition {
            clip: U64(left.0),
            edge: ClipTrimEdge::End
        }]
    );
    assert_eq!(f.app.root_project(), &paired);
    let mixed = picture(f.app.root_project(), ms(2000), [110, 40, 110, 255]);
    assert_ne!(mixed, original_cut);
    let paired_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, pair_req), pair_reply);
    assert_eq!(history(&f), paired_history);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(raw(&page, left).start, Some(single_wire));
    assert_eq!(raw(&page, left).end, Some(pair_wire));
    assert_eq!(raw(&page, right).start, Some(pair_wire));
    assert!(raw(&page, right).end.is_none());
    let noop = next(
        &mut sequence,
        Some(&page.document),
        Command::EditBatch {
            operations: vec![set(right, ClipTrimEdge::Start, pair_wire)],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), paired_history);
    let too_long = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![set(left, ClipTrimEdge::End, fade(ms(1600), None))],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, too_long)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(
        f.app.root_project(),
        &paired,
        "1.6s must refuse instead of fitting1.5s beside Start500ms"
    );
    let stale = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![clear(right, ClipTrimEdge::Start)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let rollback = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                clear(right, ClipTrimEdge::Start),
                Edit::SetTrackMuted {
                    track: locked_track,
                    muted: true,
                },
            ],
        },
    );
    let failure = exchange(&mut f, &send, &replies, rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::Locked, Some(1)));
    assert_eq!(f.app.root_project(), &paired);
    assert_eq!(history(&f), paired_history);
    let undo_pair = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, undo_pair).result.unwrap()
    else {
        panic!("one paired-edge Undo expected")
    };
    assert_eq!(f.app.root_project(), &single);
    assert_eq!(f.app.doc.editor.undo_id(), single_history.1);
    let redo_pair = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, redo_pair).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &paired);
    let active = f.path("active-fade-pair.ctproj");
    f.app.doc.save_as_new(&active).unwrap();
    assert_eq!(
        crate::document::Document::open(&active)
            .unwrap()
            .root_project(),
        &paired
    );

    let current = inspect(&mut f, &send, &replies, &mut sequence);
    let clear_pair = next(
        &mut sequence,
        Some(&current.document),
        Command::EditBatch {
            operations: vec![clear(right, ClipTrimEdge::Start)],
        },
    );
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = exchange(&mut f, &send, &replies, clear_pair)
        .result
        .unwrap()
    else {
        panic!("clearing incoming side clears the pair")
    };
    assert_eq!(
        operations,
        vec![EditResult::ClearClipTransition {
            clip: U64(right.0),
            edge: ClipTrimEdge::Start
        }]
    );
    assert_eq!(f.app.root_project(), &single);
    assert_eq!(
        picture(f.app.root_project(), ms(2000), [20, 40, 200, 255]),
        original_cut
    );
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    assert!(raw(&page, left).end.is_none() && raw(&page, right).start.is_none());
    assert_eq!(raw(&page, left).start, Some(single_wire));
    let clear_start = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![clear(left, ClipTrimEdge::Start)],
        },
    );
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, clear_start)
        .result
        .unwrap()
    else {
        panic!("single Start clear expected")
    };
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(
        picture(f.app.root_project(), ms(250), [200, 40, 20, 255]),
        original_start
    );
    let cleared_history = history(&f);
    let clear_noop = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![clear(right, ClipTrimEdge::Start)],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, clear_noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), cleared_history);
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, undo).result.unwrap()
    else {
        panic!("one Clear Undo expected")
    };
    assert_eq!(f.app.root_project(), &single);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &original);
    let saved = f.path("cleared-transitions.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &original
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range,
            f.app.state.clipboard.clone()
        ),
        ui
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
