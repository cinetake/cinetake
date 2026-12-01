//! Authenticated metadata-only Color edits, ordinary history and persistence.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{
    ClipCornerPin, ClipCornerPoint, ClipInfo, DocumentRef, Edit, EditResult, I64,
};
use ct_model::{
    Animatable, Clip, ClipSource, Easing, Group, Keyframe, Project, Timeline, motion::CornerPin,
    timed_layout,
};

type Connection = (
    mpsc::SyncSender<Vec<u8>>,
    mpsc::Receiver<Vec<u8>>,
    mpsc::Receiver<io::Result<()>>,
);

fn connect(f: &mut Fixture) -> Connection {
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
        answer(f, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    (send, replies, completion)
}

fn close(
    mut f: Fixture,
    send: mpsc::SyncSender<Vec<u8>>,
    completion: mpsc::Receiver<io::Result<()>>,
) {
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}

fn req(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut result = request(*sequence);
    *sequence += 1;
    result.document = document.cloned();
    result.command = command;
    result
}

fn edit(sequence: &mut u64, document: &DocumentRef, operations: Vec<Edit>) -> Request {
    req(sequence, Some(document), Command::EditBatch { operations })
}

fn set(clip: U64) -> Edit {
    Edit::SetClipCornerPin {
        clip,
        corners: [
            [-500_000, 250_000],
            [1_125_000, 0],
            [1_000_000, 1_000_000],
            [0, 1_000_000],
        ]
        .map(|[x, y]| ClipCornerPoint {
            x_ppm: I64(x),
            y_ppm: I64(y),
        }),
    }
}

fn edited(reply: &Reply, changed: bool, operations: &[EditResult]) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        operations: results,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("ordinary corner-pin edit expected");
    };
    assert_eq!(*actual, changed);
    assert_eq!(results, operations);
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

fn history_document(reply: Reply) -> DocumentRef {
    let Outcome::History {
        document,
        changed: true,
        ..
    } = reply.result.unwrap()
    else {
        panic!("one normal history step expected");
    };
    document
}

fn current(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> DocumentRef {
    let page = fresh(f, send, replies, *sequence);
    *sequence += 1;
    page.document
}

#[test]
fn actual_mcp_static_pin_noop_atomic_rollback_one_undo_retry_and_save_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let root_clip = f.clip;
    let other = f
        .app
        .edit("Retained picture metadata", |project| {
            let clip = &mut project.timeline.tracks[0].clips[0];
            clip.transform.position.set_at(Time(17), [11.0, -7.0], true);
            clip.transform.crop.set_at(Time(29), [0.125; 4], true);
            clip.audio.volume.set_at(Time(33), 0.5, true);
            clip.transform.rotation.value = -0.0;
            project.timeline.add_track(1);
            let other = project.timeline.insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Color([80, 90, 100, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            project.timeline.link_clips(&[root_clip, other])?;
            project.timeline.captions.add(
                Time(5),
                Time::from_millis(1000),
                "Unchanged literal <caption>".into(),
            );
            project.timeline.add_marker(Time(31), "Unchanged marker");
            Ok(other)
        })
        .unwrap();
    f.app.set_selection(vec![root_clip, other]);
    let position = Time::from_millis(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((Time(7), Time::from_millis(1500)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    );
    let clip = U64(root_clip.0);
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    let mut expected = before.clone();
    expected.timeline.tracks[0].clips[0].transform.corner_pin = Some(CornerPin {
        points: [[-0.5, 0.25], [1.125, 0.0], [1.0, 1.0], [0.0, 1.0]].map(Animatable::constant),
    });
    let (send, replies, completion) = connect(&mut f);
    let mut sequence = 1;
    let initial = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(initial.clips[0].corner_pin, Some(ClipCornerPin::None {}));
    let mut old = serde_json::to_value(&initial.clips[0]).unwrap();
    old.as_object_mut().unwrap().remove("corner_pin");
    assert_eq!(
        serde_json::from_value::<ClipInfo>(old).unwrap().corner_pin,
        None,
        "older omission remains unavailable"
    );
    let change = edit(&mut sequence, &initial.document, vec![set(clip)]);
    let receipt = exchange(&mut f, &send, &replies, &change);
    let mut document = edited(&receipt, true, &[EditResult::SetClipCornerPin { clip }]);
    assert_eq!(
        f.app.root_project(),
        &expected,
        "the linked partner and every unrelated field remain intact"
    );
    let changed_history = history(&f);
    let noop = edit(&mut sequence, &document, vec![set(clip)]);
    edited(
        &exchange(&mut f, &send, &replies, &noop),
        false,
        &[EditResult::SetClipCornerPin { clip }],
    );
    assert_eq!(history(&f), changed_history);
    let restore = edit(
        &mut sequence,
        &document,
        vec![Edit::ClearClipCornerPin { clip }, set(clip)],
    );
    edited(
        &exchange(&mut f, &send, &replies, &restore),
        false,
        &[
            EditResult::ClearClipCornerPin { clip },
            EditResult::SetClipCornerPin { clip },
        ],
    );
    assert_eq!(history(&f), changed_history);
    let rollback = edit(
        &mut sequence,
        &document,
        vec![
            Edit::ClearClipCornerPin { clip },
            Edit::DeleteClips {
                clips: vec![U64(u64::MAX)],
            },
        ],
    );
    let failure = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!(failure.code, Code::NotFound);
    assert_eq!(failure.operation, Some(1));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), changed_history);
    let stale = edit(
        &mut sequence,
        &initial.document,
        vec![Edit::ClearClipCornerPin { clip }],
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let undo = req(&mut sequence, Some(&document), Command::Undo {});
    document = history_document(exchange(&mut f, &send, &replies, &undo));
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(
        f.app.doc.editor.undo_id(),
        before_history.1,
        "one Undo removes the complete pin edit"
    );
    let undone = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), receipt);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), undone);
    let redo = req(&mut sequence, Some(&document), Command::Redo {});
    document = history_document(exchange(&mut f, &send, &replies, &redo));
    assert_eq!(f.app.root_project(), &expected);
    let clear = edit(
        &mut sequence,
        &document,
        vec![Edit::ClearClipCornerPin { clip }],
    );
    let cleared = exchange(&mut f, &send, &replies, &clear);
    document = edited(&cleared, true, &[EditResult::ClearClipCornerPin { clip }]);
    assert_eq!(f.app.root_project(), &before);
    let clear_history = history(&f);
    let absent = edit(
        &mut sequence,
        &document,
        vec![Edit::ClearClipCornerPin { clip }],
    );
    edited(
        &exchange(&mut f, &send, &replies, &absent),
        false,
        &[EditResult::ClearClipCornerPin { clip }],
    );
    assert_eq!(history(&f), clear_history);
    let undo = req(&mut sequence, Some(&document), Command::Undo {});
    document = history_document(exchange(&mut f, &send, &replies, &undo));
    assert_eq!(f.app.root_project(), &expected);
    let restored_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &clear), cleared);
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), restored_history);
    let page = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let Some(ClipCornerPin::Constant { corners }) = &page.clips[0].corner_pin else {
        panic!("constant pin metadata expected")
    };
    assert_eq!(corners[0].base_value[0].as_ref().unwrap().as_str(), "-0.5");
    assert!(corners.iter().all(|corner| corner.key_count == U64(0)
        && corner.first_key_time.is_none()
        && corner.last_key_time.is_none()));
    let path = f.path("static-corner-pin.ctproj");
    crate::automation::grant_save(&mut f.app, path.clone());
    let grants = req(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        save: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &grants).result.unwrap()
    else {
        panic!("owned save grant expected")
    };
    let save = req(&mut sequence, Some(&document), Command::SaveAs { grant });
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
    close(f, send, completion);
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

#[test]
fn actual_mcp_pin_guards_precede_noop_and_clear_repairs_authored_legacy_without_nan_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let clip = U64(f.clip.0);
    let mut group = None;
    let child_id = ct_model::ClipId(701);
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].audio.volume.value = f32::NAN;
        let mut child = Timeline::with_tracks(1);
        let mut child_clip = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([1; 4]),
            Time::ZERO,
            None,
        );
        child_clip.id = child_id;
        child.insert_clip(0, child_clip).unwrap();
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
    });
    let group = group.unwrap();
    let (send, replies, completion) = connect(&mut f);
    let mut sequence = 1;
    let mut document = current(&mut f, &send, &replies, &mut sequence);
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(&f);
    let absent = edit(
        &mut sequence,
        &document,
        vec![Edit::ClearClipCornerPin { clip }],
    );
    edited(
        &exchange(&mut f, &send, &replies, &absent),
        false,
        &[EditResult::ClearClipCornerPin { clip }],
    );
    assert_eq!(history(&f), h);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    // Seed a valid constant slot without changing unrelated raw metadata.
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].transform.corner_pin = Some(CornerPin {
            points: [[-0.5, 0.25], [1.125, -0.0], [1.0, 1.0], [-0.0, 1.0]]
                .map(Animatable::constant),
        });
    });
    document = current(&mut f, &send, &replies, &mut sequence);
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(&f);
    let equal = edit(&mut sequence, &document, vec![set(clip)]);
    edited(
        &exchange(&mut f, &send, &replies, &equal),
        false,
        &[EditResult::SetClipCornerPin { clip }],
    );
    assert_eq!(history(&f), h);
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    let pin = f.app.project().timeline.tracks[0].clips[0]
        .transform
        .corner_pin
        .as_ref()
        .unwrap();
    assert_eq!(pin.points[1].value[1].to_bits(), (-0.0_f32).to_bits());
    assert_eq!(pin.points[3].value[0].to_bits(), (-0.0_f32).to_bits());
    let undo_id = f.app.doc.editor.undo_id();
    f.app
        .reopen_live_edit(undo_id, "Pin command cannot finish human live edit");
    let h = history(&f);
    let busy = edit(&mut sequence, &document, vec![set(clip)]);
    assert_eq!(
        exchange(&mut f, &send, &replies, &busy)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert!(f.app.has_open_live_edit());
    assert_eq!(history(&f), h);
    f.app.finish_live_edit();
    f.app.doc.editor.apply_untracked(|project| {
        let point = &mut project.timeline.tracks[0].clips[0]
            .transform
            .corner_pin
            .as_mut()
            .unwrap()
            .points[2];
        point.value = [f32::NAN, f32::NEG_INFINITY];
        point.keyframes = vec![Keyframe {
            time: Time(-13),
            value: [f32::INFINITY; 2],
            easing: Easing::Hold,
        }];
    });
    let page = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    document = page.document;
    let Some(ClipCornerPin::Custom { corners }) = &page.clips[0].corner_pin else {
        panic!("raw authored pin summary expected")
    };
    assert_eq!(corners[2].base_value, [None, None]);
    assert_eq!(corners[2].key_count, U64(1));
    assert_eq!(corners[2].first_key_time, Some(I64(-13)));
    let before = format!("{:?}", f.app.root_project());
    let h = history(&f);
    let authored = edit(&mut sequence, &document, vec![set(clip)]);
    assert_eq!(
        exchange(&mut f, &send, &replies, &authored)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(format!("{:?}", f.app.root_project()), before);
    assert_eq!(history(&f), h);
    let clear = edit(
        &mut sequence,
        &document,
        vec![Edit::ClearClipCornerPin { clip }],
    );
    document = edited(
        &exchange(&mut f, &send, &replies, &clear),
        true,
        &[EditResult::ClearClipCornerPin { clip }],
    );
    assert!(
        f.app.project().timeline.tracks[0].clips[0]
            .transform
            .corner_pin
            .is_none()
    );
    assert!(
        f.app.project().timeline.tracks[0].clips[0]
            .audio
            .volume
            .value
            .is_nan()
    );
    let h = history(&f);
    let absent = edit(
        &mut sequence,
        &document,
        vec![Edit::ClearClipCornerPin { clip }],
    );
    edited(
        &exchange(&mut f, &send, &replies, &absent),
        false,
        &[EditResult::ClearClipCornerPin { clip }],
    );
    assert_eq!(history(&f), h);
    f.app.doc.editor.apply_untracked(|project| {
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.timed_layout = Some(recipe(clip));
    });
    document = current(&mut f, &send, &replies, &mut sequence);
    for operation in [set(clip), Edit::ClearClipCornerPin { clip }] {
        let before = format!("{:?}", f.app.root_project());
        let h = history(&f);
        let owned = edit(&mut sequence, &document, vec![operation]);
        assert_eq!(
            exchange(&mut f, &send, &replies, &owned)
                .result
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(format!("{:?}", f.app.root_project()), before);
        assert_eq!(history(&f), h);
    }
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].timed_layout = None;
        project.timeline.tracks[0].locked = true;
        project.timeline.tracks[1].locked = true;
    });
    document = current(&mut f, &send, &replies, &mut sequence);
    for operation in [set(clip), Edit::ClearClipCornerPin { clip }] {
        let locked = edit(&mut sequence, &document, vec![operation]);
        assert_eq!(
            exchange(&mut f, &send, &replies, &locked)
                .result
                .unwrap_err()
                .code,
            Code::Locked
        );
    }
    assert!(f.app.doc.editor.focus(vec![group]));
    let stale = edit(&mut sequence, &document, vec![set(U64(child_id.0))]);
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    document = current(&mut f, &send, &replies, &mut sequence);
    for operation in [
        set(U64(child_id.0)),
        Edit::ClearClipCornerPin {
            clip: U64(child_id.0),
        },
    ] {
        let before = format!("{:?}", f.app.root_project());
        let h = history(&f);
        let locked = edit(&mut sequence, &document, vec![operation]);
        assert_eq!(
            exchange(&mut f, &send, &replies, &locked)
                .result
                .unwrap_err()
                .code,
            Code::Locked
        );
        assert_eq!(format!("{:?}", f.app.root_project()), before);
        assert_eq!(history(&f), h);
    }
    close(f, send, completion);
}
