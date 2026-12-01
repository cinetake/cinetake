//! Delete Range and Stitch through real authenticated MCP; declared clocks, no decoder.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{Code, DocumentRef, Edit, EditResult, I64, SelectionCaption};
use ct_model::{Clip, ClipId, ClipSource, MediaId, MediaInfo, MediaItem, Project, Speed};
fn ms(n: i64) -> Time {
    Time::from_millis(n)
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn req(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut r = request(*sequence);
    *sequence += 1;
    r.document = document.cloned();
    r.command = command;
    r
}
fn deletion(ripple: bool) -> Edit {
    Edit::DeleteRange {
        start: I64(ms(1000).0),
        end: I64(ms(2000).0),
        ripple,
    }
}
fn batch(edit: Edit) -> Command {
    Command::EditBatch {
        operations: vec![edit],
    }
}
fn delta(reply: &Reply, changed: bool) -> (DocumentRef, Vec<U64>, Vec<U64>) {
    let Outcome::Edited {
        document,
        changed: actual,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual delete-range edit expected");
    };
    assert_eq!(*actual, changed);
    let [EditResult::DeleteRange { removed, created }] = operations.as_slice() else {
        panic!("one exact range delta expected");
    };
    (document.clone(), removed.clone(), created.clone())
}
fn history_document(reply: Reply) -> DocumentRef {
    let Outcome::History {
        document,
        changed: true,
        ..
    } = reply.result.unwrap()
    else {
        panic!("one normal Undo/Redo expected");
    };
    document
}

#[test]
fn actual_mcp_delete_range_and_stitch_exact_clocks_metadata_rollback_retry_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("declared-range-source.bin");
    let bytes = b"Generated saved Video metadata only; not a playable source or decoder claim.";
    std::fs::write(&source, bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let (inside, cue) = f
        .app
        .edit("Declared range-edit clocks", |project| {
            project.timeline.add_track(1);
            project.media.push(MediaItem {
                id: MediaId(901),
                path: source.clone(),
                name: "Declared range source".into(),
                cursor: None,
                info: MediaInfo {
                    duration: ms(12000),
                    container: "declared metadata only".into(),
                    video: vec![ct_model::media::VideoStreamInfo {
                        index: 3,
                        width: 64,
                        height: 48,
                        frame_rate: Some(ct_model::FrameRate::FPS_60),
                        codec: "declared-only".into(),
                        pixel_format: "declared-only".into(),
                        rotation: 0,
                        bit_rate: None,
                        title: None,
                    }],
                    audio: Vec::new(),
                    file_size: bytes.len() as u64,
                    is_still_image: false,
                },
                provenance: None,
            });
            let c = &mut project.timeline.tracks[0].clips[0];
            c.duration = ms(4000);
            c.source_in = ms(1000);
            c.source_len = Some(ms(12000));
            c.source = ClipSource::Media {
                media: MediaId(901),
                video_stream: Some(3),
                audio_stream: None,
            };
            c.speed = Speed::from_ppm(2_000_000);
            c.auto_sync_disabled = true;
            let inside = project.timeline.insert_clip(
                1,
                Clip::new(
                    ms(1200),
                    ms(600),
                    ClipSource::Color([40, 80, 120, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            project
                .timeline
                .captions
                .add(ms(200), ms(600), "Before".into());
            project
                .timeline
                .captions
                .add(ms(500), ms(2500), "Spanning <& literal>".into());
            let cue = project
                .timeline
                .captions
                .add(ms(1200), ms(1800), "Inside".into());
            project
                .timeline
                .captions
                .add(ms(3000), ms(3500), "After".into());
            for n in [750, 1500, 3000] {
                project.timeline.add_marker(ms(n), format!("Marker {n}"));
            }
            Ok((inside, cue))
        })
        .unwrap();
    f.app.set_selection(vec![f.clip, inside]);
    let position = ms(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((ms(200), ms(3800)));
    let clipboard = f.app.root_project().timeline.copy_clips(&[f.clip]);
    f.app.state.clipboard = Some(clipboard);
    let ui = (
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
        format!("{:?}", f.app.state.speed),
        format!("{:?}", f.app.state.clipboard),
    );
    let settings = f.app.settings.clone();
    let before = f.app.root_project().clone();
    let original_history = history(&f);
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
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let tools = answer(&mut f, &replies);
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 1);
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    let rule = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["if"]["properties"]["edit"]["const"] == "delete_range")
        .unwrap();
    assert_eq!(
        rule["then"]["required"],
        json!(["edit", "start", "end", "ripple"])
    );
    assert_eq!(rule["then"]["additionalProperties"], false);
    assert_eq!(rule["then"]["properties"]["ripple"]["type"], "boolean");
    let mut sequence = 1;
    let initial = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    let tiny = req(
        &mut sequence,
        Some(&initial.document),
        batch(Edit::DeleteRange {
            start: I64(1),
            end: I64(ms(2000).0),
            ripple: false,
        }),
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &tiny)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    let rollback = req(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![
                deletion(false),
                Edit::DeleteClips {
                    clips: vec![U64(u64::MAX)],
                },
            ],
        },
    );
    let error = exchange(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!(error.code, Code::NotFound);
    assert_eq!(error.operation, Some(1));
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), original_history);
    let mut document = initial.document;
    for ripple in [false, true] {
        let select = req(
            &mut sequence,
            Some(&document),
            Command::SelectClips {
                clips: vec![U64(f.clip.0), U64(inside.0)],
            },
        );
        assert!(exchange(&mut f, &send, &replies, &select).result.is_ok());
        let select = req(
            &mut sequence,
            Some(&document),
            Command::SelectCaption {
                caption: SelectionCaption::Id(U64(cue.0)),
            },
        );
        assert!(exchange(&mut f, &send, &replies, &select).result.is_ok());
        let old_document = document.clone();
        let edit = req(&mut sequence, Some(&document), batch(deletion(ripple)));
        let reply = exchange(&mut f, &send, &replies, &edit);
        let (current, removed, created) = delta(&reply, true);
        assert_eq!(removed, vec![U64(inside.0)]);
        assert_eq!(created.len(), 1);
        assert_ne!(created[0], U64(f.clip.0));
        assert_ne!(created[0], U64(inside.0));
        let right = f
            .app
            .root_project()
            .timeline
            .clip(ClipId(created[0].0))
            .unwrap();
        assert_eq!(
            (right.start, right.duration, right.source_in, right.speed),
            (
                ms(if ripple { 1000 } else { 2000 }),
                ms(2000),
                ms(5000),
                Speed::from_ppm(2_000_000)
            )
        );
        let left = f.app.root_project().timeline.clip(f.clip).unwrap();
        assert_eq!(
            (left.start, left.duration, left.source_in),
            (ms(0), ms(1000), ms(1000))
        );
        assert_eq!(f.app.state.selection, vec![f.clip]);
        assert_eq!(f.app.state.timeline.captions.selected, None);
        let changed = f.app.root_project().clone();
        let changed_history = history(&f);
        let page = fresh(&mut f, &send, &replies, sequence);
        sequence += 1;
        assert_eq!(page.document, current);
        assert_eq!(
            page.markers.iter().map(|m| m.time).collect::<Vec<_>>(),
            vec![
                I64(ms(750).0),
                I64(ms(1500).0),
                I64(ms(if ripple { 2000 } else { 3000 }).0)
            ]
        );
        assert_eq!(
            page.markers
                .iter()
                .map(|m| m.label.as_str())
                .collect::<Vec<_>>(),
            vec!["Marker 750", "Marker 1500", "Marker 3000"]
        );
        let captions = req(
            &mut sequence,
            Some(&current),
            Command::InspectCaptions {
                offset: U64(0),
                limit: 64,
            },
        );
        let Outcome::CaptionInspection(captions) =
            exchange(&mut f, &send, &replies, &captions).result.unwrap()
        else {
            panic!("raw caption metadata expected");
        };
        let intervals: Vec<_> = captions
            .captions
            .iter()
            .map(|c| (c.start.0, c.end.0, c.text.as_str()))
            .collect();
        let expected = if ripple {
            vec![
                (ms(200).0, ms(600).0, "Before"),
                (ms(500).0, ms(1500).0, "Spanning <& literal>"),
                (ms(2000).0, ms(2500).0, "After"),
            ]
        } else {
            vec![
                (ms(200).0, ms(600).0, "Before"),
                (ms(500).0, ms(1000).0, "Spanning <& literal>"),
                (ms(2000).0, ms(2500).0, "Spanning <& literal>"),
                (ms(3000).0, ms(3500).0, "After"),
            ]
        };
        assert_eq!(intervals, expected);
        if !ripple {
            let noop = req(&mut sequence, Some(&current), batch(deletion(false)));
            let (_, removed, created) = delta(&exchange(&mut f, &send, &replies, &noop), false);
            assert!(removed.is_empty() && created.is_empty());
            assert_eq!(history(&f), changed_history);
        }
        let stale = req(&mut sequence, Some(&old_document), batch(deletion(ripple)));
        assert_eq!(
            exchange(&mut f, &send, &replies, &stale)
                .result
                .unwrap_err()
                .code,
            Code::StaleDocument
        );
        assert_eq!(f.app.root_project(), &changed);
        assert_eq!(history(&f), changed_history);
        let undo = req(&mut sequence, Some(&current), Command::Undo {});
        document = history_document(exchange(&mut f, &send, &replies, &undo));
        assert_eq!(f.app.root_project(), &before);
        let undone_history = history(&f);
        assert_eq!(
            exchange(&mut f, &send, &replies, &edit),
            reply,
            "old retry cannot repeat a range edit after Undo"
        );
        assert_eq!(f.app.root_project(), &before);
        assert_eq!(history(&f), undone_history);
        let redo = req(&mut sequence, Some(&document), Command::Redo {});
        document = history_document(exchange(&mut f, &send, &replies, &redo));
        assert_eq!(f.app.root_project(), &changed);
        let path = f.path(if ripple {
            "stitch.ctproj"
        } else {
            "delete-range.ctproj"
        });
        crate::automation::grant_save(&mut f.app, path.clone());
        let grants = req(&mut sequence, None, Command::Grants {});
        let Outcome::Grants {
            save: Some(grant), ..
        } = exchange(&mut f, &send, &replies, &grants).result.unwrap()
        else {
            panic!("explicit owned save grant expected");
        };
        let save = req(&mut sequence, Some(&document), Command::SaveAs { grant });
        assert!(matches!(
            exchange(&mut f, &send, &replies, &save).result,
            Ok(Outcome::Saved { .. })
        ));
        assert_eq!(Project::load(&path).unwrap(), changed);
        assert_eq!(
            crate::document::Document::open(&path)
                .unwrap()
                .root_project(),
            &changed
        );
        let page = fresh(&mut f, &send, &replies, sequence);
        sequence += 1;
        let undo = req(&mut sequence, Some(&page.document), Command::Undo {});
        document = history_document(exchange(&mut f, &send, &replies, &undo));
        assert_eq!(f.app.root_project(), &before);
    }
    assert_eq!(
        (
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range,
            format!("{:?}", f.app.state.speed),
            format!("{:?}", f.app.state.clipboard)
        ),
        ui
    );
    assert_eq!(f.app.settings, settings);
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
