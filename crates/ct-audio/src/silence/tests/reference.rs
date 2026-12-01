use super::*;

/// Batch oracle: classify complete slices, join their frame ranges, then apply
/// duration and padding in u128. It shares no streaming state or private helper.
fn batch(samples: &[f32], settings: SilenceSettings) -> Vec<SilenceSpan> {
    let threshold = 10.0_f64.powf(f64::from(settings.threshold_db) / 20.0) as f32;
    let mut runs: Vec<Range<u64>> = Vec::new();
    let mut at = 0_u64;
    for window in samples.chunks(settings.window_frames as usize * 2) {
        let end = at + (window.len() / 2) as u64;
        if window.iter().all(|sample| sample.abs() <= threshold) {
            if let Some(previous) = runs.last_mut().filter(|run| run.end == at) {
                previous.end = end;
            } else {
                runs.push(at..end);
            }
        }
        at = end;
    }
    runs.into_iter()
        .filter_map(|quiet| {
            if quiet.end - quiet.start < settings.minimum_frames {
                return None;
            }
            let from = u128::from(quiet.start) + u128::from(settings.keep_start_frames);
            let to = u128::from(quiet.end).checked_sub(u128::from(settings.keep_end_frames))?;
            (from < to).then_some(SilenceSpan {
                quiet,
                cut: from as u64..to as u64,
            })
        })
        .collect()
}

fn next(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

#[test]
fn randomized_chunk_partitions_match_independent_batch_windows() {
    let mut seed = 0x92a4_b3d1_u64;
    let mut samples = Vec::new();
    for frame in 0..2047 {
        let random = next(&mut seed);
        let quiet = (frame / 13) % 9 < 6;
        let level = if quiet { 0.05 } else { 0.2 };
        samples.extend_from_slice(&[
            if random & 1 == 0 { level } else { -level },
            if frame % 97 == 0 {
                0.3
            } else if random & 2 == 0 {
                0.0
            } else {
                -level
            },
        ]);
    }
    for window in [1, 3, 8, 31] {
        for cfg in [
            settings(window, 1, 0, 0),
            settings(window, u64::from(window) + 1, 1, 2),
        ] {
            let expected = batch(&samples, cfg);
            assert!(
                !expected.is_empty(),
                "generated oracle has positive candidates"
            );
            for partition_seed in 1..=16 {
                let mut seed = partition_seed;
                let mut detector = SilenceDetector::new(cfg).unwrap();
                let mut actual = Vec::new();
                let mut at = 0;
                while at < samples.len() {
                    let frames = (next(&mut seed) % 37 + 1) as usize;
                    let end = (at + 2 * frames).min(samples.len());
                    detector
                        .push(&samples[at..end], |span| actual.push(span))
                        .unwrap();
                    detector
                        .push(&[], |_| panic!("empty push cannot complete a window"))
                        .unwrap();
                    at = end;
                }
                detector.finish(|span| actual.push(span));
                assert_eq!(detector.position(), 2047);
                assert_eq!(
                    actual, expected,
                    "window={window}, seed={partition_seed}, settings={cfg:?}"
                );
            }
        }
    }
}
