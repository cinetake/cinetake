//! One explicit finite selection, separate from ready proxy associations.
use super::*;
use std::collections::HashSet;

/// Counts selected media IDs before exact-source aliases are grouped.
pub const MAX_BATCH_ENTRIES: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchPhase {
    Waiting,
    Working { media: MediaId },
    Ready { streams: usize, unsupported: usize },
    Failed(Failure),
    Skipped,
    NotStarted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchRow {
    pub members: Vec<MediaId>,
    pub path: PathBuf,
    pub phase: BatchPhase,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchReport {
    pub document: u64,
    pub profile: Profile,
    pub selected_entries: usize,
    pub rows: Vec<BatchRow>,
    pub stop_reason: Option<Failure>,
}

pub(super) struct Batch {
    report: BatchReport,
    groups: Vec<Vec<Request>>,
    cache: MediaCache,
    epoch: u64,
    working: Option<usize>,
    pub(super) repaint: Repaint,
}

impl Batch {
    fn new(
        cache: MediaCache,
        requests: Vec<Request>,
        profile: Profile,
        repaint: Repaint,
    ) -> Result<Self, Failure> {
        // Complete structural admission precedes grouping and publication of the
        // report. A refused selection must never replace a prior terminal report.
        if requests.is_empty() || requests.len() > MAX_BATCH_ENTRIES {
            return Err(Failure::Generation("invalid proxy batch size".into()));
        }
        let document = requests[0].document;
        let mut ids = HashSet::new();
        for request in &requests {
            if request.document != document || !ids.insert(request.media) {
                return Err(Failure::Generation("invalid proxy batch selection".into()));
            }
            if request.info.is_still_image || request.info.video.is_empty() {
                return Err(Failure::Generation("no eligible video stream".into()));
            }
        }
        let epoch = cache.proxy_epoch().ok_or(Failure::Disabled)?;
        let selected_entries = requests.len();
        let mut groups: Vec<Vec<Request>> = Vec::new();
        for request in requests {
            if let Some(group) = groups
                .iter_mut()
                .find(|group| group[0].path == request.path && group[0].info == request.info)
            {
                // Normally the per-cache exact-path registry permits only one
                // current authority. Reject incompatible foreign captures instead
                // of silently choosing one or fabricating a new refresh ticket.
                if let Some(ticket) = request.refresh.as_ref().filter(|t| t.is_current())
                    && group
                        .iter()
                        .filter_map(|member| member.refresh.as_ref())
                        .any(|other| other.is_current() && !ticket.same_authority(other))
                {
                    return Err(Failure::Stale);
                }
                group.push(request);
            } else {
                groups.push(vec![request]);
            }
        }
        let rows = groups
            .iter()
            .map(|group| BatchRow {
                members: group.iter().map(|request| request.media).collect(),
                path: group[0].path.clone(),
                phase: BatchPhase::Waiting,
            })
            .collect();
        Ok(Self {
            report: BatchReport {
                document,
                profile,
                selected_entries,
                rows,
                stop_reason: None,
            },
            groups,
            cache,
            epoch,
            working: None,
            repaint,
        })
    }

    pub(super) fn active(&self) -> bool {
        self.working.is_some()
            || self
                .report
                .rows
                .iter()
                .any(|row| row.phase == BatchPhase::Waiting)
    }

    pub(super) fn stop(&mut self, reason: Failure) {
        // A changed global owner also supersedes a prior user cancellation.
        if self.report.stop_reason.is_none() || reason == Failure::Stale {
            self.report.stop_reason = Some(reason);
        }
        for row in &mut self.report.rows {
            if row.phase == BatchPhase::Waiting {
                row.phase = BatchPhase::NotStarted;
            }
        }
    }

    fn candidate(
        &self,
        row: usize,
        document: u64,
        library: &MediaLibrary,
        project: &ct_model::Project,
    ) -> Option<&Request> {
        let group = &self.groups[row];
        let explicit = group.iter().any(|request| request.refresh.is_some());
        group.iter().find(|request| {
            // A selected current Some retains the explicit Reload association.
            // If every captured Some expired, None must not bypass that authority.
            (!explicit || request.refresh.is_some())
                && request.is_current(document, library, project)
                && library
                    .get(request.media)
                    .is_some_and(|entry| entry.status == crate::media_library::EntryStatus::Ready)
        })
    }

    pub(super) fn completed(
        &mut self,
        row: usize,
        valid: bool,
        cancelled: bool,
        result: &Result<Outcome, Failure>,
    ) {
        self.working = None;
        let phase = if !valid {
            BatchPhase::Skipped
        } else if cancelled {
            BatchPhase::Failed(Failure::Cancelled)
        } else {
            match result {
                Ok(Outcome::Generated(ready, unsupported, _)) => BatchPhase::Ready {
                    streams: ready.len(),
                    unsupported: *unsupported,
                },
                Err(Failure::Stale) => BatchPhase::Skipped,
                Err(error) => {
                    if matches!(
                        error,
                        Failure::Busy | Failure::Budget | Failure::Disabled | Failure::WorkerFailed
                    ) {
                        self.stop(error.clone());
                    }
                    BatchPhase::Failed(error.clone())
                }
                Ok(Outcome::Removed | Outcome::Pruned(_)) => {
                    self.stop(Failure::WorkerFailed);
                    BatchPhase::Failed(Failure::WorkerFailed)
                }
            }
        };
        self.report.rows[row].phase = phase;
    }
}

impl Manager {
    /// Captures one bounded explicit selection. Only poll may dispatch native work.
    /// A running automatic job yields: it is preempted and the first row starts
    /// once that worker has retired.
    pub fn start_batch(
        &mut self,
        cache: MediaCache,
        requests: Vec<Request>,
        profile: Profile,
        repaint: Repaint,
    ) -> Result<(), Failure> {
        if self.explicit_busy() {
            return Err(Failure::Busy);
        }
        let batch = Batch::new(cache, requests, profile, repaint)?;
        let wake = batch.repaint.clone();
        self.batch = Some(batch);
        self.preempt_automatic();
        wake();
        Ok(())
    }

    pub fn batch_active(&self) -> bool {
        self.batch.as_ref().is_some_and(Batch::active)
    }

    pub fn batch_report(&self) -> Option<&BatchReport> {
        self.batch.as_ref().map(|batch| &batch.report)
    }

    pub fn dismiss_batch_report(&mut self) {
        if !self.batch_active() {
            self.batch = None;
        }
    }

    pub(super) fn validate_batch(
        &mut self,
        document: u64,
        library: &MediaLibrary,
        project: &ct_model::Project,
        cache: &MediaCache,
        epoch: Option<u64>,
    ) {
        let Some(batch) = &mut self.batch else { return };
        if !batch.active() {
            return;
        }
        if batch.report.document != document
            || epoch != Some(batch.epoch)
            || !cache.same_owner(&batch.cache)
        {
            batch.stop(Failure::Stale);
            if let Some(job) = &mut self.job
                && job.batch_row.is_some()
            {
                job.stale = true;
                job.cancel.store(true, Ordering::Release);
            }
            return;
        }
        for row in 0..batch.report.rows.len() {
            if batch.report.rows[row].phase == BatchPhase::Waiting
                && batch.candidate(row, document, library, project).is_none()
            {
                batch.report.rows[row].phase = BatchPhase::Skipped;
            }
        }
    }

    pub(super) fn dispatch_batch(
        &mut self,
        document: u64,
        library: &MediaLibrary,
        project: &ct_model::Project,
    ) {
        if self.job.is_some() {
            return;
        }
        let Some(batch) = &self.batch else { return };
        if !batch.active() || batch.report.stop_reason.is_some() {
            return;
        }
        let Some(row) = batch
            .report
            .rows
            .iter()
            .position(|row| row.phase == BatchPhase::Waiting)
        else {
            return;
        };
        let Some(request) = batch.candidate(row, document, library, project).cloned() else {
            self.batch.as_mut().unwrap().report.rows[row].phase = BatchPhase::Skipped;
            return;
        };
        let cache = batch.cache.clone();
        let epoch = batch.epoch;
        let profile = batch.report.profile;
        let repaint = batch.repaint.clone();
        let media = request.media;
        let result = self.launch_with_epoch(
            cache.clone(),
            Some(request),
            Kind::Generate(profile),
            repaint.clone(),
            Some(epoch),
        );
        let batch = self.batch.as_mut().unwrap();
        match result {
            Ok(()) => {
                self.job.as_mut().unwrap().batch_row = Some(row);
                batch.working = Some(row);
                batch.report.rows[row].phase = BatchPhase::Working { media };
            }
            Err(error) => {
                // Synchronous storage errors here are thread-start failures, not
                // per-source storage failures returned by a running worker.
                let error = match error {
                    Failure::Storage(detail) => {
                        log::error!("could not start preview-proxy batch worker: {detail}");
                        Failure::WorkerFailed
                    }
                    error => error,
                };
                if cache.proxy_epoch() != Some(epoch) {
                    batch.stop(Failure::Stale);
                    batch.report.rows[row].phase = BatchPhase::Skipped;
                } else {
                    batch.completed(row, true, false, &Err(error));
                }
                // A launch failure leaves no worker to wake the UI for the report.
                repaint();
            }
        }
    }
}
