//! Approved generated PCM -> actual MCP saved level targets -> ordinary mixer/float WAV.
use super::*;
use crate::automation::protocol::{
    ClipAudioLevels, Edit, EditResult, I64, Inspection, SavedAudioLevel,
};
use ct_engine::{
    export::{ExportJob, ExportKind, export},
    mixer::OfflineMixer,
};
use ct_media::{AudioDecodePolicy, AudioDecoder, AudioSettings, Container, MuxOptions};
use ct_model::{
    ClipId, FrameRate, Project, Timeline,
    audio::{Compressor, Leveling, Limiter, Normalize},
};
use std::{
    path::Path,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

const RATE: u32 = 48_000;
const FRAMES: usize = RATE as usize * 2;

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
        panic!("current level-target inspection expected")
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
fn clip_mut(project: &mut Project, clip: U64) -> &mut ct_model::Clip {
    let at = project.timeline.find(ClipId(clip.0)).unwrap();
    &mut project.timeline.tracks[at.track].clips[at.index]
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
    for frame in 0..FRAMES {
        // Exact repeated48-sample1kHz period; PCM16 peak8192/32768=0.25.
        let phase = std::f64::consts::TAU * (frame % 48) as f64 / 48.0;
        let sample = (8192.0 * phase.sin()).round() as i16;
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
    mixer.prepare((Time::ZERO, Time::from_millis(2000)));
    let mut samples = vec![0.0; FRAMES * 2];
    for (block, chunk) in samples.chunks_mut(514).enumerate() {
        mixer.render(Time::from_samples((block * 257) as i64, RATE), chunk);
    }
    samples
}
fn float_wav(project: &Project, path: &Path) -> Vec<f32> {
    let job = ExportJob {
        path: path.into(),
        range: (Time::ZERO, Time::from_millis(2000)),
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
    assert_eq!(info.duration, Time::from_millis(2000));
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
fn levels(page: &Inspection, clip: U64) -> &ClipAudioLevels {
    page.clips
        .iter()
        .find(|row| row.id == clip)
        .unwrap()
        .audio_levels
        .as_ref()
        .unwrap()
}
fn normalize(clip: U64) -> Edit {
    Edit::SetClipNormalize {
        clip,
        peak_millidb: I64(-6000),
    }
}
fn leveling(clip: U64) -> Edit {
    Edit::SetClipLeveling {
        clip,
        target_millilufs: I64(-18000),
    }
}
fn normalized_peak(samples: &[f32]) {
    assert_eq!(samples.len(), FRAMES * 2);
    assert!(samples.iter().all(|sample| sample.is_finite()));
    // Fixed before execution: interior0.25..1.75s, excluding authored fades.
    let peak = samples[RATE as usize / 4 * 2..RATE as usize * 7 / 4 * 2]
        .iter()
        .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
    let wanted = 10.0_f32.powf(-6.0 / 20.0);
    assert!(
        (peak - wanted).abs() <= 1e-5,
        "normalized peak{peak}, target{wanted}"
    );
}

#[test]
fn actual_mcp_level_targets_normalize_leveling_read_mutual_exclusion_history_and_pcm() {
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
    let source = f.path("approved-level-target-tone-stereo.wav");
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
    assert_eq!(info.duration, Time::from_millis(2000));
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
        (I64(0), I64(Time::from_millis(2000).ticks()))
    );
    f.app.doc.editor.apply_untracked(|project| {
        let clip = clip_mut(project, clip);
        clip.audio.volume.set_at(Time::ZERO, 1.0, true);
        clip.audio.volume.set_at(Time::from_millis(500), 1.0, true);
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
        levels(&initial, clip).leveling,
        SavedAudioLevel::None {}
    ));
    assert!(matches!(
        levels(&initial, clip).normalize,
        SavedAudioLevel::None {}
    ));
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    let untreated = mixed(&before);
    let change = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![normalize(clip)],
        },
    );
    let reply = send_request(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = reply.result.as_ref().unwrap()
    else {
        panic!("ordinary Normalize set expected")
    };
    let document = document.clone();
    assert_eq!(operations, &vec![EditResult::SetClipNormalize { clip }]);
    let mut normalized = before.clone();
    clip_mut(&mut normalized, clip).audio.effects.normalize = Some(Normalize { peak_db: -6.0 });
    clip_mut(&mut normalized, clip).audio.effects.leveling = None;
    assert_eq!(f.app.root_project(), &normalized);
    assert_ne!(f.app.doc.editor.undo_id(), before_history.1);
    let normalized_history = history(&f);
    assert_eq!(send_request(&mut f, &send, &replies, &change), reply);
    assert_eq!(history(&f), normalized_history);
    let actual_pcm = mixed(f.app.root_project());
    assert_eq!(actual_pcm, mixed(&normalized));
    normalized_peak(&actual_pcm);
    assert!(
        actual_pcm
            .iter()
            .zip(&untreated)
            .any(|(a, b)| (a - b).abs() > 0.05)
    );
    let actual_wav = float_wav(f.app.root_project(), &f.path("normalize-actual.wav"));
    assert_eq!(
        actual_wav,
        float_wav(&normalized, &f.path("normalize-reference.wav"))
    );
    normalized_peak(&actual_wav);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    let SavedAudioLevel::Finite { value } = &levels(&page, clip).normalize else {
        panic!("raw Normalize target expected")
    };
    assert_eq!(value.as_str(), "-6");
    assert!(matches!(
        levels(&page, clip).leveling,
        SavedAudioLevel::None {}
    ));
    let noop = next(
        &mut sequence,
        Some(&page.document),
        Command::EditBatch {
            operations: vec![normalize(clip)],
        },
    );
    assert!(matches!(
        send_request(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), normalized_history);
    let stale = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![leveling(clip)],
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
            operations: vec![Edit::SetClipNormalize {
                clip,
                peak_millidb: I64(-24001),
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
                leveling(clip),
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
    assert_eq!(f.app.root_project(), &normalized);
    assert_eq!(history(&f), normalized_history);

    let clear_normalize = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![Edit::ClearClipNormalize { clip }],
        },
    );
    let Outcome::Edited {
        document,
        changed: true,
        operations,
    } = send_request(&mut f, &send, &replies, &clear_normalize)
        .result
        .unwrap()
    else {
        panic!("named Normalize clear expected")
    };
    assert_eq!(operations, vec![EditResult::ClearClipNormalize { clip }]);
    assert_eq!(f.app.root_project(), &before);
    let undo_normalize_clear = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = send_request(&mut f, &send, &replies, &undo_normalize_clear)
        .result
        .unwrap()
    else {
        panic!("Undo restores Normalize before mutual replacement")
    };
    assert_eq!(f.app.root_project(), &normalized);

    let replace = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![leveling(clip)],
        },
    );
    let Outcome::Edited {
        document: _,
        changed: true,
        operations,
    } = send_request(&mut f, &send, &replies, &replace)
        .result
        .unwrap()
    else {
        panic!("Leveling replaces Normalize like Properties")
    };
    assert_eq!(operations, vec![EditResult::SetClipLeveling { clip }]);
    let mut leveled = before.clone();
    clip_mut(&mut leveled, clip).audio.effects.leveling = Some(Leveling { target_lufs: -18.0 });
    clip_mut(&mut leveled, clip).audio.effects.normalize = None;
    assert_eq!(f.app.root_project(), &leveled);
    let leveled_pcm = mixed(f.app.root_project());
    assert_eq!(leveled_pcm, mixed(&leveled));
    assert!(leveled_pcm.iter().all(|sample| sample.is_finite()));
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    assert!(matches!(
        levels(&page, clip).normalize,
        SavedAudioLevel::None {}
    ));
    let SavedAudioLevel::Finite { value } = &levels(&page, clip).leveling else {
        panic!("raw Leveling target expected")
    };
    assert_eq!(value.as_str(), "-18");
    let leveled_history = history(&f);
    let noop = next(
        &mut sequence,
        Some(&page.document),
        Command::EditBatch {
            operations: vec![leveling(clip), Edit::ClearClipNormalize { clip }],
        },
    );
    assert!(matches!(
        send_request(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), leveled_history);
    assert_eq!(
        f.app.root_project(),
        &leveled,
        "clearing only Normalize cannot remove Leveling"
    );
    let active = f.path("active-leveling.ctproj");
    f.app.doc.save_as_new(&active).unwrap();
    assert_eq!(
        crate::document::Document::open(&active)
            .unwrap()
            .root_project(),
        &leveled
    );
    let document = inspect(&mut f, &send, &replies, &mut sequence).document;

    let clear = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![Edit::ClearClipLeveling { clip }],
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
        panic!("named Leveling clear expected")
    };
    assert_eq!(operations, vec![EditResult::ClearClipLeveling { clip }]);
    assert_eq!(f.app.root_project(), &before);
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    assert!(matches!(
        levels(&page, clip).normalize,
        SavedAudioLevel::None {}
    ));
    assert!(matches!(
        levels(&page, clip).leveling,
        SavedAudioLevel::None {}
    ));
    let undo = next(&mut sequence, Some(&document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = send_request(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one Undo restores Leveling")
    };
    assert_eq!(f.app.root_project(), &leveled);
    assert_eq!(f.app.doc.editor.undo_id(), leveled_history.1);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        send_request(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(mixed(f.app.root_project()), untreated);
    let saved = f.path("levels-cleared.ctproj");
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
