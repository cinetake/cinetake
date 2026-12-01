use super::*;

struct Known(usize);

fn envelope(index: usize) -> StereoEnvelope {
    let x = (index + 1) as f32 / 512.0;
    StereoEnvelope {
        min: [x, -x],
        max: [x + 0.125, -x / 2.0],
    }
}

fn config(limit: usize) -> AnalysisConfig {
    AnalysisConfig {
        mode: PayloadMode::Waveform,
        max_buckets: limit,
    }
}

impl Evaluation for Known {
    fn evaluate(&mut self, _: Time, _: &dyn Fn() -> bool) -> Result<StereoPeak, LevelError> {
        panic!("page publication cannot render")
    }
    fn cached(&self, at: Time) -> Option<StereoPeak> {
        self.cached_envelope(at).map(|value| value.peak())
    }
    fn cached_envelope(&self, at: Time) -> Option<StereoEnvelope> {
        let count = bucket_count(at) as usize;
        (count > 0 && count <= self.0).then(|| envelope(count - 1))
    }
    fn completed_buckets(&self) -> usize {
        self.0
    }
}

#[test]
fn signed_window_crosses_partial_pages_without_a_duplicate_peak_payload() {
    let mut view = View::new(config(145)).unwrap();
    for count in [1, 63, 64, 65, 99, 100, 101, 128, 145] {
        let capacity = match &view.pages {
            Payload::Waveform(pages) => pages.capacity(),
            _ => panic!("wrong payload"),
        };
        let update = Update::build(&Known(count), view.completed, config(145)).unwrap();
        drop(view.publish(update).unwrap());
        let Payload::Waveform(pages) = &view.pages else {
            panic!("wrong payload");
        };
        assert_eq!(pages.capacity(), capacity);
        assert_eq!(pages.iter().map(|page| page.len()).sum::<usize>(), count);
        for wanted in [0, 1, count.saturating_sub(1), count] {
            let mut actual = [StereoEnvelope::default(); WINDOW_BUCKETS];
            assert!(view.window(wanted, &mut actual));
            let mut expected = [StereoEnvelope::default(); WINDOW_BUCKETS];
            let start = wanted.saturating_sub(WINDOW_BUCKETS);
            let padding = WINDOW_BUCKETS - (wanted - start);
            for (slot, source) in expected[padding..].iter_mut().zip(start..wanted) {
                *slot = envelope(source);
            }
            assert_eq!(actual, expected, "window ending at bucket {wanted}");
        }
        assert_eq!(view.get(count - 1), Some(envelope(count - 1).peak()));
        assert!(!view.window(count + 1, &mut [StereoEnvelope::default(); WINDOW_BUCKETS]));
    }
}

#[test]
fn envelope_page_budget_and_payload_type_are_explicit() {
    assert!(matches!(
        View::new(config(super::super::super::MAX_ENVELOPE_BUCKETS + 1)),
        Err(LevelError::InvalidBudget)
    ));
    let mut view = View::new(config(80)).unwrap();
    drop(
        view.publish(Update::build(&Known(63), 0, config(80)).unwrap())
            .unwrap(),
    );
    assert!(matches!(
        Update::build(&Known(81), 63, config(80)),
        Err(WorkerError::WorkerFailed)
    ));
    let peaks = AnalysisConfig {
        mode: PayloadMode::Peaks,
        max_buckets: 80,
    };
    let wrong = Update::build(&Known(64), 63, peaks).unwrap();
    assert!(matches!(
        view.publish(wrong),
        Err(WorkerError::WorkerFailed)
    ));
    assert_eq!(view.completed, 63);
    assert_eq!(view.get(62), Some(envelope(62).peak()));
}
