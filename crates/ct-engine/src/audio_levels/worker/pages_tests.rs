use super::*;

struct Known(usize);

fn peak(index: usize) -> StereoPeak {
    StereoPeak([index as f32 / 512.0, -(index as f32) / 1024.0])
}

impl Evaluation for Known {
    fn evaluate(&mut self, _: Time, _: &dyn Fn() -> bool) -> Result<StereoPeak, LevelError> {
        panic!("publication must never render")
    }
    fn completed_buckets(&self) -> usize {
        self.0
    }
    fn cached(&self, at: Time) -> Option<StereoPeak> {
        let count = bucket_count(at) as usize;
        (count > 0 && count <= self.0).then(|| peak(count - 1))
    }
}

#[test]
fn partial_pages_keep_fixed_indices_and_never_exceed_the_remaining_budget() {
    let mut view = View::new(config(145)).unwrap();
    let directory_capacity = peak_pages(&view).capacity();
    for count in [1, 63, 64, 65, 100, 128, 145] {
        let update = Update::build(&Known(count), view.completed, config(145)).unwrap();
        drop(view.publish(update).unwrap());
        assert_eq!(view.completed, count);
        assert_eq!(peak_pages(&view).capacity(), directory_capacity);
        assert_eq!(
            peak_pages(&view)
                .iter()
                .map(|page| page.len())
                .sum::<usize>(),
            count
        );
        for index in 0..count {
            assert_eq!(view.get(index), Some(peak(index)));
        }
        assert_eq!(view.get(count), None);
    }
    assert_eq!(
        peak_pages(&view)
            .iter()
            .map(|page| page.len())
            .collect::<Vec<_>>(),
        [64, 64, 17]
    );
}

#[test]
fn regressing_or_oversized_evaluator_prefix_cannot_publish_a_partial_update() {
    let mut view = View::new(config(80)).unwrap();
    drop(
        view.publish(Update::build(&Known(63), 0, config(80)).unwrap())
            .unwrap(),
    );
    assert!(matches!(
        Update::build(&Known(62), view.completed, config(80)),
        Err(WorkerError::WorkerFailed)
    ));
    assert!(matches!(
        Update::build(&Known(81), view.completed, config(80)),
        Err(WorkerError::WorkerFailed)
    ));
    assert_eq!(view.completed, 63);
    assert_eq!(view.get(62), Some(peak(62)));
}

fn config(max_buckets: usize) -> AnalysisConfig {
    AnalysisConfig {
        mode: PayloadMode::Peaks,
        max_buckets,
    }
}

fn peak_pages(view: &View) -> &Vec<Box<[StereoPeak]>> {
    let Payload::Peaks(pages) = &view.pages else {
        panic!("legacy peaks changed payload");
    };
    pages
}
