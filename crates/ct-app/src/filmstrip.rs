//! Bounded background filmstrips. Project data and the UI thread never own decoders.
use crossbeam_channel::{Receiver, Sender, TrySendError, bounded};
use ct_model::{Clip, ClipSource, MediaId, MediaInfo, Time};
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

#[cfg(test)]
mod tests;
mod worker;

pub const MAX_TEXTURES: usize = 128;
pub const MAX_PENDING: usize = 32;
const MAX_RESULTS: usize = 8;
pub const MAXIMUM_SIZE: [u32; 2] = [160, 90];
/// egui answers the worker's immediate repaint request with two frames, the one that
/// consumes the result and the next; the cache settles only after both.
const SETTLE_FRAMES: u8 = 2;

/// Generation must change when a media item is replaced, reloaded or relinked.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Source {
    pub media: MediaId,
    pub generation: u64,
    pub path: PathBuf,
    pub stream: usize,
    pub rotation: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    source: Source,
    at: Time,
}

struct Job {
    key: Key,
    ticket: u64,
    wanted: Arc<AtomicBool>,
    _outstanding: Outstanding,
}

/// Clearing the UI cache cancels jobs but does not close an in-flight decoder.
/// Its job guard acknowledges completion only after the worker releases resources.
struct Outstanding(Arc<AtomicUsize>);

impl Outstanding {
    fn new(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::Relaxed);
        Self(count.clone())
    }
}

impl Drop for Outstanding {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

struct Completed {
    key: Key,
    ticket: u64,
    frame: Option<ct_media::VideoFrame>,
}

struct Pending {
    ticket: u64,
    frame: u64,
    wanted: Arc<AtomicBool>,
}

struct Cached {
    texture: Option<TextureHandle>,
    used: u64,
}

pub struct FilmstripCache {
    enabled: bool,
    ctx: Context,
    jobs: Sender<Job>,
    results: Receiver<Completed>,
    stop: Arc<AtomicBool>,
    pending: HashMap<Key, Pending>,
    ready: HashMap<Key, Cached>,
    visible: HashSet<Key>,
    frame: u64,
    next_ticket: u64,
    backpressured: bool,
    /// Frames still to run for results consumed lately (see [`SETTLE_FRAMES`]).
    settling: u8,
    outstanding: Arc<AtomicUsize>,
}

impl FilmstripCache {
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled != enabled {
            self.enabled = enabled;
            if !enabled {
                self.clear();
            }
        }
    }

    pub fn new(ctx: &Context) -> Self {
        let (jobs, receiver) = bounded(MAX_PENDING);
        let (sender, results) = bounded(MAX_RESULTS);
        let cache = Self::from_channels(ctx.clone(), jobs, results);
        let stop = cache.stop.clone();
        let ctx = ctx.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("timeline-filmstrips".into())
            .spawn(move || worker::run(receiver, sender, ctx, stop))
        {
            log::warn!("cannot start filmstrip worker: {error}");
        }
        cache
    }

    fn from_channels(ctx: Context, jobs: Sender<Job>, results: Receiver<Completed>) -> Self {
        Self {
            enabled: true,
            ctx,
            jobs,
            results,
            stop: Arc::new(AtomicBool::new(false)),
            pending: HashMap::new(),
            ready: HashMap::new(),
            visible: HashSet::new(),
            frame: 0,
            next_ticket: 1,
            backpressured: false,
            settling: 0,
            outstanding: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Poll once before drawing visible clips. Only texture uploads happen here.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        self.visible.clear();
        self.backpressured = false;
        self.settling = self.settling.saturating_sub(1);
        while let Ok(result) = self.results.try_recv() {
            // Also a result that is dropped below came with a repaint request.
            self.settling = SETTLE_FRAMES;
            if !self
                .pending
                .get(&result.key)
                .is_some_and(|pending| pending.ticket == result.ticket)
            {
                continue;
            }
            self.pending.remove(&result.key);
            let texture = result
                .frame
                .filter(|frame| {
                    frame.width > 0
                        && frame.height > 0
                        && frame.width <= MAXIMUM_SIZE[0]
                        && frame.height <= MAXIMUM_SIZE[1]
                        && frame.rgba.len() == frame.width as usize * frame.height as usize * 4
                })
                .map(|frame| {
                    self.ctx.load_texture(
                        format!("filmstrip-{}", result.ticket),
                        ColorImage::from_rgba_unmultiplied(
                            [frame.width as usize, frame.height as usize],
                            &frame.rgba,
                        ),
                        TextureOptions::LINEAR,
                    )
                });
            self.ready.insert(
                result.key,
                Cached {
                    texture,
                    used: self.frame,
                },
            );
            self.evict();
        }
    }

    /// Request only visible tile times. `None` means use the existing thumbnail.
    /// A full queue never waits; completed work requests another UI frame.
    pub fn request(&mut self, source: &Source, at: Time) -> Option<TextureHandle> {
        if !self.enabled {
            return None;
        }
        let key = Key {
            source: source.clone(),
            at: at.max(Time::ZERO),
        };
        // A crowded viewport must not continually evict its own visible pictures.
        // Additional tiles keep the ordinary thumbnail until they enter this budget.
        if !self.visible.contains(&key) && self.visible.len() >= MAX_TEXTURES {
            return None;
        }
        self.visible.insert(key.clone());
        if let Some(cached) = self.ready.get_mut(&key) {
            cached.used = self.frame;
            return cached.texture.clone();
        }
        if let Some(pending) = self.pending.get_mut(&key) {
            pending.frame = self.frame;
            return None;
        }
        if self.pending.len() >= MAX_PENDING {
            return None;
        }
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        let wanted = Arc::new(AtomicBool::new(true));
        let job = Job {
            key: key.clone(),
            ticket,
            wanted: wanted.clone(),
            _outstanding: Outstanding::new(&self.outstanding),
        };
        match self.jobs.try_send(job) {
            Ok(()) => {
                self.pending.insert(
                    key,
                    Pending {
                        ticket,
                        frame: self.frame,
                        wanted,
                    },
                );
            }
            Err(TrySendError::Full(_)) => self.backpressured = true,
            Err(TrySendError::Disconnected(_)) => {}
        }
        None
    }

    /// Stops queued work for tiles that left the viewport. An already running
    /// decoder call may finish, but its result cannot be adopted after cancellation.
    pub fn end_frame(&mut self) {
        self.pending.retain(|_, pending| {
            let keep = pending.frame == self.frame;
            if !keep {
                pending.wanted.store(false, Ordering::Relaxed);
            }
            keep
        });
    }

    /// Call when changing documents, even if the next document reuses media IDs.
    pub fn clear(&mut self) {
        for pending in self.pending.values() {
            pending.wanted.store(false, Ordering::Relaxed);
        }
        self.pending.clear();
        self.ready.clear();
        self.visible.clear();
        self.backpressured = false;
        // Dropped results still run the frames they asked for.
        self.settling = if self.results.try_iter().count() > 0 {
            SETTLE_FRAMES
        } else {
            0
        };
    }

    /// Whether decoding, cancelled work or the frames for a published result are
    /// still settling.
    pub fn is_busy(&self) -> bool {
        !self.pending.is_empty()
            || self.backpressured
            || self.settling > 0
            || !self.results.is_empty()
            || self.outstanding.load(Ordering::Acquire) > 0
    }

    fn evict(&mut self) {
        while self.ready.len() > MAX_TEXTURES {
            if let Some(oldest) = self
                .ready
                .iter()
                .min_by_key(|(_, cached)| cached.used)
                .map(|(key, _)| key.clone())
            {
                self.ready.remove(&oldest);
            }
        }
    }
}

impl Drop for FilmstripCache {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.clear();
    }
}

/// Timeline tile centers use the same source clock as playback. Trims, speed and
/// held frames need no separate filmstrip state or schema fields.
pub fn source_time(clip: &Clip, at: Time, info: &MediaInfo) -> Option<Time> {
    let ClipSource::Media {
        video_stream: Some(stream),
        ..
    } = clip.source
    else {
        return None;
    };
    info.video.iter().find(|video| video.index == stream)?;
    if info.is_still_image {
        return Some(Time::ZERO);
    }
    if clip.duration <= Time::ZERO || info.duration <= Time::ZERO {
        return None;
    }
    let at = at.clamp(clip.start, clip.end() - Time(1));
    Some(
        clip.source_time(at)
            .clamp(Time::ZERO, info.duration - Time(1)),
    )
}

#[cfg(test)]
mod reload_tests;
