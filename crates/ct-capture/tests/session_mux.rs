//! The same portable scheduler used by native recording, fed generated sources.

use std::{path::PathBuf, sync::Arc};

use ct_capture::session::{SessionMux, VideoSample};
use ct_media::{
    AudioDecoder, AudioSettings, AudioStream, InputFormat, MediaWriter, RateControl, VideoDecoder,
    VideoSettings, VideoStream,
};
use ct_model::{FrameRate, Time, media::stream_title};

#[test]
fn sparse_camera_and_missing_audio_keep_the_common_clock() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("common-session");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sources.mkv");
    let rate = FrameRate::new(20, 1);
    let video = |title: &str, width, height| VideoStream {
        settings: VideoSettings {
            encoder: "ffv1".into(),
            width,
            height,
            frame_rate: rate,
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
    let writer = MediaWriter::create_recording(
        &path,
        &[
            video(stream_title::SCREEN, 64, 48),
            video(stream_title::WEBCAM, 32, 24),
        ],
        &[
            audio(stream_title::MICROPHONE),
            audio(stream_title::SYSTEM_AUDIO),
        ],
    )
    .unwrap();
    let mut mux = SessionMux::new(writer, vec![rate, rate], vec![48_000, 48_000]);
    let sample = |at, size: [u32; 2], color: [u8; 4]| VideoSample {
        at,
        width: size[0],
        height: size[1],
        pixels: Arc::new(color.repeat((size[0] * size[1]) as usize)),
    };
    mux.video(1, sample(Time::ZERO, [32, 24], [20, 20, 230, 255]))
        .unwrap();
    for i in 0..20 {
        mux.video(
            0,
            sample(rate.time_of_frame(i), [64, 48], [230, 20, 20, 255]),
        )
        .unwrap();
    }
    // The camera stops producing after one picture. Neither the screen's timeline
    // nor the other audio input waits for it. An overloaded source's gap is silence.
    mux.audio(0, Time::from_millis(100), &vec![0.25; 4_800 * 2])
        .unwrap();
    mux.audio(0, Time::from_millis(300), &vec![0.5; 4_800 * 2])
        .unwrap();
    mux.audio(1, Time::ZERO, &vec![-0.125; 48_000 * 2]).unwrap();
    assert_eq!(mux.frames(), 20);
    let checkpoint = mux.checkpoint().unwrap();
    assert_eq!(checkpoint.streams[0].packets, 20);
    mux.finish(Time::from_seconds(1.0)).unwrap();
    let info = ct_media::probe(&path).unwrap();
    for (slot, channel) in [(0, 0), (1, 2)] {
        let mut decoder = VideoDecoder::open(&path, Some(info.video[slot].index)).unwrap();
        let last = decoder.frame_at(Time::from_millis(950)).unwrap().unwrap();
        assert_eq!(last.pts, Time::from_millis(950));
        assert!(last.pixel(8, 8)[channel] > 200);
    }
    for (slot, expected) in [(0, [0.0, 0.25, 0.0, 0.5, 0.0]), (1, [-0.125; 5])] {
        let mut decoder =
            AudioDecoder::open(&path, Some(info.audio[slot].index), 48_000, 2).unwrap();
        let mut samples = Vec::new();
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            samples.extend(chunk.samples);
        }
        assert_eq!(samples.len(), 48_000 * 2);
        for (piece, value) in expected.into_iter().enumerate() {
            assert!(
                samples[piece * 4_800 * 2..(piece + 1) * 4_800 * 2]
                    .iter()
                    .all(|sample| *sample == value)
            );
        }
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn generated_120fps_output_has_twelve_clock_slots_and_only_two_source_pictures() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(&root).unwrap();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = root.join(format!("generated-120fps-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("screen.mkv");
    let rate = FrameRate::new(120, 1);
    let stream = VideoStream {
        settings: VideoSettings {
            encoder: "ffv1".into(),
            width: 64,
            height: 48,
            frame_rate: rate,
            rate: RateControl::Quality(0),
            keyframe_interval: None,
            preset: None,
        },
        title: Some(stream_title::SCREEN.into()),
        input: InputFormat::Rgba,
    };
    let writer = MediaWriter::create_recording(&path, &[stream], &[]).unwrap();
    let mut mux = SessionMux::new(writer, vec![rate], vec![]);
    let source_a = Arc::new([223_u8, 0, 0, 255].repeat(64 * 48));
    let source_b = Arc::new([0_u8, 0, 197, 255].repeat(64 * 48));
    for slot in 0..12 {
        let latest = if slot < 6 { &source_a } else { &source_b };
        assert!(
            mux.video(
                0,
                VideoSample {
                    at: rate.time_of_frame(slot),
                    pixels: Arc::clone(latest),
                    width: 64,
                    height: 48,
                }
            )
            .unwrap()
        );
    }
    mux.finish(Time::from_millis(100)).unwrap();
    let mut reader = VideoDecoder::open(&path, None).unwrap();
    // Independent millisecond PTS on this Matroska clock; the extra output
    // slots alone never establish that the screen supplied twelve updates.
    let mut previous = None;
    for (slot, ms) in [0, 8, 17, 25, 33, 42, 50, 58, 67, 75, 83, 92]
        .into_iter()
        .enumerate()
    {
        let picture = reader.next_frame().unwrap().unwrap();
        assert_eq!(picture.pts, Time::from_millis(ms));
        let pixel = picture.pixel(10, 12);
        let [r, g, b, a] = pixel;
        assert_eq!(a, 255);
        assert!(g < 30);
        assert!(if slot < 6 {
            r > 180 && b < 30
        } else {
            r < 30 && b > 160
        });
        if slot != 0 && slot != 6 {
            assert_eq!(Some(pixel), previous);
        }
        previous = Some(pixel);
    }
    assert!(reader.next_frame().unwrap().is_none());
}
