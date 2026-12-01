//! Exercise host grants through the actual authenticated MCP and export worker.
use super::focus_root::exchange;
use super::*;
use crate::automation::{grant_fixed_video, protocol::ExportGrantProfile};
use ct_model::{Clip, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem};
use std::{
    f32::consts::TAU,
    fs,
    path::Path,
    time::{Duration, Instant},
};

fn audio_fixture(path: &Path) -> MediaInfo {
    let settings = ct_media::AudioSettings {
        encoder: "pcm_f32le".into(),
        sample_rate: 48_000,
        channels: 2,
        bitrate: None,
    };
    let mut writer = ct_media::MediaWriter::create(path, None, Some(&settings), &[]).unwrap();
    let samples: Vec<_> = (0..48_000)
        .flat_map(|index| {
            let t = index as f32 / 48_000.0;
            [
                0.20 * (TAU * 440.0 * t).sin(),
                0.10 * (TAU * 880.0 * t).sin(),
            ]
        })
        .collect();
    writer.write_audio(&samples).unwrap();
    writer.finish().unwrap();
    ct_media::probe(path).unwrap()
}

fn check_output(path: &Path, video: &str, audio: &str, quicktime: bool) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[4..8], b"ftyp");
    assert_eq!(&bytes[8..12] == b"qt  ", quicktime);
    let info = ct_media::probe(path).unwrap();
    assert_eq!(info.video.len(), 1);
    assert_eq!(info.audio.len(), 1);
    assert_eq!((info.video[0].width, info.video[0].height), (128, 96));
    assert_eq!(info.video[0].codec, video);
    assert_eq!(info.video[0].frame_rate, Some(FrameRate::new(10, 1)));
    assert_eq!(
        (
            info.audio[0].codec.as_str(),
            info.audio[0].sample_rate,
            info.audio[0].channels,
        ),
        (audio, 48_000, 2)
    );
    assert!((Time::from_millis(900)..=Time::from_millis(1200)).contains(&info.duration));

    let mut picture = ct_media::VideoDecoder::open(path, Some(info.video[0].index)).unwrap();
    let mut frames = 0;
    while let Some(frame) = picture.next_frame().unwrap() {
        assert_eq!(frame.pts, Time::from_millis(frames * 100));
        let [r, g, b, _] = frame.pixel(64, 48);
        assert!(r > 180 && g < 60 && b < 60, "{video}: {r}, {g}, {b}");
        frames += 1;
    }
    assert_eq!(frames, 10);

    let mut sound =
        ct_media::AudioDecoder::open(path, Some(info.audio[0].index), 48_000, 2).unwrap();
    let mut present = 0;
    let mut power = [0.0; 2];
    let mut end = i64::MIN;
    while let Some(chunk) = sound.next_chunk().unwrap() {
        let start = chunk.pts.to_samples(48_000);
        let (samples, remainder) = chunk.samples.as_chunks::<2>();
        assert!(remainder.is_empty());
        end = end.max(start + samples.len() as i64);
        for (offset, frame) in samples.iter().enumerate() {
            assert!(frame.iter().all(|x| x.is_finite()));
            if (12_000..36_000).contains(&(start + offset as i64)) {
                present += 1;
                for (sum, value) in power.iter_mut().zip(frame) {
                    *sum += f64::from(*value).powi(2);
                }
            }
        }
    }
    assert!(end.abs_diff(48_000) <= 4608);
    assert_eq!(present, 24_000);
    for (sum, amplitude) in power.into_iter().zip([0.20, 0.10]) {
        let rms = (sum / f64::from(present)).sqrt();
        assert!((rms / (amplitude / 2.0_f64.sqrt()) - 1.0).abs() < 0.20);
    }
}

#[test]
fn fixed_video_actual_mcp_exports_exact_hevc_av1_prores_grants() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let audio_source = f.path("original-stereo.wav");
    let info = audio_fixture(&audio_source);
    let source_bytes = fs::read(&audio_source).unwrap();
    f.app.doc.editor.apply_root_untracked(|project| {
        project.settings.canvas = [128, 96];
        project.settings.frame_rate = FrameRate::new(10, 1);
        let color = &mut project.timeline.tracks[0].clips[0];
        color.duration = Time::from_millis(1000);
        color.source = ClipSource::Color([255, 0, 0, 255]);
        let audio_index = info.audio[0].index;
        let audio_duration = info.duration;
        project.media.push(MediaItem {
            id: MediaId(901),
            path: audio_source.clone(),
            name: "Generated stereo tones".into(),
            info,
            cursor: None,
            provenance: None,
        });
        project.timeline.add_track(1);
        project
            .timeline
            .insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(1000),
                    ClipSource::Media {
                        media: MediaId(901),
                        video_stream: None,
                        audio_stream: Some(audio_index),
                    },
                    Time::ZERO,
                    Some(audio_duration),
                ),
            )
            .unwrap();
    });
    let before = f.app.root_project().clone();
    let revision = f.app.doc.editor.revision();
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
    let current = super::focus_root::fresh(&mut f, &send, &replies, 1).document;
    let mut sequence = 2;
    let mut next = |command| {
        let mut req = request(sequence);
        sequence += 1;
        req.document = Some(current.clone());
        req.command = command;
        req
    };

    for (profile, suffix, wire_name, video, audio) in [
        (
            ExportGrantProfile::SoftwareHevc,
            "mp4",
            "software_hevc",
            "hevc",
            "aac",
        ),
        (
            ExportGrantProfile::SoftwareAv1,
            "mp4",
            "software_av1",
            "av1",
            "aac",
        ),
        (
            ExportGrantProfile::SoftwareProres,
            "mov",
            "software_prores",
            "prores",
            "pcm_s16le",
        ),
    ] {
        let name = format!("{video}.{suffix}");
        let path = f.path(&name);
        grant_fixed_video(&mut f.app, path.clone(), profile);
        assert!(f.app.automation.view().error.is_none());
        let wrong_extension = f.path("wrong.avi");
        grant_fixed_video(&mut f.app, wrong_extension, profile);
        assert!(f.app.automation.view().error.is_some());
        let request = next(Command::Grants {});
        send.send(lines(&[call(100, &request)])).unwrap();
        let reply = answer(&mut f, &replies);
        assert!(!reply.to_string().contains(&name));
        let typed_reply = typed(&reply);
        let Outcome::Grants {
            export: Some(grant),
            export_profile: Some(reported),
            ..
        } = typed_reply.result.unwrap()
        else {
            panic!("approved video grant");
        };
        assert_eq!(reported, profile);
        assert_eq!(
            reply["result"]["structuredContent"]["result"]["Ok"]["export_profile"],
            wire_name
        );
        assert!(!path.exists());

        let start = next(Command::ExportStart { grant });
        let mut invalid = call(100, &start);
        invalid["params"]["arguments"]["command"]["profile"] = json!("software_mp4");
        send.send(lines(&[invalid])).unwrap();
        assert_eq!(answer(&mut f, &replies)["error"]["code"], -32602);
        let started = exchange(&mut f, &send, &replies, &start);
        let Outcome::Job { job, .. } = started.result.as_ref().unwrap() else {
            panic!("owned video export");
        };

        let until = Instant::now() + Duration::from_secs(60);
        while f.app.automation.is_busy() {
            crate::automation::tick(&mut f.app, &f.ctx);
            assert!(Instant::now() < until, "{video} worker did not retire");
            thread::sleep(Duration::from_millis(5));
        }
        let status = next(Command::JobStatus { job: *job });
        let terminal = exchange(&mut f, &send, &replies, &status);
        assert!(
            matches!(
                &terminal.result,
                Ok(Outcome::Job {
                    state,
                    error: None,
                    completed_frames: Some(U64(10)),
                    total_frames: Some(U64(10)),
                    ..
                }) if state == "completed"
            ),
            "{video}: {terminal:?}"
        );
        check_output(&path, video, audio, suffix == "mov");
        let bytes = fs::read(&path).unwrap();
        assert_eq!(exchange(&mut f, &send, &replies, &start), started);
        grant_fixed_video(&mut f.app, path.clone(), profile);
        assert!(f.app.automation.view().error.is_some());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }

    let late = f.path("late-occupant.mov");
    grant_fixed_video(&mut f.app, late.clone(), ExportGrantProfile::SoftwareProres);
    let Outcome::Grants {
        export: Some(grant),
        ..
    } = exchange(&mut f, &send, &replies, &next(Command::Grants {}))
        .result
        .unwrap()
    else {
        panic!("approved late destination");
    };
    let sentinel = b"existing bytes must survive";
    fs::write(&late, sentinel).unwrap();
    assert_eq!(
        exchange(
            &mut f,
            &send,
            &replies,
            &next(Command::ExportStart { grant })
        )
        .result
        .unwrap_err()
        .code,
        Code::InvalidRequest
    );
    assert_eq!(fs::read(&late).unwrap(), sentinel);
    assert_eq!(fs::read(&audio_source).unwrap(), source_bytes);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.revision(), revision);
    assert_eq!(fs::read_dir(late.parent().unwrap()).unwrap().count(), 5);
    drop(send);
    f.pump(|| completion.try_recv().ok()).unwrap();
    f.join_worker();
    f.close();
}
