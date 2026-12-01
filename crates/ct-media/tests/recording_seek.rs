//! Seeking one part of a common recording must not use another stream's index.
use ct_media::{
    AudioDecoder, AudioSettings, AudioStream, InputFormat, MediaWriter, RateControl, VideoDecoder,
    VideoSettings, VideoStream,
};
use ct_model::{FrameRate, Time, media::stream_title};
use std::path::PathBuf;

struct File(PathBuf);

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn samples_from(decoder: &mut AudioDecoder, target: Time) -> (Time, Vec<f32>) {
    let mut first = None;
    let mut samples = Vec::new();
    while samples.len() < 4096 {
        let mut chunk = decoder.next_chunk().unwrap().expect("enough audio remains");
        if chunk.trim_before(target, 48_000, 2) {
            first.get_or_insert(chunk.pts);
            samples.extend(chunk.samples);
        }
    }
    samples.truncate(4096);
    (first.unwrap(), samples)
}

fn source(name: &str) -> File {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("recording-seek");
    std::fs::create_dir_all(&directory).unwrap();
    let file = File(directory.join(format!("{name}-{}.mkv", std::process::id())));
    let video = |title: &str, keyframes| VideoStream {
        settings: VideoSettings {
            encoder: "ffv1".into(),
            width: 32,
            height: 24,
            frame_rate: FrameRate::new(20, 1),
            rate: RateControl::Quality(0),
            keyframe_interval: Some(keyframes),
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
    let mut writer = MediaWriter::create_recording(
        &file.0,
        &[
            video(stream_title::SCREEN, 5),
            video(stream_title::WEBCAM, 20),
        ],
        &[
            audio(stream_title::MICROPHONE),
            audio(stream_title::SYSTEM_AUDIO),
        ],
    )
    .unwrap();
    for frame in 0..20 {
        writer
            .write_video_to(0, &[180, 20, 30, 255].repeat(32 * 24), 32, 24)
            .unwrap();
        writer
            .write_video_to(1, &[20, 30, 180, 255].repeat(32 * 24), 32, 24)
            .unwrap();
        for slot in 0..2 {
            let values: Vec<_> = (frame * 2400..(frame + 1) * 2400)
                .flat_map(|sample| {
                    let value = (slot + 1) as f32 * 0.125 + (sample % 997) as f32 / 4096.0;
                    [value, -value]
                })
                .collect();
            writer.write_audio_to(slot, &values).unwrap();
        }
    }
    writer.finish().unwrap();
    file
}

#[test]
fn selected_audio_seek_matches_sequential_samples_between_picture_keyframes() {
    let file = source("audio");
    // PCM blocks span picture keyframes. Seeking the picture's keyframe at 250ms
    // skips the earlier audio packet containing the samples at that position.
    for stream in [2, 3] {
        let mut selected = AudioDecoder::open(&file.0, Some(stream), 48_000, 2).unwrap();
        for millis in [250, 317, 555, 100] {
            let target = Time::from_millis(millis);
            let expected = samples_from(
                &mut AudioDecoder::open(&file.0, Some(stream), 48_000, 2).unwrap(),
                target,
            );
            assert_eq!(expected.0, target);
            selected.seek(target).unwrap();
            // Reuse the decoder across forward and backward jumps.
            let actual = samples_from(&mut selected, target);
            assert_eq!(
                actual.0, expected.0,
                "stream {stream} at {millis}ms has no seek gap"
            );
            assert_eq!(
                actual.1, expected.1,
                "stream {stream} at {millis}ms preserves source samples"
            );
        }
    }
}

#[test]
fn selected_audio_seek_matches_sequential_samples_just_before_coarse_packet_timestamps() {
    let file = source("audio-fractions");
    for stream in [2, 3] {
        let mut selected = AudioDecoder::open(&file.0, Some(stream), 48_000, 2).unwrap();
        for sample in [3071, 5119, 12287] {
            let target = Time::from_samples(sample, 48_000);
            let expected = samples_from(
                &mut AudioDecoder::open(&file.0, Some(stream), 48_000, 2).unwrap(),
                target,
            );
            selected.seek(target).unwrap();
            let actual = samples_from(&mut selected, target);
            assert_eq!(
                actual.0, expected.0,
                "stream {stream}, sample {sample}: first timestamp"
            );
            assert_eq!(
                actual.1, expected.1,
                "stream {stream}, sample {sample}: source samples"
            );
        }
    }
}

#[test]
fn selected_video_seek_does_not_round_up_past_requested_time() {
    let file = source("video-fractions");
    let mut selected = VideoDecoder::open(&file.0, Some(0)).unwrap();
    for sample in [11999, 23999, 35999] {
        let target = Time::from_samples(sample, 48_000);
        selected.seek(target).unwrap();
        let first = selected.next_frame().unwrap().unwrap();
        assert!(
            first.pts <= target,
            "seek to {target:?} starts at future keyframe {:?}",
            first.pts
        );
    }
}
