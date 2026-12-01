//! Real authenticated Client/MCP key authoring, model samples and history/persistence.
use super::*;
use crate::automation::protocol::{DocumentRef, Edit, EditResult, I64};
use ct_model::{
    animation::Easing,
    timed_layout::{Channels, Guard, Options, Preset, Recipe, Role, Segment, Sequence},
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
fn upsert(clip: U64, time: Time, ppm: u64) -> Edit {
    Edit::UpsertClipGainKey {
        clip,
        time: I64(time.ticks()),
        gain_ppm: U64(ppm),
    }
}
fn remove(clip: U64, time: Time) -> Edit {
    Edit::RemoveClipGainKey {
        clip,
        time: I64(time.ticks()),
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
fn actual_mcp_gain_keys_read_sample_retry_noop_rollback_one_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app.doc.editor.apply_untracked(|project| {
        let clip = &mut project.timeline.tracks[0].clips[0];
        clip.audio.volume.set_at(Time::ZERO, -0.0, true);
        clip.audio.volume.keyframes[0].easing = Easing::Linear;
        clip.audio.volume.set_at(Time::from_millis(2000), 1.0, true);
        clip.audio.volume.keyframes[1].easing = Easing::Hold;
        clip.transform.rotation.set_at(Time(17), 12.5, true);
        clip.transform.opacity.set_at(Time(31), 0.75, true);
        clip.source = ct_model::ClipSource::Media {
            media: ct_model::MediaId(71),
            video_stream: Some(2),
            audio_stream: Some(4),
        };
        clip.source_in = Time(37);
        clip.source_len = Some(Time::from_millis(10000));
        clip.audio.fade_in = Time(101);
        clip.audio.fade_out = Time(203);
        clip.audio.keep_pitch = false;
        clip.audio.pitch = 3.0;
        clip.audio.effects.limiter = Some(ct_model::audio::Limiter::default());
        clip.timed_layout = Some(Recipe {
            role: Role::Screen,
            sequence: Sequence {
                duration: clip.duration,
                segments: vec![Segment {
                    start: Time::ZERO,
                    preset: Preset::PictureInPicture,
                    transition: Time::ZERO,
                    easing: Easing::Hold,
                }],
                options: Options::default(),
            },
            local_start: Time::ZERO,
            baseline: Channels::capture(clip),
            expected: Channels::capture(clip),
            guard: Guard::capture(clip, [1920, 1080], [1280, 720]).unwrap(),
        });
        project.timeline.captions.add(
            Time::ZERO,
            Time::from_millis(500),
            "Retained caption".into(),
        );
    });
    let source = f.path("declared-source.bin");
    let source_bytes = b"Declared metadata only; never decoded by this test.";
    std::fs::write(&source, source_bytes).unwrap();
    let source_modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let mut project = f.app.root_project().clone();
    project.media.push(ct_model::MediaItem {
        id: ct_model::MediaId(71),
        path: source.clone(),
        name: "Declared source".into(),
        info: ct_model::MediaInfo {
            duration: Time::from_millis(10000),
            container: "declared-only".into(),
            video: vec![ct_model::VideoStreamInfo {
                index: 2,
                width: 1280,
                height: 720,
                frame_rate: Some(ct_model::FrameRate::FPS_30),
                codec: "declared".into(),
                pixel_format: "declared".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
            audio: vec![ct_model::AudioStreamInfo {
                index: 4,
                sample_rate: 48000,
                channels: 2,
                codec: "declared".into(),
                bit_rate: None,
                title: None,
            }],
            file_size: source_bytes.len() as u64,
            is_still_image: false,
        },
        cursor: None,
        provenance: None,
    });
    let mut child = project.timeline.clone();
    child.add_track(1);
    let partner = child
        .insert_clip(1, child.tracks[0].clips[0].clone())
        .unwrap();
    child.link_clips(&[f.clip, partner]).unwrap();
    project.timeline = ct_model::Timeline::with_tracks(1);
    let group = project
        .timeline
        .insert_clip(
            0,
            ct_model::Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ct_model::ClipSource::Group(Box::new(ct_model::Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    // Keep the already shared strong editor owner during fixture setup.
    f.app
        .doc
        .editor
        .apply_root_untracked(|root| *root = project);
    crate::ui::groups::open(&mut f.app, group);
    let clip = U64(f.clip.0);
    // Ordinary history restores the complete linked selection.
    f.app.set_selection(vec![f.clip, partner]);
    f.app.state.playhead = Time::from_millis(125) + Time(7);
    f.app.state.timeline.range = Some((Time(1), Time::from_millis(1900)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let settings = f.app.settings.clone();
    let original = f.app.root_project().clone();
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
        panic!("bootstrap")
    };
    let raw = initial.clips[0].audio_gain_keys.as_ref().unwrap();
    assert_eq!(raw.key_count, U64(2));
    assert_eq!(raw.keys[0].value.as_ref().unwrap().as_str(), "-0");
    assert!(!raw.keys_truncated);
    let changes = vec![
        upsert(clip, Time::ZERO, 250000),
        upsert(clip, Time::from_millis(1000), 500000),
        Edit::SetClipGainKeyEasing {
            clip,
            time: I64(0),
            easing: crate::automation::protocol::TransitionEasing::EaseIn,
        },
    ];
    let change_request = edit(2, &initial.document, changes.clone());
    let reply = exchange(&mut f, &send, &replies, change_request.clone());
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("one key batch")
    };
    assert_eq!(
        operations,
        &vec![
            EditResult::UpsertClipGainKey { clip },
            EditResult::UpsertClipGainKey { clip },
            EditResult::SetClipGainKeyEasing { clip }
        ]
    );
    let document = document.clone();
    let mut expected = original.clone();
    let channel = &mut expected.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
        .audio
        .volume;
    channel.set_at(Time::ZERO, 0.25, true);
    channel.set_at(Time::from_millis(1000), 0.5, true);
    channel.keyframes[0].easing = Easing::EaseIn;
    assert_eq!(f.app.root_project(), &expected);
    let channel = &f.app.project().timeline.tracks[0].clips[0].audio.volume;
    assert_eq!(channel.keyframes[0].easing, Easing::EaseIn);
    assert_eq!(channel.keyframes[1].easing, Easing::EaseInOut);
    assert_eq!(channel.keyframes[2].easing, Easing::Hold);
    // Literal cubic ease-in quarter-to-half and default-eased half-to-one midpoints.
    assert_eq!(channel.at(Time::from_millis(500)), 0.28125);
    assert_eq!(channel.at(Time::from_millis(1500)), 0.75);
    let h = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, change_request), reply);
    assert!(matches!(
        exchange(&mut f, &send, &replies, edit(3, &document, changes.clone())).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert!(matches!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(4, &document, vec![remove(clip, Time::from_millis(500))])
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), h);
    let failure = exchange(
        &mut f,
        &send,
        &replies,
        edit(
            5,
            &document,
            vec![
                remove(clip, Time::from_millis(1000)),
                upsert(U64(u64::MAX), Time::ZERO, 0),
            ],
        ),
    )
    .result
    .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), h);
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(6, &initial.document, vec![remove(clip, Time::ZERO)])
        )
        .result
        .unwrap_err()
        .code,
        Code::StaleDocument
    );
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(7))
        .result
        .unwrap()
    else {
        panic!("read keys")
    };
    let raw = read.clips[0].audio_gain_keys.as_ref().unwrap();
    assert_eq!(raw.key_count, U64(3));
    assert_eq!(raw.keys[1].time, I64(Time::from_millis(1000).ticks()));
    assert_eq!(raw.keys[1].value.as_ref().unwrap().as_str(), "0.5");
    let path = f.path("gain-keys.ctproj");
    f.app.doc.save_as(&path).unwrap();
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
            f.app.state.timeline.range
        ),
        ui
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
        panic!("one Undo")
    };
    assert_eq!(f.app.root_project(), &original);
    assert!(!f.app.doc.editor.can_undo());
    assert_eq!(
        f.app.project().timeline.tracks[0].clips[0]
            .audio
            .volume
            .keyframes[0]
            .value
            .to_bits(),
        (-0.0_f32).to_bits()
    );
    let mut redo = request(9);
    redo.document = Some(document);
    redo.command = Command::Redo {};
    assert!(matches!(
        exchange(&mut f, &send, &replies, redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.settings, settings);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    // Explicit raw legacy observation, not an ordinary user edit. Pure no-ops
    // must not create a NaN-induced history entry or revoke asynchronous custody.
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.tracks[0].clips[0].transform.rotation.value = f32::NAN
    });
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(10))
        .result
        .unwrap()
    else {
        panic!("fresh legacy observation")
    };
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(&f);
    assert!(matches!(
        exchange(&mut f, &send, &replies, edit(11, &read.document, changes)).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert!(matches!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(
                12,
                &read.document,
                vec![remove(clip, Time::from_millis(500))]
            )
        )
        .result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    assert_eq!(history(&f), h);
    // Equality never bypasses local lock, human live-edit or ancestor fixed-point guards.
    f.app
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].locked = true);
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(13))
        .result
        .unwrap()
    else {
        panic!("locked read")
    };
    let locked_history = history(&f);
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(14, &read.document, vec![upsert(clip, Time::ZERO, 250000)])
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    assert_eq!(history(&f), locked_history);
    f.app
        .doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].locked = false);
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(15))
        .result
        .unwrap()
    else {
        panic!("fresh read")
    };
    let undo_id = f.app.doc.editor.undo_id();
    f.app.reopen_live_edit(undo_id, "Human gain key typing");
    let live_history = history(&f);
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(16, &read.document, vec![upsert(clip, Time::ZERO, 250000)])
        )
        .result
        .unwrap_err()
        .code,
        Code::Busy
    );
    assert!(f.app.has_open_live_edit());
    assert_eq!(history(&f), live_history);
    f.app.finish_live_edit();
    f.app.doc.editor.apply_root_untracked(|project| {
        let at = project.timeline.find(group).unwrap();
        let wrapper = &mut project.timeline.tracks[at.track].clips[at.index];
        wrapper.duration = Time::from_millis(3000);
        wrapper.source_len = Some(wrapper.duration);
    });
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(17))
        .result
        .unwrap()
    else {
        panic!("old wrapper read")
    };
    let before = serde_json::to_vec(f.app.root_project()).unwrap();
    let h = history(&f);
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(18, &read.document, vec![upsert(clip, Time::ZERO, 250000)])
        )
        .result
        .unwrap_err()
        .code,
        Code::InvalidEdit
    );
    assert_eq!(serde_json::to_vec(f.app.root_project()).unwrap(), before);
    assert_eq!(history(&f), h);
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = true);
    let Outcome::Inspection(read) = exchange(&mut f, &send, &replies, inspect(19))
        .result
        .unwrap()
    else {
        panic!("ancestor locked read")
    };
    let h = history(&f);
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            edit(20, &read.document, vec![upsert(clip, Time::ZERO, 250000)])
        )
        .result
        .unwrap_err()
        .code,
        Code::Locked
    );
    assert_eq!(history(&f), h);
    assert_eq!(
        std::fs::read(&source).unwrap().as_slice(),
        source_bytes.as_slice()
    );
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        source_modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
