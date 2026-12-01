use std::{cell::Cell, collections::VecDeque, ops::Range};

use ct_media::{
    AudioChunk, AudioDecodeFailure, AudioTimingError, AudioTimingEvidence, AudioTimingPrecision,
    MediaError,
};
use ct_model::Time;

use super::source::{Reader, crop_frames, quantize, read_complete};
use super::*;

#[path = "fixtures.rs"]
mod fixtures;

#[path = "tests/long_crop.rs"]
mod long_crop;
#[path = "tests/long_limit.rs"]
mod long_limit;
#[path = "tests/request_limit.rs"]
mod request_limit;
use fixtures::Fixture;

const A: [i16; 9] = [i16::MIN, -16_384, -8_192, -1, 0, 1, 8_192, 16_384, i16::MAX];
const B: [i16; 9] = [24_576, -24_576, 1_234, -2_345, 30_000, -30_000, 7, -11, 0];
const FULL: Time = Time(180_765_900); // Exactly 4099 / 16000 seconds.

fn literal(pattern: &[i16], range: Range<usize>) -> Vec<i16> {
    range.map(|index| pattern[index % pattern.len()]).collect()
}

fn timing(origin: i64, frames: u64) -> AudioTimingEvidence {
    AudioTimingEvidence {
        origin: Time(origin),
        end: Time(origin + frames as i64 * 44_100),
        output_frames: frames,
        precision: AudioTimingPrecision::Exact,
        mono_stereo_only: true,
    }
}

fn standard_audio() -> PreparedAudio {
    PreparedAudio {
        pcm16: vec![0; 96_000],
        origin: Time(1_411_200_000),
        frames: 96_000,
        source_timing: timing(0, 160_000),
        source_frames: 32_000..128_000,
        requested_crop: Time(1_411_200_000)..Time(5_644_800_000),
    }
}

fn standard_clock() -> ClipClock {
    ClipClock {
        start: Time(3_528_000_000),
        source_in: Time(1_411_200_000),
        duration: Time(2_116_800_000),
        speed_ppm: 2_000_000,
    }
}

fn segment(start_sample: i64, end_sample: i64, text: &str) -> RawSegment {
    RawSegment {
        start_sample,
        end_sample,
        text: text.into(),
    }
}

#[test]
fn native_complete_eof_then_ceil_ceil_crop_matches_literal_samples() {
    let fixture = Fixture::new();
    let file = fixture.path("mono-a.wav");
    let result = read_audio(&file, 0, Time(837_901)..Time(1_543_501), &|| false).unwrap();
    assert_eq!(result.pcm16, literal(&A, 20..36));
    assert_eq!(result.origin, Time(882_000));
    assert_eq!(result.frames, 16);
    assert_eq!(result.source_frames, 20..36);
    assert_eq!(
        result.source_timing.output_frames, 4_099,
        "short crop still reads all source frames"
    );
    assert_eq!(result.source_timing.end, FULL);
    let complete = read_audio(&file, 0, Time::ZERO..FULL, &|| false).unwrap();
    assert_eq!(complete.pcm16, literal(&A, 0..4_099));
    assert!(matches!(
        read_audio(&file, 99, Time::ZERO..FULL, &|| false),
        Err(Error::Media(MediaError::BadStream(99)))
    ));
}

#[test]
fn native_global_stream_index_and_declared_start_are_independent_axes() {
    let fixture = Fixture::new();
    fixture.selection_and_origin();
    let selected = fixture.path("selected-stream.mkv");
    let info = ct_media::probe(&selected).unwrap();
    assert_eq!(info.video[0].index, 0);
    assert_eq!(
        info.audio.iter().map(|a| a.index).collect::<Vec<_>>(),
        vec![1, 2]
    );
    let second = read_audio(&selected, 2, Time::ZERO..FULL, &|| false).unwrap();
    let first = read_audio(&selected, 1, Time::ZERO..FULL, &|| false).unwrap();
    assert_eq!(second.pcm16, literal(&B, 0..4_099));
    assert_eq!(first.pcm16, literal(&A, 0..4_099));
    assert_ne!(
        second.pcm16, first.pcm16,
        "filtered ordinal 1 must not masquerade as GLOBAL 2"
    );
    assert!(matches!(
        read_audio(&selected, 0, Time::ZERO..FULL, &|| false),
        Err(Error::Media(MediaError::BadStream(0)))
    ));
    // Fixture verifies actual ffprobe stream.start_pts=125/time_base=1/1000.
    // This is a separate source fixture, not a common-origin/mixed-stream witness.
    let nonzero = read_audio(
        &fixture.path("origin-125ms.mka"),
        0,
        Time::ZERO..FULL,
        &|| false,
    )
    .unwrap();
    assert_eq!(nonzero.pcm16, literal(&B, 0..4_099));
    assert_eq!(
        nonzero.origin,
        Time::ZERO,
        "selected-stream start is subtracted once"
    );
    assert_eq!(nonzero.source_timing.origin, Time::ZERO);
}

#[test]
fn native_short_crop_does_not_hide_late_gap_or_overlong_source() {
    let fixture = Fixture::new();
    fixture.gap_and_cap();
    let short = Time::ZERO..Time(705_600);
    assert!(matches!(
        read_audio(&fixture.path("late-gap.mka"), 0, short.clone(), &|| false),
        Err(Error::Media(MediaError::AudioIntegrity(
            AudioDecodeFailure::Timing(AudioTimingError::TimestampMismatch { .. })
        )))
    ));
    assert!(matches!(
        read_audio(&fixture.path("over-limit.wav"), 0, short, &|| false),
        Err(Error::FrameLimit)
    ));
    assert!(matches!(
        read_audio(&fixture.path("mono-a.wav"), 0, Time::ZERO..FULL, &|| true),
        Err(Error::Cancelled)
    ));
}

struct Scripted {
    chunks: VecDeque<Result<Option<AudioChunk>, Error>>,
    evidence: Option<AudioTimingEvidence>,
}
impl Reader for Scripted {
    fn next(&mut self, _cancelled: &dyn Fn() -> bool) -> Result<Option<AudioChunk>, Error> {
        self.chunks.pop_front().unwrap_or(Ok(None))
    }
    fn evidence(&self) -> Option<AudioTimingEvidence> {
        self.evidence
    }
}
fn chunk(pts: i64, samples: Vec<f32>) -> Result<Option<AudioChunk>, Error> {
    Ok(Some(AudioChunk {
        pts: Time(pts),
        samples,
    }))
}

#[test]
fn private_prefix_never_becomes_prepared_audio_before_complete_admission() {
    let crop = Time::ZERO..Time(44_100);
    for tail in [
        Err(Error::Media(MediaError::Unsupported(
            "injected late decoder refusal".into(),
        ))),
        chunk(882_001, vec![0.0]),
        chunk(882_000, vec![f32::NAN]),
    ] {
        let mut reader = Scripted {
            chunks: VecDeque::from([chunk(0, vec![0.0; 20]), tail]),
            evidence: Some(timing(0, 20)),
        };
        assert!(
            read_complete(&mut reader, crop.clone(), &|| false).is_err(),
            "a complete requested crop is only a prefix until source EOF"
        );
    }
    let mut not_eof = Scripted {
        chunks: VecDeque::from([chunk(0, vec![0.0; 20]), Ok(None), chunk(882_000, vec![0.0])]),
        evidence: Some(timing(0, 20)),
    };
    assert!(matches!(
        read_complete(&mut not_eof, crop.clone(), &|| false),
        Err(Error::CoverageMismatch)
    ));
    let mut mismatch = Scripted {
        chunks: VecDeque::from([chunk(0, vec![0.0; 20])]),
        evidence: Some(timing(0, 21)),
    };
    assert!(matches!(
        read_complete(&mut mismatch, crop.clone(), &|| false),
        Err(Error::CoverageMismatch)
    ));
    let mut layout = timing(0, 20);
    layout.mono_stereo_only = false;
    let mut reader = Scripted {
        chunks: VecDeque::from([chunk(0, vec![0.0; 20])]),
        evidence: Some(layout),
    };
    assert!(matches!(
        read_complete(&mut reader, crop, &|| false),
        Err(Error::UnsupportedChannelLayout)
    ));
}

#[test]
fn cancellation_after_complete_source_still_refuses_publication() {
    struct CancelAtEof<'a> {
        first: bool,
        cancelled: &'a Cell<bool>,
    }
    impl Reader for CancelAtEof<'_> {
        fn next(&mut self, _cancelled: &dyn Fn() -> bool) -> Result<Option<AudioChunk>, Error> {
            if self.first {
                self.first = false;
                chunk(0, vec![0.0; 20])
            } else {
                self.cancelled.set(true);
                Ok(None)
            }
        }
        fn evidence(&self) -> Option<AudioTimingEvidence> {
            Some(timing(0, 20))
        }
    }
    let cancelled = Cell::new(false);
    let mut reader = CancelAtEof {
        first: true,
        cancelled: &cancelled,
    };
    assert!(matches!(
        read_complete(&mut reader, Time::ZERO..Time(44_100), &|| cancelled.get()),
        Err(Error::Cancelled)
    ));
}

#[test]
fn scalar_crop_quantizer_and_extreme_clock_oracles_are_literal() {
    let t = timing(-44_100, 50);
    assert_eq!(crop_frames(&t, &(Time::ZERO..Time(44_101))).unwrap(), 1..3);
    assert!(matches!(
        crop_frames(&t, &(Time(1)..Time(44_100))),
        Err(Error::EmptyCrop)
    ));
    assert_eq!(
        crop_frames(&t, &(Time(-100_000)..Time(44_100))).unwrap(),
        0..2
    );
    assert!(matches!(
        crop_frames(&t, &(Time(44_100)..Time(44_100))),
        Err(Error::InvalidCrop)
    ));
    assert!(matches!(
        crop_frames(&t, &(Time(9_000_000)..Time(10_000_000))),
        Err(Error::EmptyCrop)
    ));
}

#[test]
fn quantization_is_finite_ties_away_with_explicit_clamping() {
    for (value, expected) in [
        (0.0, 0),
        (-0.0, 0),
        (1.0 / 65_536.0, 1),
        (-1.0 / 65_536.0, -1),
        (1.0, 32_767),
        (-1.0, -32_768),
        (2.0, 32_767),
        (-2.0, -32_768),
    ] {
        assert_eq!(quantize(value).unwrap(), expected);
    }
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(matches!(quantize(value), Err(Error::NonfiniteSample)));
    }
    assert_eq!(frame_time(Time(i64::MAX - 44_100), 1).unwrap(), Time::MAX);
    assert!(matches!(
        frame_time(Time(i64::MAX - 44_100), 2),
        Err(Error::TimeOverflow)
    ));
    assert!(matches!(
        frame_time(Time::ZERO, u64::MAX),
        Err(Error::TimeOverflow)
    ));
}

#[test]
fn exact_trim_speed_local_clock_and_overlapping_text_are_preserved() {
    let audio = standard_audio();
    let input = vec![
        segment(16_000, 48_000, "  First\nline <&>  "),
        segment(32_000, 64_000, "overlap"),
    ];
    let cues = admit_segments(&input, &audio, standard_clock()).unwrap();
    assert_eq!(
        cues,
        vec![
            Cue {
                start: Time(3_880_800_000),
                end: Time(4_586_400_000),
                text: input[0].text.clone()
            },
            Cue {
                start: Time(4_233_600_000),
                end: Time(4_939_200_000),
                text: input[1].text.clone()
            },
        ]
    );
    let restored_vad = admit_segments(
        &[segment(161, 321, "non-10ms VAD boundary")],
        &audio,
        standard_clock(),
    )
    .unwrap();
    assert_eq!(
        (restored_vad[0].start, restored_vad[0].end),
        (Time(3_531_550_050), Time(3_535_078_050)),
        "retain exact sample endpoints, no 160-sample rerounding"
    );
    // Only the owning local composition's start/speed is used; ancestor mapping
    // belongs to the existing canonical caption resolver, not this source adapter.
    let slow = ClipClock {
        start: Time(7_056_000_000),
        source_in: Time(1_411_200_000),
        duration: Time(8_467_200_000),
        speed_ppm: 500_000,
    };
    let slow_cues = admit_segments(&input[..1], &audio, slow).unwrap();
    assert_eq!(
        (slow_cues[0].start, slow_cues[0].end),
        (Time(8_467_200_000), Time(11_289_600_000))
    );
    assert!(
        admit_segments(&[], &audio, standard_clock())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn partial_sample_crop_maps_origin_once_and_clips_exact_occurrence_end() {
    let audio = PreparedAudio {
        pcm16: vec![0; 16],
        origin: Time(882_000),
        frames: 16,
        source_timing: timing(0, 100),
        source_frames: 20..36,
        requested_crop: Time(837_901)..Time(1_543_501),
    };
    let clock = ClipClock {
        start: Time(3_528_000_000),
        source_in: Time(837_901),
        duration: Time(705_600),
        speed_ppm: 1_000_000,
    };
    let cue = admit_segments(&[segment(0, 16, "last sample cell")], &audio, clock)
        .unwrap()
        .remove(0);
    assert_eq!(
        (cue.start, cue.end),
        (Time(3_528_044_099), Time(3_528_705_600))
    );
    assert!(
        cue.end.ticks() - cue.start.ticks() < 705_600,
        "mapper does not widen to CaptionTrack::add's 1ms minimum"
    );
    let clock = ClipClock {
        start: Time::ZERO,
        source_in: Time(837_901),
        duration: Time(2_116_803),
        speed_ppm: 333_333,
    };
    // floor(2_116_803 * 333333 / 1e6) = 705600: same exact source crop.
    let cue = admit_segments(&[segment(0, 1, "fractional speed")], &audio, clock)
        .unwrap()
        .remove(0);
    // Independent literal ceil inverse of deltas 44099 and 88199.
    assert_eq!((cue.start, cue.end), (Time(132_298), Time(264_598)));
}

#[test]
fn segment_refusals_are_all_or_none_without_heuristic_repairs() {
    let audio = standard_audio();
    for invalid in [
        segment(-1, 1, "negative"),
        segment(1, 1, "point"),
        segment(2, 1, "reverse"),
        segment(0, 96_001, "beyond upload"),
        segment(0, i64::MAX, "overflow"),
        segment(0, 1, " \n\t"),
    ] {
        assert!(matches!(
            admit_segments(
                &[segment(0, 1, "valid prefix"), invalid],
                &audio,
                standard_clock()
            ),
            Err(Error::InvalidSegment(1))
        ));
    }
    assert!(matches!(
        admit_segments(&vec![segment(0, 1, "x"); 4_097], &audio, standard_clock()),
        Err(Error::SegmentLimit)
    ));
    assert!(matches!(
        admit_segments(
            &[segment(0, 1, &"x".repeat(65_537))],
            &audio,
            standard_clock()
        ),
        Err(Error::TextLimit)
    ));
    assert!(matches!(
        admit_segments(
            &vec![segment(0, 1, &"x".repeat(65_536)); 17],
            &audio,
            standard_clock()
        ),
        Err(Error::TextLimit)
    ));
    let mut wrong_clock = standard_clock();
    wrong_clock.source_in = Time(wrong_clock.source_in.ticks() + 1);
    assert!(matches!(
        admit_segments(&[], &audio, wrong_clock),
        Err(Error::CoverageMismatch)
    ));
    wrong_clock = standard_clock();
    wrong_clock.speed_ppm = 0;
    assert!(matches!(
        admit_segments(&[], &audio, wrong_clock),
        Err(Error::InvalidClipClock)
    ));
}

#[test]
fn legal_terminal_clip_end_is_exact_and_impossible_own_end_refuses() {
    let audio = PreparedAudio {
        pcm16: vec![0; 2],
        origin: Time::ZERO,
        frames: 2,
        source_timing: timing(0, 2),
        source_frames: 0..2,
        requested_crop: Time::ZERO..Time(88_200),
    };
    let clock = ClipClock {
        start: Time(i64::MAX - 88_200),
        source_in: Time::ZERO,
        duration: Time(88_200),
        speed_ppm: 1_000_000,
    };
    let cue = admit_segments(&[segment(0, 2, "terminal")], &audio, clock)
        .unwrap()
        .remove(0);
    assert_eq!((cue.start, cue.end), (Time(i64::MAX - 88_200), Time::MAX));
    let impossible = ClipClock {
        start: Time(i64::MAX - 88_199),
        ..clock
    };
    assert!(matches!(
        admit_segments(&[], &audio, impossible),
        Err(Error::TimeOverflow)
    ));
}
