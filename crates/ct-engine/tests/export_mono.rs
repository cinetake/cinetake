use ct_engine::export::{ExportJob, ExportKind, export};
use ct_media::{AudioDecoder, AudioSettings, Container, MuxOptions};
use ct_model::{Clip, ClipSource, FrameRate, MediaItem, Project, Time};
use std::sync::atomic::AtomicBool;

#[test]
fn mono_export_downmixes_stereo_without_doubling_duration() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("mono-{stamp}"));
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("stereo.wav");
    let audio = AudioSettings {
        encoder: "pcm_s16le".into(),
        sample_rate: 48_000,
        channels: 2,
        bitrate: None,
    };
    let mut writer = ct_media::MediaWriter::create(&source, None, Some(&audio), &[]).unwrap();
    let samples = (0..48_000)
        .flat_map(|i| {
            let signal = (i as f32 * std::f32::consts::TAU * 440.0 / 48_000.0).sin() * 0.25;
            [signal, 0.0]
        })
        .collect::<Vec<_>>();
    writer.write_audio(&samples).unwrap();
    writer.finish().unwrap();
    let mut project = Project::default();
    let media = MediaItem {
        id: ct_model::MediaId(1),
        path: source.clone(),
        name: "Stereo".into(),
        info: ct_media::probe(&source).unwrap(),
        cursor: None,
        provenance: None,
    };
    let clip = Clip::new(
        Time::ZERO,
        Time::from_seconds(1.0),
        ClipSource::Media {
            media: media.id,
            video_stream: None,
            audio_stream: Some(0),
        },
        Time::ZERO,
        Some(Time::from_seconds(1.0)),
    );
    project.media.push(media);
    project.timeline.insert_clip(0, clip).unwrap();
    let path = dir.join("mono.flac");
    let job = ExportJob {
        path: path.clone(),
        range: (Time::ZERO, Time::from_seconds(1.0)),
        size: [160, 90],
        frame_rate: FrameRate::FPS_30,
        captions: Default::default(),
        fit: Default::default(),
        mux: MuxOptions {
            container: Container::Flac,
            fast_start: false,
        },
        chapters: false,
        kind: ExportKind::Audio(AudioSettings {
            encoder: "flac".into(),
            channels: 1,
            ..audio
        }),
        mark_synthetic: true,
    };
    export(&project, &job, None, &AtomicBool::new(false), |_| {}).unwrap();
    let info = ct_media::probe(&path).unwrap();
    assert_eq!(info.audio[0].channels, 1);
    assert!((info.duration.as_seconds() - 1.0).abs() < 0.01);
    let mut decoder = AudioDecoder::open(&path, None, 48_000, 1).unwrap();
    let mut samples = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        samples.extend(chunk.samples);
    }
    assert_eq!(samples.len(), 48_000);
    let rms =
        (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32).sqrt();
    assert!((rms - 0.125 / 2.0f32.sqrt()).abs() < 0.005, "{rms}");
}
