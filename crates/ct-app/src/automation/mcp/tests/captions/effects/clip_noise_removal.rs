//! Approved generated PCM -> actual MCP noise_removal -> ordinary mixer/float WAV.
use super::*;
use crate::automation::protocol::{ClipNoiseRemoval, Edit, EditResult, I64, Inspection};
use ct_engine::{
    export::{ExportJob, ExportKind, export},
    mixer::OfflineMixer,
};
use ct_media::{AudioDecodePolicy, AudioDecoder, AudioSettings, Container, MuxOptions};
use ct_model::{
    ClipId, FrameRate, Project, Timeline,
    audio::{Compressor, Limiter, NoiseRemoval},
};
use std::{
    path::Path,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

const RATE: u32 = 48_000;
const FRAMES: usize = RATE as usize;

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn send_request(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    req: &Request,
) -> Reply {
    exchange(f, send, replies, req.clone())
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
    let Outcome::Inspection(page) = send_request(f, send, replies, &req).result.unwrap() else {
        panic!("current noise_removal inspection expected")
    };
    page
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
    )
}
fn set(clip: U64) -> Edit {
    Edit::SetClipNoiseRemoval {
        clip,
        amount_ppm: U64(500_000),
    }
}
fn clip_mut(project: &mut Project, clip: U64) -> &mut ct_model::Clip {
    let at = project.timeline.find(ClipId(clip.0)).unwrap();
    &mut project.timeline.tracks[at.track].clips[at.index]
}
fn raw_noise_removal(page: &Inspection, clip: U64) -> &ClipNoiseRemoval {
    page.clips
        .iter()
        .find(|row| row.id == clip)
        .unwrap()
        .audio_noise_removal
        .as_ref()
        .unwrap()
}
fn pcm16(path: &Path) {
    let payload = (FRAMES * 4) as u32;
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
    let mut state = 0x1234_5678_u32;
    for _ in 0..FRAMES {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let sample = (state >> 16) as i16 / 4;
        bytes.extend_from_slice(&sample.to_le_bytes());
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    assert_eq!(bytes.len(), 44 + payload as usize);
    std::fs::write(path, bytes).unwrap();
}
fn decode(path: &Path) -> Vec<f32> {
    let mut decoder = AudioDecoder::open_with_policy(
        path,
        Some(0),
        RATE,
        2,
        AudioDecodePolicy::RequireContinuousTiming,
    )
    .unwrap();
    let mut samples = Vec::with_capacity(FRAMES * 2);
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        assert_eq!(
            chunk.pts,
            Time::from_samples((samples.len() / 2) as i64, RATE)
        );
        assert!(chunk.samples.iter().all(|sample| sample.is_finite()));
        assert!(samples.len() + chunk.samples.len() <= FRAMES * 2);
        samples.extend(chunk.samples);
    }
    assert!(decoder.next_chunk().unwrap().is_none());
    assert_eq!(samples.len(), FRAMES * 2);
    samples
}
fn mixed(project: &Project) -> Vec<f32> {
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), RATE);
    let mut samples = vec![0.0; FRAMES * 2];
    for (block, chunk) in samples.chunks_mut(514).enumerate() {
        mixer.render(Time::from_samples((block * 257) as i64, RATE), chunk);
    }
    samples
}
fn float_wav(project: &Project, path: &Path) -> Vec<f32> {
    let job = ExportJob {
        path: path.into(),
        range: (Time::ZERO, Time::from_millis(1000)),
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
    assert_eq!(info.duration, Time::from_millis(1000));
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
    decode(path)
}
fn applied_output(samples: &[f32], untreated: &[f32]) {
    assert_eq!(samples.len(), FRAMES * 2);
    assert_eq!(untreated.len(), FRAMES * 2);
    assert!(
        samples
            .iter()
            .chain(untreated)
            .all(|sample| sample.is_finite())
    );
    // Fixed before execution: an applied-effect witness, not denoising quality
    // or a raw-delay oracle. The normal pipeline owns compensation.
    assert!(
        samples
            .iter()
            .zip(untreated)
            .any(|(a, b)| (a - b).abs() > 1e-6)
    );
}

#[test]
fn actual_mcp_noise_removal_read_set_clear_retry_atomic_history_and_generated_pcm_float_wav() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline = Timeline::with_tracks(2);
        project.timeline.tracks[1].locked = true;
        project.timeline.tracks[1].name = Some("Unchanged locked track".into());
    });
    let track = U64(f.app.project().timeline.tracks[0].id.0);
    let locked_track = U64(f.app.project().timeline.tracks[1].id.0);
    let source = f.path("approved-noise-removal-hiss-stereo.wav");
    pcm16(&source);
    let source_bytes = std::fs::read(&source).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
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
    let bootstrap = inspect(&mut f, &send, &replies, &mut sequence);
    crate::automation::choose_media(&mut f.app, vec![source.clone()]);
    crate::automation::approve_input(&mut f.app);
    let grants = next(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        media: Some(grant), ..
    } = send_request(&mut f, &send, &replies, &grants)
        .result
        .unwrap()
    else {
        panic!("explicit generated PCM approval expected")
    };
    let import = next(
        &mut sequence,
        Some(&bootstrap.document),
        Command::MediaImport { grant },
    );
    let Outcome::Import { job, .. } = send_request(&mut f, &send, &replies, &import)
        .result
        .unwrap()
    else {
        panic!("owned PCM import expected")
    };
    let began = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "generated PCM import must retire"
        );
        thread::sleep(Duration::from_millis(2));
    }
    let imported = inspect(&mut f, &send, &replies, &mut sequence);
    let status = next(
        &mut sequence,
        Some(&imported.document),
        Command::JobStatus { job },
    );
    let Outcome::Import { state, items, .. } = send_request(&mut f, &send, &replies, &status)
        .result
        .unwrap()
    else {
        panic!("completed PCM import expected")
    };
    assert_eq!(state, "completed");
    assert_eq!(items.len(), 1);
    assert!(items[0].error.is_none());
    let media = items[0].media.unwrap();
    let info = &f
        .app
        .root_project()
        .media
        .iter()
        .find(|item| item.id.0 == media.0)
        .unwrap()
        .info;
    assert!(info.video.is_empty());
    assert!(!info.is_still_image);
    assert_eq!(info.duration, Time::from_millis(1000));
    assert_eq!(info.audio.len(), 1);
    assert_eq!(
        (
            info.audio[0].index,
            info.audio[0].sample_rate,
            info.audio[0].channels
        ),
        (0, RATE, 2)
    );
    let raw = decode(&source);
    assert!(
        raw.iter()
            .all(|sample| sample.is_finite() && sample.abs() <= 0.25)
    );
    assert!(raw.iter().any(|sample| *sample > 0.1));
    assert!(raw.iter().any(|sample| *sample < -0.1));
    let place = next(
        &mut sequence,
        Some(&imported.document),
        Command::PlaceMedia {
            media,
            track,
            at: I64(0),
        },
    );
    let Outcome::MediaPlaced {
        clip,
        start,
        duration,
        ..
    } = send_request(&mut f, &send, &replies, &place)
        .result
        .unwrap()
    else {
        panic!("approved first audio clip expected")
    };
    assert_eq!(
        (start, duration),
        (I64(0), I64(Time::from_millis(1000).ticks()))
    );
    f.app.doc.editor.apply_untracked(|project| {
        let clip = clip_mut(project, clip);
        clip.audio.volume.set_at(Time::ZERO, 1.0, true);
        clip.audio.volume.set_at(Time::from_millis(500), 0.9, true);
        clip.audio.fade_in = Time::from_millis(10);
        clip.audio.fade_out = Time::from_millis(20);
        clip.audio.effects.limiter = Some(Limiter {
            ceiling_db: 0.0,
            release_ms: 80.0,
        });
        clip.audio.effects.compressor = Some(Compressor {
            threshold_db: 0.0,
            ratio: 1.0,
            makeup_db: 0.0,
            knee_db: 0.0,
            ..Default::default()
        });
    });
    f.app.set_selection(vec![ClipId(clip.0)]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    f.app.state.clipboard = Some(f.app.root_project().timeline.copy_clips(&[ClipId(clip.0)]));
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
        f.app.state.clipboard.clone(),
    );
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    assert!(matches!(
        raw_noise_removal(&initial, clip),
        ClipNoiseRemoval::None {}
    ));
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    let untreated = mixed(&before);
    let untreated_wav = float_wav(&before, &f.path("noise_removal-untreated.wav"));
    let change = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![set(clip)],
        },
    );
    let reply = send_request(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("existing noise_removal set expected")
    };
    let document = document.clone();
    assert_eq!(operations, &vec![EditResult::SetClipNoiseRemoval { clip }]);
    let mut expected = before.clone();
    clip_mut(&mut expected, clip).audio.effects.noise_removal = Some(NoiseRemoval { amount: 0.5 });
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only the noise_removal slot changes"
    );
    assert_ne!(f.app.doc.editor.undo_id(), before_history.1);
    let changed_history = history(&f);
    assert_eq!(send_request(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), changed_history);
    let actual_pcm = mixed(f.app.root_project());
    assert_eq!(actual_pcm, mixed(&expected));
    applied_output(&actual_pcm, &untreated);
    let actual_wav = float_wav(f.app.root_project(), &f.path("noise_removal-actual.wav"));
    assert_eq!(
        actual_wav,
        float_wav(&expected, &f.path("noise_removal-reference.wav"))
    );
    applied_output(&actual_wav, &untreated_wav);
    let current = inspect(&mut f, &send, &replies, &mut sequence);
    let ClipNoiseRemoval::Finite { amount } = raw_noise_removal(&current, clip) else {
        panic!("saved raw finite noise-removal amount expected")
    };
    assert_eq!(amount.as_str(), "0.5");
    let noop = next(
        &mut sequence,
        Some(&current.document),
        Command::EditBatch {
            operations: vec![set(clip)],
        },
    );
    assert!(matches!(
        send_request(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), changed_history);
    let stale = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![Edit::ClearClipNoiseRemoval { clip }],
        },
    );
    assert_eq!(
        send_request(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let invalid = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![Edit::SetClipNoiseRemoval {
                clip,
                amount_ppm: U64(1_000_001),
            }],
        },
    );
    assert_eq!(
        send_request(&mut f, &send, &replies, &invalid)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    let rollback = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![
                Edit::ClearClipNoiseRemoval { clip },
                Edit::SetTrackMuted {
                    track: locked_track,
                    muted: true,
                },
            ],
        },
    );
    let failure = send_request(&mut f, &send, &replies, &rollback)
        .result
        .unwrap_err();
    assert_eq!((failure.code, failure.operation), (Code::Locked, Some(1)));
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), changed_history);
    // Explicit Some(0) is an authored setting, not Clear/None. Its existing
    // bypass output equals the control while saved readback remains finite0.
    let zero = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![Edit::SetClipNoiseRemoval {
                clip,
                amount_ppm: U64(0),
            }],
        },
    );
    let Outcome::Edited {
        document,
        changed: true,
        ..
    } = send_request(&mut f, &send, &replies, &zero).result.unwrap()
    else {
        panic!("explicit Some(0) is a changed saved setting")
    };
    let mut zero_project = before.clone();
    clip_mut(&mut zero_project, clip)
        .audio
        .effects
        .noise_removal = Some(NoiseRemoval { amount: 0.0 });
    assert_ne!(zero_project, before);
    assert_eq!(f.app.root_project(), &zero_project);
    assert_eq!(mixed(f.app.root_project()), untreated);
    assert_eq!(
        float_wav(f.app.root_project(), &f.path("noise-removal-zero.wav")),
        untreated_wav
    );
    let zero_page = inspect(&mut f, &send, &replies, &mut sequence);
    let ClipNoiseRemoval::Finite { amount } = raw_noise_removal(&zero_page, clip) else {
        panic!("Some(0) must remain finite, not none")
    };
    assert_eq!(amount.as_str(), "0");
    let zero_history = history(&f);
    let clear = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![Edit::ClearClipNoiseRemoval { clip }],
        },
    );
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = send_request(&mut f, &send, &replies, &clear)
        .result
        .unwrap()
    else {
        panic!("only existing noise_removal cleared")
    };
    assert_eq!(operations, vec![EditResult::ClearClipNoiseRemoval { clip }]);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(mixed(f.app.root_project()), untreated);
    let cleared = inspect(&mut f, &send, &replies, &mut sequence);
    assert!(matches!(
        raw_noise_removal(&cleared, clip),
        ClipNoiseRemoval::None {}
    ));
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = send_request(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one Undo restores explicit Some(0)")
    };
    assert_eq!(f.app.root_project(), &zero_project);
    assert_eq!(f.app.doc.editor.undo_id(), zero_history.1);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        send_request(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &before);
    let saved = f.path("noise_removal-cleared.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &before
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range,
            f.app.state.clipboard.clone()
        ),
        ui
    );
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close_retaining_inputs();
}
