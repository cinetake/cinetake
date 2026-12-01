//! Opt-in automatic preview proxies for heavy imported videos.
//!
//! Candidates are runtime-only. Each one names a single probed project member
//! together with the cache owner and epoch current when it was captured. It
//! starts as ordinary default-profile generation through the same single native
//! owner as explicit work: no saved queue, no retry and no project/settings change
//! beyond the opt-in preference.
//!
//! Automatic work always yields. Explicit Generate, Remove and batches are
//! admitted while an automatic job runs: that job is preempted (cancelled without
//! an outcome) and its candidate waits again at the front of the queue. The app
//! preempts it the same way while a capture owns the machine.
use super::*;
use crate::media_library::EntryStatus;

/// Pixels of a 1920 x 1080 picture. A stream storing more is heavy at any rate.
pub const FULL_HD_PIXELS: u64 = 1920 * 1080;
/// Frames per second above which a stream of at least Full HD size is heavy.
pub const HIGH_FRAME_RATE: u64 = 60;
/// Codec names, as stored by the probe, that are expensive to decode in software
/// at every size.
pub const EXPENSIVE_CODECS: [&str; 3] = ["hevc", "av1", "prores"];
/// Automatic candidates (waiting ones plus the running one) are bounded like an
/// explicit batch selection.
pub const MAX_AUTOMATIC_ENTRIES: usize = MAX_BATCH_ENTRIES;

/// Whether a probed source is heavy enough to get a preview proxy automatically
/// after import (only when the user enabled that preference).
///
/// Still images and audio-only media are never heavy. A moving video is heavy
/// when at least one of its video streams
/// - stores more pixels than 1920 x 1080 (rotation does not matter, so a
///   portrait 1080 x 1920 phone video is Full HD, not heavy),
/// - stores at least 1920 x 1080 pixels at a declared rate above 60 fps
///   (59.94 and 60 fps are not above), or
/// - uses one of [`EXPENSIVE_CODECS`] (HEVC, AV1, ProRes) at any size.
///
/// The decision uses probe metadata only and never touches the disk.
pub fn is_heavy_video(info: &MediaInfo) -> bool {
    if info.is_still_image {
        return false;
    }
    info.video.iter().any(|stream| {
        let pixels = u64::from(stream.width) * u64::from(stream.height);
        let high_rate = stream.frame_rate.is_some_and(|rate| {
            rate.den > 0 && u64::from(rate.num) > HIGH_FRAME_RATE * u64::from(rate.den)
        });
        pixels > FULL_HD_PIXELS
            || (pixels >= FULL_HD_PIXELS && high_rate)
            || EXPENSIVE_CODECS.contains(&stream.codec.as_str())
    })
}

/// One newly imported video waiting for automatic generation.
pub(super) struct Candidate {
    document: u64,
    media: MediaId,
    generation: u64,
    path: PathBuf,
    info: MediaInfo,
    cache: MediaCache,
    epoch: u64,
}

impl Candidate {
    /// Exact captured ownership: document, project member, library generation,
    /// source identity and cache owner/epoch. A probe still running for the
    /// recording sidecar keeps the candidate waiting; a failed one drops it.
    fn current(
        &self,
        document: u64,
        library: &MediaLibrary,
        project: &ct_model::Project,
        cache: &MediaCache,
        epoch: Option<u64>,
    ) -> bool {
        self.document == document
            && epoch == Some(self.epoch)
            && cache.same_owner(&self.cache)
            && project.media.iter().any(|item| {
                item.id == self.media && item.path == self.path && item.info == self.info
            })
            && library.get(self.media).is_some_and(|entry| {
                entry.generation() == self.generation
                    && entry.path == self.path
                    && entry.info.as_ref() == Some(&self.info)
                    && !matches!(entry.status, EntryStatus::Failed(_))
            })
    }
}

/// The candidate a running automatic job started from.
pub(super) struct Running {
    candidate: Candidate,
    preempted: bool,
}

impl Running {
    /// Explicit work or a capture took the native slot; no outcome is recorded.
    pub(super) fn preempted(&self) -> bool {
        self.preempted
    }

    pub(super) fn into_candidate(self) -> Candidate {
        self.candidate
    }
}

impl Manager {
    /// Captures one newly imported, probed video for automatic generation of the
    /// default profile under the library's current cache owner and epoch. The
    /// caller decides the preference and heaviness. Returns whether the candidate
    /// now waits. Nothing here touches the disk or starts native work;
    /// [`Manager::dispatch_automatic`] does that through the single job owner.
    /// A disabled cache, an audio-only or still source, an earlier outcome or
    /// ready proxy (also of an exact-path alias), running or deferred work for
    /// the same source and a duplicate are all refused. At most
    /// [`MAX_AUTOMATIC_ENTRIES`] candidates exist, the running one included.
    pub fn queue_automatic(
        &mut self,
        document: u64,
        library: &MediaLibrary,
        project: &ct_model::Project,
        media: MediaId,
    ) -> bool {
        let cache = library.proxy_cache();
        let Some(epoch) = cache.proxy_epoch() else {
            return false;
        };
        let Some(entry) = library.get(media) else {
            return false;
        };
        let Some(info) = entry.info.as_ref() else {
            return false;
        };
        let running = self.job.as_ref().is_some_and(|job| job.automatic.is_some());
        if info.is_still_image
            || info.video.is_empty()
            || self.automatic.len() + usize::from(running) >= MAX_AUTOMATIC_ENTRIES
            || self.automatic.iter().any(|other| {
                other.media == media || (other.path == entry.path && &other.info == info)
            })
            || self.has_proxy_work(media, &entry.path, info)
        {
            return false;
        }
        let candidate = Candidate {
            document,
            media,
            generation: entry.generation(),
            path: entry.path.clone(),
            info: info.clone(),
            cache: cache.clone(),
            epoch,
        };
        if !candidate.current(document, library, project, &cache, Some(epoch)) {
            return false;
        }
        self.automatic.push(candidate);
        true
    }

    /// Candidates still waiting for the native owner.
    pub fn automatic_waiting(&self) -> usize {
        self.automatic.len()
    }

    /// Drops every waiting candidate (the preference was switched off). A
    /// running job stays visible and cancellable like explicit work.
    pub fn discard_automatic(&mut self) {
        self.automatic.clear();
    }

    /// Any explicit or earlier automatic outcome (ready, removed, Cancelled or
    /// Failed) of this member or of an exact-path alias, or running or deferred
    /// work for the source, already decides it; automatic work never repeats or
    /// replaces that decision.
    fn has_proxy_work(&self, media: MediaId, path: &std::path::Path, info: &MediaInfo) -> bool {
        let same = |request: &Request| {
            request.media == media || (request.path == path && &request.info == info)
        };
        self.entries.contains_key(&media)
            || self.entries.values().any(|entry| same(&entry.request))
            || self
                .job
                .as_ref()
                .and_then(|job| job.request.as_ref())
                .is_some_and(same)
            || self
                .pending
                .as_ref()
                .is_some_and(|pending| same(&pending.request))
    }

    /// Lets explicit work or a capture own the native slot: a running automatic
    /// job is cancelled without recording an outcome, and its candidate waits
    /// again at the front of the queue once the worker has retired. A job the
    /// user already cancelled, or whose owner went stale, is left alone. Returns
    /// whether a job was preempted now.
    pub fn preempt_automatic(&mut self) -> bool {
        let Some(job) = &mut self.job else {
            return false;
        };
        let Some(running) = &mut job.automatic else {
            return false;
        };
        if running.preempted || job.cancel.load(Ordering::Acquire) {
            return false;
        }
        running.preempted = true;
        job.cancel.store(true, Ordering::Release);
        (job.repaint)();
        true
    }

    /// Expires candidates of a closed or replaced document, removed or replaced
    /// media, a changed cache owner/epoch and sources that meanwhile got a proxy.
    pub(super) fn validate_automatic(
        &mut self,
        document: u64,
        library: &MediaLibrary,
        project: &ct_model::Project,
        cache: &MediaCache,
        epoch: Option<u64>,
    ) {
        let automatic = std::mem::take(&mut self.automatic);
        self.automatic = automatic
            .into_iter()
            .filter(|candidate| {
                candidate.current(document, library, project, cache, epoch)
                    && !self.has_proxy_work(candidate.media, &candidate.path, &candidate.info)
            })
            .collect();
    }

    /// Starts the oldest ready candidate when no explicit job, deferred work or
    /// batch owns the native slot. Call after [`Manager::poll`] each frame, and
    /// not while the app holds automatic work (capture, batch picker); `repaint`
    /// wakes the UI for progress and completion exactly like an explicit Generate.
    pub fn dispatch_automatic(
        &mut self,
        document: u64,
        library: &MediaLibrary,
        project: &ct_model::Project,
        repaint: Repaint,
    ) {
        if self.automatic.is_empty() {
            return;
        }
        let cache = library.proxy_cache();
        self.validate_automatic(document, library, project, &cache, cache.proxy_epoch());
        if self.job.is_some() || self.pending.is_some() || self.batch_active() {
            return;
        }
        // A source whose sidecar is still being analyzed waits; later ones may go.
        let Some(at) = self.automatic.iter().position(|candidate| {
            library
                .get(candidate.media)
                .is_some_and(|entry| entry.status == EntryStatus::Ready)
        }) else {
            return;
        };
        let candidate = self.automatic.remove(at);
        let Some(request) = library
            .proxy_request(document, candidate.media)
            .filter(|request| {
                request.generation == candidate.generation
                    && request.is_current(document, library, project)
            })
        else {
            return;
        };
        match self.launch_with_epoch(
            candidate.cache.clone(),
            Some(request),
            Kind::Generate(Profile::default()),
            repaint,
            Some(candidate.epoch),
        ) {
            Ok(()) => {
                self.job.as_mut().unwrap().automatic = Some(Running {
                    candidate,
                    preempted: false,
                });
            }
            // Nothing started: no worker, entry or cache reservation exists.
            Err(error) => log::warn!("automatic preview proxy did not start: {error:?}"),
        }
    }
}
