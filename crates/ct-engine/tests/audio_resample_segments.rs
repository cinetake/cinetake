//! Converted seeks and true discontinuities keep independent PCM and time oracles.

use std::sync::Arc;

use ct_engine::mixer::OfflineMixer;
use ct_media::{AudioChunk, AudioDecoder, MediaError};
use ct_model::Time;

#[path = "support/resample_fixture.rs"]
mod fixture;
use fixture::{CUT_MS, Fixture};

const RATES: [(u32, u32); 4] = [
    (44_100, 48_000),
    (48_000, 44_100),
    (48_000, 96_000),
    (96_000, 48_000),
];
const SEGMENT_RATES: [(u32, u32); 2] = [(44_100, 48_000), (48_000, 44_100)];

fn mismatch(actual: &[f32], expected: &[f32]) -> Option<(usize, f32, f32)> {
    assert_eq!(actual.len(), expected.len());
    actual
        .iter()
        .zip(expected)
        .enumerate()
        .find_map(|(index, (&a, &b))| (a != b).then_some((index, a, b)))
}

fn render(mixer: &mut OfflineMixer, from: usize, frames: usize, rate: u32) -> Vec<f32> {
    let mut actual = vec![0.0; frames * 2];
    for (index, output) in actual.chunks_mut(137 * 2).enumerate() {
        mixer.render(
            Time::from_samples((from + index * 137) as i64, rate),
            output,
        );
    }
    actual
}

fn chunks(decoder: &mut AudioDecoder) -> Vec<AudioChunk> {
    let mut result = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        result.push(chunk);
    }
    result
}

fn same_chunks(actual: &[AudioChunk], expected: &[AudioChunk]) -> bool {
    actual.len() == expected.len()
        && actual
            .iter()
            .zip(expected)
            .all(|(a, b)| a.pts == b.pts && a.samples == b.samples)
}

#[test]
fn converted_source_offsets_match_the_independent_complete_conversion() {
    let mut failures = Vec::new();
    for (input, output) in RATES {
        let fixture = Fixture::new(input, output, None);
        for offset in [1, 31, 127, 1600, output as usize / 3 + 1] {
            let mut mixer = OfflineMixer::new(Arc::new(fixture.project(offset)), output);
            let actual = render(&mut mixer, 0, 4096, output);
            if let Some(found) =
                mismatch(&actual, &fixture.expected[offset * 2..(offset + 4096) * 2])
            {
                failures.push(format!("{input}->{output}, offset {offset}: {found:?}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "converted source offsets: {failures:?}"
    );
}

#[test]
fn converted_forward_and_backward_seeks_preserve_filter_history_at_the_target() {
    let mut failures = Vec::new();
    for (input, output) in RATES {
        let fixture = Fixture::new(input, output, None);
        let mut mixer = OfflineMixer::new(Arc::new(fixture.project(0)), output);
        let mut decoder = AudioDecoder::open(&fixture.path, None, output, 2).unwrap();
        for at in [
            0,
            11,
            output as usize / 2 + 3,
            511,
            output as usize - 8192,
            1600,
        ] {
            let expected = &fixture.expected[at * 2..(at + 2048) * 2];
            let actual = render(&mut mixer, at, 2048, output);
            if let Some(found) = mismatch(&actual, expected) {
                failures.push(format!("mixer {input}->{output}, seek {at}: {found:?}"));
            }
            let target = Time::from_samples(at as i64, output);
            decoder.seek(target).unwrap();
            let mut actual = Vec::new();
            let mut first = None;
            while actual.len() < expected.len() {
                let mut chunk = decoder
                    .next_chunk()
                    .unwrap()
                    .expect("known generated source");
                if chunk.trim_before(target, output, 2) {
                    first.get_or_insert(chunk.pts);
                    actual.extend(chunk.samples);
                }
            }
            actual.truncate(expected.len());
            if first != Some(target) || mismatch(&actual, expected).is_some() {
                failures.push(format!(
                    "decoder {input}->{output}, seek {at}, first {first:?}: {:?}",
                    mismatch(&actual, expected)
                ));
            }
        }
    }
    assert!(failures.is_empty(), "converted seeks: {failures:?}");
}

#[test]
fn converted_discontinuities_keep_old_filter_tail_at_its_old_timestamp() {
    let mut failures = Vec::new();
    for (input, output) in SEGMENT_RATES {
        for shift_ms in [100, -20] {
            let fixture = Fixture::new(input, output, Some(shift_ms));
            let mut decoder = AudioDecoder::open(&fixture.path, None, output, 2).unwrap();
            let decoded = chunks(&mut decoder);
            let actual: Vec<_> = decoded
                .iter()
                .flat_map(|chunk| {
                    let start = chunk.pts.to_rational(1, i64::from(output));
                    chunk
                        .samples
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .enumerate()
                        .map(move |(index, pair)| (start + index as i64, pair[0], pair[1]))
                })
                .collect();
            let expected: Vec<_> = fixture
                .segments
                .iter()
                .flat_map(|(start, samples)| {
                    samples
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .enumerate()
                        .map(move |(index, pair)| (*start + index as i64, pair[0], pair[1]))
                })
                .collect();
            let first = actual.iter().zip(&expected).position(|(a, b)| a != b);
            if first.is_some() || actual.len() != expected.len() {
                failures.push(format!(
                    "{input}->{output}, shift {shift_ms} ms: frames {}/{}, first {:?}",
                    actual.len(),
                    expected.len(),
                    first.map(|i| (i, actual[i], expected[i]))
                ));
            }
        }
    }
    assert!(failures.is_empty(), "converted segments: {failures:?}");
}

#[test]
fn converted_gap_and_overlap_mixing_follow_independent_segment_placement() {
    let mut failures = Vec::new();
    for (input, output) in SEGMENT_RATES {
        for shift_ms in [100, -20] {
            let fixture = Fixture::new(input, output, Some(shift_ms));
            let cut = (i64::from(output) * CUT_MS / 1000) as usize;
            let new_start = (i64::from(output) * (CUT_MS + shift_ms) / 1000) as usize;
            for offset in [0, 32, cut - 17, cut + 17, new_start + 31] {
                let mut mixer = OfflineMixer::new(Arc::new(fixture.project(offset)), output);
                let frames = if offset == 0 {
                    output as usize / 2
                } else {
                    4096
                };
                let actual = render(&mut mixer, 0, frames, output);
                if let Some(found) = mismatch(
                    &actual,
                    &fixture.expected[offset * 2..(offset + frames) * 2],
                ) {
                    failures.push(format!(
                        "{input}->{output}, shift {shift_ms} ms, offset {offset}: {found:?}"
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "converted segment placement: {failures:?}"
    );
}

#[test]
fn cancellation_at_every_poll_preserves_pending_converted_boundaries_and_tails() {
    let mut failures = Vec::new();
    for (input, output) in SEGMENT_RATES {
        let fixture = Fixture::new(input, output, Some(100));
        let mut reference = AudioDecoder::open(&fixture.path, None, output, 2).unwrap();
        let mut expected = Vec::new();
        let mut total_checks = 0;
        while let Some(chunk) = reference
            .next_chunk_interruptible(|| {
                total_checks += 1;
                false
            })
            .unwrap()
        {
            expected.push(chunk);
        }
        drop(reference);
        assert!(
            total_checks > 8,
            "the generated source has many packet boundaries"
        );
        for budget in 0..total_checks {
            let mut decoder = AudioDecoder::open(&fixture.path, None, output, 2).unwrap();
            let mut actual = Vec::new();
            let mut calls = 0;
            let cancelled = loop {
                match decoder.next_chunk_interruptible(|| {
                    calls += 1;
                    calls > budget
                }) {
                    Ok(Some(chunk)) => actual.push(chunk),
                    Ok(None) => break false,
                    Err(MediaError::Cancelled) => break true,
                    Err(error) => panic!("unexpected generated decode error: {error}"),
                }
            };
            actual.extend(chunks(&mut decoder));
            if !cancelled || !same_chunks(&actual, &expected) {
                failures.push(format!(
                    "{input}->{output}, poll budget {budget}, cancelled {cancelled}"
                ));
                break;
            }
        }
    }
    assert!(
        failures.is_empty(),
        "pending boundary cancellation: {failures:?}"
    );
}
