//! Actor-local lazy owners; no native object or context enters the mailbox.
use super::super::ContextPool;
use super::*;
use crate::audio_levels::worker::pages::{Update, View};

#[derive(Default)]
struct Slot {
    evaluator: Option<Box<dyn Evaluation>>,
    published: usize,
    failed: bool,
}

pub(super) struct Registry {
    generation: Arc<Generation>,
    slots: Vec<Slot>,
    contexts: ContextPool,
    cursor: usize,
}

pub(super) struct Visit {
    pub view: Option<View>,
    pub update: Option<Update>,
    pub completed: usize,
    pub failure: Option<ScopedWorkerError>,
}

impl Registry {
    pub fn new(generation: Arc<Generation>) -> Self {
        let slots = (0..generation.manifest.sources.len())
            .map(|_| Slot::default())
            .collect();
        Self {
            contexts: ContextPool::new(generation.manifest.clone()),
            generation,
            slots,
            cursor: 0,
        }
    }

    /// Visible work takes priority globally; each pass rotates across sources.
    pub fn next(&mut self, demand: &[Option<Demand>]) -> Option<(usize, usize)> {
        for visible in [true, false] {
            for offset in 0..self.slots.len() {
                let index = (self.cursor + offset) % self.slots.len();
                let slot = &self.slots[index];
                let Some(wanted) = demand[index] else {
                    continue;
                };
                let end = if visible {
                    wanted.visible
                } else {
                    wanted.horizon
                };
                if !slot.failed && end > slot.published {
                    self.cursor = (index + 1) % self.slots.len();
                    return Some((index, end.min(slot.published.saturating_add(100))));
                }
            }
        }
        None
    }

    fn initialize(
        &mut self,
        index: usize,
        factory: &mut Factory,
    ) -> Result<Option<View>, ScopedWorkerError> {
        if self.slots[index].evaluator.is_some() {
            return Ok(None);
        }
        let source = &self.generation.manifest.sources[index];
        let view = View::new(source.config).map_err(ExecutionError::Analysis)?;
        let context = self.contexts.get(&source.key)?;
        self.slots[index].evaluator = Some(factory(
            self.generation.manifest.clone(),
            source.key.clone(),
            context,
        )?);
        Ok(Some(view))
    }

    pub fn visit(
        &mut self,
        index: usize,
        target: usize,
        stop: &dyn Fn() -> bool,
        factory: &mut Factory,
    ) -> Result<Visit, ScopedWorkerError> {
        if stop() {
            return Err(
                ExecutionError::Analysis(crate::audio_levels::LevelError::Interrupted).into(),
            );
        }
        let mut visit = Visit {
            view: None,
            update: None,
            completed: self.slots[index].published,
            failure: None,
        };
        match self.initialize(index, factory) {
            Ok(view) => visit.view = view,
            Err(error) => {
                visit.failure = Some(error);
            }
        }
        if visit.failure.is_none() {
            if stop() {
                return Err(
                    ExecutionError::Analysis(crate::audio_levels::LevelError::Interrupted).into(),
                );
            }
            let slot = &mut self.slots[index];
            let evaluator = slot.evaluator.as_mut().expect("initialized source");
            // Already resolved local times advance directly from canonical zero.
            let at = ct_model::Time::from_samples(
                (target * crate::audio_levels::BUCKET_FRAMES) as i64,
                crate::audio_levels::SAMPLE_RATE,
            );
            let result = evaluator.evaluate(at, stop);
            let completed = evaluator.completed_buckets();
            if completed > target || completed < slot.published {
                return Err(WorkerError::WorkerFailed.into());
            }
            match Update::build(
                evaluator.as_ref(),
                slot.published,
                self.generation.manifest.sources[index].config,
            ) {
                Ok(update) => {
                    visit.update = Some(update);
                    visit.completed = completed;
                }
                Err(error) => visit.failure = Some(error.into()),
            }
            if visit.failure.is_none() {
                visit.failure = result
                    .err()
                    .map(|error| ExecutionError::Analysis(error).into());
            }
            if visit.failure.is_none() && completed <= slot.published {
                return Err(WorkerError::WorkerFailed.into());
            }
        }
        if visit.failure.is_some() {
            self.slots[index].failed = true;
            // Publish an ordinary failure only after its native owner is gone.
            drop(self.slots[index].evaluator.take());
        }
        self.slots[index].published = visit.completed;
        Ok(visit)
    }
}
