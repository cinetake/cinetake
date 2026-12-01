//! Actual authenticated per-track ripple edit; declared metadata, no media decode.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult};
use ct_model::{
    Clip, ClipId, ClipMarker, ClipSource, FrameRate, MarkerAddress, MarkerId, MediaId, MediaInfo,
    MediaItem, SyncGroupId, Timeline,
    media::{AudioStreamInfo, VideoStreamInfo},
};
fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: Request,
) -> Reply {
    send.send(lines(&[call(100, &request)])).unwrap();
    typed(&answer(f, replies))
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
fn op(clips: &[ClipId]) -> Edit {
    Edit::RippleDeleteClips {
        clips: clips.iter().map(|id| U64(id.0)).collect(),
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
#[test]
fn actual_mcp_ripple_delete_noncontiguous_partners_clocks_cleanup_retry_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("ripple-declared-source.bin");
    let source_bytes = b"Owned metadata-only ripple fixture, not a native media/decode proof.";
    std::fs::write(&source, source_bytes).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let mut video = Vec::new();
    let mut audio = Vec::new();
    let mut removed_caption = None;
    f.app.doc.editor.apply_untracked(|project| {
        project.media.push(MediaItem {
            id: MediaId(17),
            path: source.clone(),
            name: "Declared ripple metadata".into(),
            cursor: None,
            info: MediaInfo {
                duration: Time::from_millis(8000),
                container: "metadata fixture".into(),
                file_size: source_bytes.len() as u64,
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
        project.timeline = Timeline::with_tracks(2);
        for index in 0..5 {
            video.push(
                project
                    .timeline
                    .insert_clip(
                        0,
                        Clip::new(
                            Time::from_millis(index * 1000),
                            Time::from_millis(1000),
                            ClipSource::Media {
                                media: MediaId(17),
                                video_stream: Some(3),
                                audio_stream: None,
                            },
                            Time::from_millis(index * 1000),
                            Some(Time::from_millis(8000)),
                        ),
                    )
                    .unwrap(),
            );
            audio.push(
                project
                    .timeline
                    .insert_clip(
                        1,
                        Clip::new(
                            Time::from_millis(index * 1000),
                            Time::from_millis(1000),
                            ClipSource::Media {
                                media: MediaId(17),
                                video_stream: None,
                                audio_stream: Some(11),
                            },
                            Time::from_millis(index * 1000),
                            Some(Time::from_millis(8000)),
                        ),
                    )
                    .unwrap(),
            );
        }
        project.timeline.link_clips(&[video[0], audio[0]]).unwrap();
        project.timeline.tracks[0].clips[2].sync_group = Some(SyncGroupId(90));
        project.timeline.tracks[1].clips[2].sync_group = Some(SyncGroupId(90));
        project.timeline.tracks[0].clips[0]
            .markers
            .push(ClipMarker {
                id: MarkerId(101),
                source_time: Time::from_millis(500),
                label: "removed address".into(),
            });
        project.timeline.tracks[0].clips[1]
            .markers
            .push(ClipMarker {
                id: MarkerId(102),
                source_time: Time::from_millis(1500),
                label: "retained source marker".into(),
            });
        removed_caption = Some(project.timeline.captions.add(
            Time::from_millis(100),
            Time::from_millis(900),
            "removed cue".into(),
        ));
        project.timeline.captions.add(
            Time::from_millis(1100),
            Time::from_millis(1900),
            "retained B cue".into(),
        );
        project.timeline.captions.add(
            Time::from_millis(3100),
            Time::from_millis(3900),
            "retained D cue".into(),
        );
        project
            .timeline
            .add_marker(Time::from_millis(3500), "global lane marker remains");
        project.timeline.camera = Some(ct_model::camera::CompositionCamera::default());
        project.timeline.tracks[1].locked = true;
    });
    f.clip = video[1];
    f.app.set_selection(vec![video[0], video[1], video[2]]);
    f.app.state.timeline.captions.selected = removed_caption;
    f.app.state.markers.selected = Some(MarkerAddress {
        path: vec![],
        clip: Some(video[0]),
        id: MarkerId(101),
    });
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(500), Time::from_millis(4500)));
    f.app.state.clipboard = Some(f.app.root_project().timeline.copy_clips(&[video[1]]));
    let view = (f.app.state.playhead, f.app.state.timeline.range);
    let clipboard = f.app.state.clipboard.clone();
    let settings = f.app.settings.clone();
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
    let Outcome::Inspection(initial) = exchange(&mut f, &send, &replies, inspect(1))
        .result
        .unwrap()
    else {
        panic!("current ref")
    };
    let locked = f.app.root_project().clone();
    let locked_history = history(&f);
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(2, &initial.document, vec![op(&[video[0], video[2]])])
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    assert_eq!(f.app.root_project(), &locked);
    assert_eq!(history(&f), locked_history);
    // Explicit raw generated setup, not an ordinary successful user edit claim.
    f.app
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[1].locked = false);
    let Outcome::Inspection(current) = exchange(&mut f, &send, &replies, inspect(3))
        .result
        .unwrap()
    else {
        panic!("unlocked current ref")
    };
    let original = f.app.root_project().clone();
    let original_history = history(&f);
    let failure = exchange(
        &mut f,
        &send,
        &replies,
        edit(
            4,
            &current.document,
            vec![
                op(&[video[0], video[2]]),
                Edit::DeleteClips {
                    clips: vec![U64(u64::MAX)],
                },
            ],
        ),
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &original);
    assert_eq!(history(&f), original_history);
    assert_eq!(f.app.state.selection, vec![video[0], video[1], video[2]]);
    assert_eq!(f.app.state.timeline.captions.selected, removed_caption);
    assert!(f.app.state.markers.selected.is_some());
    let change = edit(5, &current.document, vec![op(&[video[0], video[2]])]);
    let changed = exchange(&mut f, &send, &replies, change.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one ripple edit")
    };
    assert_eq!(
        operations,
        &vec![EditResult::RippleDeleteClips {
            removed: vec![
                U64(video[2].0),
                U64(video[0].0),
                U64(audio[2].0),
                U64(audio[0].0)
            ]
        }]
    );
    let document = document.clone();
    let mut expected = original.clone();
    expected
        .timeline
        .ripple_delete_clips(&[video[0], video[2]])
        .unwrap();
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.state.selection, vec![video[1]]);
    assert!(f.app.state.timeline.captions.selected.is_none());
    assert!(f.app.state.markers.selected.is_none());
    let track = &f.app.root_project().timeline.tracks[0];
    assert_eq!(
        track
            .clips
            .iter()
            .map(|clip| (clip.id, clip.start, clip.source_in))
            .collect::<Vec<_>>(),
        vec![
            (video[1], Time::ZERO, Time::from_millis(1000)),
            (video[3], Time::from_millis(1000), Time::from_millis(3000)),
            (video[4], Time::from_millis(2000), Time::from_millis(4000))
        ]
    );
    let cue_times: Vec<_> = f
        .app
        .root_project()
        .timeline
        .captions
        .cues
        .iter()
        .map(|cue| (cue.start, cue.end))
        .collect();
    assert_eq!(
        cue_times,
        vec![
            (Time::from_millis(100), Time::from_millis(900)),
            (Time::from_millis(1100), Time::from_millis(1900))
        ]
    );
    assert_eq!(
        f.app.root_project().timeline.markers[0].time,
        Time::from_millis(3500)
    );
    let resolved = f.app.root_project().timeline.resolved_markers();
    assert_eq!(
        resolved
            .iter()
            .find(|marker| marker.address.clip == Some(video[1])
                && marker.address.id == MarkerId(102))
            .unwrap()
            .time,
        Time::from_millis(500)
    );
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, change.clone()), changed);
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(6, &document, vec![op(&[video[0], video[2]])])
        )
        .result
        .unwrap_err()
        .code,
        Code::NotFound
    );
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(7, &current.document, vec![op(&[video[1]])])
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    let path = f.path("ripple-delete.ctproj");
    f.app.doc.save_as(&path).unwrap();
    assert_eq!(
        crate::document::Document::open(&path)
            .unwrap()
            .root_project(),
        &expected
    );
    let mut undo = request(8);
    undo.document = Some(document);
    undo.command = Command::Undo {};
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, undo).result.unwrap()
    else {
        panic!("one ripple Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    let restored_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, change), changed);
    assert_eq!(
        f.app.root_project(),
        &original,
        "retry must not remove restored later material"
    );
    assert_eq!(history(&f), restored_history);
    let mut redo = request(9);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut f, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.state.clipboard, clipboard);
    assert_eq!(f.app.settings, settings);
    assert_eq!((f.app.state.playhead, f.app.state.timeline.range), view);
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
