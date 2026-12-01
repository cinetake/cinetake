//! Actual authenticated lossy exports; numeric presentation/energy criteria fixed before execution.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{DocumentRef, ExportGrantProfile};
use ct_model::{Clip, ClipSource, FrameRate, MediaId, MediaItem, Timeline};
use std::{
    f64::consts::TAU,
    time::{Duration, Instant},
};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn grants(
    f: &mut Fixture,
    send: &mpsc::SyncSender<Vec<u8>>,
    replies: &mpsc::Receiver<Vec<u8>>,
    sequence: &mut u64,
) -> (Option<U64>, Option<ExportGrantProfile>) {
    let req = next(sequence, None, Command::Grants {});
    let Outcome::Grants {
        export,
        export_profile,
        ..
    } = exchange(f, send, replies, &req).result.unwrap()
    else {
        panic!("host export grant")
    };
    (export, export_profile)
}
fn history(f: &Fixture) -> (u64, Option<u64>, Option<u64>, bool, u64) {
    (
        f.app.doc.editor.revision(),
        f.app.doc.editor.undo_id(),
        f.app.doc.editor.redo_id(),
        f.app.doc.is_dirty(),
        f.app.doc.editor.identity_epoch(),
    )
}
fn generate(path: &std::path::Path) -> ct_model::MediaInfo {
    let settings = ct_media::AudioSettings {
        encoder: "pcm_f32le".into(),
        sample_rate: 48_000,
        channels: 2,
        bitrate: None,
    };
    let streams = (0..2)
        .map(|index| ct_media::AudioStream {
            settings: settings.clone(),
            title: Some(format!("Generated stream{index}")),
        })
        .collect::<Vec<_>>();
    let mut writer = ct_media::MediaWriter::create_multi(path, &[], &streams, &[]).unwrap();
    writer
        .write_audio_to(0, &[0.75_f32, 0.75].repeat(144_000))
        .unwrap();
    let selected = (0..144_000)
        .flat_map(|index| {
            let t = index as f64 / 48_000.0;
            let (left, right, amplitude) = if index < 24_000 {
                (220.0, 330.0, 0.05)
            } else {
                (440.0, 880.0, 0.20)
            };
            [
                (amplitude * (TAU * left * t).sin()) as f32,
                (amplitude * 0.5 * (TAU * right * t).sin()) as f32,
            ]
        })
        .collect::<Vec<_>>();
    writer.write_audio_to(1, &selected).unwrap();
    writer.finish().unwrap();
    ct_media::probe(path).unwrap()
}
fn window(pcm: &[Option<[f32; 2]>], start: usize, end: usize, channel: usize) -> Vec<f64> {
    pcm[start..end]
        .iter()
        .map(|frame| f64::from(frame.expect("presented window must be covered")[channel]))
        .collect()
}
fn rms(values: &[f64]) -> f64 {
    (values.iter().map(|x| x * x).sum::<f64>() / values.len() as f64).sqrt()
}
fn active(pcm: &[Option<[f32; 2]>], start: usize, end: usize, gain: f64) {
    for (channel, frequency, amplitude) in [(0, 440.0, 0.20), (1, 880.0, 0.10)] {
        let values = window(pcm, start, end, channel);
        let measured = rms(&values);
        let expected = amplitude * gain / 2.0_f64.sqrt();
        assert!(
            (measured / expected - 1.0).abs() < 0.20,
            "lossy RMS {measured} expected {expected}"
        );
        assert!(
            (values.iter().sum::<f64>() / values.len() as f64).abs() < 0.02,
            "sentinel DC must be absent"
        );
        // Phase-independent correlation admits native codec phase/priming while
        // distinguishing the selected offset's tones from220/330Hz and silence.
        let (mut sine, mut cosine) = (0.0_f64, 0.0_f64);
        for (index, value) in values.iter().enumerate() {
            let phase = TAU * frequency * (start + index) as f64 / 48_000.0;
            sine += value * phase.sin();
            cosine += value * phase.cos();
        }
        let correlation =
            (2.0 * (sine * sine + cosine * cosine)).sqrt() / (values.len() as f64 * measured);
        assert!(
            correlation > 0.92,
            "selected-channel tone correlation {correlation}"
        );
    }
}
fn assert_lossy(path: &std::path::Path, profile: ExportGrantProfile) {
    let info = ct_media::probe(path).unwrap();
    assert!(info.video.is_empty());
    assert_eq!(info.audio.len(), 1);
    let stream = &info.audio[0];
    assert_eq!((stream.sample_rate, stream.channels), (48_000, 2));
    match profile {
        ExportGrantProfile::AudioM4a => {
            assert!(
                info.container
                    .split(',')
                    .any(|name| name == "mp4" || name == "m4a")
            );
            assert_eq!(stream.codec, "aac");
            assert_eq!(&std::fs::read(path).unwrap()[4..8], b"ftyp");
        }
        ExportGrantProfile::AudioMp3 => {
            assert_eq!(info.container, "mp3");
            assert_eq!(stream.codec, "mp3");
        }
        _ => unreachable!(),
    }
    assert!(
        info.duration.to_samples(48_000).abs_diff(96_000) <= 4608,
        "container duration includes normal codec metadata"
    );
    let mut decoder = ct_media::AudioDecoder::open(path, Some(stream.index), 48_000, 2).unwrap();
    let mut pcm = vec![None; 100_608];
    let (mut count, mut first, mut end) = (0usize, i64::MAX, i64::MIN);
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        assert_eq!(chunk.samples.len() % 2, 0);
        let start = chunk.pts.to_samples(48_000);
        first = first.min(start);
        end = end.max(start + chunk.frames(2) as i64);
        count += chunk.frames(2);
        for (offset, frame) in chunk.samples.as_chunks::<2>().0.iter().enumerate() {
            assert!(frame.iter().all(|value| value.is_finite()));
            let at = start + offset as i64;
            if at >= 0 {
                let slot = pcm
                    .get_mut(at as usize)
                    .expect("presented tail bounded before execution");
                assert!(slot.is_none(), "ordinary decoded chunks must not overlap");
                *slot = Some(*frame);
            }
        }
    }
    assert!(first >= -4608);
    assert!(
        end.abs_diff(96_000) <= 4608,
        "normal decoder presentation is codec-aware, not an exact PCM count"
    );
    assert!(count <= 100_608);
    for channel in 0..2 {
        for (start, end) in [(2400, 5760), (91_200, 95_040)] {
            assert!(
                rms(&window(&pcm, start, end, channel)) < 0.001,
                "leading gap / silent ROOT tail"
            );
        }
    }
    active(&pcm, 21_600, 31_200, 1.0); //0.45..0.65s, source offset0.5s.
    active(&pcm, 57_600, 67_200, 1.5); //1.20..1.40s, aligned two-clip mix.
}

#[test]
fn actual_mcp_compressed_audio_grants_codecs_presented_energy_retry_and_no_clobber() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("generated-two-audio-streams.mkv");
    let info = generate(&source);
    assert_eq!(info.audio.len(), 2);
    let selected = info.audio[1].index;
    assert_ne!(selected, info.audio[0].index);
    let duration = info.duration;
    let source_bytes = std::fs::read(&source).unwrap();
    let mut first = None;
    f.app.doc.editor.apply_untracked(|p| {
        p.settings.canvas = [63, 47];
        p.settings.frame_rate = FrameRate {
            num: 30_000,
            den: 1001,
        };
        p.media.push(MediaItem {
            id: MediaId(901),
            path: source.clone(),
            name: "Generated explicit nonfirst audio".into(),
            info,
            cursor: None,
            provenance: None,
        });
        p.timeline = Timeline::with_tracks(3);
        first = Some(
            p.timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::from_millis(250),
                        Time::from_millis(1500),
                        ClipSource::Media {
                            media: MediaId(901),
                            video_stream: None,
                            audio_stream: Some(selected),
                        },
                        Time::from_millis(500),
                        Some(duration),
                    ),
                )
                .unwrap(),
        );
        let mut second = Clip::new(
            Time::from_millis(1000),
            Time::from_millis(750),
            ClipSource::Media {
                media: MediaId(901),
                video_stream: None,
                audio_stream: Some(selected),
            },
            Time::from_millis(500),
            Some(duration),
        );
        second.audio.volume.value = 0.5;
        p.timeline.insert_clip(1, second).unwrap();
        p.timeline
            .insert_clip(
                2,
                Clip::new(
                    Time::ZERO,
                    Time::from_samples(96_000, 48_000) + Time(7),
                    ClipSource::Color([20, 40, 60, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        p.timeline.add_marker(Time(23), "Retained marker");
    });
    f.app.set_selection(vec![first.unwrap()]);
    f.app.state.playhead = Time::from_millis(20);
    f.app.state.timeline.range = Some((Time::ZERO, Time::from_millis(5)));
    let before = f.app.root_project().clone();
    let h = history(&f);
    let owner = f.app.doc.editor.owner();
    let settings = f.app.settings.clone();
    let ui = (
        f.app.state.selection.clone(),
        f.app.state.playhead,
        f.app.player.position(),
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
        json!({"jsonrpc":"2.0","id":10,"method":"tools/list"}),
    ]))
    .unwrap();
    let help = answer(&mut f, &replies);
    let help = help["result"]["tools"][0]["inputSchema"]["properties"]["command"]["description"]
        .as_str()
        .unwrap();
    for text in [
        "audio_m4a",
        "audio_mp3",
        "256000",
        "4608",
        "lossy",
        "opaque grant",
    ] {
        assert!(help.contains(text));
    }
    let mut sequence = 1;
    let initial = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(grants(&mut f, &send, &replies, &mut sequence), (None, None));
    for (profile, extension, approve) in [
        (
            ExportGrantProfile::AudioM4a,
            "m4a",
            crate::automation::grant_audio_m4a as fn(&mut crate::EditorApp, std::path::PathBuf),
        ),
        (
            ExportGrantProfile::AudioMp3,
            "mp3",
            crate::automation::grant_audio_mp3 as fn(&mut crate::EditorApp, std::path::PathBuf),
        ),
    ] {
        let destination = f.path(&format!("ui-approved-whole-root.{extension}"));
        approve(&mut f.app, destination.clone());
        assert!(f.app.automation.view().error.is_none());
        assert!(!destination.exists());
        let (current, actual) = grants(&mut f, &send, &replies, &mut sequence);
        assert_eq!(actual, Some(profile));
        let probe = next(
            &mut sequence,
            Some(&initial.document),
            Command::ExportStart {
                grant: current.unwrap(),
            },
        );
        for (name, value) in [
            ("path", json!("ungranted.mp3")),
            ("profile", json!(format!("audio_{extension}"))),
            ("range", json!(["0", "1"])),
            ("bitrate", json!(256_000)),
            ("sample_rate", json!(48_000)),
        ] {
            let mut wire = call(101, &probe);
            wire["params"]["arguments"]["command"][name] = value;
            send.send(lines(&[wire])).unwrap();
            assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
        }
        // Invalid MCP shapes never consume the prepared service sequence.
        let started = exchange(&mut f, &send, &replies, &probe);
        let Outcome::Job { job, .. } = started.result.as_ref().unwrap() else {
            panic!("owned audio job")
        };
        let job = *job;
        assert_eq!(exchange(&mut f, &send, &replies, &probe), started);
        let deadline = Instant::now() + Duration::from_secs(30);
        while f.app.automation.is_busy() {
            crate::automation::tick(&mut f.app, &f.ctx);
            assert!(
                Instant::now() < deadline,
                "short generated audio must retire"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let status = next(
            &mut sequence,
            Some(&initial.document),
            Command::JobStatus { job },
        );
        assert!(matches!(exchange(&mut f, &send, &replies, &status).result,
            Ok(Outcome::Job { state,error:None,completed_frames:Some(U64(24)),total_frames:Some(U64(24)),.. }) if state=="completed"));
        assert_eq!(grants(&mut f, &send, &replies, &mut sequence), (None, None));
        assert_lossy(&destination, profile);
        let output_bytes = std::fs::read(&destination).unwrap();
        assert_eq!(exchange(&mut f, &send, &replies, &probe), started);
        assert_eq!(std::fs::read(&destination).unwrap(), output_bytes);
        let cancel = next(
            &mut sequence,
            Some(&initial.document),
            Command::JobCancel { job },
        );
        assert!(
            matches!(exchange(&mut f, &send, &replies, &cancel).result, Ok(Outcome::Job { state,.. }) if state=="completed")
        );
        let occupied = f.path(&format!("late-audio-occupant.{extension}"));
        approve(&mut f.app, occupied.clone());
        let (late, actual) = grants(&mut f, &send, &replies, &mut sequence);
        assert_eq!(actual, Some(profile));
        std::fs::write(&occupied, b"late compressed occupant stays").unwrap();
        let req = next(
            &mut sequence,
            Some(&initial.document),
            Command::ExportStart {
                grant: late.unwrap(),
            },
        );
        assert_eq!(
            exchange(&mut f, &send, &replies, &req)
                .result
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
        assert_eq!(
            std::fs::read(&occupied).unwrap(),
            b"late compressed occupant stays"
        );
        assert_eq!(
            grants(&mut f, &send, &replies, &mut sequence),
            (late, Some(profile))
        );
        assert_eq!(std::fs::read(&destination).unwrap(), output_bytes);
    }
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(history(&f), h);
    assert_eq!(f.app.doc.editor.owner(), owner);
    assert_eq!(f.app.settings, settings);
    assert_eq!(
        (
            f.app.state.selection.clone(),
            f.app.state.playhead,
            f.app.player.position(),
            f.app.state.timeline.range
        ),
        ui
    );
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
