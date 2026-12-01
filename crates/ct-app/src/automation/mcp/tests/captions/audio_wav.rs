//! Actual authenticated whole-root WAV export with a literal selected-stream PCM oracle.
use super::focus_root::{exchange, fresh};
use super::*;
use crate::automation::protocol::{DocumentRef, ExportGrantProfile};
use ct_model::{Clip, ClipSource, FrameRate, MediaId, MediaItem, Timeline};
use std::time::{Duration, Instant};

fn next(sequence: &mut u64, document: Option<&DocumentRef>, command: Command) -> Request {
    let mut req = request(*sequence);
    *sequence += 1;
    req.document = document.cloned();
    req.command = command;
    req
}
fn grant(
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
    let first = [0.75_f32, 0.75].repeat(9600);
    let selected = (0..9600)
        .flat_map(|index| {
            let step = (index / 1200) % 8 + 1;
            [step as f32 / 128.0, -(step as f32) / 256.0]
        })
        .collect::<Vec<_>>();
    writer.write_audio_to(0, &first).unwrap();
    writer.write_audio_to(1, &selected).unwrap();
    writer.finish().unwrap();
    ct_media::probe(path).unwrap()
}
fn samples(path: &std::path::Path) -> Vec<[i16; 2]> {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(
        u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize + 8,
        bytes.len()
    );
    let mut offset = 12;
    let mut format = false;
    let mut result = None;
    while offset + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let start = offset + 8;
        let end = start.checked_add(size).unwrap();
        assert!(end <= bytes.len());
        match &bytes[offset..offset + 4] {
            b"fmt " => {
                let data = &bytes[start..end];
                let tag = u16::from_le_bytes(data[0..2].try_into().unwrap());
                assert!(
                    tag == 1 || (tag == 0xfffe && data.len() >= 40 && data[24..28] == [1, 0, 0, 0])
                );
                assert_eq!(u16::from_le_bytes(data[2..4].try_into().unwrap()), 2);
                assert_eq!(u32::from_le_bytes(data[4..8].try_into().unwrap()), 48_000);
                assert_eq!(u16::from_le_bytes(data[12..14].try_into().unwrap()), 4);
                assert_eq!(u16::from_le_bytes(data[14..16].try_into().unwrap()), 16);
                format = true;
            }
            b"data" => {
                assert_eq!(size % 4, 0);
                result = Some(
                    bytes[start..end]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|frame| {
                            [
                                i16::from_le_bytes([frame[0], frame[1]]),
                                i16::from_le_bytes([frame[2], frame[3]]),
                            ]
                        })
                        .collect(),
                );
            }
            _ => {}
        }
        offset = end + (size % 2);
    }
    assert!(format);
    result.expect("RIFF PCM data")
}

#[test]
fn actual_mcp_audio_wav_host_grant_selected_global_stream_gap_offset_mix_floor_and_no_clobber() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let source = f.path("generated-two-global-audio-streams.mkv");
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
            name: "Generated explicit global audio selection".into(),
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
                        Time::from_samples(480, 48_000),
                        Time::from_samples(1200, 48_000),
                        ClipSource::Media {
                            media: MediaId(901),
                            video_stream: None,
                            audio_stream: Some(selected),
                        },
                        Time::from_samples(2400, 48_000),
                        Some(duration),
                    ),
                )
                .unwrap(),
        );
        let mut second = Clip::new(
            Time::from_samples(960, 48_000),
            Time::from_samples(960, 48_000),
            ClipSource::Media {
                media: MediaId(901),
                video_stream: None,
                audio_stream: Some(selected),
            },
            Time::ZERO,
            Some(duration),
        );
        second.audio.volume.value = 0.5;
        p.timeline.insert_clip(1, second).unwrap();
        // This legal visual tail controls ROOT end but must not render or select
        // a video frame. Seven extra ticks do not emit another audio sample.
        p.timeline
            .insert_clip(
                2,
                Clip::new(
                    Time::ZERO,
                    Time::from_samples(1920, 48_000) + Time(7),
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
    let mut sequence = 1;
    let initial = fresh(&mut f, &send, &replies, sequence);
    sequence += 1;
    assert_eq!(grant(&mut f, &send, &replies, &mut sequence), (None, None));
    let destination = f.path("ui-approved-whole-root.wav");
    crate::automation::grant_audio_wav(&mut f.app, destination.clone());
    assert!(f.app.automation.view().error.is_none());
    assert!(!destination.exists());
    let (current, profile) = grant(&mut f, &send, &replies, &mut sequence);
    let current = current.unwrap();
    assert_eq!(profile, Some(ExportGrantProfile::AudioWav));
    let probe = next(
        &mut sequence,
        Some(&initial.document),
        Command::ExportStart { grant: current },
    );
    for (name, value) in [
        ("path", json!("ungranted.wav")),
        ("profile", json!("audio_wav")),
        ("range", json!(["0", "1"])),
        ("sample_rate", json!(48_000)),
    ] {
        let mut wire = call(101, &probe);
        wire["params"]["arguments"]["command"][name] = value;
        send.send(lines(&[wire])).unwrap();
        assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
    }
    // Rejected MCP shapes never reach the service; the prepared next sequence
    // is still the required one for the first valid export request.
    let started = exchange(&mut f, &send, &replies, &probe);
    let Outcome::Job { job, .. } = started.result.as_ref().unwrap() else {
        panic!("owned WAV export job")
    };
    let job = *job;
    assert_eq!(
        exchange(&mut f, &send, &replies, &probe),
        started,
        "exact retry cannot run another WAV writer"
    );
    let deadline = Instant::now() + Duration::from_secs(30);
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(Instant::now() < deadline, "short generated WAV must retire");
        std::thread::sleep(Duration::from_millis(5));
    }
    let req = next(
        &mut sequence,
        Some(&initial.document),
        Command::JobStatus { job },
    );
    let status = exchange(&mut f, &send, &replies, &req);
    assert!(
        matches!(status.result,Ok(Outcome::Job { state,error:None,completed_frames:Some(U64(1)),total_frames:Some(U64(1)),.. }) if state=="completed")
    );
    assert_eq!(grant(&mut f, &send, &replies, &mut sequence), (None, None));
    let pcm = samples(&destination);
    assert_eq!(
        pcm.len(),
        1920,
        "shared audio path floors the nonsample-aligned ROOT end, without FPS quantization or PCM tail padding"
    );
    assert!(
        pcm[..480].iter().all(|frame| *frame == [0, 0]),
        "full ROOT includes the leading gap"
    );
    // Literal oracle, fixed before execution: selected stream1 has 25ms plateaus;
    // stream0 is0.75 and must never enter this mix. Source offset is50ms.
    for (index, expected) in [
        (600usize, [768_i16, -384_i16]),
        (1100, [896, -448]),
        (1750, [128, -64]),
    ] {
        assert!(
            pcm[index]
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 2),
            "PCM frame{index}: {:?} versus{expected:?}",
            pcm[index]
        );
    }
    let output_bytes = std::fs::read(&destination).unwrap();
    assert_eq!(exchange(&mut f, &send, &replies, &probe), started);
    assert_eq!(std::fs::read(&destination).unwrap(), output_bytes);
    // Cancelling a genuinely terminal owned job is harmless; deterministic held
    // cancellation/retirement is covered by the private shared-owner case.
    let req = next(
        &mut sequence,
        Some(&initial.document),
        Command::JobCancel { job },
    );
    assert!(
        matches!(exchange(&mut f,&send,&replies,&req).result,Ok(Outcome::Job { state,.. }) if state=="completed")
    );
    let occupied = f.path("late-audio-occupant.wav");
    crate::automation::grant_audio_wav(&mut f.app, occupied.clone());
    let (late, profile) = grant(&mut f, &send, &replies, &mut sequence);
    assert_eq!(profile, Some(ExportGrantProfile::AudioWav));
    std::fs::write(&occupied, b"late WAV occupant stays").unwrap();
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
        b"late WAV occupant stays"
    );
    assert_eq!(std::fs::read(&destination).unwrap(), output_bytes);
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
