//! Live recording checkpoints use generated sources and never access capture devices.

use std::path::PathBuf;

use ct_media::{
    AudioDecoder, AudioSettings, AudioStream, InputFormat, MediaWriter, RateControl, VideoDecoder,
    VideoSettings, VideoStream, probe,
};
use ct_model::{FrameRate, Time, media::stream_title};

struct Files(Vec<PathBuf>);

impl Drop for Files {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[test]
fn seeking_a_sparse_camera_uses_its_own_keyframe_index() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("recording-flush");
    std::fs::create_dir_all(&directory).unwrap();
    let files = Files(vec![directory.join("sparse-keyframes.mkv")]);
    let video = |title: &str| VideoStream {
        settings: VideoSettings {
            encoder: "ffv1".into(),
            width: 32,
            height: 24,
            frame_rate: FrameRate::new(20, 1),
            rate: RateControl::Quality(0),
            keyframe_interval: Some(10),
            preset: None,
        },
        title: Some(title.into()),
        input: InputFormat::Rgba,
    };
    let mut writer = MediaWriter::create_recording(
        &files.0[0],
        &[video(stream_title::SCREEN), video(stream_title::WEBCAM)],
        &[],
    )
    .unwrap();
    writer
        .write_video_to(1, &[20, 20, 230, 255].repeat(32 * 24), 32, 24)
        .unwrap();
    for _ in 0..20 {
        writer
            .write_video_to(0, &[230, 20, 20, 255].repeat(32 * 24), 32, 24)
            .unwrap();
    }
    writer.skip_video_frames(1, 18);
    writer
        .write_video_to(1, &[20, 230, 20, 255].repeat(32 * 24), 32, 24)
        .unwrap();
    writer.finish().unwrap();
    // The screen has a keyframe at500ms, but the camera's preceding keyframe is0.
    for (at, expected, channel) in [(600, 0, 2), (950, 950, 1), (100, 0, 2)] {
        let mut decoder = VideoDecoder::open(&files.0[0], Some(1)).unwrap();
        let frame = decoder.frame_at(Time::from_millis(at)).unwrap().unwrap();
        assert_eq!(frame.pts, Time::from_millis(expected));
        assert!(frame.pixel(8, 8)[channel] > 200);
    }
}

#[test]
fn a_live_common_recording_exposes_complete_packets_before_finish() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("recording-flush");
    std::fs::create_dir_all(&dir).unwrap();
    let files = Files(vec![dir.join("live.mkv"), dir.join("checkpoint.mkv")]);
    let video = |title: &str, width, height| VideoStream {
        settings: VideoSettings {
            encoder: "ffv1".into(),
            width,
            height,
            frame_rate: FrameRate::new(20, 1),
            rate: RateControl::Quality(0),
            keyframe_interval: Some(10),
            preset: None,
        },
        title: Some(title.into()),
        input: InputFormat::Rgba,
    };
    let audio = |title: &str| AudioStream {
        settings: AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: 48_000,
            channels: 2,
            bitrate: None,
        },
        title: Some(title.into()),
    };
    let videos = [
        video(stream_title::SCREEN, 64, 48),
        video(stream_title::WEBCAM, 32, 24),
    ];
    let audios = [
        audio(stream_title::MICROPHONE),
        audio(stream_title::SYSTEM_AUDIO),
    ];
    let mut writer = MediaWriter::create_recording(&files.0[0], &videos, &audios).unwrap();
    let header = writer.checkpoint_recording().unwrap();
    assert!(
        header
            .streams
            .iter()
            .all(|stream| stream.packets == 0 && stream.end.is_none())
    );
    for i in 0..20 {
        let screen = [220, 20 + i as u8, 20, 255].repeat(64 * 48);
        let camera = [20, 20 + i as u8, 220, 255].repeat(32 * 24);
        writer.write_video_to(0, &screen, 64, 48).unwrap();
        writer.write_video_to(1, &camera, 32, 24).unwrap();
        writer.write_audio_to(0, &vec![0.25; 2_400 * 2]).unwrap();
        writer.write_audio_to(1, &vec![-0.125; 2_400 * 2]).unwrap();
    }
    // Taking a byte copy before finish detects an unflushed Matroska cluster. Drop
    // or a normal final trailer must not be responsible for making it readable.
    let progress = writer.checkpoint_recording().unwrap();
    assert!(progress.media_bytes > header.media_bytes);
    assert_eq!(progress.streams[0].packets, 20);
    assert_eq!(progress.streams[1].packets, 20);
    assert_eq!(progress.streams[0].end, Some(Time::from_seconds(1.0)));
    std::fs::copy(&files.0[0], &files.0[1]).unwrap();
    let info = probe(&files.0[1]);
    assert!(
        info.is_ok(),
        "the live checkpoint must be independently readable: {info:?}"
    );
    let info = info.unwrap();
    assert_eq!(info.video.len(), 2);
    assert_eq!(info.audio.len(), 2);
    for (slot, dimensions, channel) in [(0, [64, 48], 0), (1, [32, 24], 2)] {
        let stream = &info.video[slot];
        assert_eq!([stream.width, stream.height], dimensions);
        assert_eq!(stream.title, videos[slot].title);
        let mut decoder = VideoDecoder::open(&files.0[1], Some(stream.index)).unwrap();
        let mut frames = 0;
        let mut last = Time::ZERO;
        while let Some(frame) = decoder.next_frame().unwrap() {
            assert!(
                frame.pixel(8, 8)[channel] > 200,
                "selected stream keeps its own picture"
            );
            frames += 1;
            last = frame.pts;
        }
        assert_eq!(
            frames, 20,
            "every submitted lossless video packet reached the checkpoint"
        );
        assert_eq!(last, Time::from_millis(950));
    }
    for (slot, level) in [(0, 0.25), (1, -0.125)] {
        let stream = &info.audio[slot];
        assert_eq!(stream.title, audios[slot].title);
        let mut decoder = AudioDecoder::open(&files.0[1], Some(stream.index), 48_000, 2).unwrap();
        let mut samples = 0;
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            assert!(chunk.samples.iter().all(|sample| *sample == level));
            samples += chunk.samples.len();
        }
        assert!(
            samples >= 46_080 * 2,
            "complete PCM blocks are visible: {samples}"
        );
    }
    // A checkpoint must not send encoder EOF. The same four streams continue.
    writer
        .write_video_to(0, &[220, 40, 20, 255].repeat(64 * 48), 64, 48)
        .unwrap();
    writer
        .write_video_to(1, &[20, 40, 220, 255].repeat(32 * 24), 32, 24)
        .unwrap();
    let continued = writer.checkpoint_recording().unwrap();
    assert_eq!(continued.streams[0].packets, 21);
    assert_eq!(continued.streams[1].packets, 21);
    assert_eq!(continued.streams[0].end, Some(Time::from_millis(1050)));
    writer.finish().unwrap();
}
