//! Source-clock clip markers through actual authenticated MCP and ordinary persistence.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{Code, DocumentRef, Edit, EditResult, I64};
use ct_model::{
    ClipMarker, ClipSource, MarkerAddress, MarkerId, MediaId, MediaInfo, MediaItem, Project, Speed,
};

fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn req(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn edited(reply: &Reply, changed: bool) -> DocumentRef {
    let Outcome::Edited {
        document,
        changed: actual,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("actual clip-marker edit expected");
    };
    assert_eq!(*actual, changed);
    document.clone()
}
fn page(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    document: &DocumentRef,
    expected: &[(u64, Time, &str)],
) {
    let project = f.app.root_project().clone();
    let state = history(f);
    for offset in 0..expected.len().max(1) {
        let request = req(
            sequence,
            Some(document),
            Command::InspectClipMarkers {
                clip: U64(f.clip.0),
                offset: U64(offset as u64),
                limit: 1,
            },
        );
        let Outcome::ClipMarkersInfo {
            document: actual,
            clip,
            marker_count,
            markers,
            next_offset,
        } = exchange(f, send, replies, &request).result.unwrap()
        else {
            panic!("raw source-marker page expected");
        };
        assert_eq!(actual, *document);
        assert_eq!(clip, U64(f.clip.0));
        assert_eq!(marker_count, U64(expected.len() as u64));
        assert_eq!(
            next_offset,
            (offset + 1 < expected.len()).then_some(U64((offset + 1) as u64))
        );
        let rows: Vec<_> = expected.get(offset).into_iter().map(|(id, time, label)| {
            json!({"id":id.to_string(),"source_time":time.0.to_string(),"label":label,"label_truncated":false})
        }).collect();
        assert_eq!(serde_json::to_value(markers).unwrap(), json!(rows));
    }
    assert_eq!(f.app.root_project(), &project);
    assert_eq!(history(f), state, "raw marker pages never mutate history");
}
fn resolved(f: &Fixture, source_id: u64, time: Time, label: &str) {
    let resolved: Vec<_> = f
        .app
        .root_project()
        .timeline
        .resolved_markers()
        .into_iter()
        .filter(|marker| marker.address.clip == Some(f.clip))
        .collect();
    assert_eq!(
        resolved.len(),
        1,
        "trim-hidden source markers are not resolved chapters"
    );
    assert_eq!(resolved[0].time, time);
    assert_eq!(resolved[0].label, label);
    assert_eq!(resolved[0].address.id, MarkerId(source_id));
}

#[test]
fn actual_mcp_clip_markers_source_clock_pages_add_update_remove_retry_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("declared-marker-source.bin");
    let bytes = b"Generated saved metadata only; not a playable media or decode claim.";
    std::fs::write(&source, bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let media = MediaId(901);
    f.app
        .edit("Declared trimmed two-speed Media source clock", |project| {
            project.media.push(MediaItem {
                id: media,
                path: source.clone(),
                name: "Declared marker source".into(),
                cursor: None,
                info: MediaInfo {
                    duration: Time::from_millis(8000),
                    container: "declared metadata-only fixture".into(),
                    video: Vec::new(),
                    audio: vec![ct_model::media::AudioStreamInfo {
                        index: 2,
                        sample_rate: 16000,
                        channels: 1,
                        codec: "declared-only".into(),
                        bit_rate: None,
                        title: None,
                    }],
                    file_size: bytes.len() as u64,
                    is_still_image: false,
                },
                provenance: None,
            });
            let clip = &mut project.timeline.tracks[0].clips[0];
            clip.source = ClipSource::Media {
                media,
                video_stream: None,
                audio_stream: Some(2),
            };
            clip.source_in = Time::from_millis(1000);
            clip.source_len = Some(Time::from_millis(8000));
            clip.speed = Speed::from_ppm(2_000_000);
            project
                .timeline
                .add_marker(Time::from_millis(250), "Unchanged lane marker");
            Ok(())
        })
        .unwrap();
    f.app.set_selection(vec![f.clip]);
    let position = Time::from_millis(333) + Time(7);
    f.app.state.playhead = position;
    f.app.player.seek(position);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(1800)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
        f.app.state.timeline.range,
    );
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    let literal = " Literal <&\"界>\nSource point ";
    let updated = " Updated <source> & \u{3b1}\nSecond line ";
    let hidden = "Stored beyond the played trim";
    let mut added = before.clone();
    added.timeline.tracks[0].clips[0].markers = vec![
        ClipMarker {
            id: MarkerId(11),
            source_time: Time::from_millis(3000),
            label: literal.into(),
        },
        ClipMarker {
            id: MarkerId(12),
            source_time: Time::from_millis(7000),
            label: hidden.into(),
        },
    ];
    let mut expected = added.clone();
    expected.timeline.tracks[0].clips[0].markers[0].source_time = Time::from_millis(4000);
    expected.timeline.tracks[0].clips[0].markers[0].label = updated.into();
    let mut removed = expected.clone();
    removed.timeline.tracks[0].clips[0].markers.remove(0);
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
    page(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &initial.document,
        &[],
    );
    assert_eq!(history(&f), before_history);
    let add = req(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![
                Edit::AddClipMarker {
                    clip: U64(f.clip.0),
                    marker: U64(11),
                    source_time: I64(Time::from_millis(3000).0),
                    label: literal.into(),
                },
                Edit::AddClipMarker {
                    clip: U64(f.clip.0),
                    marker: U64(12),
                    source_time: I64(Time::from_millis(7000).0),
                    label: hidden.into(),
                },
            ],
        },
    );
    let add_reply = exchange(&mut f, &send, &replies, &add);
    let document = edited(&add_reply, true);
    let Outcome::Edited { operations, .. } = add_reply.result.as_ref().unwrap() else {
        unreachable!()
    };
    assert_eq!(
        operations,
        &vec![
            EditResult::AddClipMarker {
                clip: U64(f.clip.0),
                marker: U64(11)
            },
            EditResult::AddClipMarker {
                clip: U64(f.clip.0),
                marker: U64(12)
            }
        ]
    );
    assert_eq!(f.app.root_project(), &added);
    resolved(&f, 11, Time::from_millis(1000), literal);
    page(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &document,
        &[
            (11, Time::from_millis(3000), literal),
            (12, Time::from_millis(7000), hidden),
        ],
    );
    let update_command = Command::EditBatch {
        operations: vec![Edit::UpdateClipMarker {
            clip: U64(f.clip.0),
            marker: U64(11),
            source_time: I64(Time::from_millis(4000).0),
            label: updated.into(),
        }],
    };
    let update = req(&mut sequence, Some(&document), update_command.clone());
    let update_reply = exchange(&mut f, &send, &replies, &update);
    let document = edited(&update_reply, true);
    assert_eq!(f.app.root_project(), &expected);
    resolved(&f, 11, Time::from_millis(1500), updated);
    let updated_history = history(&f);
    let noop = req(&mut sequence, Some(&document), update_command);
    edited(&exchange(&mut f, &send, &replies, &noop), false);
    assert_eq!(history(&f), updated_history);
    page(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &document,
        &[
            (11, Time::from_millis(4000), updated),
            (12, Time::from_millis(7000), hidden),
        ],
    );
    f.app.state.markers.selected = Some(MarkerAddress {
        path: vec![],
        clip: Some(f.clip),
        id: MarkerId(11),
    });
    let selected_marker = f.app.state.markers.selected.clone();
    let retire_then_readd = req(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                Edit::RemoveClipMarker {
                    clip: U64(f.clip.0),
                    marker: U64(11),
                },
                Edit::AddClipMarker {
                    clip: U64(f.clip.0),
                    marker: U64(11),
                    source_time: I64(Time::from_millis(4000).0),
                    label: updated.into(),
                },
            ],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &retire_then_readd)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit,
        "a retired clip-local pair cannot be reused within one batch"
    );
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        history(&f),
        updated_history,
        "the failed batch publishes no partial removal or Undo entry"
    );
    assert_eq!(f.app.state.markers.selected, selected_marker);
    let remove = req(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![Edit::RemoveClipMarker {
                clip: U64(f.clip.0),
                marker: U64(11),
            }],
        },
    );
    let remove_reply = exchange(&mut f, &send, &replies, &remove);
    let document = edited(&remove_reply, true);
    assert_eq!(f.app.root_project(), &removed);
    assert_eq!(f.app.state.markers.selected, None);
    let removed_history = history(&f);
    assert_eq!(
        exchange(&mut f, &send, &replies, &update),
        update_reply,
        "old Update retry must not recreate the removed marker"
    );
    assert_eq!(f.app.root_project(), &removed);
    assert_eq!(history(&f), removed_history);
    page(
        &mut f,
        &send,
        &replies,
        &mut sequence,
        &document,
        &[(12, Time::from_millis(7000), hidden)],
    );
    let undo = req(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one marker-removal Undo expected");
    };
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.doc.editor.undo_id(), updated_history.1);
    assert_eq!(
        f.app.state.markers.selected, None,
        "Undo does not revive UI selection"
    );
    let restored_history = history(&f);
    assert_eq!(
        exchange(&mut f, &send, &replies, &remove),
        remove_reply,
        "old Remove retry returns its receipt without deleting a restored marker"
    );
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), restored_history);
    let redo = req(&mut sequence, Some(&document), Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("marker-removal Redo expected");
    };
    assert_eq!(f.app.root_project(), &removed);
    let undo = req(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("restore both saved source-marker rows");
    };
    assert_eq!(f.app.root_project(), &expected);
    let destination = f.path("clip-source-markers.ctproj");
    crate::automation::grant_save(&mut f.app, destination.clone());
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
    assert_eq!(Project::load(&destination).unwrap(), expected);
    assert_eq!(
        crate::document::Document::open(&destination)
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
    assert_eq!(f.app.state.markers.selected, None);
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
