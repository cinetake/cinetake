//! Existing neutral grouping/flattening through actual authenticated MCP/app edits.
use super::*;
use crate::automation::protocol::{Edit, EditResult};
use ct_model::{Clip, ClipId, ClipSource, Project};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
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
) -> crate::automation::protocol::Inspection {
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
        panic!("current Group inspection expected")
    };
    page
}
fn frame(project: &Project) -> Vec<u8> {
    let frame = ct_engine::export::render_frame(project, ms(1800), [64, 36], None).unwrap();
    let offset = (4 * 64 + 4) * 4;
    assert!(
        frame[offset..offset + 4]
            .iter()
            .zip([20_u8, 40, 240, 255])
            .all(|(a, b)| a.abs_diff(b) <= 1),
        "literal blue overlap away from caption glyphs"
    );
    frame
}
fn static_cue(project: &mut Project, start: Time, end: Time, text: &str) {
    let id = project.timeline.captions.add(start, end, text.to_owned());
    let cue = project.timeline.captions.cue_mut(id).unwrap();
    cue.style.text.size = 8.0;
    cue.style.margin = 2.0;
    cue.style.background = None;
}

#[test]
fn actual_mcp_group_ungroup_preserves_picture_caption_clocks_retry_atomic_history_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let red = f.clip;
    let mut blue = None;
    f.app.doc.editor.apply_untracked(|project| {
        project.settings.canvas = [64, 36];
        let at = project.timeline.find(red).unwrap();
        let clip = &mut project.timeline.tracks[at.track].clips[at.index];
        clip.start = ms(1000);
        clip.duration = ms(2000);
        clip.source = ClipSource::Color([240, 20, 40, 255]);
        project.timeline.add_track(1);
        blue = Some(
            project
                .timeline
                .insert_clip(
                    1,
                    Clip::new(
                        ms(1500),
                        ms(1000),
                        ClipSource::Color([20, 40, 240, 255]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap(),
        );
        static_cue(project, ms(100), ms(600), "Outside");
        static_cue(project, ms(1700), ms(2200), "Inside");
        project.timeline.add_marker(ms(1800), "Parent chapter");
    });
    let blue = blue.unwrap();
    f.app.set_selection(vec![red, blue]);
    f.app.state.playhead = ms(1800) + Time(7);
    f.app.state.timeline.range = Some((ms(1300), ms(2400)));
    f.app.state.clipboard = Some(f.app.root_project().timeline.copy_clips(&[red]));
    let clipboard = f.app.state.clipboard.clone();
    let times = (f.app.state.playhead, f.app.state.timeline.range);
    let original = f.app.root_project().clone();
    let original_history = history(&f);
    let original_frame = frame(&original);
    let mut grouped = original.clone();
    let expected_group = grouped.timeline.group_clips(&[red, blue]).unwrap();
    let wrapper = grouped.timeline.clip(expected_group).unwrap();
    assert_eq!(
        (
            wrapper.start,
            wrapper.duration,
            wrapper.source_in,
            wrapper.source_len
        ),
        (ms(1000), ms(2000), Time::ZERO, Some(ms(2000)))
    );
    let ClipSource::Group(group) = &wrapper.source else {
        panic!("ordinary neutral Group expected")
    };
    assert_eq!(
        (
            group.timeline.clip(red).unwrap().start,
            group.timeline.clip(blue).unwrap().start
        ),
        (Time::ZERO, ms(500))
    );
    let child_cue = group
        .timeline
        .captions
        .cues
        .iter()
        .find(|cue| cue.text == "Inside")
        .unwrap();
    assert_eq!((child_cue.start, child_cue.end), (ms(700), ms(1200)));
    assert!(group.timeline.markers.is_empty());
    assert_eq!(grouped.timeline.markers, original.timeline.markers);
    assert_eq!(grouped.timeline.captions.cues.len(), 1);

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
    let group_req = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![Edit::GroupClips {
                clips: vec![U64(red.0), U64(blue.0)],
            }],
        },
    );
    let group_reply = exchange(&mut f, &send, &replies, group_req.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = group_reply.result.as_ref().unwrap()
    else {
        panic!("grouped through ordinary atomic actor")
    };
    assert_eq!(
        operations,
        &vec![EditResult::GroupClips {
            group: U64(expected_group.0)
        }]
    );
    let document = document.clone();
    assert_eq!(f.app.root_project(), &grouped);
    assert!(
        f.app.state.selection.is_empty(),
        "old selected leaf IDs are pruned; wrapper is not automatically selected"
    );
    assert!(
        f.app.doc.editor.path().is_empty(),
        "grouping does not enter the Group"
    );
    assert_eq!(f.app.state.clipboard, clipboard);
    assert_eq!((f.app.state.playhead, f.app.state.timeline.range), times);
    assert_eq!(frame(f.app.root_project()), original_frame);
    let grouped_history = history(&f);
    assert_ne!(grouped_history.1, original_history.1);
    assert_eq!(exchange(&mut f, &send, &replies, group_req), group_reply);
    assert_eq!(history(&f), grouped_history);
    assert_eq!(f.app.root_project(), &grouped);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(page.clips.len(), 1);
    assert_eq!(page.clips[0].id, U64(expected_group.0));
    assert_eq!(
        (page.clips[0].start.0, page.clips[0].duration.0),
        (ms(1000).ticks(), ms(2000).ticks())
    );
    let stale = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![Edit::UngroupClip {
                clip: U64(expected_group.0),
            }],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, undo).result.unwrap()
    else {
        panic!("one Undo restores original leaves and caption lane")
    };
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(f.app.doc.editor.undo_id(), original_history.1);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &grouped);
    let grouped_file = f.path("grouped-colors.ctproj");
    f.app.doc.save_as_new(&grouped_file).unwrap();
    assert_eq!(
        crate::document::Document::open(&grouped_file)
            .unwrap()
            .root_project(),
        &grouped
    );

    let current = inspect(&mut f, &send, &replies, &mut sequence);
    let select = next(
        &mut sequence,
        Some(&current.document),
        Command::SelectClips {
            clips: vec![U64(expected_group.0)],
        },
    );
    let Outcome::SelectionChanged {
        document,
        changed: true,
    } = exchange(&mut f, &send, &replies, select).result.unwrap()
    else {
        panic!("only explicit selection selects the wrapper")
    };
    assert_eq!(f.app.state.selection, vec![expected_group]);
    let before_ungroup_history = history(&f);
    let failed = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                Edit::UngroupClip {
                    clip: U64(expected_group.0),
                },
                Edit::RenameClip {
                    clip: U64(u64::MAX),
                    name: Some("refuse".into()),
                },
            ],
        },
    );
    let failure = exchange(&mut f, &send, &replies, failed)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &grouped);
    assert_eq!(history(&f), before_ungroup_history);
    assert_eq!(f.app.state.selection, vec![expected_group]);
    let mut flattened = grouped.clone();
    let expected_created = flattened.timeline.ungroup_clip(expected_group).unwrap();
    assert_eq!(expected_created.len(), 2);
    assert!(
        expected_created
            .iter()
            .all(|id| ![red, blue, expected_group].contains(id))
    );
    let ungroup_req = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![Edit::UngroupClip {
                clip: U64(expected_group.0),
            }],
        },
    );
    let ungroup_reply = exchange(&mut f, &send, &replies, ungroup_req.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = ungroup_reply.result.as_ref().unwrap()
    else {
        panic!("ordinary bounded Ungroup expected")
    };
    let document = document.clone();
    assert_eq!(
        operations,
        &vec![EditResult::UngroupClip {
            created: expected_created.iter().map(|id| U64(id.0)).collect()
        }]
    );
    assert_eq!(f.app.root_project(), &flattened);
    assert!(
        f.app.state.selection.is_empty(),
        "removed wrapper is pruned without selecting new leaves"
    );
    assert!(f.app.doc.editor.path().is_empty());
    assert_eq!(frame(f.app.root_project()), original_frame);
    let flattened_history = history(&f);
    assert_eq!(
        exchange(&mut f, &send, &replies, ungroup_req),
        ungroup_reply
    );
    assert_eq!(history(&f), flattened_history);
    for id in &expected_created {
        let clip = flattened.timeline.clip(*id).unwrap();
        let wanted = match clip.source {
            ClipSource::Color([240, 20, 40, 255]) => (ms(1000), ms(2000)),
            ClipSource::Color([20, 40, 240, 255]) => (ms(1500), ms(1000)),
            _ => panic!("same generated color sources expected"),
        };
        assert_eq!((clip.start, clip.duration), wanted);
        assert_eq!(clip.source_in, Time::ZERO);
    }
    for (text, start, end) in [
        ("Inside", ms(1700), ms(2200)),
        ("Outside", ms(100), ms(600)),
    ] {
        let cue = flattened
            .timeline
            .captions
            .cues
            .iter()
            .find(|cue| cue.text == text)
            .unwrap();
        assert_eq!((cue.start, cue.end), (start, end));
    }
    assert_eq!(flattened.timeline.markers, original.timeline.markers);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(page.clips.len(), 2);
    let mut inspected_ids = page
        .clips
        .iter()
        .map(|clip| ClipId(clip.id.0))
        .collect::<Vec<_>>();
    inspected_ids.sort();
    let mut created_ids = expected_created.clone();
    created_ids.sort();
    assert_eq!(inspected_ids, created_ids);
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, undo).result.unwrap()
    else {
        panic!("one Ungroup Undo restores wrapper and child caption")
    };
    assert_eq!(f.app.root_project(), &grouped);
    assert_eq!(f.app.doc.editor.undo_id(), before_ungroup_history.1);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &flattened);
    let flattened_file = f.path("ungrouped-colors.ctproj");
    f.app.doc.save_as_new(&flattened_file).unwrap();
    assert_eq!(
        crate::document::Document::open(&flattened_file)
            .unwrap()
            .root_project(),
        &flattened
    );
    assert_eq!(f.app.state.clipboard, clipboard);
    assert_eq!((f.app.state.playhead, f.app.state.timeline.range), times);
    assert!(f.app.doc.editor.path().is_empty());
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
