//! Approved stereo PCM -> real MCP saved fades -> normal mixer/float-WAV output.
use super::*;
use crate::automation::protocol::{ClipAudioFades, DocumentRef, Edit, EditResult, I64, Inspection};
use ct_engine::{
    export::{ExportJob, ExportKind, export},
    mixer::OfflineMixer,
};
use ct_media::{AudioSettings, Container, MuxOptions};
use ct_model::{ClipId, FrameRate, Project};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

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
        panic!("fresh saved-fade inspection")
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
fn fades(clip: U64) -> Edit {
    Edit::SetClipFades {
        clip,
        fade_in: I64(Time::from_millis(1500).ticks()),
        fade_out: I64(Time::from_millis(1500).ticks()),
    }
}
fn wav(path: &Path) {
    // Two seconds,48000Hz stereo PCM16, both channels exactly8192/32768=0.25.
    // No resampler, mono projection, device, external fixture or generated ASR.
    let data_bytes = 96_000_u32 * 4;
    let mut bytes = Vec::with_capacity(data_bytes as usize + 44);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(data_bytes + 36).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&48_000_u32.to_le_bytes());
    bytes.extend_from_slice(&192_000_u32.to_le_bytes());
    bytes.extend_from_slice(&4_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_bytes.to_le_bytes());
    for _ in 0..192_000 {
        bytes.extend_from_slice(&8192_i16.to_le_bytes());
    }
    assert_eq!(bytes.len(), 384_044);
    std::fs::write(path, bytes).unwrap();
}
fn offline(project: &Project) -> Vec<f32> {
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), 48_000);
    let mut output = vec![0.0; 192_000 * 2];
    for (block, chunk) in output.chunks_mut(514).enumerate() {
        mixer.render(Time::from_samples((block * 257) as i64, 48_000), chunk);
    }
    output
}
fn float_wav(project: &Project, path: &Path) -> Vec<f32> {
    assert!(!path.exists());
    let job = ExportJob {
        path: path.into(),
        range: (Time::ZERO, Time::from_millis(4000)),
        size: [320, 180],
        frame_rate: FrameRate::new(25, 1),
        kind: ExportKind::Audio(AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: 48_000,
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
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    let mut at = 12;
    let mut format = None;
    let mut payload = None;
    while at + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let end = at + 8 + size;
        assert!(end <= bytes.len());
        match &bytes[at..at + 4] {
            b"fmt " => format = Some(&bytes[at + 8..end]),
            b"data" => payload = Some(&bytes[at + 8..end]),
            _ => {}
        }
        at = end + size % 2;
    }
    let format = format.unwrap();
    let tag = u16::from_le_bytes(format[..2].try_into().unwrap());
    if tag == 0xfffe {
        assert_eq!(u16::from_le_bytes(format[24..26].try_into().unwrap()), 3);
    } else {
        assert_eq!(tag, 3);
    }
    assert_eq!(u16::from_le_bytes(format[2..4].try_into().unwrap()), 2);
    assert_eq!(u32::from_le_bytes(format[4..8].try_into().unwrap()), 48_000);
    assert_eq!(u16::from_le_bytes(format[14..16].try_into().unwrap()), 32);
    let (words, remainder) = payload.unwrap().as_chunks::<4>();
    assert!(remainder.is_empty());
    words.iter().map(|word| f32::from_le_bytes(*word)).collect()
}
fn expected(frame: usize) -> f32 {
    if !(48_000..144_000).contains(&frame) {
        return 0.0;
    }
    let local = frame - 48_000;
    // Each saved1500ms fade fits the2s clip individually. Their3s sum fits
    // proportionally to1s each. Independent quarter-sine/cosine reference;
    // this does not call production fade/sampling/measurement helpers.
    let phase = std::f64::consts::FRAC_PI_2;
    if local <= 48_000 {
        (0.25 * (local as f64 / 48_000.0 * phase).sin()) as f32
    } else {
        (0.25 * ((local - 48_000) as f64 / 48_000.0 * phase).cos()) as f32
    }
}
fn assert_pcm(label: &str, samples: &[f32]) {
    // Predeclared absolute f32 sine/PCM arithmetic tolerance, never tuned by a run.
    const EPSILON: f32 = 0.000_001;
    assert_eq!(samples.len(), 192_000 * 2);
    assert_eq!(
        Time::from_samples((samples.len() / 2) as i64, 48_000),
        Time::from_millis(4000)
    );
    for (frame, channels) in samples.as_chunks::<2>().0.iter().enumerate() {
        let target = expected(frame);
        for &actual in channels {
            assert!(actual.is_finite());
            assert!(
                (actual - target).abs() <= EPSILON,
                "{label} frame{frame}: {actual} vs{target}"
            );
            if target == 0.0 {
                assert_eq!(actual, 0.0, "{label} exact quiet/end frame{frame}");
            }
        }
    }
    assert_eq!(&samples[96_000 * 2..96_000 * 2 + 2], &[0.25, 0.25]);
    assert!(samples[143_999 * 2] > 0.0);
    assert_eq!(&samples[144_000 * 2..144_000 * 2 + 2], &[0.0, 0.0]);
}

#[test]
fn actual_mcp_approved_stereo_fades_read_retry_noop_undo_reopen_and_normal_float_wav() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("approved-quarter-stereo.wav");
    wav(&source);
    let source_bytes = std::fs::read(&source).unwrap();
    let source_hash = Sha256::digest(&source_bytes);
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    f.app.doc.editor.apply_untracked(|project| {
        project.timeline.add_track(1);
    });
    let track = U64(f.app.project().timeline.tracks[1].id.0);
    f.app.set_selection(vec![f.clip]);
    f.app.state.playhead = Time::from_millis(333) + Time(7);
    f.app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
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
    let edit_schema = &tools["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"]
        ["operations"]["items"];
    assert!(
        edit_schema["properties"]["edit"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("set_clip_fades"))
    );
    let rule = edit_schema["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| rule["if"]["properties"]["edit"]["const"] == "set_clip_fades")
        .unwrap();
    assert_eq!(
        rule["then"]["required"],
        json!(["edit", "clip", "fade_in", "fade_out"])
    );
    assert_eq!(rule["then"]["additionalProperties"], false);
    let mut sequence = 1;
    let bootstrap = inspect(&mut f, &send, &replies, &mut sequence);
    crate::automation::choose_media(&mut f.app, vec![source.clone()]);
    assert!(f.app.automation.view().pending_input.is_some());
    crate::automation::approve_input(&mut f.app);
    let req = next(&mut sequence, None, Command::Grants {});
    let Outcome::Grants {
        media: Some(grant), ..
    } = exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("explicit owned input grant")
    };
    let req = next(
        &mut sequence,
        Some(&bootstrap.document),
        Command::MediaImport { grant },
    );
    let Outcome::Import { job, .. } = exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("actual approved import")
    };
    let began = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(began.elapsed() < Duration::from_secs(10));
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
        panic!("retired owned import")
    };
    assert_eq!(state, "completed");
    assert_eq!(items.len(), 1);
    assert!(items[0].error.is_none());
    let media = items[0].media.unwrap();
    let req = next(
        &mut sequence,
        Some(&imported.document),
        Command::PlaceMedia {
            media,
            track,
            at: I64(Time::from_millis(1000).ticks()),
        },
    );
    let Outcome::MediaPlaced {
        clip,
        start,
        duration,
        ..
    } = exchange(&mut f, &send, &replies, &req).result.unwrap()
    else {
        panic!("approved stereo audio placement")
    };
    assert_eq!(
        (start, duration),
        (
            I64(Time::from_millis(1000).ticks()),
            I64(Time::from_millis(2000).ticks())
        )
    );
    let initial = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(
        initial
            .clips
            .iter()
            .find(|row| row.id == clip)
            .unwrap()
            .audio_fades,
        Some(ClipAudioFades {
            fade_in: I64(0),
            fade_out: I64(0)
        })
    );
    let before = f.app.root_project().clone();
    let before_history = history(&f);
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.state.timeline.range,
    );
    let mut malformed = request(sequence);
    malformed.document = Some(initial.document.clone());
    malformed.command = Command::EditBatch {
        operations: vec![fades(clip)],
    };
    let mut wire = call(101, &malformed);
    wire["params"]["arguments"]["command"]["operations"][0]
        .as_object_mut()
        .unwrap()
        .remove("fade_out")
        .unwrap();
    send.send(lines(&[wire])).unwrap();
    assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), before_history);
    let change = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![fades(clip)],
        },
    );
    let changed = exchange(&mut f, &send, &replies, &change);
    let Outcome::Edited {
        document,
        changed: true,
        operations,
        ..
    } = changed.result.as_ref().unwrap()
    else {
        panic!("one fade pair")
    };
    assert_eq!(operations, &vec![EditResult::SetClipFades { clip }]);
    let document = document.clone();
    let mut expected_project = before.clone();
    let at = expected_project.timeline.find(ClipId(clip.0)).unwrap();
    expected_project.timeline.tracks[at.track].clips[at.index]
        .audio
        .fade_in = Time::from_millis(1500);
    expected_project.timeline.tracks[at.track].clips[at.index]
        .audio
        .fade_out = Time::from_millis(1500);
    assert_eq!(f.app.root_project(), &expected_project);
    let after_history = history(&f);
    assert_ne!(after_history.1, before_history.1);
    assert_eq!(exchange(&mut f, &send, &replies, &change), changed);
    let noop = next(
        &mut sequence,
        Some(&document),
        Command::EditBatch {
            operations: vec![fades(clip)],
        },
    );
    assert!(matches!(
        exchange(&mut f, &send, &replies, &noop).result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&f), after_history);
    let stale = next(
        &mut sequence,
        Some(&initial.document),
        Command::EditBatch {
            operations: vec![fades(clip)],
        },
    );
    assert_eq!(
        exchange(&mut f, &send, &replies, &stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let page = inspect(&mut f, &send, &replies, &mut sequence);
    assert_eq!(
        page.clips
            .iter()
            .find(|row| row.id == clip)
            .unwrap()
            .audio_fades,
        Some(ClipAudioFades {
            fade_in: I64(Time::from_millis(1500).ticks()),
            fade_out: I64(Time::from_millis(1500).ticks())
        })
    );
    assert_eq!(
        history(&f),
        after_history,
        "fresh read/retry/noop/stale refusal have no model/history edit"
    );
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.state.timeline.range
        ),
        ui
    );
    assert_pcm("ordinary OfflineMixer", &offline(&expected_project));
    assert_pcm(
        "ordinary float-WAV export",
        &float_wav(&expected_project, &f.path("owned-proportional-fades.wav")),
    );
    let undo = next(&mut sequence, Some(&page.document), Command::Undo {});
    let Outcome::History {
        document,
        changed: true,
        ..
    } = exchange(&mut f, &send, &replies, &undo).result.unwrap()
    else {
        panic!("one fade Undo")
    };
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), before_history.1);
    let redo = next(&mut sequence, Some(&document), Command::Redo {});
    assert!(matches!(
        exchange(&mut f, &send, &replies, &redo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(f.app.root_project(), &expected_project);
    let saved = f.path("approved-stereo-fades.ctproj");
    f.app.doc.save_as_new(&saved).unwrap();
    assert_eq!(
        crate::document::Document::open(&saved)
            .unwrap()
            .root_project(),
        &expected_project
    );
    let after_bytes = std::fs::read(&source).unwrap();
    assert_eq!(Sha256::digest(&after_bytes), source_hash);
    assert_eq!(after_bytes, source_bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close_retaining_inputs();
}
