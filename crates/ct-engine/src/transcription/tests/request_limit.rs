//! Explicit request budgets do not weaken complete-source or clock admission.
use std::{cell::Cell, collections::VecDeque};

use ct_media::{AudioChunk, AudioTimingEvidence, AudioTimingPrecision, MediaError};
use ct_model::Time;

use super::super::source::{Reader, read_complete, read_complete_with_limit};
use super::super::*;
use super::{Scripted, chunk, segment, timing};

pub(super) const ORIGIN: Time = Time(88_200_000);

pub(super) struct Complete {
    frames: u64,
    emitted: u64,
    pub(super) eof_calls: usize,
    evidence_calls: Cell<usize>,
}

impl Complete {
    pub(super) fn new(frames: u64) -> Self {
        Self {
            frames,
            emitted: 0,
            eof_calls: 0,
            evidence_calls: Cell::new(0),
        }
    }
}

impl Reader for Complete {
    fn next(&mut self, _cancelled: &dyn Fn() -> bool) -> Result<Option<AudioChunk>, Error> {
        if self.emitted == self.frames {
            self.eof_calls += 1;
            return Ok(None);
        }
        let start = self.emitted;
        // A distinct final seven-sample drain is still required before EOF.
        let end = if start < self.frames - 7 {
            (start + 16_000).min(self.frames - 7)
        } else {
            self.frames
        };
        self.emitted = end;
        Ok(Some(AudioChunk {
            pts: Time(88_200_000 + start as i64 * 44_100),
            samples: (start..end)
                .map(|frame| if frame % 2 == 0 { 0.5 } else { -0.5 })
                .collect(),
        }))
    }

    fn evidence(&self) -> Option<AudioTimingEvidence> {
        self.evidence_calls.set(self.evidence_calls.get() + 1);
        assert_eq!(self.emitted, self.frames);
        assert_eq!(self.eof_calls, 2);
        Some(AudioTimingEvidence {
            origin: ORIGIN,
            end: Time(88_200_000 + self.frames as i64 * 44_100),
            output_frames: self.frames,
            precision: AudioTimingPrecision::Exact,
            mono_stereo_only: true,
        })
    }
}

fn prepared(frames: u64) -> PreparedAudio {
    PreparedAudio {
        pcm16: vec![0; frames as usize],
        origin: Time::ZERO,
        frames,
        source_timing: timing(0, frames),
        source_frames: 0..frames,
        requested_crop: Time::ZERO..Time(frames as i64 * 44_100),
    }
}

pub(super) fn clock(audio: &PreparedAudio) -> ClipClock {
    ClipClock {
        start: Time::ZERO,
        source_in: audio.requested_crop.start,
        duration: Time(audio.requested_crop.end.ticks() - audio.requested_crop.start.ticks()),
        speed_ppm: 1_000_000,
    }
}

#[test]
fn explicit_request_limits_keep_standard_default_and_both_exact_boundaries() {
    assert_eq!(RequestLimit::default(), RequestLimit::Standard60);
    assert_eq!(DEFAULT_REQUEST_LIMIT, RequestLimit::Standard60);
    assert_eq!(RequestLimit::Standard60.frames(), 960_000);
    assert_eq!(RequestLimit::Extended600.frames(), 9_600_000);
    assert_eq!(MAX_REQUEST_FRAMES, 960_000);
    assert_eq!(MAX_SOURCE_FRAMES, 9_600_000);
    for (limit, frames, end) in [
        (RequestLimit::Standard60, 960_000, Time(42_424_200_000)),
        (RequestLimit::Extended600, 9_600_000, Time(423_448_200_000)),
    ] {
        let mut reader = Complete::new(frames);
        let audio = read_complete_with_limit(&mut reader, ORIGIN..end, limit, &|| false).unwrap();
        assert_eq!(audio.frames, frames);
        assert_eq!(audio.origin, ORIGIN);
        assert_eq!(audio.source_frames, 0..frames);
        assert_eq!(audio.source_timing.end, end);
        assert_eq!(reader.eof_calls, 2);
        assert_eq!(reader.evidence_calls.get(), 1);
        assert_eq!(audio.pcm16.len() as u64, frames);
        assert!(
            audio.pcm16.iter().enumerate().all(|(index, sample)| {
                *sample == if index % 2 == 0 { 16_384 } else { -16_384 }
            })
        );
        audio.validate_with_limit(limit).unwrap();
        assert!(
            admit_segments_with_limit(&[], &audio, clock(&audio), limit)
                .unwrap()
                .is_empty()
        );
        if limit == RequestLimit::Extended600 {
            assert!(matches!(audio.validate(), Err(Error::RequestFrameLimit)));
            assert!(matches!(
                admit_segments(&[], &audio, clock(&audio)),
                Err(Error::RequestFrameLimit)
            ));
        }
    }
}

#[test]
fn extended_request_does_not_change_legacy_one_extra_anchor_refusal() {
    let crop = ORIGIN..Time(42_424_200_001);
    let mut legacy = Complete::new(960_001);
    assert!(matches!(
        read_complete(&mut legacy, crop.clone(), &|| false),
        Err(Error::RequestFrameLimit)
    ));
    let mut extended = Complete::new(960_001);
    let audio = read_complete_with_limit(&mut extended, crop, RequestLimit::Extended600, &|| false)
        .unwrap();
    assert_eq!(audio.frames, 960_001);
    assert_eq!(audio.source_frames, 0..960_001);
    assert_eq!(audio.origin, ORIGIN);
    assert_eq!(extended.eof_calls, 2);
    audio
        .validate_with_limit(RequestLimit::Extended600)
        .unwrap();
}

#[test]
fn extended_prepared_data_and_empty_mapping_cannot_bypass_cap_or_identity() {
    let mut audio = prepared(1);
    audio.frames = 9_600_001;
    assert!(matches!(
        audio.validate_with_limit(RequestLimit::Extended600),
        Err(Error::ExtendedRequestFrameLimit)
    ));
    assert!(matches!(
        admit_segments_with_limit(&[], &audio, clock(&audio), RequestLimit::Extended600),
        Err(Error::ExtendedRequestFrameLimit)
    ));
    audio.frames = 1;
    audio.pcm16.resize(9_600_001, 0);
    assert!(matches!(
        audio.validate_with_limit(RequestLimit::Extended600),
        Err(Error::ExtendedRequestFrameLimit)
    ));
    assert!(matches!(
        admit_segments_with_limit(&[], &audio, clock(&audio), RequestLimit::Extended600),
        Err(Error::ExtendedRequestFrameLimit)
    ));
    audio.pcm16.truncate(1);
    audio.source_frames = 1..2;
    assert!(matches!(
        audio.validate_with_limit(RequestLimit::Extended600),
        Err(Error::CoverageMismatch)
    ));
    assert!(matches!(
        admit_segments_with_limit(&[], &audio, clock(&audio), RequestLimit::Extended600),
        Err(Error::CoverageMismatch)
    ));
}

#[test]
fn extended_request_still_refuses_a_complete_source_one_sample_over_six_hundred_seconds() {
    let mut reader = Complete::new(9_600_001);
    let result = read_complete_with_limit(
        &mut reader,
        ORIGIN..Time(88_244_100),
        RequestLimit::Extended600,
        &|| false,
    );
    assert!(matches!(result, Err(Error::FrameLimit)));
    assert_eq!(reader.evidence_calls.get(), 0);
}

#[test]
fn extended_discarded_tail_stable_eof_and_cancellation_remain_mandatory() {
    for tail in [
        chunk(882_000, vec![f32::NAN]),
        chunk(882_001, vec![0.0]),
        Err(Error::Media(MediaError::Unsupported(
            "owned late decode error".into(),
        ))),
    ] {
        let mut reader = Scripted {
            chunks: VecDeque::from([chunk(0, vec![0.0; 20]), tail]),
            evidence: Some(timing(0, 20)),
        };
        assert!(
            read_complete_with_limit(
                &mut reader,
                Time::ZERO..Time(44_100),
                RequestLimit::Extended600,
                &|| false
            )
            .is_err()
        );
    }
    let mut reader = Scripted {
        chunks: VecDeque::from([chunk(0, vec![0.0; 20]), Ok(None), chunk(882_000, vec![0.0])]),
        evidence: Some(timing(0, 20)),
    };
    assert!(matches!(
        read_complete_with_limit(
            &mut reader,
            Time::ZERO..Time(44_100),
            RequestLimit::Extended600,
            &|| false
        ),
        Err(Error::CoverageMismatch)
    ));
    let mut reader = Complete::new(32_000);
    let polls = Cell::new(0);
    assert!(matches!(
        read_complete_with_limit(
            &mut reader,
            ORIGIN..Time(88_244_100),
            RequestLimit::Extended600,
            &|| {
                polls.set(polls.get() + 1);
                polls.get() >= 4
            }
        ),
        Err(Error::Cancelled)
    ));
    assert_eq!(
        reader.emitted, 16_000,
        "cancel inside discarded suffix before another decoder call"
    );
    assert_eq!(reader.evidence_calls.get(), 0);
}

#[test]
fn extended_nonzero_origin_ceil_crop_and_inverse_speed_remain_exact() {
    let mut reader = Complete::new(1_920_000);
    let crop = Time(88_200_001)..Time(42_424_244_101);
    let audio = read_complete_with_limit(
        &mut reader,
        crop.clone(),
        RequestLimit::Extended600,
        &|| false,
    )
    .unwrap();
    assert_eq!(audio.source_frames, 1..960_002);
    assert_eq!(audio.origin, Time(88_244_100));
    assert_eq!(audio.frames, 960_001);
    assert_eq!(audio.source_timing.output_frames, 1_920_000);
    assert_eq!(reader.eof_calls, 2);
    let clock = ClipClock {
        start: Time(3_528_000_000),
        source_in: crop.start,
        duration: Time(21_168_022_050),
        speed_ppm: 2_000_000,
    };
    let cues = admit_segments_with_limit(
        &[segment(16_000, 32_000, "  original\ntext  ")],
        &audio,
        clock,
        RequestLimit::Extended600,
    )
    .unwrap();
    assert_eq!(
        cues,
        [Cue {
            start: Time(3_880_822_050),
            end: Time(4_233_622_050),
            text: "  original\ntext  ".into(),
        }]
    );
    assert!(matches!(
        admit_segments_with_limit(
            &[segment(0, 960_002, "beyond retained audio")],
            &audio,
            clock,
            RequestLimit::Extended600
        ),
        Err(Error::InvalidSegment(0))
    ));
    assert!(matches!(
        admit_segments_with_limit(
            &[segment(1, 1, "point")],
            &audio,
            clock,
            RequestLimit::Extended600
        ),
        Err(Error::InvalidSegment(0))
    ));
}
