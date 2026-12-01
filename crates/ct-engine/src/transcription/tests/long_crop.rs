//! Literal bounded-crop diagnostics through the installed source-reader seam.
//! These synthetic readers do not establish native decoder or worker behavior.
use std::{cell::Cell, ops::Range, rc::Rc};

use ct_media::{AudioChunk, AudioTimingEvidence, AudioTimingPrecision, MediaError};
use ct_model::Time;

use super::super::source::{Reader, read_complete};
use super::super::{ClipClock, Cue, Error, PreparedAudio, RawSegment, admit_segments};

#[path = "long_crop_allocation.rs"]
mod allocation;

const PATTERN: [i16; 9] = [-32_768, -16_384, -8_192, -1, 0, 1, 8_192, 16_384, 32_767];
const ORIGIN: Time = Time(88_200_000);

fn expected_samples(range: Range<u64>) -> Vec<i16> {
    range
        .map(|index| PATTERN[index as usize % PATTERN.len()])
        .collect()
}

fn evidence(origin: Time, frames: u64) -> AudioTimingEvidence {
    AudioTimingEvidence {
        origin,
        end: Time(origin.ticks() + i64::try_from(frames).unwrap() * 44_100),
        output_frames: frames,
        precision: AudioTimingPrecision::Exact,
        mono_stereo_only: true,
    }
}

#[derive(Clone, Copy, Debug, Default)]
enum EvidenceFault {
    #[default]
    None,
    Missing,
    FrameCount,
    Origin,
    End,
    Layout,
}

#[derive(Clone, Copy, Debug, Default)]
enum AfterEof {
    #[default]
    Stable,
    ExtraChunk,
    Error,
}

/// Chunks are generated lazily, so a long test does not itself preallocate the
/// complete source. The final seven frames stand for distinct drain output.
struct Synthetic {
    origin: Time,
    total: u64,
    emitted: u64,
    calls: usize,
    eof_calls: usize,
    evidence_calls: Cell<usize>,
    drain_seen: bool,
    bad_sample: Option<(u64, f32)>,
    shifted_pts: Option<(u64, i64)>,
    error_at: Option<u64>,
    empty_at: Option<u64>,
    evidence_fault: EvidenceFault,
    after_eof: AfterEof,
    cancelled: Rc<Cell<bool>>,
    cancel_at: Option<u64>,
    cancel_at_eof: bool,
}

impl Synthetic {
    fn new(origin: Time, total: u64) -> Self {
        assert!(total >= 7);
        Self {
            origin,
            total,
            emitted: 0,
            calls: 0,
            eof_calls: 0,
            evidence_calls: Cell::new(0),
            drain_seen: false,
            bad_sample: None,
            shifted_pts: None,
            error_at: None,
            empty_at: None,
            evidence_fault: EvidenceFault::None,
            after_eof: AfterEof::Stable,
            cancelled: Rc::new(Cell::new(false)),
            cancel_at: None,
            cancel_at_eof: false,
        }
    }

    fn read(&mut self, crop: Range<Time>) -> Result<PreparedAudio, Error> {
        let cancelled = self.cancelled.clone();
        read_complete(self, crop, &|| cancelled.get())
    }

    fn assert_complete(&self) {
        assert_eq!(self.emitted, self.total, "full source, including drain");
        assert!(self.drain_seen, "the distinct final drain chunk was read");
        assert_eq!(self.eof_calls, 2, "EOF and a separate stable EOF call");
        assert_eq!(self.evidence_calls.get(), 1, "final source evidence read");
    }
}

impl Reader for Synthetic {
    fn next(&mut self, _cancelled: &dyn Fn() -> bool) -> Result<Option<AudioChunk>, Error> {
        self.calls += 1;
        if self.error_at == Some(self.emitted) {
            return Err(Error::Media(MediaError::Unsupported(
                "owned synthetic late source error".into(),
            )));
        }
        if self.emitted == self.total {
            self.eof_calls += 1;
            if self.cancel_at_eof {
                self.cancelled.set(true);
            }
            if self.eof_calls == 2 {
                match self.after_eof {
                    AfterEof::Stable => {}
                    AfterEof::ExtraChunk => {
                        return Ok(Some(AudioChunk {
                            pts: evidence(self.origin, self.total).end,
                            samples: allocation::fixture_input(|| vec![0.0]),
                        }));
                    }
                    AfterEof::Error => {
                        return Err(Error::Media(MediaError::Unsupported(
                            "owned synthetic stable EOF error".into(),
                        )));
                    }
                }
            }
            return Ok(None);
        }
        let begin = self.emitted;
        if self.cancel_at == Some(begin) {
            self.cancelled.set(true);
        }
        let mut pts = self.origin.ticks() + i64::try_from(begin).unwrap() * 44_100;
        if let Some((at, delta)) = self.shifted_pts
            && begin == at
        {
            pts += delta;
        }
        if self.empty_at == Some(begin) {
            return Ok(Some(AudioChunk {
                pts: Time(pts),
                samples: Vec::new(),
            }));
        }
        let remaining = if begin < self.total - 7 {
            self.total - 7 - begin
        } else {
            self.drain_seen = true;
            7
        };
        let end = begin + remaining.min(16_000);
        // Exclusion surrounds only this test input allocation. The actual
        // read_complete call, PTS checks, sample scan and retention stay measured.
        let samples = allocation::fixture_input(|| {
            (begin..end)
                .map(|index| {
                    if let Some((at, value)) = self.bad_sample
                        && at == index
                    {
                        return value;
                    }
                    f32::from(PATTERN[index as usize % PATTERN.len()]) / 32_768.0
                })
                .collect()
        });
        self.emitted = end;
        Ok(Some(AudioChunk {
            pts: Time(pts),
            samples,
        }))
    }

    fn evidence(&self) -> Option<AudioTimingEvidence> {
        self.evidence_calls.set(self.evidence_calls.get() + 1);
        if self.emitted != self.total || self.eof_calls < 2 {
            return None;
        }
        let mut value = evidence(self.origin, self.total);
        match self.evidence_fault {
            EvidenceFault::None => {}
            EvidenceFault::Missing => return None,
            EvidenceFault::FrameCount => value.output_frames += 1,
            EvidenceFault::Origin => value.origin = Time(value.origin.ticks() + 1),
            EvidenceFault::End => value.end = Time(value.end.ticks() + 1),
            EvidenceFault::Layout => value.mono_stereo_only = false,
        }
        Some(value)
    }
}

#[test]
fn long_crop_nonzero_origin_ceil_ceil_and_inverse_speed_are_literal() {
    let mut reader = Synthetic::new(ORIGIN, 2_880_000);
    let crop = Time(84_760_200_001)..Time(105_928_200_001);
    let audio = reader
        .read(crop.clone())
        .expect("30s crop in complete 180s source");
    reader.assert_complete();
    assert_eq!(audio.source_timing.origin, Time(88_200_000));
    assert_eq!(audio.source_timing.end, Time(127_096_200_000));
    assert_eq!(audio.source_timing.output_frames, 2_880_000);
    assert_eq!(audio.source_timing.precision, AudioTimingPrecision::Exact);
    assert!(audio.source_timing.mono_stereo_only);
    assert_eq!(audio.source_frames, 1_920_001..2_400_001);
    assert_eq!(audio.origin, Time(84_760_244_100));
    assert_eq!(audio.frames, 480_000);
    assert_eq!(audio.requested_crop, crop);
    assert_eq!(audio.pcm16, expected_samples(1_920_001..2_400_001));
    let cues = admit_segments(
        &[RawSegment {
            start_sample: 16_000,
            end_sample: 32_000,
            text: "  exact late-source text\n<&>  ".into(),
        }],
        &audio,
        ClipClock {
            start: Time(3_528_000_000),
            source_in: Time(84_760_200_001),
            duration: Time(10_584_000_000),
            speed_ppm: 2_000_000,
        },
    )
    .unwrap();
    assert_eq!(
        cues,
        [Cue {
            start: Time(3_880_822_050),
            end: Time(4_233_622_050),
            text: "  exact late-source text\n<&>  ".into(),
        }]
    );
}

#[test]
fn original_sixty_second_source_keeps_literal_end_crop_and_drain() {
    let mut reader = Synthetic::new(Time::ZERO, 960_000);
    let audio = reader
        .read(Time(41_630_400_000)..Time(42_336_000_000))
        .unwrap();
    reader.assert_complete();
    assert_eq!(audio.source_frames, 944_000..960_000);
    assert_eq!(audio.origin, Time(41_630_400_000));
    assert_eq!(audio.frames, 16_000);
    assert_eq!(audio.pcm16, expected_samples(944_000..960_000));
    assert_eq!(audio.source_timing.output_frames, 960_000);
    assert_eq!(audio.source_timing.end, Time(42_336_000_000));
    audio.validate().unwrap();
}

#[test]
fn complete_source_exact_ten_minutes_accepts_only_requested_end_crop() {
    let mut reader = Synthetic::new(Time::ZERO, 9_600_000);
    let audio = reader
        .read(Time(422_654_400_000)..Time(423_360_000_000))
        .unwrap();
    reader.assert_complete();
    assert_eq!(audio.source_timing.output_frames, 9_600_000);
    assert_eq!(audio.source_timing.end, Time(423_360_000_000));
    assert_eq!(audio.source_frames, 9_584_000..9_600_000);
    assert_eq!(audio.origin, Time(422_654_400_000));
    assert_eq!(audio.frames, 16_000);
    assert_eq!(audio.pcm16, expected_samples(9_584_000..9_600_000));
    audio.validate().unwrap();
}

#[test]
fn complete_source_one_frame_over_ten_minutes_refuses_tiny_crop() {
    let mut reader = Synthetic::new(Time::ZERO, 9_600_001);
    assert!(matches!(
        reader.read(Time::ZERO..Time(705_600_000)),
        Err(Error::FrameLimit)
    ));
    assert_eq!(reader.evidence_calls.get(), 0);
}

#[test]
fn retained_request_exact_sixty_seconds_accepts_complete_longer_source() {
    let mut reader = Synthetic::new(Time::ZERO, 1_920_000);
    let audio = reader.read(Time::ZERO..Time(42_336_000_000)).unwrap();
    reader.assert_complete();
    assert_eq!(audio.frames, 960_000);
    assert_eq!(audio.source_frames, 0..960_000);
    assert_eq!(audio.pcm16, expected_samples(0..960_000));
    assert_eq!(audio.source_timing.output_frames, 1_920_000);
    assert_eq!(audio.source_timing.end, Time(84_672_000_000));
    audio.validate().unwrap();
}

#[test]
fn retained_request_one_extra_anchor_refuses_without_truncating() {
    let mut reader = Synthetic::new(Time::ZERO, 1_920_000);
    assert!(
        reader.read(Time::ZERO..Time(42_336_000_001)).is_err(),
        "ceil/ceil selects 960001 anchors; it must not return a truncated success"
    );
}

#[test]
fn shifted_sixty_second_request_counts_anchors_not_absolute_end() {
    let mut reader = Synthetic::new(Time::ZERO, 1_920_000);
    let audio = reader.read(Time(1)..Time(42_336_000_001)).unwrap();
    reader.assert_complete();
    assert_eq!(audio.source_frames, 1..960_001);
    assert_eq!(audio.origin, Time(44_100));
    assert_eq!(audio.frames, 960_000);
    assert_eq!(audio.pcm16, expected_samples(1..960_001));
    audio.validate().unwrap();
}

fn prepared(request_frames: u64) -> PreparedAudio {
    PreparedAudio {
        pcm16: vec![0; usize::try_from(request_frames).unwrap()],
        origin: Time::ZERO,
        frames: request_frames,
        source_timing: evidence(Time::ZERO, 9_600_000),
        source_frames: 0..request_frames,
        requested_crop: Time::ZERO..Time(i64::try_from(request_frames).unwrap() * 44_100),
    }
}

#[test]
fn direct_prepared_audio_accepts_short_request_with_complete_long_evidence() {
    let audio = prepared(16_000);
    audio.validate().unwrap();
    assert!(
        admit_segments(
            &[],
            &audio,
            ClipClock {
                start: Time::ZERO,
                source_in: Time::ZERO,
                duration: Time(705_600_000),
                speed_ppm: 1_000_000,
            },
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn direct_prepared_audio_accepts_exact_request_limit() {
    let exact = prepared(960_000);
    exact.validate().unwrap();
}

#[test]
fn direct_prepared_audio_refuses_request_limit_even_without_reader() {
    let over = prepared(960_001);
    assert!(
        over.validate().is_err(),
        "request limit is independent of source limit"
    );
    assert!(
        admit_segments(
            &[],
            &over,
            ClipClock {
                start: Time::ZERO,
                source_in: Time::ZERO,
                duration: Time(42_336_044_100),
                speed_ppm: 1_000_000,
            },
        )
        .is_err(),
        "empty recognizer output cannot bypass preparation admission"
    );
}

#[test]
fn original_source_crop_intersects_eof_without_zeroing_its_origin() {
    let mut reader = Synthetic::new(ORIGIN, 16_000);
    let crop = Time(-1)..Time(1_499_400_000);
    let audio = reader.read(crop.clone()).unwrap();
    reader.assert_complete();
    assert_eq!(audio.source_frames, 0..16_000);
    assert_eq!(audio.origin, ORIGIN);
    assert_eq!(audio.source_timing.end, Time(793_800_000));
    assert_eq!(audio.requested_crop, crop);
    assert_eq!(audio.pcm16, expected_samples(0..16_000));
    audio.validate().unwrap();
}

#[test]
fn excluded_prefix_nonfinite_sample_is_not_ignored() {
    let mut reader = Synthetic::new(ORIGIN, 1_920_000);
    reader.bad_sample = Some((0, f32::NAN));
    assert!(matches!(
        reader.read(Time(793_800_000)..Time(1_499_400_000)),
        Err(Error::NonfiniteSample)
    ));
    assert_eq!(reader.evidence_calls.get(), 0);
}

#[test]
fn excluded_suffix_nonfinite_drain_sample_is_not_ignored() {
    let mut reader = Synthetic::new(ORIGIN, 1_920_000);
    reader.bad_sample = Some((1_919_999, f32::INFINITY));
    assert!(matches!(
        reader.read(Time(793_800_000)..Time(1_499_400_000)),
        Err(Error::NonfiniteSample)
    ));
    assert!(reader.drain_seen);
    assert_eq!(reader.evidence_calls.get(), 0);
}

#[test]
fn late_discarded_suffix_error_prevents_prepared_audio() {
    let mut reader = Synthetic::new(Time::ZERO, 2_880_000);
    reader.error_at = Some(1_920_000);
    assert!(matches!(
        reader.read(Time(705_600_000)..Time(1_411_200_000)),
        Err(Error::Media(MediaError::Unsupported(message)))
            if message == "owned synthetic late source error"
    ));
    assert_eq!(reader.emitted, 1_920_000);
    assert_eq!(reader.eof_calls, 0);
}

#[test]
fn excluded_prefix_duplicate_pts_is_refused() {
    let mut reader = Synthetic::new(ORIGIN, 48_000);
    reader.shifted_pts = Some((16_000, -705_600_000));
    assert!(matches!(
        reader.read(Time(1_499_400_000)..Time(2_205_000_000)),
        Err(Error::CoverageMismatch)
    ));
}

#[test]
fn excluded_late_suffix_one_tick_gap_is_refused() {
    let mut reader = Synthetic::new(ORIGIN, 2_880_000);
    reader.shifted_pts = Some((1_920_000, 1));
    assert!(matches!(
        reader.read(Time(793_800_000)..Time(1_499_400_000)),
        Err(Error::CoverageMismatch)
    ));
    assert_eq!(reader.evidence_calls.get(), 0);
}

#[test]
fn final_evidence_must_cover_discarded_audio_exactly() {
    for fault in [
        EvidenceFault::Missing,
        EvidenceFault::FrameCount,
        EvidenceFault::Origin,
        EvidenceFault::End,
    ] {
        let mut reader = Synthetic::new(ORIGIN, 48_000);
        reader.evidence_fault = fault;
        assert!(
            matches!(
                reader.read(Time(970_200_000)..Time(1_146_600_000)),
                Err(Error::CoverageMismatch)
            ),
            "{fault:?}"
        );
        reader.assert_complete();
    }
    let mut reader = Synthetic::new(ORIGIN, 48_000);
    reader.evidence_fault = EvidenceFault::Layout;
    assert!(matches!(
        reader.read(Time(970_200_000)..Time(1_146_600_000)),
        Err(Error::UnsupportedChannelLayout)
    ));
    reader.assert_complete();
}

#[test]
fn first_eof_cannot_hide_extra_output_or_terminal_failure() {
    let mut extra = Synthetic::new(ORIGIN, 48_000);
    extra.after_eof = AfterEof::ExtraChunk;
    assert!(matches!(
        extra.read(Time(970_200_000)..Time(1_146_600_000)),
        Err(Error::CoverageMismatch)
    ));
    assert_eq!(extra.eof_calls, 2);
    assert_eq!(extra.evidence_calls.get(), 0);
    let mut failed = Synthetic::new(ORIGIN, 48_000);
    failed.after_eof = AfterEof::Error;
    assert!(matches!(
        failed.read(Time(970_200_000)..Time(1_146_600_000)),
        Err(Error::Media(MediaError::Unsupported(message)))
            if message == "owned synthetic stable EOF error"
    ));
    assert_eq!(failed.eof_calls, 2);
    assert_eq!(failed.evidence_calls.get(), 0);
}

#[test]
fn empty_discarded_chunk_is_not_treated_as_successful_eof() {
    let mut reader = Synthetic::new(ORIGIN, 48_000);
    reader.empty_at = Some(32_000);
    assert!(matches!(
        reader.read(Time(793_800_000)..Time(1_499_400_000)),
        Err(Error::CoverageMismatch)
    ));
    assert_eq!(reader.eof_calls, 0);
}

#[test]
fn cancellation_in_excluded_prefix_refuses_preparation() {
    let mut reader = Synthetic::new(ORIGIN, 1_920_000);
    reader.cancel_at = Some(0);
    assert!(matches!(
        reader.read(Time(793_800_000)..Time(1_499_400_000)),
        Err(Error::Cancelled)
    ));
    assert_eq!(reader.calls, 1);
}

#[test]
fn cancellation_in_late_excluded_suffix_refuses_preparation() {
    let mut reader = Synthetic::new(ORIGIN, 2_880_000);
    reader.cancel_at = Some(1_920_000);
    assert!(matches!(
        reader.read(Time(793_800_000)..Time(1_499_400_000)),
        Err(Error::Cancelled)
    ));
    assert_eq!(reader.evidence_calls.get(), 0);
}

#[test]
fn cancellation_on_eof_refuses_after_drained_requested_audio() {
    let mut reader = Synthetic::new(ORIGIN, 48_000);
    reader.cancel_at_eof = true;
    assert!(matches!(
        reader.read(Time(793_800_000)..Time(1_499_400_000)),
        Err(Error::Cancelled)
    ));
    assert!(reader.drain_seen);
    assert_eq!(reader.eof_calls, 1);
    assert_eq!(reader.evidence_calls.get(), 0);
}

#[test]
fn empty_crop_is_refused_only_after_complete_original_source_evidence() {
    let mut reader = Synthetic::new(ORIGIN, 16_000);
    assert!(matches!(
        reader.read(Time(793_800_000)..Time(1_499_400_000)),
        Err(Error::EmptyCrop)
    ));
    reader.assert_complete();
}

fn allocation_case(total: u64, begin: u64, crop: Range<Time>) -> usize {
    let mut warm = Synthetic::new(Time::ZERO, 32_000);
    warm.read(Time::ZERO..Time(705_600_000)).unwrap();
    let mut reader = Synthetic::new(Time::ZERO, total);
    let (result, bytes) = allocation::measure(|| reader.read(crop));
    let audio = result.expect("complete source with one-second end crop");
    reader.assert_complete();
    assert_eq!(audio.source_timing.output_frames, total);
    assert_eq!(audio.source_frames, begin..total);
    assert_eq!(audio.frames, 16_000);
    assert_eq!(audio.pcm16, expected_samples(begin..total));
    audio.validate().unwrap();
    eprintln!("P4_CROP_RUST_TRAFFIC total={total} retained=16000 bytes={bytes}");
    assert!(
        bytes <= 512 * 1024,
        "actual adapter allocated {bytes} Rust bytes for a 16000-frame crop from {total}; synthetic input chunks alone were excluded"
    );
    bytes
}

#[test]
fn original_sixty_second_end_crop_does_not_allocate_complete_source_pcm() {
    allocation_case(960_000, 944_000, Time(41_630_400_000)..Time(42_336_000_000));
}

#[test]
fn ten_minute_end_crop_has_bounded_adapter_allocation_traffic() {
    allocation_case(
        9_600_000,
        9_584_000,
        Time(422_654_400_000)..Time(423_360_000_000),
    );
}

#[test]
fn discarded_chunk_polls_cancellation_before_requesting_another_chunk() {
    let mut reader = Synthetic::new(Time::ZERO, 48_000);
    let polls = Cell::new(0_usize);
    // The first returned chunk covers 0..1s, outside this 2..3s crop.
    // Reader::next ignores the callback. Original adapter polls before/after
    // that call, then at sample 0 and 4096; the fourth poll revokes authority.
    let result = read_complete(
        &mut reader,
        Time(1_411_200_000)..Time(2_116_800_000),
        &|| {
            let count = polls.get() + 1;
            polls.set(count);
            count >= 4
        },
    );
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(polls.get(), 4);
    assert_eq!(
        reader.calls, 1,
        "discarded-chunk cancellation must precede another decoder read"
    );
    assert_eq!(reader.emitted, 16_000);
    assert_eq!(reader.eof_calls, 0);
    assert_eq!(reader.evidence_calls.get(), 0);
}
