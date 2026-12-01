//! Fixed-index typed pages. Allocation and evaluator reads precede locking.
use super::*;

const PAGE: usize = 64;

enum Payload {
    Peaks(Vec<Box<[StereoPeak]>>),
    Waveform(Vec<Box<[StereoEnvelope]>>),
    Spectrum(Vec<Box<[SpectrumBucket]>>),
}

pub(in crate::audio_levels) enum RetiredPage {
    Peaks { _page: Box<[StereoPeak]> },
    Waveform { _page: Box<[StereoEnvelope]> },
    Spectrum { _page: Box<[SpectrumBucket]> },
}

pub(in crate::audio_levels) struct View {
    pages: Payload,
    pub completed: usize,
}

pub(in crate::audio_levels) struct Update {
    first: usize,
    pages: Payload,
    completed: usize,
}

impl View {
    pub fn new(config: AnalysisConfig) -> Result<Self, LevelError> {
        config.validate()?;
        let pages = match config.mode {
            PayloadMode::Peaks => Payload::Peaks(directory(config.max_buckets)?),
            PayloadMode::Waveform => Payload::Waveform(directory(config.max_buckets)?),
            PayloadMode::Spectrum => Payload::Spectrum(directory(config.max_buckets)?),
        };
        Ok(Self {
            pages,
            completed: 0,
        })
    }

    pub fn get(&self, index: usize) -> Option<StereoPeak> {
        match &self.pages {
            Payload::Peaks(pages) => value(pages, index),
            Payload::Waveform(pages) => value(pages, index).map(|envelope| envelope.peak()),
            Payload::Spectrum(pages) => value(pages, index).map(|bucket| bucket.envelope.peak()),
        }
    }

    pub fn window(&self, count: usize, output: &mut EnvelopeWindow) -> bool {
        if matches!(self.pages, Payload::Peaks(_)) {
            return false;
        }
        if count > self.completed {
            return false;
        }
        let start = count.saturating_sub(WINDOW_BUCKETS);
        let padding = WINDOW_BUCKETS - (count - start);
        for (slot, index) in output[padding..].iter_mut().zip(start..count) {
            let envelope = match &self.pages {
                Payload::Waveform(pages) => value(pages, index),
                Payload::Spectrum(pages) => value(pages, index).map(|bucket| bucket.envelope),
                Payload::Peaks(_) => None,
            };
            let Some(envelope) = envelope else {
                return false;
            };
            *slot = envelope;
        }
        true
    }

    pub fn spectrum(&self, index: usize) -> Option<SpectrumBands> {
        let Payload::Spectrum(pages) = &self.pages else {
            return None;
        };
        value(pages, index).map(|bucket| bucket.bands)
    }

    /// The directory was reserved on the worker before installation. The only
    /// replaced partial tail is returned for destruction outside the mailbox lock.
    pub fn publish(&mut self, update: Update) -> Result<Option<RetiredPage>, WorkerError> {
        let replaced = match (&mut self.pages, update.pages) {
            (Payload::Peaks(pages), Payload::Peaks(next)) => {
                publish(pages, next, update.first).map(|page| RetiredPage::Peaks { _page: page })
            }
            (Payload::Waveform(pages), Payload::Waveform(next)) => {
                publish(pages, next, update.first).map(|page| RetiredPage::Waveform { _page: page })
            }
            (Payload::Spectrum(pages), Payload::Spectrum(next)) => {
                publish(pages, next, update.first).map(|page| RetiredPage::Spectrum { _page: page })
            }
            _ => return Err(WorkerError::WorkerFailed),
        };
        self.completed = update.completed;
        Ok(replaced)
    }
}

impl Update {
    pub fn build(
        evaluator: &dyn Evaluation,
        published: usize,
        config: AnalysisConfig,
    ) -> Result<Self, WorkerError> {
        let completed = evaluator.completed_buckets();
        if completed < published || completed > config.max_buckets {
            return Err(WorkerError::WorkerFailed);
        }
        let first = published / PAGE;
        let end = if completed == published {
            first
        } else {
            completed.div_ceil(PAGE)
        };
        let pages = match config.mode {
            PayloadMode::Peaks => Payload::Peaks(build_pages(first, end, completed, |index| {
                evaluator.cached(time(index + 1))
            })?),
            PayloadMode::Waveform => {
                Payload::Waveform(build_pages(first, end, completed, |index| {
                    evaluator.cached_envelope(time(index + 1))
                })?)
            }
            PayloadMode::Spectrum => {
                Payload::Spectrum(build_pages(first, end, completed, |index| {
                    evaluator.cached_spectrum_bucket(time(index + 1))
                })?)
            }
        };
        Ok(Self {
            first,
            pages,
            completed,
        })
    }
}

fn directory<T>(limit: usize) -> Result<Vec<Box<[T]>>, LevelError> {
    let mut pages = Vec::new();
    pages
        .try_reserve_exact(limit.div_ceil(PAGE))
        .map_err(|_| LevelError::Allocation)?;
    Ok(pages)
}

fn value<T: Copy>(pages: &[Box<[T]>], index: usize) -> Option<T> {
    pages.get(index / PAGE)?.get(index % PAGE).copied()
}

fn build_pages<T>(
    first: usize,
    end: usize,
    completed: usize,
    mut cached: impl FnMut(usize) -> Option<T>,
) -> Result<Vec<Box<[T]>>, WorkerError> {
    let mut pages = Vec::new();
    pages
        .try_reserve_exact(end - first)
        .map_err(|_| LevelError::Allocation)?;
    for page in first..end {
        let start = page * PAGE;
        let length = (completed - start).min(PAGE);
        let mut values = Vec::new();
        values
            .try_reserve_exact(length)
            .map_err(|_| LevelError::Allocation)?;
        for index in start..start + length {
            values.push(cached(index).ok_or(WorkerError::WorkerFailed)?);
        }
        pages.push(values.into_boxed_slice());
    }
    Ok(pages)
}

fn publish<T>(pages: &mut Vec<Box<[T]>>, next: Vec<Box<[T]>>, first: usize) -> Option<Box<[T]>> {
    let mut replaced = None;
    for (offset, page) in next.into_iter().enumerate() {
        let index = first + offset;
        if index == pages.len() {
            pages.push(page);
        } else {
            debug_assert!(replaced.is_none());
            replaced = Some(std::mem::replace(&mut pages[index], page));
        }
    }
    replaced
}

#[cfg(test)]
#[path = "pages_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "envelope_pages_tests.rs"]
mod envelope_tests;

#[cfg(test)]
#[path = "spectrum_pages_tests.rs"]
mod spectrum_tests;
