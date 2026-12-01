//! Conversion segments preserve their input boundary and actual output count.

use super::*;

fn prepared(rate: u32, channels: u16, frames: usize, pts: Time, value: f32) -> Prepared {
    crate::init();
    let mut audio = frame::Audio::new(
        Sample::F32(SampleType::Packed),
        frames,
        ChannelLayout::default(i32::from(channels)),
    );
    audio.set_rate(rate);
    for bytes in audio.data_mut(0)[..frames * usize::from(channels) * 4]
        .as_chunks_mut::<4>()
        .0
    {
        bytes.copy_from_slice(&value.to_ne_bytes());
    }
    Prepared { frame: audio, pts }
}

#[test]
fn a_negative_half_sample_origin_remains_continuous_across_zero() {
    let rate = 48_000;
    let first = prepared(
        rate,
        2,
        1,
        Time::from_rational(-1, 1, 2 * i64::from(rate)),
        0.125,
    );
    let next = prepared(
        rate,
        2,
        1,
        Time::from_rational(1, 1, 2 * i64::from(rate)),
        0.25,
    );
    let mut converter = Resampler::new(&first, rate, 2).unwrap();
    let output = converter.run(&first).unwrap().unwrap();
    assert_eq!(output.pts, first.pts);
    assert_eq!(output.end, next.pts);
    assert_eq!(converter.input_end().unwrap(), next.pts);
    assert!(
        converter.continues(&next).unwrap(),
        "one input sample cannot create a new segment"
    );
    let output = converter.run(&next).unwrap().unwrap();
    assert_eq!(output.pts, next.pts);
    assert_eq!(output.frame.samples(), 1);
}

#[test]
fn an_unknown_quantized_origin_keeps_real_single_sample_discontinuities() {
    // Source sample 6 at 44100 Hz is rounded to PTS 7 on a 48000-Hz clock.
    // With no preceding exact segment this origin cannot be inferred instead.
    let first = prepared(44_100, 2, 1024, Time::from_samples(7, 48_000), 0.125);
    let mut converter = Resampler::new(&first, 48_000, 2).unwrap();
    converter.run(&first).unwrap();
    for (timestamp, continuous) in [(1120, false), (1121, true), (1122, false)] {
        let next = prepared(44_100, 2, 127, Time::from_samples(timestamp, 48_000), 0.25);
        assert_eq!(
            converter.continues(&next).unwrap(),
            continuous,
            "PTS {timestamp}"
        );
    }
}

#[test]
fn input_end_includes_delayed_samples_and_complete_drain_advances_only_output() {
    let input = prepared(44_100, 2, 441, Time::ZERO, 0.125);
    let mut converter = Resampler::new(&input, 48_000, 2).unwrap();
    let first = converter.run(&input).unwrap().unwrap();
    let input_end = Time::from_millis(10);
    assert_eq!(converter.input_end().unwrap(), input_end);
    assert!(
        first.end < input_end,
        "the resampler retains a real filter tail"
    );
    let mut frames = first.frame.samples();
    let mut end = first.end;
    let mut drained = false;
    for _ in 0..4 {
        let Some(output) = converter.flush().unwrap() else {
            drained = true;
            break;
        };
        assert_eq!(output.pts, end);
        frames += output.frame.samples();
        end = output.end;
        assert_eq!(end, Time::from_samples(frames as i64, 48_000));
        assert_eq!(
            converter.input_end().unwrap(),
            input_end,
            "flush does not accept new input"
        );
    }
    assert!(drained);
    assert_eq!(frames, 480);
    assert_eq!(end, input_end);
    assert!(converter.flush().unwrap().is_none());
}

#[test]
fn invalid_rates_channels_and_unrepresentable_clock_offsets_are_errors() {
    for (input, output, channels) in [
        (0, 48_000, 2),
        (u32::MAX, 48_000, 2),
        (48_000, 0, 2),
        (48_000, u32::MAX, 2),
        (48_000, 48_000, 0),
    ] {
        let mut frame = prepared(48_000, 2, 1, Time::ZERO, 0.125);
        frame.frame.set_rate(input);
        assert!(Resampler::new(&frame, output, channels).is_err());
    }
    assert!(offset(Time::from_ticks(i64::MAX), 1, 48_000).is_err());
    assert!(offset(Time::ZERO, i64::MAX, 1).is_err());
    assert!(nearest_sample(Time::from_ticks(i64::MAX), u32::MAX).is_err());
}

#[path = "tests/key_change.rs"]
mod key_change;
