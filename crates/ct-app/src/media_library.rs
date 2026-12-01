//! Runtime cache for media: background analysis (probing, thumbnails, waveforms) and
//! textures. The project's media list is the source of truth; entries that are still
//! being analyzed or failed to import exist only here.

use std::collections::HashMap;
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crossbeam_channel::{Receiver, Sender, unbounded};
use ct_media::{VideoFrame, Waveform};
use ct_model::cursor::CursorTrack;
use ct_model::cursor::RecordingMarker;
use ct_model::media::stream_title;
use ct_model::recording_drawing::RecordingDrawings;
use ct_model::{MediaId, MediaInfo, MediaItem, MediaKind, Project, Time};
use egui::{ColorImage, Context, TextureHandle, TextureOptions};

/// Thumbnail size (fits a 16:9 tile at 2× scale).
const THUMB_SIZE: (u32, u32) = (320, 180);
/// Waveform resolution.
const WAVEFORM_BUCKETS_PER_SECOND: u32 = 100;
const WORKER_THREADS: usize = 2;
/// egui answers a worker's immediate repaint request with two frames, the one that
/// polls the result and the next; the library settles only after both.
const SETTLE_POLLS: u8 = 2;

/// File extensions offered in the import dialog (anything FFmpeg reads also works
/// through "All files" and drag & drop).
pub const MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "mov", "mkv", "avi", "webm", "wmv", "flv", "m4v", "mpg", "mpeg", "ts", "mts", "m2ts",
    "3gp", "ogv", "mxf", "vob", "gif", "mp3", "wav", "m4a", "aac", "flac", "ogg", "oga", "opus",
    "wma", "aif", "aiff", "ac3", "png", "jpg", "jpeg", "bmp", "webp", "tif", "tiff", "tga", "avif",
];

#[derive(Debug, Clone, PartialEq)]
pub enum EntryStatus {
    Analyzing,
    Ready,
    Failed(String),
}

pub struct MediaEntry {
    generation: u64,
    refresh: Option<crate::media_cache::RefreshTicket>,
    pub id: MediaId,
    pub path: PathBuf,
    pub name: String,
    pub info: Option<MediaInfo>,
    pub status: EntryStatus,
    pub thumbnail: Option<TextureHandle>,
    /// A queued thumbnail is distinct from a settled, unavailable thumbnail.
    pub thumbnail_pending: bool,
    cursor: Option<PathBuf>,
    /// Source-time markers recovered in the worker, ready for new clip instances.
    pub recording_markers: Vec<RecordingMarker>,
    pub recording_drawings: RecordingDrawings,
    pub recording_marker_error: Option<String>,
    /// Waveform of the first audio stream (media bin, audio preview).
    pub waveform: Option<Arc<Waveform>>,
    /// Waveforms of all audio streams by stream index.
    pub stream_waveforms: HashMap<usize, Arc<Waveform>>,
    /// The file is named as an editing copy and does not open as one
    /// (`ct_media::editing_copy`): it is there, and it is not read.
    refused: bool,
    /// What the project's item says about where its content comes from.
    pub provenance: Option<ct_model::provenance::Provenance>,
}

impl MediaEntry {
    /// Whether the file is named as an editing copy and is not one.
    pub fn is_refused_copy(&self) -> bool {
        self.refused
    }

    /// Runtime identity changes whenever a media source is replaced or reloaded.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The configured input log, including a settled log with no events.
    pub(crate) fn cursor_path(&self) -> Option<&Path> {
        self.cursor.as_deref()
    }

    pub fn kind(&self) -> Option<MediaKind> {
        self.info.as_ref().and_then(MediaInfo::kind)
    }

    /// Waveform of audio stream `stream` (a recording's clips play different streams).
    pub fn stream_waveform(&self, stream: usize) -> Option<&Arc<Waveform>> {
        self.stream_waveforms.get(&stream)
    }
}

#[derive(Clone)]
enum Job {
    Probe(MediaId, u64, PathBuf),
    /// The stream, its clockwise display rotation and the source time.
    Thumbnail(
        MediaId,
        u64,
        PathBuf,
        Option<usize>,
        i32,
        Time,
        Option<crate::media_cache::RefreshTicket>,
    ),
    Waveform(
        MediaId,
        u64,
        PathBuf,
        usize,
        Option<crate::media_cache::RefreshTicket>,
    ),
    Markers(MediaId, u64, PathBuf),
    /// A file of a project that is named as an editing copy: whether it opens.
    Copy(MediaId, u64, PathBuf),
}

enum JobResult {
    /// The media info and the cursor log found next to the file.
    Probed(MediaId, Result<(MediaInfo, Option<PathBuf>), String>),
    Thumbnail(MediaId, Result<VideoFrame, String>),
    Waveform(MediaId, usize, Result<Waveform, String>),
    Markers(
        MediaId,
        Result<(Vec<RecordingMarker>, RecordingDrawings), String>,
        PathBuf,
    ),
    Copy(MediaId, Result<(), String>),
}

pub struct MediaLibrary {
    cache: crate::media_cache::MediaCache,
    entries: Vec<MediaEntry>,
    next_id: u64,
    reserved_ids: ct_model::media::MediaIdReservations,
    jobs: Sender<Job>,
    results: Receiver<(u64, JobResult)>,
    cancel: Arc<AtomicBool>,
    /// Probed items not yet added to the project.
    ready: Vec<MediaItem>,
    next_generation: u64,
    /// Polls still to run for results received lately (see [`SETTLE_POLLS`]).
    settling: u8,
}

impl MediaLibrary {
    pub fn new(ctx: &Context) -> Self {
        Self::new_with_cache(ctx, None)
    }

    pub fn new_with_cache(ctx: &Context, config: Option<crate::media_cache::CacheConfig>) -> Self {
        let cache = crate::media_cache::MediaCache::default();
        cache.configure(config);
        let (jobs_tx, jobs_rx) = unbounded::<Job>();
        let (results_tx, results_rx) = unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        for i in 0..WORKER_THREADS {
            let jobs = jobs_rx.clone();
            let results = results_tx.clone();
            let ctx = ctx.clone();
            let cancel = cancel.clone();
            let cache = cache.clone();
            std::thread::Builder::new()
                .name(format!("media-worker-{i}"))
                .spawn(move || worker(jobs, results, ctx, cancel, cache))
                .expect("spawning a media worker");
        }
        Self {
            cache,
            entries: Vec::new(),
            next_id: 1,
            reserved_ids: Default::default(),
            jobs: jobs_tx,
            results: results_rx,
            cancel,
            ready: Vec::new(),
            next_generation: 0,
            settling: 0,
        }
    }

    pub fn proxy_cache(&self) -> crate::media_cache::MediaCache {
        self.cache.clone()
    }

    pub fn proxy_request(&self, document: u64, media: MediaId) -> Option<crate::proxies::Request> {
        let entry = self.get(media)?;
        let info = entry.info.as_ref()?;
        if !matches!(entry.status, EntryStatus::Ready) {
            return None;
        }
        Some(crate::proxies::Request {
            document,
            media,
            generation: entry.generation,
            path: entry.path.clone(),
            info: info.clone(),
            refresh: entry.refresh.clone(),
        })
    }

    pub fn configure_cache(&mut self, config: Option<crate::media_cache::CacheConfig>) {
        let previous = self.cache.proxy_epoch();
        self.cache.configure(config);
        if self.cache.proxy_epoch() == previous {
            return;
        }
        // A prepared refresh token belongs to its cache generation. Renew only
        // existing explicit-refresh associations after this explicit configuration
        // action; exact-path aliases share one new lazy ticket. No file I/O here.
        let mut tickets = HashMap::new();
        for entry in &mut self.entries {
            if entry.refresh.is_some() {
                let ticket = tickets
                    .entry(entry.path.clone())
                    .or_insert_with(|| self.cache.refresh_ticket(&entry.path));
                entry.refresh = Some(ticket.clone());
            }
        }
    }

    /// Replaces the cache with the media of a (newly opened) project.
    pub fn reset_for(&mut self, project: &Project) {
        self.entries.clear();
        self.ready.clear();
        self.reserved_ids = Default::default();
        self.next_id = 1;
        self.observe_project(project);
        for item in &project.media {
            self.track(item);
        }
    }

    /// Makes sure every project media item has a cache entry (e.g. after undo of a
    /// removal). Cheap when nothing is missing.
    pub fn sync(&mut self, project: &Project) {
        self.observe_project(project);
        for item in &project.media {
            // Replacing or undoing a replacement keeps the ID. Drop decoded assets
            // and ignore any late worker result from the previous generation.
            if self.get(item.id).is_some_and(|e| {
                e.path != item.path
                    || e.info.as_ref() != Some(&item.info)
                    || e.cursor != item.cursor
                    || e.provenance != item.provenance
                    // A file that is there and refused stays refused until it is
                    // replaced; trying again every frame would not change it.
                    || (matches!(e.status, EntryStatus::Failed(_))
                        && !e.refused
                        && item.path.is_file())
            }) {
                self.entries.retain(|e| e.id != item.id);
                self.ready.retain(|m| m.id != item.id);
            }
            if self.get(item.id).is_none() {
                self.track(item);
            }
        }
    }

    /// Retires runtime assets after an accepted explicit source replacement.
    /// All exact-path aliases share the same refreshed source revision.
    pub fn reload_path(&mut self, project: &Project, path: &Path) {
        let targets: Vec<_> = project
            .media
            .iter()
            .filter(|item| item.path == path)
            .collect();
        if targets.is_empty() {
            return;
        }
        // Ticket allocation and entry retirement do no filesystem work. The
        // replacement dialog already accepted a successful probe; fresh reads
        // and revision preparation belong to the media workers.
        let ticket = self.cache.refresh_ticket(path);
        self.entries
            .retain(|entry| !targets.iter().any(|item| item.id == entry.id));
        self.ready
            .retain(|entry| !targets.iter().any(|item| item.id == entry.id));
        for item in targets {
            self.track_ready(item, true, Some(ticket.clone()));
        }
    }

    fn track(&mut self, item: &MediaItem) {
        self.track_ready(item, item.path.is_file(), None);
    }

    fn track_ready(
        &mut self,
        item: &MediaItem,
        available: bool,
        ticket: Option<crate::media_cache::RefreshTicket>,
    ) {
        let generation = self.next_generation;
        self.next_generation += 1;
        let mut status = if available {
            EntryStatus::Ready
        } else {
            EntryStatus::Failed(format!("missing file: {}", item.path.display()))
        };
        let thumbnail_pending = status == EntryStatus::Ready
            && self.queue_assets_with_ticket(
                item.id,
                generation,
                &item.path,
                &item.info,
                ticket.clone(),
            );
        let mut recording_marker_error = None;
        if status == EntryStatus::Ready
            && let Some(cursor) = &item.cursor
        {
            match self
                .jobs
                .send(Job::Markers(item.id, generation, cursor.clone()))
            {
                Ok(()) => status = EntryStatus::Analyzing,
                Err(error) => recording_marker_error = Some(error.to_string()),
            }
        }
        // The stored description of a project's file is not read from the file
        // again. A file named as an editing copy is opened once, so that one that
        // was replaced by something else is said to be, here and not only where a
        // picture stays black.
        if available && ct_media::editing_copy::named(&item.path) {
            let _ = self
                .jobs
                .send(Job::Copy(item.id, generation, item.path.clone()));
        }
        self.entries.push(MediaEntry {
            generation,
            refresh: ticket,
            id: item.id,
            path: item.path.clone(),
            name: item.name.clone(),
            info: Some(item.info.clone()),
            status,
            thumbnail: None,
            thumbnail_pending,
            cursor: item.cursor.clone(),
            recording_markers: Vec::new(),
            recording_drawings: RecordingDrawings::default(),
            recording_marker_error,
            waveform: None,
            stream_waveforms: HashMap::new(),
            refused: false,
            provenance: item.provenance.clone(),
        });
        self.reserved_ids.reserve(item.id);
        self.next_id = self.next_id.max(item.id.0.checked_add(1).unwrap_or(1));
    }

    pub fn entries(&self) -> &[MediaEntry] {
        &self.entries
    }

    pub fn get(&self, id: MediaId) -> Option<&MediaEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub(crate) fn has_pending_ready(&self) -> bool {
        !self.ready.is_empty()
    }

    pub fn is_busy(&self) -> bool {
        self.entries
            .iter()
            .any(|e| e.status == EntryStatus::Analyzing || e.thumbnail_pending)
    }

    /// Whether a worker result arrived within the last [`SETTLE_POLLS`] polls: the
    /// repaints it asked for may still be running. Tests waiting for an idle UI wait
    /// for this besides [`Self::is_busy`].
    pub fn is_settling(&self) -> bool {
        self.settling > 0
    }

    /// Reserves an ID for generated media without colliding with pending probes.
    pub fn reserve_id(&mut self, project: &Project) -> MediaId {
        self.observe_project(project);
        self.fresh_id()
    }

    /// Merge metadata ownership without starting analysis or touching files.
    pub fn observe_project(&mut self, project: &Project) {
        let ids = project.media_id_reservations();
        self.next_id = self.next_id.max(ids.maximum().checked_add(1).unwrap_or(1));
        self.reserved_ids.extend(&ids);
    }

    /// An asset edit must exclude in-flight probes and generated reservations as
    /// well as the complete root, even when its editable view is a nested group.
    pub fn reservations_for(&mut self, project: &Project) -> ct_model::media::MediaIdReservations {
        self.observe_project(project);
        self.reserved_ids.clone()
    }

    fn fresh_id(&mut self) -> MediaId {
        let id = self.reserved_ids.allocate_from(self.next_id);
        self.next_id = id.0.checked_add(1).unwrap_or(1);
        id
    }

    /// A cache entry can outlive removal or undo. Explicitly importing that file
    /// again must create a new project item. Keep in-flight imports for adoption.
    pub fn prepare_reimport(&mut self, paths: &[PathBuf], owned: &[MediaId]) {
        self.entries.retain(|entry| {
            (entry.status == EntryStatus::Analyzing && entry.info.is_none())
                || owned.contains(&entry.id)
                || !paths.contains(&entry.path)
                || self.ready.iter().any(|item| item.id == entry.id)
        });
    }

    /// Starts analyzing files (ignoring ones already known). Successfully probed
    /// files are handed out by [`MediaLibrary::take_ready`]. A path the project
    /// cannot store fails at once and is never probed.
    pub fn import(&mut self, paths: impl IntoIterator<Item = PathBuf>) -> Vec<MediaId> {
        let mut added = Vec::new();
        for path in paths {
            if path.is_dir() || self.entries.iter().any(|e| e.path == path) {
                continue;
            }
            let id = self.fresh_id();
            let generation = self.next_generation;
            self.next_generation += 1;
            let status = if storable_path(&path) {
                let _ = self.jobs.send(Job::Probe(id, generation, path.clone()));
                EntryStatus::Analyzing
            } else {
                log::warn!("cannot import {}: path is not Unicode", path.display());
                EntryStatus::Failed(ct_i18n::tr("media-path-unstorable"))
            };
            self.entries.push(MediaEntry {
                generation,
                refresh: None,
                id,
                name: file_name(&path),
                path,
                info: None,
                status,
                thumbnail: None,
                thumbnail_pending: false,
                cursor: None,
                recording_markers: Vec::new(),
                recording_drawings: RecordingDrawings::default(),
                recording_marker_error: None,
                waveform: None,
                stream_waveforms: HashMap::new(),
                refused: false,
                provenance: None,
            });
            added.push(id);
        }
        added
    }

    /// A recorder's explicit log path takes precedence over sidecar discovery.
    pub fn import_recording(&mut self, path: PathBuf, cursor: PathBuf) -> Vec<MediaId> {
        let added = self.import([path.clone()]);
        if let Some(entry) = self.entries.iter().find(|entry| entry.path == path) {
            self.use_recording_cursor(entry.id, &cursor);
        }
        added
    }

    pub(crate) fn use_recording_cursor(&mut self, id: MediaId, cursor: &Path) {
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) else {
            return;
        };
        if (entry.cursor.as_deref() == Some(cursor) && entry.recording_marker_error.is_none())
            || matches!(entry.status, EntryStatus::Failed(_))
        {
            return;
        }
        entry.cursor = Some(cursor.to_owned());
        if let Some(item) = self.ready.iter_mut().find(|item| item.id == entry.id) {
            item.cursor = Some(cursor.to_owned());
        }
        if entry.info.is_some() {
            entry.recording_markers.clear();
            entry.recording_drawings = Default::default();
            entry.recording_marker_error = None;
            match self
                .jobs
                .send(Job::Markers(entry.id, entry.generation, cursor.to_owned()))
            {
                Ok(()) => entry.status = EntryStatus::Analyzing,
                Err(error) => {
                    entry.status = EntryStatus::Ready;
                    entry.recording_marker_error = Some(error.to_string());
                }
            }
        }
    }

    /// Items that finished probing since the last call; the app adds them to the project.
    pub fn take_ready(&mut self) -> Vec<MediaItem> {
        std::mem::take(&mut self.ready)
    }

    /// Hands out `item` as if it had just been probed (tests).
    #[cfg(test)]
    pub(crate) fn push_ready(&mut self, item: MediaItem) {
        self.ready.push(item);
    }

    /// Forgets failed entries (they are not part of the project).
    pub fn remove_failed(&mut self, id: MediaId) {
        self.entries
            .retain(|e| !(e.id == id && matches!(e.status, EntryStatus::Failed(_))));
    }

    /// Returns whether a thumbnail was successfully queued.
    fn queue_assets(&self, id: MediaId, generation: u64, path: &Path, info: &MediaInfo) -> bool {
        self.queue_assets_with_ticket(id, generation, path, info, None)
    }

    fn queue_assets_with_ticket(
        &self,
        id: MediaId,
        generation: u64,
        path: &Path,
        info: &MediaInfo,
        ticket: Option<crate::media_cache::RefreshTicket>,
    ) -> bool {
        let Some(kind) = info.kind() else {
            return false;
        };
        let thumbnail_pending = if kind != MediaKind::Audio {
            let at = if kind == MediaKind::Image {
                Time::ZERO
            } else {
                // Skip fade-ins and black first frames.
                (info.duration / 10).min(Time::from_seconds(1.0))
            };
            // Bin tiles, filmstrip fallbacks and zoom previews show it upright.
            let video = info.video.first();
            self.jobs
                .send(Job::Thumbnail(
                    id,
                    generation,
                    path.to_owned(),
                    video.map(|video| video.index),
                    video.map_or(0, |video| video.rotation),
                    at,
                    ticket.clone(),
                ))
                .is_ok()
        } else {
            false
        };
        // Every stream: the clips of a recording play the system audio and the microphone.
        for audio in &info.audio {
            let _ = self.jobs.send(Job::Waveform(
                id,
                generation,
                path.to_owned(),
                audio.index,
                ticket.clone(),
            ));
        }
        thumbnail_pending
    }

    /// Applies finished background results. Call once per frame.
    pub fn poll(&mut self, ctx: &Context) {
        let results: Vec<_> = self.results.try_iter().collect();
        // Also a result that is dropped below came with a repaint request.
        self.settling = if results.is_empty() {
            self.settling.saturating_sub(1)
        } else {
            SETTLE_POLLS
        };
        for (generation, result) in results {
            let id = match &result {
                JobResult::Probed(id, _)
                | JobResult::Thumbnail(id, _)
                | JobResult::Waveform(id, _, _)
                | JobResult::Copy(id, _)
                | JobResult::Markers(id, ..) => *id,
            };
            if !self.get(id).is_some_and(|e| e.generation == generation) {
                continue;
            }
            match result {
                JobResult::Probed(id, Ok((info, cursor))) => {
                    let Some(index) = self.entries.iter().position(|e| e.id == id) else {
                        continue;
                    };
                    let (path, name) = (
                        self.entries[index].path.clone(),
                        self.entries[index].name.clone(),
                    );
                    let thumbnail_pending = self.queue_assets(id, generation, &path, &info);
                    let entry = &mut self.entries[index];
                    entry.info = Some(info.clone());
                    entry.status = EntryStatus::Ready;
                    entry.thumbnail_pending = thumbnail_pending;
                    let cursor = entry.cursor.clone().or(cursor);
                    entry.cursor = cursor.clone();
                    if let Some(path) = &cursor {
                        match self.jobs.send(Job::Markers(id, generation, path.clone())) {
                            Ok(()) => entry.status = EntryStatus::Analyzing,
                            Err(error) => entry.recording_marker_error = Some(error.to_string()),
                        }
                    }
                    self.ready.push(MediaItem {
                        id,
                        path,
                        name,
                        info,
                        cursor,
                        provenance: None,
                    });
                }
                JobResult::Probed(id, Err(err)) => {
                    if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                        log::warn!("cannot import {}: {err}", entry.path.display());
                        entry.status = EntryStatus::Failed(err);
                    }
                }
                JobResult::Thumbnail(id, Ok(frame)) => {
                    if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                        entry.thumbnail_pending = false;
                        let image = ColorImage::from_rgba_unmultiplied(
                            [frame.width as usize, frame.height as usize],
                            &frame.rgba,
                        );
                        entry.thumbnail = Some(ctx.load_texture(
                            format!("thumb-{}", id.0),
                            image,
                            TextureOptions::LINEAR,
                        ));
                    }
                }
                JobResult::Waveform(id, stream, Ok(waveform)) => {
                    if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                        let waveform = Arc::new(waveform);
                        let first = entry
                            .info
                            .as_ref()
                            .and_then(|i| i.audio.first())
                            .map(|a| a.index);
                        if first == Some(stream) {
                            entry.waveform = Some(waveform.clone());
                        }
                        entry.stream_waveforms.insert(stream, waveform);
                    }
                }
                JobResult::Thumbnail(id, Err(err)) => {
                    if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                        entry.thumbnail_pending = false;
                    }
                    log::debug!("thumbnail analysis failed: {err}");
                }
                JobResult::Waveform(_, _, Err(err)) => {
                    log::debug!("media analysis step failed: {err}");
                }
                JobResult::Copy(_, Ok(())) => {}
                JobResult::Copy(id, Err(err)) => {
                    if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
                        log::warn!("{} is no editing copy: {err}", entry.path.display());
                        entry.status = EntryStatus::Failed(ct_i18n::tr("media-copy-refused"));
                        entry.refused = true;
                    }
                }
                JobResult::Markers(id, result, path) => {
                    if let Some(entry) = self
                        .entries
                        .iter_mut()
                        .find(|entry| entry.id == id && entry.cursor.as_ref() == Some(&path))
                    {
                        entry.status = EntryStatus::Ready;
                        match result {
                            Ok((markers, drawings)) => {
                                entry.recording_markers = markers;
                                entry.recording_drawings = drawings;
                            }
                            Err(error) => entry.recording_marker_error = Some(error),
                        }
                    }
                }
            }
        }
    }
}

impl Drop for MediaLibrary {
    fn drop(&mut self) {
        // Workers exit once the job channel closes; long waveform jobs stop early.
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Project files store media paths as Unicode text. A path that is not (such as a
/// Windows name with an unpaired surrogate) may still decode, but once it is part
/// of the project every save and recovery checkpoint fails.
pub(crate) fn storable_path(path: &Path) -> bool {
    path.to_str().is_some()
}

/// The cursor log the recorder wrote next to a screen recording (same name with the
/// cursor extension), so that a recording imported by hand still shows its pointer.
/// Only the recorder's own output qualifies: a Matroska file with a screen stream of
/// the size the log was recorded at. Files that merely share the name, such as an
/// export of the recording (with the pointer in its pixels), get none.
pub fn cursor_sidecar(path: &Path, info: &MediaInfo) -> Option<PathBuf> {
    // The header is the first, short line of the log.
    const HEADER_LIMIT: u64 = 1024;
    // The recorder always writes Matroska files.
    const RECORDING_EXT: &str = "mkv";
    if info.is_still_image
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(RECORDING_EXT))
    {
        return None;
    }
    let video = info
        .video
        .iter()
        .find(|v| stream_title::matches(v.title.as_deref(), stream_title::SCREEN))?;
    let sidecar = path.with_extension(ct_brand::CURSOR_EXT);
    let file = std::fs::File::open(&sidecar).ok()?;
    let mut header = String::new();
    std::io::BufReader::new(file.take(HEADER_LIMIT))
        .read_line(&mut header)
        .ok()?;
    let size = CursorTrack::parse(header.as_bytes()).size;
    (size == [video.width, video.height]).then_some(sidecar)
}

/// Thumbnail and waveform lookups by media id (used by timeline drawing).
pub fn asset_index(library: &MediaLibrary) -> HashMap<MediaId, &MediaEntry> {
    library.entries().iter().map(|e| (e.id, e)).collect()
}

fn worker(
    jobs: Receiver<Job>,
    results: Sender<(u64, JobResult)>,
    ctx: Context,
    cancel: Arc<AtomicBool>,
    cache: crate::media_cache::MediaCache,
) {
    for job in jobs {
        let (generation, result) = contained(job, |job| run(job, &cancel, &cache));
        if results.send((generation, result)).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// A panicking decoder must not end its worker (the pool is small) or leave its
/// entry analyzing forever: the job reports a failure instead.
fn contained(job: Job, analyze: impl FnOnce(Job) -> (u64, JobResult)) -> (u64, JobResult) {
    let retained = job.clone();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| analyze(job))).unwrap_or_else(
        |payload| {
            let message = payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "media analysis panicked".into());
            retained.failed(message)
        },
    )
}

impl Job {
    /// The result this job reports when its analysis fails without returning.
    fn failed(self, message: String) -> (u64, JobResult) {
        match self {
            Job::Probe(id, generation, _) => (generation, JobResult::Probed(id, Err(message))),
            Job::Thumbnail(id, generation, ..) => {
                (generation, JobResult::Thumbnail(id, Err(message)))
            }
            Job::Waveform(id, generation, _, stream, _) => {
                (generation, JobResult::Waveform(id, stream, Err(message)))
            }
            Job::Markers(id, generation, path) => {
                (generation, JobResult::Markers(id, Err(message), path))
            }
            Job::Copy(id, generation, _) => (generation, JobResult::Copy(id, Err(message))),
        }
    }
}

fn run(job: Job, cancel: &AtomicBool, cache: &crate::media_cache::MediaCache) -> (u64, JobResult) {
    match job {
        Job::Probe(id, generation, path) => (
            generation,
            JobResult::Probed(
                id,
                // A long duration scan stops when the library goes away.
                ct_media::probe_cancellable(&path, cancel)
                    .map(|info| {
                        let cursor = cursor_sidecar(&path, &info);
                        (info, cursor)
                    })
                    .map_err(|e| e.to_string()),
            ),
        ),
        Job::Thumbnail(id, generation, path, stream, rotation, at, ticket) => (
            generation,
            JobResult::Thumbnail(
                id,
                cache.thumbnail_display_with_ticket(
                    &path,
                    stream,
                    at,
                    rotation,
                    [THUMB_SIZE.0, THUMB_SIZE.1],
                    ticket.as_ref(),
                    || {
                        ct_media::thumbnail_display(
                            &path,
                            stream,
                            at,
                            rotation,
                            THUMB_SIZE.0,
                            THUMB_SIZE.1,
                        )
                        .map_err(|e| e.to_string())
                    },
                ),
            ),
        ),
        Job::Waveform(id, generation, path, stream, ticket) => (
            generation,
            JobResult::Waveform(
                id,
                stream,
                cache.waveform_with_ticket(
                    &path,
                    stream,
                    WAVEFORM_BUCKETS_PER_SECOND,
                    ticket.as_ref(),
                    || {
                        ct_media::waveform(&path, Some(stream), WAVEFORM_BUCKETS_PER_SECOND, cancel)
                            .map_err(|e| e.to_string())
                    },
                ),
            ),
        ),
        Job::Copy(id, generation, path) => (
            generation,
            JobResult::Copy(
                id,
                ct_media::probe_cancellable(&path, cancel)
                    .map(drop)
                    .map_err(|e| e.to_string()),
            ),
        ),
        Job::Markers(id, generation, path) => (
            generation,
            JobResult::Markers(
                id,
                CursorTrack::load_markers(&path)
                    .and_then(|markers| {
                        RecordingDrawings::load(&path).map(|drawings| (markers, drawings))
                    })
                    .map_err(|e| e.to_string()),
                path,
            ),
        ),
    }
}

#[cfg(test)]
#[path = "media_library/markers_tests.rs"]
mod markers_tests;

#[cfg(test)]
#[path = "media_library/thumbnail_tests.rs"]
mod thumbnail_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::FrameRate;
    use ct_model::cursor::CursorWriter;
    use ct_model::media::VideoStreamInfo;

    #[test]
    fn thumbnail_pending_settles_on_success_or_error_and_ignores_stale_results() {
        for succeeds in [false, true] {
            let (jobs, queued) = unbounded();
            let (tx, results) = unbounded();
            let mut library = MediaLibrary {
                cache: Default::default(),
                entries: Vec::new(),
                next_id: 1,
                reserved_ids: Default::default(),
                jobs,
                results,
                cancel: Arc::new(AtomicBool::new(false)),
                ready: Vec::new(),
                next_generation: 2,
                settling: 0,
            };
            let ctx = Context::default();
            let id = library.import([PathBuf::from("thumbnail-state.mkv")])[0];
            assert!(library.is_busy(), "the probe is pending");
            assert!(matches!(queued.try_recv(), Ok(Job::Probe(..))));
            let generation = library.get(id).unwrap().generation;
            tx.send((generation, JobResult::Probed(id, Ok((screen(2, 2), None)))))
                .unwrap();
            library.poll(&ctx);
            assert_eq!(library.get(id).unwrap().status, EntryStatus::Ready);
            assert!(library.get(id).unwrap().thumbnail_pending);
            assert!(library.is_busy(), "Ready still has a pending thumbnail");
            assert!(matches!(queued.try_recv(), Ok(Job::Thumbnail(..))));
            let frame = || VideoFrame {
                pts: Time::ZERO,
                width: 2,
                height: 2,
                rgba: vec![255; 16],
            };
            for stale in [Ok(frame()), Err("old decode failure".into())] {
                tx.send((generation - 1, JobResult::Thumbnail(id, stale)))
                    .unwrap();
                library.poll(&ctx);
                let entry = library.get(id).unwrap();
                assert!(entry.thumbnail_pending);
                assert!(entry.thumbnail.is_none());
                assert!(
                    library.is_busy(),
                    "an old generation cannot settle this job"
                );
            }
            let result = if succeeds {
                Ok(frame())
            } else {
                Err("decode failure".into())
            };
            tx.send((generation, JobResult::Thumbnail(id, result)))
                .unwrap();
            library.poll(&ctx);
            let entry = library.get(id).unwrap();
            assert!(!entry.thumbnail_pending);
            assert_eq!(entry.thumbnail.is_some(), succeeds);
            assert_eq!(entry.status, EntryStatus::Ready);
            assert!(
                !library.is_busy(),
                "success and failure both settle the spinner"
            );
        }
    }

    #[test]
    fn a_disconnected_thumbnail_queue_does_not_leave_media_busy() {
        let (jobs, queued) = unbounded();
        let (tx, results) = unbounded();
        let mut library = MediaLibrary {
            cache: Default::default(),
            entries: Vec::new(),
            next_id: 1,
            reserved_ids: Default::default(),
            jobs,
            results,
            cancel: Arc::new(AtomicBool::new(false)),
            ready: Vec::new(),
            next_generation: 0,
            settling: 0,
        };
        let ctx = Context::default();
        let id = library.import([PathBuf::from("thumbnail-disconnected.mkv")])[0];
        let generation = library.get(id).unwrap().generation;
        drop(queued);
        tx.send((generation, JobResult::Probed(id, Ok((screen(2, 2), None)))))
            .unwrap();
        library.poll(&ctx);
        assert_eq!(library.get(id).unwrap().status, EntryStatus::Ready);
        assert!(!library.get(id).unwrap().thumbnail_pending);
        assert!(!library.is_busy());
    }

    #[test]
    fn received_results_settle_over_both_frames_egui_runs_for_them() {
        let (jobs, _queued) = unbounded();
        let (tx, results) = unbounded();
        let mut library = MediaLibrary {
            cache: Default::default(),
            entries: Vec::new(),
            next_id: 1,
            reserved_ids: Default::default(),
            jobs,
            results,
            cancel: Arc::new(AtomicBool::new(false)),
            ready: Vec::new(),
            next_generation: 0,
            settling: 0,
        };
        let ctx = Context::default();
        let id = library.import([PathBuf::from("settle.mkv")])[0];
        library.poll(&ctx);
        assert!(!library.is_settling(), "nothing received yet");
        let generation = library.get(id).unwrap().generation;
        tx.send((generation, JobResult::Probed(id, Ok((screen(2, 2), None)))))
            .unwrap();
        library.poll(&ctx);
        let frame = VideoFrame {
            pts: Time::ZERO,
            width: 2,
            height: 2,
            rgba: vec![255; 16],
        };
        tx.send((generation, JobResult::Thumbnail(id, Ok(frame))))
            .unwrap();
        library.poll(&ctx);
        assert!(!library.is_busy(), "the spinner settles with the thumbnail");
        assert!(
            library.is_settling(),
            "settled, but the repaint the thumbnail asked for is still running"
        );
        library.poll(&ctx);
        assert!(library.is_settling(), "egui runs a second frame");
        library.poll(&ctx);
        assert!(!library.is_settling(), "settled after both frames");

        // A result of another generation is dropped, but asked for frames as well.
        tx.send((
            generation + 1,
            JobResult::Thumbnail(id, Err("stale".into())),
        ))
        .unwrap();
        library.poll(&ctx);
        assert!(library.get(id).unwrap().thumbnail.is_some());
        assert!(library.is_settling());
        library.poll(&ctx);
        library.poll(&ctx);
        assert!(!library.is_settling());
    }

    #[test]
    fn replacement_and_undo_discard_stale_worker_results() {
        let (jobs, _) = unbounded();
        let (tx, results) = unbounded();
        let mut library = MediaLibrary {
            cache: Default::default(),
            entries: Vec::new(),
            next_id: 1,
            reserved_ids: Default::default(),
            jobs,
            results,
            cancel: Arc::new(AtomicBool::new(false)),
            ready: Vec::new(),
            next_generation: 0,
            settling: 0,
        };
        let ctx = Context::default();
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: MediaId(1),
            path: "missing-old.mkv".into(),
            name: "Old".into(),
            info: screen(1280, 720),
            cursor: None,
            provenance: None,
        });
        library.sync(&project);
        let old = library.get(MediaId(1)).unwrap().generation;
        project.media[0].path = "missing-new.mkv".into();
        library.sync(&project);
        let new = library.get(MediaId(1)).unwrap().generation;
        assert_ne!(old, new);
        tx.send((
            old,
            JobResult::Probed(MediaId(1), Ok((screen(320, 180), None))),
        ))
        .unwrap();
        library.poll(&ctx);
        assert_eq!(
            library
                .get(MediaId(1))
                .unwrap()
                .info
                .as_ref()
                .unwrap()
                .video[0]
                .width,
            1280
        );
        // Relinking can restore the same path and metadata after a file was moved
        // back. The failure state must not survive merely because the ID matches.
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let restored = std::env::temp_dir().join(format!("ct-restored-{stamp}.mkv"));
        project.media[0].path = restored.clone();
        library.sync(&project);
        assert!(matches!(
            library.get(MediaId(1)).unwrap().status,
            EntryStatus::Failed(_)
        ));
        std::fs::write(&restored, []).unwrap();
        library.sync(&project);
        assert_eq!(library.get(MediaId(1)).unwrap().status, EntryStatus::Ready);
        std::fs::remove_file(restored).unwrap();
        assert!(library.take_ready().is_empty());
        project.media[0].path = "missing-old.mkv".into();
        library.sync(&project);
        assert_eq!(library.get(MediaId(1)).unwrap().path, project.media[0].path);
        assert_ne!(library.get(MediaId(1)).unwrap().generation, old);
        tx.send((
            new,
            JobResult::Probed(MediaId(1), Ok((screen(640, 360), None))),
        ))
        .unwrap();
        library.poll(&ctx);
        assert!(library.take_ready().is_empty());
        // New projects may reuse both the original ID and original path.
        library.reset_for(&project);
        tx.send((
            old,
            JobResult::Probed(MediaId(1), Ok((screen(160, 90), None))),
        ))
        .unwrap();
        library.poll(&ctx);
        assert_eq!(
            library
                .get(MediaId(1))
                .unwrap()
                .info
                .as_ref()
                .unwrap()
                .video[0]
                .width,
            1280
        );
    }

    fn video(width: u32, height: u32, still: bool, title: Option<&str>) -> MediaInfo {
        MediaInfo {
            duration: Time::from_seconds(3.0),
            container: "matroska,webm".into(),
            video: vec![VideoStreamInfo {
                index: 0,
                width,
                height,
                frame_rate: Some(FrameRate::FPS_30),
                codec: "h264".into(),
                pixel_format: "yuv420p".into(),
                rotation: 0,
                bit_rate: None,
                title: title.map(str::to_owned),
            }],
            audio: Vec::new(),
            file_size: 1,
            is_still_image: still,
        }
    }

    /// A video as the recorder writes it.
    fn screen(width: u32, height: u32) -> MediaInfo {
        video(width, height, false, Some(stream_title::SCREEN))
    }

    #[test]
    fn finds_the_cursor_log_recorded_with_a_video() {
        let dir = std::env::temp_dir().join(format!("ct-cursor-sidecar-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let recording = dir.join("Recording 1.mkv");
        let log = dir.join(format!("Recording 1.{}", ct_brand::CURSOR_EXT));
        let info = screen(1280, 720);
        assert_eq!(cursor_sidecar(&recording, &info), None, "no log");
        std::fs::write(&log, "not a cursor log").unwrap();
        assert_eq!(cursor_sidecar(&recording, &info), None, "no header");

        let mut writer =
            CursorWriter::new(std::fs::File::create(&log).unwrap(), 1280, 720).unwrap();
        writer.flush().unwrap();
        drop(writer);
        assert_eq!(cursor_sidecar(&recording, &info), Some(log.clone()));
        let mut mixed = info.clone();
        mixed.video[0].title = Some(" screen ".into());
        let mut webcam = mixed.video[0].clone();
        webcam.title = Some("WEBCAM".into());
        webcam.width = 640;
        mixed.video.insert(0, webcam);
        assert_eq!(cursor_sidecar(&recording, &mixed), Some(log.clone()));
        assert_eq!(
            cursor_sidecar(&dir.join("Recording 1.MKV"), &info),
            Some(log.clone()),
            "the extension in any case"
        );
        // Same name, other size: e.g. an export, which has the pointer in its pixels.
        assert_eq!(cursor_sidecar(&recording, &screen(1920, 1080)), None);
        assert_eq!(
            cursor_sidecar(
                &recording,
                &video(1280, 720, true, Some(stream_title::SCREEN))
            ),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exports_next_to_a_recording_get_no_cursor_log() {
        let dir = std::env::temp_dir().join(format!("ct-cursor-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join(format!("Recording 1.{}", ct_brand::CURSOR_EXT));
        let mut writer =
            CursorWriter::new(std::fs::File::create(&log).unwrap(), 1280, 720).unwrap();
        writer.flush().unwrap();
        drop(writer);
        let mut export = video(1280, 720, false, None);
        export.container = "mov,mp4,m4a,3gp,3g2,mj2".into();
        // An export at the recording's size, saved under the recording's name.
        assert_eq!(cursor_sidecar(&dir.join("Recording 1.mp4"), &export), None);
        // Neither another container with a screen stream nor Matroska without one.
        assert_eq!(
            cursor_sidecar(&dir.join("Recording 1.mp4"), &screen(1280, 720)),
            None
        );
        assert_eq!(
            cursor_sidecar(&dir.join("Recording 1.mkv"), &video(1280, 720, false, None)),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
pub(crate) mod reload_tests;

#[cfg(test)]
#[path = "media_library/id_tests.rs"]
mod id_tests;

#[cfg(test)]
#[path = "media_library/handoff_tests.rs"]
mod handoff_tests;
