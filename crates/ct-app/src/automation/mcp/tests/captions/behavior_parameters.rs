//! Authenticated parameter-only editing of generated authored behavior rows.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult};
use ct_model::{
    Clip, ClipId, ClipSource, Easing, Group, Keyframe, Project, Timeline,
    behavior::{Behavior, BehaviorKind, BehaviorPhase},
    timed_layout,
};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut result = request(*sequence);
    *sequence += 1;
    result.document = document.cloned();
    result.command = command;
    result
}

fn edit(sequence: &mut u64, document: &DocumentRef, operations: Vec<Edit>) -> Request {
    next(sequence, Some(document), Command::EditBatch { operations })
}

fn set(clip: U64, index: u64, amount: u64, cycles: u64) -> Edit {
    Edit::SetClipBehaviorParameters {
        clip,
        index: U64(index),
        behavior_amount_ppm: U64(amount),
        behavior_cycles_ppm: U64(cycles),
    }
}

fn result(clip: U64, index: u64) -> EditResult {
    EditResult::SetClipBehaviorParameters {
        clip,
        index: U64(index),
    }
}

fn edited(reply: &Reply, changed: bool, expected: &[EditResult]) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("parameter edit expected")
    };
    assert_eq!(*actual, changed);
    assert_eq!(operations, expected);
    document.clone()
}

fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}

fn current(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> DocumentRef {
    let document = fresh(f, send, replies, *sequence).document;
    *sequence += 1;
    document
}

fn history_document(reply: Reply) -> DocumentRef {
    let Outcome::History {
        document,
        changed: true,
        ..
    } = reply.result.unwrap()
    else {
        panic!("one ordinary history step expected")
    };
    document
}

fn recipe(clip: &Clip) -> timed_layout::Recipe {
    let channels = timed_layout::Channels::capture(clip);
    timed_layout::Recipe {
        role: timed_layout::Role::Screen,
        sequence: timed_layout::Sequence {
            duration: clip.duration,
            segments: vec![timed_layout::Segment {
                start: Time::ZERO,
                preset: timed_layout::Preset::ScreenOnly,
                transition: Time::ZERO,
                easing: Easing::Linear,
            }],
            options: timed_layout::Options::default(),
        },
        local_start: Time::ZERO,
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

fn behavior(duration: Time) -> Behavior {
    let mut row = Behavior::new(BehaviorKind::Shake, BehaviorPhase::Exit, duration);
    row.amount = -0.0;
    row.cycles = 7.25;
    row.progress.value = -0.0;
    row.progress.keyframes = vec![
        Keyframe {
            time: Time(77),
            value: 0.125,
            easing: Easing::Hold,
        },
        Keyframe {
            time: Time(-13),
            value: 0.875,
            easing: Easing::EaseOut,
        },
        Keyframe {
            time: Time(-13),
            value: 0.25,
            easing: Easing::EaseIn,
        },
    ];
    row
}

#[test]
fn actual_mcp_behavior_parameters_preserve_recipe_progress_rows_with_undo_retry_rollback_save_and_guards()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let root_clip = f.clip;
    let child_clip = ClipId(701);
    let mut group = None;
    let partner = f
        .app
        .edit("Generated authored rows and retained layout", |project| {
            let clip = &mut project.timeline.tracks[0].clips[0];
            clip.transform.behaviors = vec![behavior(clip.duration); 34];
            clip.transform.position.set_at(Time(17), [13.0, -7.0], true);
            clip.transform.opacity.set_at(Time(23), 0.75, true);
            clip.audio.volume.set_at(Time(29), 0.5, true);
            clip.timed_layout = Some(recipe(clip));
            project.timeline.add_track(1);
            let partner = project.timeline.insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([10, 20, 30, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            project.timeline.link_clips(&[root_clip, partner])?;
            let mut child = Timeline::with_tracks(1);
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([30, 40, 50, 255]),
                Time::ZERO,
                None,
            );
            clip.id = child_clip;
            clip.transform.behaviors = vec![behavior(clip.duration)];
            child.insert_clip(0, clip)?;
            project.timeline.add_track(2);
            group = Some(project.timeline.insert_clip(
                2,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(Time::from_millis(2000)),
                ),
            )?);
            project.timeline.captions.add(
                Time(3),
                Time::from_millis(1000),
                "Unchanged manual <caption>".into(),
            );
            project.timeline.add_marker(Time(31), "Unchanged marker");
            Ok(partner)
        })
        .unwrap();
    let group = group.unwrap();
    f.app.set_selection(vec![root_clip, partner]);
    f.app.state.playhead = Time::from_millis(125) + Time(7);
    f.app.player.seek(f.app.state.playhead);
    f.app.state.timeline.range = Some((Time(5), Time::from_millis(1900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    let mut expected = before.clone();
    expected.timeline.tracks[0].clips[0].transform.behaviors[0].amount = 0.375;
    expected.timeline.tracks[0].clips[0].transform.behaviors[0].cycles = 2.5;
    expected.timeline.tracks[0].clips[0].transform.behaviors[33].amount = 1000.0;
    expected.timeline.tracks[0].clips[0].transform.behaviors[33].cycles = 0.1;
    let clip = U64(root_clip.0);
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
    let initial = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let raw = initial.clips[0].behaviors.as_ref().unwrap();
    assert_eq!(
        (
            raw.behavior_count,
            raw.behaviors.len(),
            raw.behaviors_truncated
        ),
        (U64(34), 32, true)
    );
    let change = edit(
        &mut sequence,
        &initial.document,
        vec![
            set(clip, 0, 375_000, 2_500_000),
            set(clip, 33, 1_000_000_000, 100_000),
        ],
    );
    let receipt = exchange(&mut f, &send, &replies, &change);
    let mut document = edited(&receipt, true, &[result(clip, 0), result(clip, 33)]);
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only selected rows' amount/cycles differ; recipe, progress and linked partner stay exact"
    );
    let h = history(&f);
    let equal = edit(
        &mut sequence,
        &document,
        vec![
            set(clip, 0, 375_000, 2_500_000),
            set(clip, 33, 1_000_000_000, 100_000),
        ],
    );
    edited(
        &exchange(&mut f, &send, &replies, &equal),
        false,
        &[result(clip, 0), result(clip, 33)],
    );
    assert_eq!(history(&f), h);
    let net = edit(
        &mut sequence,
        &document,
        vec![
            set(clip, 0, 500_000, 3_000_000),
            set(clip, 0, 375_000, 2_500_000),
        ],
    );
    edited(
        &exchange(&mut f, &send, &replies, &net),
        false,
        &[result(clip, 0), result(clip, 0)],
    );
    assert_eq!(history(&f), h);
    for operations in [
        vec![
            set(clip, 0, 500_000, 3_000_000),
            set(clip, u64::MAX, 0, 1_000_000),
        ],
        vec![
            set(clip, 0, 500_000, 3_000_000),
            Edit::DeleteClips {
                clips: vec![U64(u64::MAX)],
            },
        ],
    ] {
        let rollback = edit(&mut sequence, &document, operations);
        let failure = exchange(&mut f, &send, &replies, &rollback)
            .result
            .unwrap_err();
        assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
        assert_eq!(f.app.root_project(), &expected);
        assert_eq!(history(&f), h);
    }
    let stale = edit(
        &mut sequence,
        &initial.document,
        vec![set(clip, 0, 0, 1_000_000)],
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let read = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let raw = &read.clips[0].behaviors.as_ref().unwrap().behaviors[0];
    assert_eq!(raw.amount.as_ref().unwrap().as_str(), "0.375");
    assert_eq!(raw.cycles.as_ref().unwrap().as_str(), "2.5");
    assert_eq!(raw.progress.key_count, U64(3));
    assert_eq!(
        raw.progress.first_key,
        Some(crate::automation::protocol::I64(77))
    );
    assert_eq!(
        raw.progress.last_key,
        Some(crate::automation::protocol::I64(-13))
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range
        ),
        ui
    );
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    document = history_document(exchange(&mut f, &send, &replies, &undo));
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(
        f.app.doc.editor.undo_id(),
        before_history.1,
        "one Undo removes both selected-row updates"
    );
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), receipt);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), h);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    document = history_document(exchange(&mut f, &send, &replies, &redo));
    assert_eq!(f.app.root_project(), &expected);
    let path = f.path("behavior-parameters.ctproj");
    crate::automation::grant_save(&mut f.app, path.clone());
    let grants = next(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        save: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &grants).result.unwrap()
    else {
        panic!("owned save grant")
    };
    let save = next(&mut sequence, Some(&document), Command::SaveAs { grant });
    assert!(matches!(
        exchange(&mut f, &send, &replies, &save).result,
        Ok(Outcome::Saved { .. })
    ));
    assert_eq!(Project::load(&path).unwrap(), expected);
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range
        ),
        ui
    );
    // Unrelated legacy values are observational setup, not a new adoption policy.
    let original_gain = f.app.root_project().timeline.tracks[0].clips[0]
        .audio
        .volume
        .value;
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].audio.volume.value = f32::from_bits(0x7fc00029);
    });
    document = current(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let epoch = f.app.doc.editor.identity_epoch();
    let before = format!("{:?}", f.app.root_project());
    let equal = edit(
        &mut sequence,
        &document,
        vec![set(clip, 0, 375_000, 2_500_000), set(clip, 1, 0, 7_250_000)],
    );
    edited(
        &exchange(&mut f, &send, &replies, &equal),
        false,
        &[result(clip, 0), result(clip, 1)],
    );
    let net = edit(
        &mut sequence,
        &document,
        vec![
            set(clip, 0, 500_000, 3_000_000),
            set(clip, 0, 375_000, 2_500_000),
        ],
    );
    edited(
        &exchange(&mut f, &send, &replies, &net),
        false,
        &[result(clip, 0), result(clip, 0)],
    );
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.identity_epoch(), epoch);
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(
        f.app.project().timeline.tracks[0].clips[0]
            .transform
            .behaviors[1]
            .amount
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    assert_eq!(
        f.app.project().timeline.tracks[0].clips[0]
            .audio
            .volume
            .value
            .to_bits(),
        0x7fc00029
    );
    // The raw nonfinite observation is complete; ordinary gesture equality
    // below starts from the original finite value instead of unsupported NaN.
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].audio.volume.value = original_gain;
    });
    document = current(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    f.app.state.pending = Some(crate::app::Pending::Quit);
    let busy = edit(
        &mut sequence,
        &document,
        vec![set(clip, 0, 375_000, 2_500_000)],
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &busy)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    f.app.state.pending = None;
    let undo_id = f.app.doc.editor.undo_id();
    f.app
        .reopen_live_edit(undo_id, "Parameter command cannot finish human live edit");
    let busy = edit(
        &mut sequence,
        &document,
        vec![set(clip, 0, 375_000, 2_500_000)],
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &busy)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert!(f.app.has_open_live_edit());
    assert_eq!(
        history(&f),
        h,
        "refused automation did not finish the gesture"
    );
    f.app.finish_live_edit();
    assert_eq!(history(&f), h);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = true);
    document = current(&mut f, &send, &replies, &mut sequence);
    let locked = edit(
        &mut sequence,
        &document,
        vec![set(clip, 0, 375_000, 2_500_000)],
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &locked)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = false);
    assert!(f.app.doc.editor.focus(vec![group]));
    f.app.state.selection = vec![child_clip];
    document = current(&mut f, &send, &replies, &mut sequence);
    let h = history(&f);
    let equal = edit(
        &mut sequence,
        &document,
        vec![set(U64(child_clip.0), 0, 0, 7_250_000)],
    );
    edited(
        &exchange(&mut f, &send, &replies, &equal),
        false,
        &[result(U64(child_clip.0), 0)],
    );
    assert_eq!(history(&f), h);
    f.app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[2].clips[0].duration = Time::from_millis(3000);
        project.timeline.tracks[2].clips[0].source_len = Some(Time::from_millis(3000));
    });
    document = current(&mut f, &send, &replies, &mut sequence);
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let fixed_point = edit(
        &mut sequence,
        &document,
        vec![set(U64(child_clip.0), 0, 0, 7_250_000)],
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &fixed_point)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(history(&f), h);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[2].locked = true);
    document = current(&mut f, &send, &replies, &mut sequence);
    let locked = edit(
        &mut sequence,
        &document,
        vec![set(U64(child_clip.0), 0, 0, 7_250_000)],
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &locked)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
