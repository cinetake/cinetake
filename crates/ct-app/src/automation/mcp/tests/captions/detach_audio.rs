//! Actual authenticated MCP metadata/history route, NOT a media decode acceptance.
use super::*;
use crate::automation::protocol::{
    ClipMediaBinding, ClipStreamIndex, DocumentRef, Edit, EditResult,
};
use ct_model::{
    Clip, ClipId, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem, Speed, Timeline,
    media::{AudioStreamInfo, VideoStreamInfo},
};

fn exchange(
    fixture: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: Request,
) -> Reply {
    send.send(lines(&[call(100, &request)])).unwrap();
    typed(&answer(fixture, replies))
}
fn inspect(sequence: u64) -> Request {
    let mut request = request(sequence);
    request.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 64,
    };
    request
}
fn edit(sequence: u64, document: &DocumentRef, operations: Vec<Edit>) -> Request {
    let mut request = request(sequence);
    request.document = Some(document.clone());
    request.command = Command::EditBatch { operations };
    request
}
fn history(fixture: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        fixture.app.doc.editor.revision(),
        fixture.app.doc.editor.undo_id(),
        fixture.app.doc.editor.redo_id(),
        fixture.app.doc.is_dirty(),
    )
}

#[test]
fn actual_mcp_detach_audio_metadata_binding_rollback_retry_one_undo_and_save_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    let source = fixture.path("declared-metadata-source.bin");
    let bytes = b"Generated opaque bytes: metadata-only detach test, never a media decoder proof.";
    std::fs::write(&source, bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let mut clip = ClipId(0);
    fixture.app.doc.editor.apply_untracked(|project| {
        project.timeline = Timeline::with_tracks(2);
        project.media.push(MediaItem {
            id: MediaId(17),
            path: source.clone(),
            name: "Declared metadata fixture".into(),
            cursor: None,
            info: MediaInfo {
                duration: Time::from_millis(4000),
                container: "metadata fixture".into(),
                file_size: bytes.len() as u64,
                is_still_image: false,
                video: vec![VideoStreamInfo {
                    index: 3,
                    width: 32,
                    height: 24,
                    frame_rate: Some(FrameRate::FPS_30),
                    codec: "not decoded".into(),
                    pixel_format: "not decoded".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: None,
                }],
                audio: vec![AudioStreamInfo {
                    index: 11,
                    sample_rate: 48000,
                    channels: 2,
                    codec: "not decoded".into(),
                    bit_rate: None,
                    title: None,
                }],
            },
            provenance: None,
        });
        let mut incoming = Clip::new(
            Time::from_millis(200),
            Time::from_millis(1000),
            ClipSource::Media {
                media: MediaId(17),
                video_stream: Some(3),
                audio_stream: Some(11),
            },
            Time::from_millis(500),
            Some(Time::from_millis(4000)),
        );
        incoming.speed = Speed::from_ppm(2_000_000);
        incoming.audio.volume.value = 0.75;
        incoming.audio.effects.limiter = Some(ct_model::audio::Limiter::default());
        clip = project.timeline.insert_clip(1, incoming).unwrap();
        project.timeline.tracks[0].locked = true;
        project.timeline.captions.add(
            Time::from_millis(250),
            Time::from_millis(800),
            "Retained manual caption".into(),
        );
    });
    fixture.clip = clip;
    fixture.app.set_selection(vec![clip]);
    fixture.app.state.playhead = Time::from_millis(333) + Time(7);
    fixture.app.state.timeline.range = Some((Time(1), Time::from_millis(800)));
    let ui = (
        fixture.app.state.selection.clone(),
        fixture.app.state.playhead,
        fixture.app.state.timeline.range,
    );
    let settings = fixture.app.settings.clone();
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
    let Outcome::Inspection(initial) = exchange(&mut fixture, &send, &replies, inspect(1))
        .result
        .unwrap()
    else {
        panic!("current metadata document")
    };
    let locked_project = fixture.app.root_project().clone();
    let locked_history = history(&fixture);
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(
                2,
                &initial.document,
                vec![Edit::DetachAudio { clip: U64(clip.0) }]
            )
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    assert_eq!(fixture.app.root_project(), &locked_project);
    assert_eq!(history(&fixture), locked_history);
    // Explicit generated fixture setup, not a successful ordinary human edit.
    fixture
        .app
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].locked = false);
    let Outcome::Inspection(current) = exchange(&mut fixture, &send, &replies, inspect(3))
        .result
        .unwrap()
    else {
        panic!("current unlocked document")
    };
    let original = fixture.app.root_project().clone();
    let original_history = history(&fixture);
    let refusal = exchange(
        &mut fixture,
        &send,
        &replies,
        edit(
            4,
            &current.document,
            vec![
                Edit::DetachAudio { clip: U64(clip.0) },
                Edit::DetachAudio { clip: U64(clip.0) },
            ],
        ),
    )
    .result
    .unwrap_err();
    assert_eq!(
        (refusal.code, refusal.operation),
        (Code::InvalidEdit, Some(1))
    );
    assert_eq!(fixture.app.root_project(), &original);
    assert_eq!(history(&fixture), original_history);
    let change = edit(
        5,
        &current.document,
        vec![Edit::DetachAudio { clip: U64(clip.0) }],
    );
    let changed = exchange(&mut fixture, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("normal detached sound")
    };
    let [
        EditResult::DetachAudio {
            clip: video,
            audio,
            track,
        },
    ] = operations.as_slice()
    else {
        panic!("exact detached IDs")
    };
    assert_eq!(*video, U64(clip.0));
    assert_eq!(*track, U64(original.timeline.tracks[0].id.0));
    let audio = *audio;
    let document = document.clone();
    let mut expected = original.clone();
    assert_eq!(expected.timeline.detach_audio(clip).unwrap().0, audio.0);
    assert_eq!(fixture.app.root_project(), &expected);
    let changed_history = history(&fixture);
    assert_eq!(
        exchange(&mut fixture, &send, &replies, change.clone()),
        changed
    );
    assert_eq!(history(&fixture), changed_history);
    let Outcome::Inspection(page) = exchange(&mut fixture, &send, &replies, inspect(6))
        .result
        .unwrap()
    else {
        panic!("fresh saved bindings")
    };
    assert_eq!(page.clip_count, U64(2));
    let sound = page.clips.iter().find(|row| row.id == audio).unwrap();
    let picture = page.clips.iter().find(|row| row.id == U64(clip.0)).unwrap();
    assert_eq!(sound.track, *track);
    assert_eq!(
        sound.media_binding,
        Some(ClipMediaBinding::Media {
            media: U64(17),
            video_stream: ClipStreamIndex::None,
            audio_stream: ClipStreamIndex::Index(U64(11))
        })
    );
    assert_eq!(
        picture.media_binding,
        Some(ClipMediaBinding::Media {
            media: U64(17),
            video_stream: ClipStreamIndex::Index(U64(3)),
            audio_stream: ClipStreamIndex::None
        })
    );
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(7, &document, vec![Edit::DetachAudio { clip: U64(clip.0) }])
        )
        .result
        .unwrap_err()
        .code,
        Code::InvalidEdit
    );
    assert_eq!(
        exchange(
            &mut fixture,
            &send,
            &replies,
            edit(
                8,
                &current.document,
                vec![Edit::DetachAudio { clip: U64(clip.0) }]
            )
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(history(&fixture), changed_history);
    let path = fixture.path("detached-metadata.ctproj");
    fixture.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut undo = request(9);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut fixture, &send, &replies, undo)
        .result
        .unwrap()
    else {
        panic!("one detach Undo")
    };
    assert_eq!(fixture.app.root_project(), &original);
    assert!(!fixture.app.doc.editor.can_undo());
    let mut redo = request(10);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut fixture, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(exchange(&mut fixture, &send, &replies, change), changed);
    assert_eq!(fixture.app.root_project(), &expected);
    assert_eq!(fixture.app.settings, settings);
    assert_eq!(
        (
            fixture.app.state.selection.clone(),
            fixture.app.state.playhead,
            fixture.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    fixture.close();
}
