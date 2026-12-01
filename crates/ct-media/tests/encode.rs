//! Encoding round trips: write synthetic frames and audio, then probe and decode.

use std::path::{Path, PathBuf};

use ct_media::{
    AudioDecoder, AudioSettings, Chapter, MediaWriter, RateControl, VideoDecoder, VideoSettings,
    probe,
};
use ct_model::{FrameRate, Time};

fn out(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("encode-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let _ = std::fs::remove_file(&path);
    path
}

/// Frame `i`: left half red, right half a gray level that encodes `i`.
fn frame(i: u32, w: u32, h: u32) -> Vec<u8> {
    let gray = (40 + i * 3).min(250) as u8;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for _y in 0..h {
        for x in 0..w {
            if x < w / 2 {
                rgba.extend_from_slice(&[230, 20, 20, 255]);
            } else {
                rgba.extend_from_slice(&[gray, gray, gray, 255]);
            }
        }
    }
    rgba
}

fn tone(seconds: f32, rate: u32) -> Vec<f32> {
    let n = (seconds * rate as f32) as usize;
    (0..n)
        .flat_map(|i| {
            let v = (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.25;
            [v, v]
        })
        .collect()
}

fn write(
    path: &Path,
    video: Option<VideoSettings>,
    audio: Option<AudioSettings>,
    seconds: u32,
    chapters: &[Chapter],
) {
    let mut writer = MediaWriter::create(path, video.as_ref(), audio.as_ref(), chapters).unwrap();
    if let Some(v) = &video {
        let frames = seconds * v.frame_rate.nominal_fps();
        for i in 0..frames {
            writer
                .write_video(&frame(i, v.width, v.height), v.width, v.height)
                .unwrap();
            if let Some(a) = &audio {
                // One frame of audio per video frame.
                let per_frame = a.sample_rate / v.frame_rate.nominal_fps();
                let samples = tone(per_frame as f32 / a.sample_rate as f32, a.sample_rate);
                writer.write_audio(&samples).unwrap();
            }
        }
    } else if let Some(a) = &audio {
        writer
            .write_audio(&tone(seconds as f32, a.sample_rate))
            .unwrap();
    }
    writer.finish().unwrap();
}

fn video(encoder: &str, rate: RateControl) -> VideoSettings {
    VideoSettings {
        encoder: encoder.into(),
        width: 320,
        height: 240,
        frame_rate: FrameRate::FPS_30,
        rate,
        keyframe_interval: Some(30),
        preset: None,
    }
}

fn audio(encoder: &str, bitrate: Option<u64>) -> AudioSettings {
    AudioSettings {
        encoder: encoder.into(),
        sample_rate: 48_000,
        channels: 2,
        bitrate,
    }
}

fn check_colors(path: &Path, at_frame: u32) {
    let mut dec = VideoDecoder::open(path, None).unwrap();
    let f = dec
        .frame_at(FrameRate::FPS_30.time_of_frame(at_frame as i64))
        .unwrap()
        .unwrap();
    let [r, g, b, _] = f.pixel(40, 120);
    assert!(
        r > 200 && g < 60 && b < 60,
        "left half should be red: {r} {g} {b}"
    );
    let [gr, ..] = f.pixel(280, 120);
    let expected = (40 + at_frame * 3) as i32;
    assert!(
        (gr as i32 - expected).abs() <= 6,
        "gray {gr}, expected {expected}"
    );
}

#[test]
fn mp4_h264_aac_with_chapters() {
    let path = out("h264.mp4");
    let chapters = [
        Chapter {
            start: Time::ZERO,
            end: Time::from_seconds(1.0),
            title: "Intro".into(),
        },
        Chapter {
            start: Time::from_seconds(1.0),
            end: Time::from_seconds(2.0),
            title: "Main".into(),
        },
    ];
    write(
        &path,
        Some(video("libx264", RateControl::Quality(18))),
        Some(audio("aac", Some(160_000))),
        2,
        &chapters,
    );
    let info = probe(&path).unwrap();
    assert_eq!(info.video[0].codec, "h264");
    assert_eq!((info.video[0].width, info.video[0].height), (320, 240));
    assert_eq!(info.video[0].frame_rate, Some(FrameRate::FPS_30));
    assert_eq!(info.audio[0].codec, "aac");
    assert!(
        (info.duration.as_seconds() - 2.0).abs() < 0.1,
        "{:?}",
        info.duration
    );
    check_colors(&path, 0);
    check_colors(&path, 45);

    // Audio level survives encoding.
    let mut dec = AudioDecoder::open(&path, None, 48_000, 2).unwrap();
    let mut samples = Vec::new();
    while let Some(c) = dec.next_chunk().unwrap() {
        samples.extend(c.samples);
    }
    let mid = &samples[48_000..96_000];
    let rms = (mid.iter().map(|s| s * s).sum::<f32>() / mid.len() as f32).sqrt();
    assert!((rms - 0.25 / 2f32.sqrt()).abs() < 0.02, "rms {rms}");
}

#[test]
fn webm_vp9_opus() {
    let path = out("vp9.webm");
    write(
        &path,
        Some(video("libvpx-vp9", RateControl::Quality(30))),
        Some(audio("libopus", Some(128_000))),
        1,
        &[],
    );
    let info = probe(&path).unwrap();
    assert_eq!(info.video[0].codec, "vp9");
    assert_eq!(info.audio[0].codec, "opus");
    check_colors(&path, 10);
}

#[test]
fn mov_prores_and_bitrate_mode() {
    let path = out("prores.mov");
    write(
        &path,
        Some(video("prores_ks", RateControl::Quality(0))),
        Some(audio("pcm_s16le", None)),
        1,
        &[],
    );
    let info = probe(&path).unwrap();
    assert_eq!(info.video[0].codec, "prores");
    assert!(
        info.video[0].pixel_format.contains("422"),
        "{}",
        info.video[0].pixel_format
    );
    check_colors(&path, 5);

    let path = out("cbr.mp4");
    write(
        &path,
        Some(video(
            "libx264",
            RateControl::Bitrate {
                average: 800_000,
                max: Some(1_000_000),
            },
        )),
        None,
        2,
        &[],
    );
    let info = probe(&path).unwrap();
    assert!(info.audio.is_empty());
    let kbps = info.file_size as f64 * 8.0 / info.duration.as_seconds() / 1000.0;
    assert!(kbps < 1_500.0, "{kbps} kbit/s");
}

#[test]
fn audio_only_files() {
    for (name, encoder, codec) in [
        ("a.wav", "pcm_s16le", "pcm_s16le"),
        ("a.flac", "flac", "flac"),
        ("a.mp3", "libmp3lame", "mp3"),
        ("a.m4a", "aac", "aac"),
    ] {
        let path = out(name);
        write(&path, None, Some(audio(encoder, None)), 1, &[]);
        let info = probe(&path).unwrap();
        assert!(info.video.is_empty(), "{name}");
        assert_eq!(info.audio[0].codec, codec, "{name}");
        assert!(
            (info.duration.as_seconds() - 1.0).abs() < 0.1,
            "{name}: {:?}",
            info.duration
        );
    }
}

#[test]
fn aac_recordings_resample_device_rates_above_its_maximum() {
    // Windows lets a device mix at 176.4/192 kHz; AAC stops at 96 kHz.
    for (name, rate) in [("hi-rate-192.mkv", 192_000), ("hi-rate-176.mkv", 176_400)] {
        let path = out(name);
        let stream = ct_media::AudioStream {
            settings: AudioSettings {
                encoder: "aac".into(),
                sample_rate: rate,
                channels: 2,
                bitrate: Some(192_000),
            },
            title: None,
        };
        let mut writer = MediaWriter::create_recording(&path, &[], &[stream])
            .unwrap_or_else(|error| panic!("{rate} Hz recording cannot start: {error}"));
        // Odd block sizes, like device callbacks.
        let samples = tone(1.0, rate);
        for block in samples.chunks(2 * 441) {
            writer.write_audio(block).unwrap();
        }
        writer.finish().unwrap();
        let info = probe(&path).unwrap();
        assert_eq!(info.audio[0].sample_rate, 48_000, "{name}");
        let mut decoder = AudioDecoder::open(&path, None, 48_000, 2).unwrap();
        let mut decoded = Vec::new();
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            decoded.extend(chunk.samples);
        }
        let frames = decoded.len() / 2;
        // AAC adds at most one frame of padding beyond the written second.
        assert!(
            (48_000..=48_000 + 2048).contains(&frames),
            "{name}: {frames} frames"
        );
        let middle = &decoded[2 * 12_000..2 * 36_000];
        let rms = (middle.iter().map(|s| s * s).sum::<f32>() / middle.len() as f32).sqrt();
        assert!((rms - 0.25 / 2f32.sqrt()).abs() < 0.02, "{name}: rms {rms}");
    }
}

#[test]
fn wav_files_reserve_room_for_an_rf64_header() {
    let path = out("rf64-ready.wav");
    write(&path, None, Some(audio("pcm_s16le", None)), 1, &[]);
    let bytes = std::fs::read(&path).unwrap();
    // A file below 4 GiB stays ordinary RIFF; the reserved JUNK chunk is where the
    // muxer would put its ds64 sizes once the data outgrew 32 bits.
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[12..16], b"JUNK");
    assert_eq!(u32::from_le_bytes(bytes[16..20].try_into().unwrap()), 28);
    assert_eq!(
        u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize + 8,
        bytes.len()
    );
    let info = probe(&path).unwrap();
    assert_eq!(info.audio[0].codec, "pcm_s16le");
    assert!((info.duration.as_seconds() - 1.0).abs() < 0.01);
}

#[test]
fn odd_sizes_are_rounded_to_even() {
    let path = out("odd.mp4");
    let mut v = video("libx264", RateControl::Quality(23));
    v.width = 321;
    v.height = 241;
    write(&path, Some(v), None, 1, &[]);
    let info = probe(&path).unwrap();
    assert_eq!((info.video[0].width, info.video[0].height), (320, 240));
}

#[test]
fn encoder_availability() {
    assert!(ct_media::video_encoder_available("libx264"));
    assert!(ct_media::video_encoder_available("libsvtav1"));
    assert!(!ct_media::video_encoder_available("no_such_encoder"));
    // Hardware encoders depend on the machine; just make sure probing does not crash.
    for hw in ["h264_nvenc", "hevc_nvenc", "h264_amf", "h264_qsv"] {
        println!("{hw}: {}", ct_media::video_encoder_available(hw));
    }
}

#[test]
fn animated_gif() {
    let path = out("anim.gif");
    let mut writer = ct_media::GifWriter::create(&path, 160, 120, FrameRate::FPS_25).unwrap();
    for i in 0..25 {
        writer.write_frame(&frame(i * 8, 160, 120)).unwrap();
    }
    writer.finish().unwrap();
    let info = probe(&path).unwrap();
    assert_eq!(info.video[0].codec, "gif");
    assert_eq!((info.video[0].width, info.video[0].height), (160, 120));
    let mut dec = VideoDecoder::open(&path, None).unwrap();
    let mut count = 0;
    let mut first = None;
    while let Some(f) = dec.next_frame().unwrap() {
        first.get_or_insert(f.pixel(20, 60));
        count += 1;
    }
    assert!(count >= 20, "{count} frames");
    let [r, g, b, _] = first.unwrap();
    assert!(
        r > 180 && g < 80 && b < 80,
        "palette keeps red: {r} {g} {b}"
    );
}

#[test]
fn animated_gif_preserves_terminal_solid_color_and_all_ten_frame_clocks() {
    let path = out("terminal-solid-color.gif");
    let rate = FrameRate::new(10, 1);
    let mut writer = ct_media::GifWriter::create(&path, 32, 24, rate).unwrap();
    for index in 0..10 {
        let color = if index < 5 {
            [255, 0, 0, 255]
        } else {
            [0, 0, 255, 255]
        };
        writer.write_frame(&color.repeat(32 * 24)).unwrap();
    }
    writer.finish().unwrap();
    let info = probe(&path).unwrap();
    assert_eq!(info.video.len(), 1);
    assert!(info.audio.is_empty());
    assert_eq!(info.video[0].codec, "gif");
    assert_eq!((info.video[0].width, info.video[0].height), (32, 24));
    assert!(
        info.duration >= Time::from_millis(900) && info.duration <= Time::from_millis(1200),
        "ordinary one-second GIF duration: {:?}",
        info.duration
    );
    let mut decoder = VideoDecoder::open(&path, None).unwrap();
    let mut count = 0;
    while let Some(frame) = decoder.next_frame().unwrap() {
        assert!(count < 10, "unexpected extra GIF frame");
        assert_eq!((frame.width, frame.height), (32, 24));
        // Ten FPS has exact centisecond timestamps. This does not assert an
        // arbitrary-rate sub-centisecond or final-delay guarantee.
        assert_eq!(frame.pts, Time::from_millis(count * 100));
        let expected = if count < 5 {
            [255, 0, 0, 255]
        } else {
            [0, 0, 255, 255]
        };
        let (pixels, remainder) = frame.rgba.as_chunks::<4>();
        assert!(remainder.is_empty());
        assert_eq!(pixels.len(), 32 * 24);
        for pixel in pixels {
            assert!(
                pixel
                    .iter()
                    .zip(expected)
                    .all(|(actual, expected)| actual.abs_diff(expected) <= 2),
                "GIF frame{count} at {:?}: {pixel:?} expected {expected:?}",
                frame.pts
            );
        }
        count += 1;
    }
    assert_eq!(count, 10);
}

#[test]
fn multi_stream_recording_layout() {
    use ct_media::{AudioStream, InputFormat, VideoStream};
    let path = out("recording.mkv");
    let screen = VideoStream {
        settings: video("libx264", RateControl::Quality(20)),
        title: Some("Screen".into()),
        input: InputFormat::Bgra,
    };
    let mut camera_settings = video("libx264", RateControl::Quality(23));
    camera_settings.width = 160;
    camera_settings.height = 120;
    let camera = VideoStream {
        settings: camera_settings,
        title: Some("Camera".into()),
        input: InputFormat::Rgba,
    };
    let mic = AudioStream {
        settings: audio("aac", Some(128_000)),
        title: Some("Microphone".into()),
    };
    let system = AudioStream {
        settings: audio("aac", Some(128_000)),
        title: Some("System audio".into()),
    };
    let mut writer =
        MediaWriter::create_multi(&path, &[screen, camera], &[mic, system], &[]).unwrap();
    for i in 0..30 {
        // BGRA: red stored as B=20, G=20, R=230 -> the decoded left half must be red.
        let rgba = frame(i, 320, 240);
        let bgra: Vec<u8> = rgba
            .chunks(4)
            .flat_map(|p| [p[2], p[1], p[0], p[3]])
            .collect();
        writer.write_video_to(0, &bgra, 320, 240).unwrap();
        writer
            .write_video_to(1, &frame(i, 160, 120), 160, 120)
            .unwrap();
        writer.write_audio_to(0, &tone(1.0 / 30.0, 48_000)).unwrap();
        writer.write_audio_to(1, &vec![0.0; 3200]).unwrap();
    }
    writer.finish().unwrap();
    let info = probe(&path).unwrap();
    assert_eq!(info.video.len(), 2);
    assert_eq!(info.audio.len(), 2);
    assert_eq!(info.video[0].title.as_deref(), Some("Screen"));
    assert_eq!(info.video[1].title.as_deref(), Some("Camera"));
    assert_eq!(info.audio[0].title.as_deref(), Some("Microphone"));
    assert_eq!(info.audio[1].title.as_deref(), Some("System audio"));
    check_colors(&path, 10);
}

#[test]
fn animated_gif_keeps_nominal_final_delay_at_exact_centisecond_rates() {
    // Both sequences are exactly one second and every dwell is representable
    // in GIF's centisecond clock. Fractional/subcentisecond rates are not an
    // exactness promise: their existing native timestamp quantization remains.
    for (fps, frames, delay_cs) in [(10_u32, 10_i64, 10_i64), (25, 25, 4)] {
        let path = out(&format!("nominal-final-delay-{fps}fps.gif"));
        let rate = FrameRate::new(fps, 1);
        let mut writer = ct_media::GifWriter::create(&path, 32, 24, rate).unwrap();
        for index in 0..frames {
            writer.write_frame(&frame(index as u32, 32, 24)).unwrap();
        }
        writer.finish().unwrap();

        assert_eq!(probe(&path).unwrap().duration, Time::from_millis(1000));
        let mut input = ct_media::ffmpeg::format::input(&path).unwrap();
        assert_eq!(input.nb_streams(), 1);
        let time_base = input.stream(0).unwrap().time_base();
        assert_eq!((time_base.numerator(), time_base.denominator()), (1, 100));
        let mut packets = Vec::new();
        loop {
            let mut packet = ct_media::ffmpeg::Packet::empty();
            match packet.read(&mut input) {
                Ok(()) => {}
                Err(ct_media::ffmpeg::Error::Eof) => break,
                Err(error) => panic!("read generated GIF packet: {error}"),
            }
            assert_eq!(packet.stream(), 0);
            packets.push((packet.pts().unwrap(), packet.duration()));
        }
        assert_eq!(packets.len(), frames as usize, "{fps}fps frame count");
        for (index, (pts, duration)) in packets.iter().copied().enumerate() {
            assert_eq!(pts, index as i64 * delay_cs, "{fps}fps PTS{index}");
            assert_eq!(duration, delay_cs, "{fps}fps dwell{index}");
        }
        let (last_pts, last_dwell) = *packets.last().unwrap();
        assert_eq!(last_pts + last_dwell, 100, "nominal one-second sequence");
        assert_eq!(last_dwell, delay_cs, "final frame retains its full dwell");

        let mut decoder = VideoDecoder::open(&path, None).unwrap();
        let mut decoded = Vec::new();
        while let Some(frame) = decoder.next_frame().unwrap() {
            decoded.push(frame.pts);
        }
        assert_eq!(
            decoded.len(),
            frames as usize,
            "no padding or dropped frame"
        );
        for (index, pts) in decoded.into_iter().enumerate() {
            assert_eq!(pts, rate.time_of_frame(index as i64));
        }
    }
}
