//! Actual approved stereo sine -> MCP pitch -> ordinary octave/mixer/float-WAV/history.
use super::*;
use crate::automation::protocol::{ClipAudioPitch, DocumentRef, Edit, EditResult, I64, Inspection};
use ct_engine::{
    export::{ExportJob, ExportKind, export},
    mixer::OfflineMixer,
};
use ct_media::{AudioDecodePolicy, AudioDecoder, AudioSettings, Container, MuxOptions};
use ct_model::{ClipId, FrameRate, Project};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

const RATE: u32 = 48_000;
const SOURCE_FRAMES: usize = 48_000;
const OUTPUT_FRAMES: usize = 144_000;

fn exchange(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    request: &Request,
) -> Reply {
    send.send(lines(&[call(100, request)])).unwrap();
    typed(&answer(f, replies))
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
        panic!("fresh pitch inspection expected")
    };
    page
}

fn stored_pitch(page: &Inspection, clip: U64) -> &str {
    let row = page.clips.iter().find(|row| row.id == clip).unwrap();
    let ClipAudioPitch::Finite { semitones } = row.audio_pitch.as_ref().unwrap() else {
        panic!("saved finite clip pitch expected")
    };
    semitones.as_str()
}

fn octave(clip: U64) -> Edit {
    Edit::SetClipPitch {
        clip,
        millisemitones: I64(12_000),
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

fn pcm16_sine(path: &Path) {
    // Generated1s48k stereo PCM16,1024Hz sine at quarter-scale; no asset/pan/resampling.
    let payload_bytes = (SOURCE_FRAMES * 2 * 2) as u32;
    let mut bytes = Vec::with_capacity(44 + payload_bytes as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + payload_bytes).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 4).to_le_bytes());
    bytes.extend_from_slice(&4_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&payload_bytes.to_le_bytes());
    for frame in 0..SOURCE_FRAMES {
        let phase = std::f64::consts::TAU * 1024.0 * frame as f64 / f64::from(RATE);
        let sample = (8192.0 * phase.sin()).round() as i16;
        bytes.extend_from_slice(&sample.to_le_bytes());
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    assert_eq!(bytes.len(), 44 + payload_bytes as usize);
    std::fs::write(path, bytes).unwrap();
}

fn decode(path: &Path, frames: usize) -> Vec<f32> {
    let mut decoder = AudioDecoder::open_with_policy(
        path,
        Some(0),
        RATE,
        2,
        AudioDecodePolicy::RequireContinuousTiming,
    )
    .unwrap();
    let mut samples = Vec::with_capacity(frames * 2);
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        assert_eq!(
            chunk.pts,
            Time::from_samples((samples.len() / 2) as i64, RATE)
        );
        assert!(chunk.samples.iter().all(|value| value.is_finite()));
        assert!(samples.len() + chunk.samples.len() <= frames * 2);
        samples.extend(chunk.samples);
    }
    assert!(decoder.next_chunk().unwrap().is_none());
    assert_eq!(samples.len(), frames * 2);
    samples
}

// Fixed before any run:4096frames, local12000 (Root108000), both channels,
// normalized expected-frequency power >1e-5 and >20x the other1024/2048Hz power.
// This is a two-frequency generated witness, not hearing/general DSP quality.
fn tone(samples: &[f32], start: usize, expected_hz: u32) {
    const WINDOW: usize = 4096;
    assert!(samples.iter().all(|sample| sample.is_finite()));
    let (pairs, remainder) = samples.as_chunks::<2>();
    assert!(remainder.is_empty());
    let window = pairs
        .get(start..start + WINDOW)
        .expect("fixed interior spectral window");
    let other_hz = match expected_hz {
        1024 => 2048,
        2048 => 1024,
        _ => panic!("fixed frequency pair"),
    };
    for channel in [0usize, 1] {
        let power = |hz: u32| {
            let (real, imaginary) = window.iter().enumerate().fold(
                (0.0_f64, 0.0_f64),
                |(real, imaginary), (frame, pair)| {
                    let phase =
                        std::f64::consts::TAU * f64::from(hz) * frame as f64 / f64::from(RATE);
                    let (sin, cos) = phase.sin_cos();
                    let sample = f64::from(pair[channel]);
                    (real + sample * cos, imaginary - sample * sin)
                },
            );
            (real * real + imaginary * imaginary) / (WINDOW * WINDOW) as f64
        };
        let wanted = power(expected_hz);
        let other = power(other_hz);
        assert!(wanted.is_finite() && other.is_finite());
        assert!(
            wanted > 1e-5 && wanted > 20.0 * other,
            "channel{channel}: expected{expected_hz}Hz power{wanted} versus{other_hz}Hz power{other}"
        );
    }
}

fn mixed(project: &Project) -> Vec<f32> {
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), RATE);
    let mut samples = vec![0.0; OUTPUT_FRAMES * 2];
    for (block, chunk) in samples.chunks_mut(514).enumerate() {
        mixer.render(Time::from_samples((block * 257) as i64, RATE), chunk);
    }
    assert_eq!(
        Time::from_samples((samples.len() / 2) as i64, RATE),
        Time::from_millis(3000)
    );
    samples
}

fn float_wav(project: &Project, path: &Path) -> Vec<f32> {
    // Direct owned test export, not a new wire output kind or WAV destination grant.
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
    let metadata = ct_media::probe(path).unwrap();
    assert!(metadata.video.is_empty());
    assert_eq!(metadata.duration, Time::from_millis(3000));
    assert_eq!(metadata.audio.len(), 1);
    let audio = &metadata.audio[0];
    assert_eq!(
        (audio.index, audio.sample_rate, audio.channels),
        (0, RATE, 2)
    );
    assert_eq!(audio.codec, "pcm_f32le");
    decode(path, OUTPUT_FRAMES)
}

#[test]
fn actual_mcp_approved_stereo_clip_pitch_read_octave_float_wav_retry_noop_undo_and_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("approved-1024hz-stereo.wav");
    pcm16_sine(&source);
    let source_bytes = std::fs::read(&source).unwrap();
    let source_hash = Sha256::digest(&source_bytes);
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let track = U64(f.app.project().timeline.tracks[0].id.0);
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
    assert!(
        schema["properties"]["edit"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("set_clip_pitch"))
    );
    let rule = schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["edit"]["const"] == "set_clip_pitch")
        .unwrap();
    assert_eq!(
        rule["then"]["required"],
        json!(["edit", "clip", "millisemitones"])
    );
    assert_eq!(rule["then"]["additionalProperties"], false);
    let mut sequence = 1;
    let bootstrap = inspect(&mut f, &send, &replies, &mut sequence);
    crate::automation::choose_media(&mut f.app, vec![source.clone()]);
    assert!(f.app.automation.view().pending_input.is_some());
    crate::automation::approve_input(&mut f.app);
    let grant_req = next(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        media: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &grant_req)
        .result
        .unwrap()
    else {
        panic!("explicit generated WAV approval expected")
    };
    let import_req = next(
        &mut sequence,
        Some(&bootstrap.document),
        Command::MediaImport { grant },
    );
    let Outcome::Import { job, .. } = exchange(&mut f, &send, &replies, &import_req)
        .result
        .unwrap()
    else {
        panic!("owned WAV import expected")
    };
    let began = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "generated WAV import must retire"
        );
        thread::sleep(Duration::from_millis(2));
    }
    let imported = inspect(&mut f, &send, &replies, &mut sequence);
    let status = next(
        &mut sequence,
        Some(&imported.document),
        Command::JobStatus { job },
    );
    let Outcome::Import { state, items, .. } =
        exchange(&mut f, &send, &replies, &status).result.unwrap()
    else {
        panic!("completed WAV import expected")
    };
    assert_eq!(state, "completed");
    assert_eq!(items.len(), 1);
    assert!(items[0].error.is_none());
    let media = items[0].media.unwrap();
    let item = f
        .app
        .root_project()
        .media
        .iter()
        .find(|item| item.id.0 == media.0)
        .unwrap();
    assert!(item.info.video.is_empty());
    assert!(!item.info.is_still_image);
    assert_eq!(item.info.duration, Time::from_millis(1000));
    assert_eq!(item.info.audio.len(), 1);
    assert_eq!(
        (
            item.info.audio[0].index,
            item.info.audio[0].sample_rate,
            item.info.audio[0].channels
        ),
        (0, RATE, 2)
    );
    let source_pcm = decode(&source, SOURCE_FRAMES);
    assert_eq!(
        Time::from_samples((source_pcm.len() / 2) as i64, RATE),
        Time::from_millis(1000)
    );
    tone(&source_pcm, 12000, 1024);
    let start = Time::from_millis(2000);
    let place_req = next(
        &mut sequence,
        Some(&imported.document),
        Command::PlaceMedia {
            media,
            track,
            at: I64(start.ticks()),
        },
    );
    let Outcome::MediaPlaced {
        clip,
        start: got_start,
        duration,
        ..
    } = exchange(&mut f, &send, &replies, &place_req)
        .result
        .unwrap()
    else {
        panic!("approved audio placement expected")
    };
    assert_eq!(
        (got_start, duration),
        (I64(start.ticks()), I64(Time::from_millis(1000).ticks()))
    );
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(stored_pitch(&initial, clip), "0");
    let before = f.app.root_project().clone();
    let saved_clip = before.timeline.clip(ClipId(clip.0)).unwrap();
    assert_eq!(saved_clip.source_in, Time::ZERO);
    assert_eq!(saved_clip.source_len, Some(Time::from_millis(1000)));
    assert_eq!(saved_clip.speed.ppm(), 1_000_000);
    let before_history = history(&f);
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    tone(&mixed(&before), 108000, 1024);
    tone(
        &float_wav(&before, &f.path("before-zero-pitch-float.wav")),
        108000,
        1024,
    );
    let mut malformed = request(sequence);
    malformed.document = Some(initial.document.clone());
    malformed.command = Command::EditBatch {
        operations: vec![octave(clip)],
    };
    let mut wire = call(101, &malformed);
    wire["params"]["arguments"]["command"]["operations"][0]["millisemitones"] = json!(12000);
    send.send(lines(&[wire])).unwrap();
    assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), before_history);
    let change = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![octave(clip)],
        },
    );
    let changed = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations: results,
        ..
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one clip pitch edit expected")
    };
    assert_eq!(results, &vec![EditResult::SetClipPitch { clip }]);
    let document = document.clone();
    let mut expected = before.clone();
    let address = expected.timeline.find(ClipId(clip.0)).unwrap();
    expected.timeline.tracks[address.track].clips[address.index]
        .audio
        .pitch = 12.0;
    assert_eq!(
        f.app.root_project(),
        &expected,
        "only saved audio.pitch changes"
    );
    let after_history = history(&f);
    assert_eq!(exchange(&mut f, &send, &replies, &change), changed);
    let noop = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![octave(clip)],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), after_history);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(stored_pitch(&page, clip), "12");
    tone(&mixed(f.app.root_project()), 108000, 2048);
    tone(
        &float_wav(f.app.root_project(), &f.path("after-octave-float.wav")),
        108000,
        2048,
    );
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(history(&f), after_history);
    let undo = next(&mut sequence, Some(&page.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one clip pitch Undo expected")
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected);
    let saved = f.path("approved-stereo-clip-pitch.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected
    );
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    assert_eq!(Sha256::digest(std::fs::read(&source).unwrap()), source_hash);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close_retaining_inputs();
}
