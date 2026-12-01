//! Real outputs exercise custom codec combinations, canvas fitting and FLAC audio.
use ct_app::export_presets::{AudioCodec, ExportOptions, Format, VideoCodec, build_job};
use ct_engine::captions::CaptionExport;
use ct_media::{AudioDecoder, AudioSettings, Container, MediaWriter, VideoDecoder, probe};
use ct_model::{Clip, ClipSource, FrameRate, MediaId, MediaItem, Project, Time};
use std::path::Path;
use std::sync::atomic::AtomicBool;

fn fixture(root: &Path) -> Project {
    let audio = root.join("tone.wav");
    let mut writer = MediaWriter::create(
        &audio,
        None,
        Some(&AudioSettings {
            encoder: "pcm_s16le".into(),
            sample_rate: 48_000,
            channels: 2,
            bitrate: None,
        }),
        &[],
    )
    .unwrap();
    let samples = (0..24_000)
        .flat_map(|i| {
            let value = (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.2;
            [value, value]
        })
        .collect::<Vec<_>>();
    writer.write_audio(&samples).unwrap();
    writer.finish().unwrap();
    let mut p = Project::default();
    p.settings.canvas = [256, 144];
    p.settings.frame_rate = FrameRate::FPS_25;
    p.settings.background = [0, 0, 0, 255];
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(0.5),
                ClipSource::Color([240, 20, 20, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    p.media.push(MediaItem {
        id: MediaId(1),
        name: "Tone".into(),
        info: probe(&audio).unwrap(),
        path: audio,
        cursor: None,
        provenance: None,
    });
    p.timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(0.5),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: None,
                    audio_stream: Some(0),
                },
                Time::ZERO,
                Some(Time::from_seconds(0.5)),
            ),
        )
        .unwrap();
    p
}

#[test]
fn custom_webm_mov_avi_and_mp4_preserve_geometry_audio_and_web_order() {
    let dir = tempfile::tempdir().unwrap();
    let p = fixture(dir.path());
    for (container, video, audio, ext, video_name, audio_name) in [
        (
            Container::WebM,
            VideoCodec::Vp9,
            AudioCodec::Opus,
            "webm",
            "vp9",
            "opus",
        ),
        (
            Container::Mov,
            VideoCodec::DnxHr,
            AudioCodec::Pcm,
            "mov",
            "dnxhd",
            "pcm_s16le",
        ),
        (
            Container::Avi,
            VideoCodec::H264,
            AudioCodec::Pcm,
            "avi",
            "h264",
            "pcm_s16le",
        ),
        (
            Container::Mp4,
            VideoCodec::H264,
            AudioCodec::Aac,
            "mp4",
            "h264",
            "aac",
        ),
    ] {
        let mut o = ExportOptions {
            hardware: false,
            ..Default::default()
        };
        o.customize();
        o.custom.container = container;
        o.custom.video = Some(video);
        o.custom.audio = Some(audio);
        o.exact_size = Some([256, 256]);
        o.fast_start = container == Container::Mp4;
        o.captions = CaptionExport::Off;
        let path = dir.path().join(format!("custom.{ext}"));
        let job = build_job(&p, &o, path.clone()).unwrap();
        ct_engine::export::export(&p, &job, None, &AtomicBool::new(false), |_| {}).unwrap();
        let info = probe(&path).unwrap();
        assert_eq!(info.display_size(), Some([256, 256]));
        assert_eq!(info.video[0].codec, video_name);
        assert_eq!(info.audio[0].codec, audio_name);
        let mut dec = VideoDecoder::open(&path, None).unwrap();
        let frame = dec.frame_at(Time::from_seconds(0.2)).unwrap().unwrap();
        assert!(frame.pixel(128, 128)[0] > 200, "center remains red");
        assert!(
            frame.pixel(128, 10)[0] < 20,
            "contain adds top bar instead of stretching"
        );
        if container == Container::Mp4 {
            let bytes = std::fs::read(path).unwrap();
            let atom = |name: &[u8]| bytes.windows(4).position(|x| x == name).unwrap();
            assert!(atom(b"moov") < atom(b"mdat"));
        }
    }
}

#[test]
fn flac_export_preserves_the_mixed_audio_samples() {
    let dir = tempfile::tempdir().unwrap();
    let p = fixture(dir.path());
    let options = ExportOptions {
        format: Format::AudioFlac,
        hardware: false,
        ..Default::default()
    };
    let path = dir.path().join("audio.flac");
    let job = build_job(&p, &options, path.clone()).unwrap();
    ct_engine::export::export(&p, &job, None, &AtomicBool::new(false), |_| {}).unwrap();
    let info = probe(&path).unwrap();
    assert!(info.video.is_empty());
    assert_eq!(info.audio[0].codec, "flac");
    let mut decoded = AudioDecoder::open(&path, None, 48_000, 2).unwrap();
    let mut output = Vec::new();
    while let Some(chunk) = decoded.next_chunk().unwrap() {
        output.extend(chunk.samples);
    }
    assert!(output.len() >= 48_000);
    let error = output[..48_000]
        .as_chunks::<2>()
        .0
        .iter()
        .enumerate()
        .map(|(i, samples)| {
            let expected = (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.2;
            (samples[0] - expected).abs()
        })
        .sum::<f32>()
        / 24_000.0;
    assert!(error < 0.0001, "FLAC sample error {error}");
}
