//! Container-clock checks independent of the decoders' stream-origin normalization.

use std::path::Path;

use ct_media::ffmpeg;
use ct_model::{Time, media::stream_title};

use super::fixtures::{AUDIO_RATE, REC_SECONDS, VIDEO_NUM, slots, slots_count};

fn video_slots(role: usize) -> impl Iterator<Item = u64> {
    let last = slots_count(role) - 1;
    let held = slots(role).last().unwrap() < last;
    // Sparse packets retain their source slots. Finishing the camera emits one
    // final held picture, not copies of every missing slot or a picture at stop.
    slots(role).chain(held.then_some(last))
}

fn close(actual: Time, expected: Time, stream: usize, context: &str) {
    assert!(
        (actual - expected).abs() <= Time::from_millis(1),
        "raw stream {stream} {context}: {actual:?} != {expected:?}"
    );
}

pub(super) fn verify(path: &Path) {
    ct_media::init();
    let mut input = ffmpeg::format::input(path).unwrap();
    assert_eq!(input.nb_streams(), 4);
    let titles = [
        stream_title::SCREEN,
        stream_title::WEBCAM,
        stream_title::MICROPHONE,
        stream_title::SYSTEM_AUDIO,
    ];
    for (index, title) in titles.iter().enumerate() {
        let stream = input.stream(index).unwrap();
        assert_eq!(stream.metadata().get("title"), Some(*title));
        assert_eq!(
            stream.parameters().id().name(),
            if index < 2 { "ffv1" } else { "pcm_f32le" }
        );
        // An absent declaration is allowed; a declaration must not hide an offset.
        let origin = stream.start_time();
        if origin != ffmpeg::ffi::AV_NOPTS_VALUE {
            assert_eq!(origin, 0, "raw stream {index} declared origin");
        }
    }

    let mut expected_video = [video_slots(0), video_slots(1)];
    let mut first = [None; 4];
    let mut last = [None; 4];
    let mut packet_count = [0_u64; 4];
    let mut audio_samples = [0_u64; 2];
    let mut audio_end = [Time::ZERO; 2];
    loop {
        // Keep one packet only, and fail on corruption/I/O errors rather than
        // allowing PacketIter to skip a damaged packet or conceal a terminal error.
        let mut packet = ffmpeg::Packet::empty();
        match packet.read(&mut input) {
            Ok(()) => {}
            Err(ffmpeg::Error::Eof) => break,
            Err(error) => panic!("raw packet demux failed: {error}"),
        }
        let index = packet.stream();
        assert!(index < 4, "unexpected container stream {index}");
        let stream = input.stream(index).unwrap();
        let base = stream.time_base();
        assert!(base.numerator() > 0 && base.denominator() > 0);
        let to_time = |value| {
            Time::from_rational(
                value,
                i64::from(base.numerator()),
                i64::from(base.denominator()),
            )
        };
        assert!(to_time(1) <= Time::from_millis(1));
        let pts = to_time(packet.pts().expect("generated packet must have a PTS"));
        if first[index].is_none() {
            assert_eq!(pts, Time::ZERO, "raw stream {index} first packet origin");
            first[index] = Some(pts);
        }
        assert!(
            last[index].is_none_or(|previous| pts > previous),
            "raw stream {index} must have increasing packet PTS"
        );
        last[index] = Some(pts);
        packet_count[index] += 1;

        if index < 2 {
            let slot = expected_video[index]
                .next()
                .expect("unexpected video packet");
            let expected = Time::from_rational(slot as i64, 1001, VIDEO_NUM[index] as i64);
            close(pts, expected, index, "video slot");
        } else {
            let role = index - 2;
            // PCM f32 stereo has no encoder delay or padding. Payload length is
            // an independent sample count, not the decoder's adjusted timestamp.
            assert!(packet.size().is_multiple_of(8));
            let frames = (packet.size() / 8) as u64;
            assert!((1..=1024).contains(&frames));
            close(
                pts,
                Time::from_samples(audio_samples[role] as i64, AUDIO_RATE[role]),
                index,
                "PCM packet start",
            );
            audio_samples[role] += frames;
            audio_end[role] = pts + Time::from_samples(frames as i64, AUDIO_RATE[role]);
        }
    }

    assert_eq!(first, [Some(Time::ZERO); 4]);
    let stop = Time::from_seconds(REC_SECONDS as f64);
    for role in 0..2 {
        assert!(
            expected_video[role].next().is_none(),
            "missing video packet"
        );
        assert_eq!(packet_count[role], video_slots(role).count() as u64);
        let slot = slots_count(role) - 1;
        let frame_start = Time::from_rational(slot as i64, 1001, VIDEO_NUM[role] as i64);
        let frame_end = Time::from_rational((slot + 1) as i64, 1001, VIDEO_NUM[role] as i64);
        assert!(frame_start < stop && stop <= frame_end);
        close(
            last[role].unwrap(),
            frame_start,
            role,
            "final held video slot",
        );
        assert_eq!(
            audio_samples[role],
            REC_SECONDS * u64::from(AUDIO_RATE[role])
        );
        close(audio_end[role], stop, role + 2, "absolute PCM endpoint");
        assert_eq!(packet_count[role + 2], audio_samples[role].div_ceil(1024));
    }
}
