//! Combined pages retain exact codes and signed envelopes at one fixed index.
use super::*;

struct Known(usize);

fn bucket(count: usize) -> SpectrumBucket {
    let x = count as f32 / 512.0;
    SpectrumBucket {
        envelope: StereoEnvelope {
            min: [x, -x],
            max: [x + 0.125, -x / 2.0],
        },
        bands: if count < FIRST_SPECTRUM_BUCKET {
            SpectrumBands::default()
        } else {
            SpectrumBands(std::array::from_fn(|channel| {
                std::array::from_fn(|bin| (count + channel * 1000 + bin * 7) as u16)
            }))
        },
    }
}

fn config(limit: usize) -> AnalysisConfig {
    AnalysisConfig {
        mode: PayloadMode::Spectrum,
        max_buckets: limit,
    }
}

impl Evaluation for Known {
    fn evaluate(&mut self, _: Time, _: &dyn Fn() -> bool) -> Result<StereoPeak, LevelError> {
        panic!("publication must not render");
    }
    fn cached(&self, at: Time) -> Option<StereoPeak> {
        self.cached_spectrum_bucket(at)
            .map(|value| value.envelope.peak())
    }
    fn cached_envelope(&self, at: Time) -> Option<StereoEnvelope> {
        self.cached_spectrum_bucket(at).map(|value| value.envelope)
    }
    fn cached_spectrum_bucket(&self, at: Time) -> Option<SpectrumBucket> {
        let count = bucket_count(at) as usize;
        (count > 0 && count <= self.0).then(|| bucket(count))
    }
    fn completed_buckets(&self) -> usize {
        self.0
    }
}

#[test]
fn spectrum_partial_pages_preserve_codes_and_envelopes_without_peak_duplication() {
    let mut view = View::new(config(145)).unwrap();
    for count in [1, 4, 5, 63, 64, 65, 99, 100, 101, 128, 145] {
        let capacity = match &view.pages {
            Payload::Spectrum(pages) => pages.capacity(),
            _ => panic!("wrong payload"),
        };
        let previous = view.completed;
        let retired = view
            .publish(Update::build(&Known(count), previous, config(145)).unwrap())
            .unwrap();
        assert_eq!(
            retired.is_some(),
            previous > 0 && !previous.is_multiple_of(PAGE)
        );
        if let Some(page) = retired {
            assert!(matches!(page, RetiredPage::Spectrum { .. }));
        }
        let Payload::Spectrum(pages) = &view.pages else {
            panic!("wrong payload");
        };
        assert_eq!(pages.capacity(), capacity);
        assert_eq!(pages.iter().map(|page| page.len()).sum::<usize>(), count);
        for wanted in 0..count {
            assert_eq!(view.get(wanted), Some(bucket(wanted + 1).envelope.peak()));
            assert_eq!(view.spectrum(wanted), Some(bucket(wanted + 1).bands));
        }
        assert_eq!(view.spectrum(count), None);
        let mut window = [StereoEnvelope::default(); WINDOW_BUCKETS];
        assert!(view.window(count, &mut window));
        let start = count.saturating_sub(WINDOW_BUCKETS);
        let mut expected = [StereoEnvelope::default(); WINDOW_BUCKETS];
        for (slot, complete) in expected[WINDOW_BUCKETS - (count - start)..]
            .iter_mut()
            .zip(start + 1..=count)
        {
            *slot = bucket(complete).envelope;
        }
        assert_eq!(window, expected);
    }
}

#[test]
fn spectrum_page_budget_and_wrong_payload_rejection_preserve_existing_prefix() {
    assert_eq!(std::mem::size_of::<SpectrumBucket>(), 144);
    assert!(matches!(
        View::new(config(super::super::super::MAX_SPECTRUM_BUCKETS + 1)),
        Err(LevelError::InvalidBudget)
    ));
    let mut view = View::new(config(80)).unwrap();
    drop(
        view.publish(Update::build(&Known(63), 0, config(80)).unwrap())
            .unwrap(),
    );
    assert!(matches!(
        Update::build(&Known(62), 63, config(80)),
        Err(WorkerError::WorkerFailed)
    ));
    assert!(matches!(
        Update::build(&Known(81), 63, config(80)),
        Err(WorkerError::WorkerFailed)
    ));
    for mode in [PayloadMode::Peaks, PayloadMode::Waveform] {
        let old_config = AnalysisConfig {
            mode,
            max_buckets: 80,
        };
        let wrong = Update::build(&Known(64), 63, old_config).unwrap();
        assert!(matches!(
            view.publish(wrong),
            Err(WorkerError::WorkerFailed)
        ));
        assert_eq!(view.completed, 63);
        assert_eq!(view.spectrum(62), Some(bucket(63).bands));
        let mut old = View::new(old_config).unwrap();
        drop(
            old.publish(Update::build(&Known(64), 0, old_config).unwrap())
                .unwrap(),
        );
        assert_eq!(old.spectrum(63), None);
        assert_eq!(old.get(63), Some(bucket(64).envelope.peak()));
    }
}
