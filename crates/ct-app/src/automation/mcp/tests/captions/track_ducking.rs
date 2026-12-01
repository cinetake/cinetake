//! Approved generated music/speech -> MCP ducking -> normal mixer/float WAV.
use super::*;
use crate::automation::protocol::{
    DocumentRef, Edit, EditResult, I64, Inspection, TrackDuckingInfo, TracksInspection,
};
use ct_engine::{
    export::{ExportJob, ExportKind, export},
    mixer::OfflineMixer,
};
use ct_media::{AudioDecodePolicy, AudioDecoder, AudioSettings, Container, MuxOptions};
use ct_model::{FrameRate, Project, audio::Ducking};
use std::{
    path::Path,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

const RATE: u32 = 48_000;
const OUTPUT_FRAMES: usize = 144_000;
const STEADY_TOLERANCE: f32 = 2.0e-5;

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
) -> Reply {
    send.send(lines(&[call(100, req)])).unwrap();
    typed(&answer(f, replies))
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
    let Outcome::Inspection(page) = exchange(f, send, replies, &req).result.unwrap() else {
        panic!("fresh ducking inspection expected")
    };
    page
}

fn tracks(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
    document: &DocumentRef,
) -> TracksInspection {
    let req = next(
        sequence,
        Some(document),
        Command::InspectTracks {
            offset: U64(0),
            limit: 64,
        },
    );
    let Outcome::TracksInfo { inspection } = exchange(f, send, replies, &req).result.unwrap()
    else {
        panic!("saved track settings expected")
    };
    inspection
}

fn settings(page: &TracksInspection, track: U64) -> &TrackDuckingInfo {
    page.tracks
        .iter()
        .find(|row| row.id == track)
        .unwrap()
        .ducking
        .as_ref()
        .unwrap()
}

fn set(track: U64) -> Command {
    Command::EditBatch {
        operations: vec![Edit::SetTrackDucking {
            track,
            depth_millidb: U64(20_000),
            threshold_millidb: I64(-40_000),
            attack_ms: U64(5),
            release_ms: U64(50),
        }],
    }
}

fn clear(track: U64) -> Command {
    Command::EditBatch {
        operations: vec![Edit::ClearTrackDucking { track }],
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

fn source(path: &Path, frames: usize, speech: bool) {
    // Exact PCM16: music4096/32768=.125; speech alternates +/-8192 every24
    // frames (=1kHz square): zero mean with steady detector power.
    let payload = (frames * 4) as u32;
    let mut bytes = Vec::with_capacity(44 + payload as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + payload).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 4).to_le_bytes());
    bytes.extend_from_slice(&4_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&payload.to_le_bytes());
    for frame in 0..frames {
        let sample: i16 = if speech {
            if (frame / 24).is_multiple_of(2) {
                8192
            } else {
                -8192
            }
        } else {
            4096
        };
        bytes.extend_from_slice(&sample.to_le_bytes());
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    assert_eq!(bytes.len(), 44 + payload as usize);
    std::fs::write(path, bytes).unwrap();
}

fn steady(samples: &[f32], ducked: bool) {
    assert_eq!(samples.len(), OUTPUT_FRAMES * 2);
    assert!(samples.iter().all(|sample| sample.is_finite()));
    // Independently frozen before runtime:96 frames at.5/1.5/2.9seconds.
    // Music is.125; a20dB reduction is the literal linear factor.1. Speech
    // contributes its original +/- .25 only during1..2s. The10ms detector,
    // 250ms hold and50ms release settle before2.9s. No Ducker oracle is used.
    for start in [24_000_usize, 72_000, 139_200] {
        for frame in start..start + 96 {
            let speech = if (48_000..96_000).contains(&frame) {
                if ((frame - 48_000) / 24).is_multiple_of(2) {
                    0.25
                } else {
                    -0.25
                }
            } else {
                0.0
            };
            let music = if ducked && start == 72_000 {
                0.0125
            } else {
                0.125
            };
            let expected = music + speech;
            for channel in 0..2 {
                let actual = samples[frame * 2 + channel];
                assert!(
                    (actual - expected).abs() <= STEADY_TOLERANCE,
                    "ducked={ducked},frame{frame},channel{channel}: {actual} versus {expected}"
                );
            }
        }
    }
    assert_eq!(
        Time::from_samples((samples.len() / 2) as i64, RATE),
        Time::from_millis(3000)
    );
}

fn mixed(project: &Project) -> Vec<f32> {
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), RATE);
    let mut samples = vec![0.0; OUTPUT_FRAMES * 2];
    for (block, chunk) in samples.chunks_mut(514).enumerate() {
        mixer.render(Time::from_samples((block * 257) as i64, RATE), chunk);
    }
    samples
}

fn float_wav(project: &Project, path: &Path) -> Vec<f32> {
    // Ordinary owned test export, not a new wire output kind/destination grant.
    let job = ExportJob {
        path: path.into(),
        range: (Time::ZERO, Time::from_millis(3000)),
        size: [32, 16],
        frame_rate: FrameRate::new(25, 1),
        kind: ExportKind::Audio(AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: RATE,
            channels: 2,
            bitrate: None,
        }),
        chapters: false,
        mux: MuxOptions {
            container: Container::Wav,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        mark_synthetic: true,
    };
    export(project, &job, None, &AtomicBool::new(false), |_| {}).unwrap();
    let info = ct_media::probe(path).unwrap();
    assert!(info.video.is_empty());
    assert_eq!(info.duration, Time::from_millis(3000));
    assert_eq!(info.audio.len(), 1);
    assert_eq!(
        (
            info.audio[0].index,
            info.audio[0].sample_rate,
            info.audio[0].channels
        ),
        (0, RATE, 2)
    );
    assert_eq!(info.audio[0].codec, "pcm_f32le");
    let mut decoder = AudioDecoder::open_with_policy(
        path,
        Some(0),
        RATE,
        2,
        AudioDecodePolicy::RequireContinuousTiming,
    )
    .unwrap();
    let mut samples = Vec::with_capacity(OUTPUT_FRAMES * 2);
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        assert_eq!(
            chunk.pts,
            Time::from_samples((samples.len() / 2) as i64, RATE)
        );
        assert!(chunk.samples.iter().all(|sample| sample.is_finite()));
        assert!(samples.len() + chunk.samples.len() <= OUTPUT_FRAMES * 2);
        samples.extend(chunk.samples);
    }
    assert!(decoder.next_chunk().unwrap().is_none());
    assert_eq!(samples.len(), OUTPUT_FRAMES * 2);
    samples
}

#[test]
fn actual_mcp_approved_track_ducking_read_set_clear_retry_undo_mix_wav_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app
        .edit("Generated music and speech tracks", |project| {
            project.timeline.add_track(1);
            project.timeline.add_track(2);
            Ok(())
        })
        .unwrap();
    let music_track = U64(f.app.root_project().timeline.tracks[1].id.0);
    let speech_track = U64(f.app.root_project().timeline.tracks[2].id.0);
    let music = f.path("generated-music-eighth.wav");
    let speech = f.path("generated-square-speech.wav");
    source(&music, OUTPUT_FRAMES, false);
    source(&speech, RATE as usize, true);
    let originals: Vec<_> = [&music, &speech]
        .into_iter()
        .map(|path| {
            (
                path.clone(),
                std::fs::read(path).unwrap(),
                std::fs::metadata(path).unwrap().modified().unwrap(),
            )
        })
        .collect();
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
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
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let tools = answer(&mut f, &replies);
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 1);
    let schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    for name in ["set_track_ducking", "clear_track_ducking"] {
        assert!(
            schema["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!(name))
        );
        let rule = schema["allOf"]
            .as_array()
            .unwrap()
            .iter()
            .find(|rule| rule["if"]["properties"]["edit"]["const"] == name)
            .unwrap();
        assert_eq!(rule["then"]["additionalProperties"], false);
        assert_eq!(
            rule["then"]["required"],
            if name == "set_track_ducking" {
                json!([
                    "edit",
                    "track",
                    "depth_millidb",
                    "threshold_millidb",
                    "attack_ms",
                    "release_ms"
                ])
            } else {
                json!(["edit", "track"])
            }
        );
    }
    let mut sequence = 1;
    let bootstrap = inspect(&mut f, &send, &replies, &mut sequence);
    crate::automation::choose_media(&mut f.app, vec![music.clone(), speech.clone()]);
    assert!(f.app.automation.view().pending_input.is_some());
    crate::automation::approve_input(&mut f.app);
    let req = next(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        media: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("explicit generated inputs approval expected")
    };
    let req = next(
        &mut sequence,
        Some(&bootstrap.document),
        Command::MediaImport { grant },
    );
    let Outcome::Import { job, .. } = exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("owned music/speech import expected")
    };
    let began = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "generated imports must retire"
        );
        thread::sleep(Duration::from_millis(2));
    }
    let imported = inspect(&mut f, &send, &replies, &mut sequence);
    let req = next(
        &mut sequence,
        Some(&imported.document),
        Command::JobStatus { job },
    );
    let Outcome::Import { state, items, .. } =
        exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("completed imports expected")
    };
    assert_eq!(state, "completed");
    assert_eq!(items.len(), 2);
    assert!(
        items
            .iter()
            .all(|item| item.error.is_none() && item.media.is_some())
    );
    let media = |duration| {
        let id = items
            .iter()
            .find_map(|item| {
                let id = item.media.unwrap();
                let source = f
                    .app
                    .root_project()
                    .media
                    .iter()
                    .find(|source| source.id.0 == id.0)
                    .unwrap();
                (source.info.duration == duration).then_some((id, &source.info))
            })
            .unwrap();
        assert!(!id.1.is_still_image && id.1.video.is_empty());
        assert_eq!(id.1.audio.len(), 1);
        assert_eq!(
            (
                id.1.audio[0].index,
                id.1.audio[0].sample_rate,
                id.1.audio[0].channels
            ),
            (0, RATE, 2)
        );
        id.0
    };
    let music_media = media(Time::from_millis(3000));
    let speech_media = media(Time::from_millis(1000));
    for (media, track, start, duration) in [
        (
            music_media,
            music_track,
            Time::ZERO,
            Time::from_millis(3000),
        ),
        (
            speech_media,
            speech_track,
            Time::from_millis(1000),
            Time::from_millis(1000),
        ),
    ] {
        let fresh = inspect(&mut f, &send, &replies, &mut sequence);
        let req = next(
            &mut sequence,
            Some(&fresh.document),
            Command::PlaceMedia {
                media,
                track,
                at: I64(start.ticks()),
            },
        );
        let Outcome::MediaPlaced {
            start: actual,
            duration: length,
            ..
        } = exchange(&mut f, &send, &replies, &req).result.unwrap()
        else {
            panic!("approved placement expected")
        };
        assert_eq!(
            (actual, length),
            (I64(start.ticks()), I64(duration.ticks()))
        );
    }
    let fresh = inspect(&mut f, &send, &replies, &mut sequence);
    let initial = tracks(&mut f, &send, &replies, &mut sequence, &fresh.document);
    assert_eq!(settings(&initial, music_track), &TrackDuckingInfo::None {});
    assert_eq!(settings(&initial, speech_track), &TrackDuckingInfo::None {});
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    steady(&mixed(&before), false);
    let mut malformed = request(sequence);
    malformed.document = Some(initial.document.clone());
    malformed.command = set(music_track);
    let mut wire = call(101, &malformed);
    wire["params"]["arguments"]["command"]["operations"][0]["attack_ms"] = json!(5);
    send.send(lines(&[wire])).unwrap();
    assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), before_history);
    let change = next(&mut sequence, Some(&initial.document), set(music_track));
    let changed = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
        ..
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one full ducking configuration expected")
    };
    assert_eq!(
        operations,
        &vec![EditResult::SetTrackDucking { track: music_track }]
    );
    let document = document.clone();
    let mut expected = before.clone();
    expected.timeline.tracks[1].ducking = Some(Ducking {
        depth_db: 20.0,
        threshold_db: -40.0,
        attack_ms: 5.0,
        release_ms: 50.0,
    });
    assert_eq!(f.app.root_project(), &expected);
    let changed_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), changed);
    let noop = next(&mut sequence, Some(&document), set(music_track));
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), changed_history);
    let page = tracks(&mut f, &send, &replies, &mut sequence, &document);
    let TrackDuckingInfo::Finite {
        depth_db,
        threshold_db,
        attack_ms,
        release_ms,
    } = settings(&page, music_track)
    else {
        panic!("saved ducking configuration expected")
    };
    assert_eq!(
        [
            depth_db.as_str(),
            threshold_db.as_str(),
            attack_ms.as_str(),
            release_ms.as_str()
        ],
        ["20", "-40", "5", "50"]
    );
    steady(&mixed(&expected), true);
    steady(
        &float_wav(&expected, &f.path("ducked-music-speech-float.wav")),
        true,
    );
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), changed_history);
    let undo = next(&mut sequence, Some(&page.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one set Undo expected")
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &redo).result.unwrap()
    else {
        panic!("set Redo expected")
    };
    assert_eq!(f.app.root_project(), &expected);
    let clear_req = next(&mut sequence, Some(&document), clear(music_track));
    let cleared = exchange(&mut f, &send, &replies, &clear_req);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
        ..
    } = cleared.result.as_ref().unwrap()
    else {
        panic!("explicit ducking clear expected")
    };
    assert_eq!(
        operations,
        &vec![EditResult::ClearTrackDucking { track: music_track }]
    );
    assert_eq!(f.app.root_project(), &before);
    let cleared_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &clear_req), cleared);
    let noop = next(&mut sequence, Some(document), clear(music_track));
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), cleared_history);
    let page = tracks(&mut f, &send, &replies, &mut sequence, document);
    assert_eq!(settings(&page, music_track), &TrackDuckingInfo::None {});
    steady(
        &float_wav(&before, &f.path("cleared-music-speech-float.wav")),
        false,
    );
    let undo = next(&mut sequence, Some(&page.document), Command::Undo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let saved = f.path("approved-track-ducking.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    steady(&mixed(reopened.root_project()), true);
    for (path, bytes, modified) in originals {
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            modified
        );
    }
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close_retaining_inputs();
}
