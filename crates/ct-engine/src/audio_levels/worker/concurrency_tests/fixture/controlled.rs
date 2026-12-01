use super::*;

pub(super) struct Controlled {
    id: u32,
    completed: usize,
    plan: Plan,
    observer: Arc<Observer>,
}

impl Controlled {
    pub(super) fn new(id: u32, plan: Plan, observer: Arc<Observer>) -> Self {
        Self {
            id,
            completed: 0,
            plan,
            observer,
        }
    }
}

impl Evaluation for Controlled {
    fn evaluate(&mut self, at: Time, stop: &dyn Fn() -> bool) -> Result<StereoPeak, LevelError> {
        let count = (at.to_samples(SAMPLE_RATE).max(0) as usize) / BUCKET_FRAMES;
        self.observer
            .event(Event::Entered(self.id, self.completed, count));
        let action = self
            .plan
            .actions
            .pop_front()
            .unwrap_or_else(|| Action::immediate(Outcome::Complete));
        if action.gate.is_some_and(|gate| !gate.wait()) {
            self.observer.timeout();
        }
        self.observer.event(Event::Checked(self.id, stop()));
        match action.outcome {
            Outcome::Complete => {
                // A late completion models return immediately after the final
                // internal cancellation check; publication must check generation.
                self.completed = self.completed.max(count);
                Ok(peak(self.id, count))
            }
            Outcome::Error => {
                // Real evaluation can commit earlier buckets before a later
                // non-finite block fails in the same requested quantum.
                self.completed += count.saturating_sub(self.completed) / 2;
                Err(LevelError::NonFiniteSamples)
            }
            Outcome::Panic => panic!("controlled generation panic"),
        }
    }

    fn cached(&self, at: Time) -> Option<StereoPeak> {
        let count = (at.to_samples(SAMPLE_RATE).max(0) as usize) / BUCKET_FRAMES;
        (count <= self.completed).then(|| peak(self.id, count))
    }

    fn cached_envelope(&self, at: Time) -> Option<StereoEnvelope> {
        let count = (at.to_samples(SAMPLE_RATE).max(0) as usize) / BUCKET_FRAMES;
        (count <= self.completed).then(|| envelope(self.id, count))
    }

    fn cached_spectrum_bucket(&self, at: Time) -> Option<SpectrumBucket> {
        let count = bucket_count(at) as usize;
        (count <= self.completed).then(|| SpectrumBucket {
            envelope: envelope(self.id, count),
            bands: bands(self.id, count),
        })
    }

    fn completed_buckets(&self) -> usize {
        self.completed
    }
}

impl Drop for Controlled {
    fn drop(&mut self) {
        self.observer
            .event(Event::Dropping(self.id, thread::current().id()));
        if self
            .plan
            .drop_gate
            .as_ref()
            .is_some_and(|gate| !gate.wait())
        {
            self.observer.timeout();
        }
        self.observer.event(Event::Dropped(self.id));
    }
}
