//! One owned analysis worker. Publication happens only after actual retirement.
use ct_audio::alignment::{Estimate, estimate};
use ct_engine::audio_alignment::{PreparedAudio, read_audio};
use ct_model::Time;
use std::{
    ops::Range,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};

pub(super) struct Input {
    pub path: PathBuf,
    pub stream: usize,
    pub crop: Range<Time>,
}
pub(super) struct Request {
    pub reference: Input,
    pub targets: Vec<Input>,
}
pub(super) struct Report {
    pub estimate: Estimate,
    pub reference_origin: Time,
    pub target_origin: Time,
}
type Analysis = Result<Vec<Report>, String>;

pub(super) struct Worker {
    cancel: Arc<AtomicBool>,
    result: Arc<Mutex<Option<Analysis>>>,
    join: Option<JoinHandle<()>>,
}
impl Worker {
    pub fn spawn(request: Request, repaint: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        let cancel = Arc::new(AtomicBool::new(false));
        let result = Arc::new(Mutex::new(None));
        let owned_cancel = Arc::clone(&cancel);
        let owned_result = Arc::clone(&result);
        let join = thread::Builder::new()
            .name("audio-alignment".into())
            .spawn(move || {
                let stopped = || owned_cancel.load(Ordering::Acquire);
                let output = (|| {
                    let read = |input: &Input| -> Result<PreparedAudio, String> {
                        read_audio(&input.path, input.stream, input.crop.clone(), &stopped)
                            .map_err(|e| e.to_string())
                    };
                    let reference = read(&request.reference)?;
                    reference.validate().map_err(|e| e.to_string())?;
                    let mut reports = Vec::with_capacity(request.targets.len());
                    for (index, input) in request.targets.iter().enumerate() {
                        let report = (|| {
                            let target = read(input)?;
                            target.validate().map_err(|e| e.to_string())?;
                            let estimate = estimate(&reference.samples, &target.samples, &stopped)
                                .map_err(|e| e.to_string())?;
                            if stopped() {
                                return Err("cancelled".to_owned());
                            }
                            Ok(Report {
                                estimate,
                                reference_origin: reference.origin,
                                target_origin: target.origin,
                            })
                        })()
                        .map_err(|error| {
                            if request.targets.len() == 1 {
                                error
                            } else {
                                format!("Target {}: {error}", index + 1)
                            }
                        })?;
                        reports.push(report);
                    }
                    Ok(reports)
                })();
                *owned_result.lock().unwrap_or_else(|e| e.into_inner()) = Some(output);
                repaint();
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            cancel,
            result,
            join: Some(join),
        })
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }
    pub fn is_finished(&self) -> bool {
        self.join.as_ref().is_none_or(|j| j.is_finished())
    }
    pub fn take_finished(&mut self) -> Option<Analysis> {
        if !self.is_finished() {
            return None;
        }
        if let Some(join) = self.join.take()
            && join.join().is_err()
        {
            return Some(Err("audio alignment worker stopped unexpectedly".into()));
        }
        self.result.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}
