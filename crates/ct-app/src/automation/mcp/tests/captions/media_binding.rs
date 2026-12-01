//! Actual authenticated MCP/pipe reads saved bindings, not probed source metadata.
use super::*;
use crate::automation::protocol::{ClipMediaBinding, ClipStreamIndex, Inspection};
use ct_model::{Clip, ClipSource, Group, MediaId, Timeline};

fn exchange(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: Request,
) -> Reply {
    let project = fixture.app.root_project().clone();
    let history = (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    );
    let selection = fixture.app.state.selection.clone();
    let playhead = fixture.app.state.playhead;
    let range = fixture.app.state.timeline.range;
    send.send(lines(&[call(100, &request)])).unwrap();
    let reply = typed(&answer(fixture, replies));
    assert_eq!(fixture.app.root_project(), &project);
    assert_eq!(
        (
            fixture.app.doc.editor.revision(),
            fixture.app.doc.editor.undo_id(),
            fixture.app.doc.editor.redo_id(),
            fixture.app.doc.is_dirty(),
        ),
        history
    );
    assert_eq!(fixture.app.state.selection, selection);
    assert_eq!(fixture.app.state.playhead, playhead);
    assert_eq!(fixture.app.state.timeline.range, range);
    reply
}

fn page(reply: &Reply) -> &Inspection {
    let Outcome::Inspection(page) = reply.result.as_ref().unwrap() else {
        panic!("ordinary bounded clip inspection expected");
    };
    page
}

#[test]
fn actual_mcp_saved_media_pages_retry_busy_and_stale_mutation_preserve_sources_and_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let source = fixture.path("opaque-source.bin");
    let bytes = b"Generated opaque bytes: inspection must not probe this as a media container.";
    std::fs::write(&source, bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let media = MediaId(9_007_199_254_740_993);
    fixture.app.doc.editor.apply_untracked(|project| {
        project.media.push(ct_model::media::MediaItem {
            id: media,
            path: source.clone(),
            name: "Unprobed generated item".into(),
            info: ct_model::media::MediaInfo {
                duration: Time::from_millis(2000),
                container: "unprobed fixture".into(),
                video: Vec::new(),
                audio: Vec::new(),
                file_size: bytes.len() as u64,
                is_still_image: false,
            },
            cursor: None,
            provenance: None,
        });
        project.timeline.tracks[0].clips[0].source = ClipSource::Media {
            media,
            video_stream: Some(3),
            audio_stream: Some(7),
        };
        let mut insert = |at, source| {
            project
                .timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::from_millis(at),
                        Time::from_millis(2000),
                        source,
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap();
        };
        // No ready/probed metadata or media-table lookup is needed to report
        // saved indices, missing stream bindings or an unresolved saved media ID.
        insert(
            2000,
            ClipSource::Media {
                media: MediaId(u64::MAX),
                video_stream: None,
                audio_stream: Some(11),
            },
        );
        insert(
            4000,
            ClipSource::Media {
                media,
                video_stream: None,
                audio_stream: None,
            },
        );
        let mut child = Timeline::with_tracks(1);
        child
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Media {
                        media,
                        video_stream: Some(99),
                        audio_stream: None,
                    },
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        insert(6000, ClipSource::Group(Box::new(Group::new(child))));
        for index in 0..62 {
            insert(8000 + index * 2000, ClipSource::Color([10, 20, 30, 255]));
        }
    });
    let original = fixture.app.root_project().clone();
    let (pipe, token) = fixture.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    fixture.own_worker(thread::spawn(move || {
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
        answer(&mut fixture, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    let mut initial = request(1);
    initial.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    let first = exchange(&mut fixture, &send, &replies, initial.clone());
    let first_page = page(&first);
    assert_eq!(first_page.clip_count, U64(66));
    assert_eq!(first_page.clips.len(), 64);
    assert_eq!(first_page.next_clip_offset, Some(U64(64)));
    assert_eq!(
        first_page.clips[0].media_binding,
        Some(ClipMediaBinding::Media {
            media: U64(media.0),
            video_stream: ClipStreamIndex::Index(U64(3)),
            audio_stream: ClipStreamIndex::Index(U64(7)),
        })
    );
    assert_eq!(
        first_page.clips[1].media_binding,
        Some(ClipMediaBinding::Media {
            media: U64(u64::MAX),
            video_stream: ClipStreamIndex::None,
            audio_stream: ClipStreamIndex::Index(U64(11)),
        })
    );
    assert_eq!(
        first_page.clips[2].media_binding,
        Some(ClipMediaBinding::Media {
            media: U64(media.0),
            video_stream: ClipStreamIndex::None,
            audio_stream: ClipStreamIndex::None,
        })
    );
    assert_eq!(
        first_page.clips[3].media_binding,
        Some(ClipMediaBinding::NotMedia {}),
        "a group is not recursively read as one of its media children"
    );
    assert!(
        first_page.clips[4..]
            .iter()
            .all(|clip| clip.media_binding == Some(ClipMediaBinding::NotMedia {}))
    );
    let wire = serde_json::to_string(&first).unwrap();
    assert!(!wire.contains("opaque-source.bin"));
    assert!(!wire.contains("unprobed fixture"));
    let old_document = first_page.document.clone();
    let mut next = request(2);
    next.document = Some(old_document.clone());
    next.command = Command::Inspect {
        clip_offset: U64(64),
        marker_offset: U64(0),
        limit: 64,
    };
    let second = exchange(&mut fixture, &send, &replies, next);
    assert_eq!(page(&second).clips.len(), 2);
    assert_eq!(page(&second).next_clip_offset, None);
    assert!(
        page(&second)
            .clips
            .iter()
            .all(|clip| clip.media_binding == Some(ClipMediaBinding::NotMedia {}))
    );
    assert_eq!(fixture.app.root_project(), &original);

    // Raw fixture observation, not an ordinary edit of these intentionally
    // unprobed/unresolved saved bindings. This advances revision without history.
    fixture.app.doc.editor.apply_untracked(|project| {
        let ClipSource::Media { audio_stream, .. } =
            &mut project.timeline.tracks[0].clips[0].source
        else {
            panic!("generated media fixture");
        };
        *audio_stream = Some(47);
    });
    let mut stale = request(3);
    stale.document = Some(old_document);
    stale.command = Command::EditBatch {
        operations: vec![protocol::Edit::RenameClip {
            clip: U64(fixture.clip.0),
            name: Some("Must not apply".into()),
        }],
    };
    assert_eq!(
        exchange(&mut fixture, &send, &replies, stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let mut fresh = request(4);
    fresh.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    let fresh = exchange(&mut fixture, &send, &replies, fresh);
    assert_eq!(
        page(&fresh).clips[0].media_binding,
        Some(ClipMediaBinding::Media {
            media: U64(media.0),
            video_stream: ClipStreamIndex::Index(U64(3)),
            audio_stream: ClipStreamIndex::Index(U64(47)),
        })
    );
    assert_eq!(
        exchange(&mut fixture, &send, &replies, initial),
        first,
        "an exact retry returns its saved page, without rereading current bindings"
    );
    let mut oversized = request(5);
    oversized.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 65,
    };
    assert_eq!(
        exchange(&mut fixture, &send, &replies, oversized)
            .result
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
    fixture.app.state.show_about = true;
    let mut busy = request(6);
    busy.document = Some(page(&fresh).document.clone());
    busy.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    let busy = exchange(&mut fixture, &send, &replies, busy);
    assert!(
        page(&busy).busy,
        "the existing Inspect busy-read policy is unchanged"
    );
    assert_eq!(
        page(&busy).clips[0].media_binding,
        page(&fresh).clips[0].media_binding
    );
    fixture.app.state.show_about = false;
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    assert!(!fixture.app.transcription_review.is_busy());
    fixture.close();
}
