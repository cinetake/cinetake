//! Isolated outgoing review of the already rendered MP4, initially paused/silent.
//!
//! The owner thread creates and retires both decoder and output device. UI Drop
//! only requests closure; it never joins native teardown. A review-only lease
//! prevents reopening from overlapping an earlier player's unfinished retirement.
//! The caller pauses editor playback. open_retained transfers the immutable
//! artifact and store pins to the thread until all native retirement has finished.
use crossbeam_channel::{Receiver, Sender, bounded};
use ct_engine::{MediaPlayer, PlayerEvent};
use ct_media::VideoFrame;
use ct_model::{MediaInfo, Time};
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const POLL: Duration = Duration::from_millis(16);
const MAX_EDGE: u32 = 2048;
// This gates only this outgoing-review surface, never editor or export workers.
static OWNER: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PreviewError {
    InvalidMedia,
    NoAudio,
    Output(String),
    Decode(String),
    WorkerUnavailable,
    InvalidFrame,
}

#[derive(Clone)]
struct Request {
    revision: u64,
    seek_id: u64,
    seek: Time,
    play_id: u64,
    playing: bool,
    sound_id: u64,
    sound: bool,
    size: (u32, u32),
}
#[derive(Clone)]
struct Status {
    revision: u64,
    position: Time,
    playing: bool,
    sound: bool,
    busy: bool,
    frame: Option<(u64, Arc<VideoFrame>)>,
    error: Option<PreviewError>,
}
struct Shared {
    request: Mutex<Request>,
    status: Mutex<Status>,
    closed: AtomicBool,
}

pub(crate) struct Preview {
    shared: Arc<Shared>,
    wake: Sender<()>,
    status: Status,
    duration: Time,
    has_audio: bool,
    revision: u64,
    texture: Option<TextureHandle>,
    shown_serial: u64,
    requested: (u32, u32),
    size: (u32, u32),
    texture_limit: u32,
    action_error: Option<PreviewError>,
}

impl Preview {
    /// Compatibility for owned test fixtures whose lifetime is managed separately.
    #[cfg(test)]
    pub fn open(path: PathBuf, info: MediaInfo, ctx: &Context) -> Self {
        Self::open_inner(path, info, ctx, None)
    }

    /// Retain the caller's opaque file/store custody through background retirement,
    /// including decoder errors, panic unwinding and closing the review window.
    /// No audio endpoint is queried or opened; only enable_sound authorizes it.
    pub fn open_retained(
        path: PathBuf,
        info: MediaInfo,
        ctx: &Context,
        custody: Box<dyn Send + 'static>,
    ) -> Self {
        Self::open_inner(path, info, ctx, Some(custody))
    }

    fn open_inner(
        path: PathBuf,
        info: MediaInfo,
        ctx: &Context,
        custody: Option<Box<dyn Send + 'static>>,
    ) -> Self {
        let texture_limit = limit(ctx);
        let requested = (960, 540);
        let size = bounded_size(requested, texture_limit);
        let error = (info.video.len() != 1 || info.is_still_image || info.duration <= Time::ZERO)
            .then_some(PreviewError::InvalidMedia);
        let status = Status {
            revision: 0,
            position: Time::ZERO,
            playing: false,
            sound: false,
            busy: error.is_none(),
            frame: None,
            error,
        };
        let shared = Arc::new(Shared {
            request: Mutex::new(Request {
                revision: 0,
                seek_id: 0,
                seek: Time::ZERO,
                play_id: 0,
                playing: false,
                sound_id: 0,
                sound: false,
                size,
            }),
            status: Mutex::new(status.clone()),
            closed: AtomicBool::new(false),
        });
        let (wake, receive) = bounded(1);
        let mut result = Self {
            shared: shared.clone(),
            wake,
            status,
            duration: info.duration.max(Time::ZERO),
            has_audio: !info.audio.is_empty(),
            revision: 0,
            texture: None,
            shown_serial: 0,
            requested,
            size,
            texture_limit,
            action_error: None,
        };
        if result.status.error.is_none() {
            let ctx = ctx.clone();
            let started = std::thread::Builder::new()
                .name("recording-review".into())
                .spawn(move || {
                    // Declared outside the unwind boundary: run's player and its
                    // native workers are fully dropped before custody can retire.
                    // Spawn failure or invalid metadata never creates a player,
                    // so those paths may release the owner immediately.
                    let _custody = custody;
                    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        run(path, info, &shared, &receive, &ctx)
                    }));
                    if run.is_err() {
                        shared.closed.store(true, Ordering::Release);
                        let mut state = shared.status.lock().unwrap_or_else(|e| e.into_inner());
                        state.busy = false;
                        state.playing = false;
                        state.sound = false;
                        state.frame = None;
                        state.error = Some(PreviewError::WorkerUnavailable);
                        drop(state);
                        ctx.request_repaint();
                    }
                });
            if started.is_err() {
                result.status.busy = false;
                result.status.error = Some(PreviewError::WorkerUnavailable);
                *result
                    .shared
                    .status
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = result.status.clone();
            }
        }
        result
    }

    pub fn update(&mut self, ctx: &Context) {
        let cap = limit(ctx);
        if cap != self.texture_limit {
            self.texture_limit = cap;
            self.apply_size();
        }
        if let Ok(state) = self.shared.status.try_lock()
            && (state.revision >= self.revision
                || state.error == Some(PreviewError::WorkerUnavailable))
        {
            self.status = state.clone();
        }
        let valid = self.status.frame.as_ref().filter(|(_, f)| {
            f.width <= self.size.0
                && f.height <= self.size.1
                && f.width <= self.texture_limit
                && f.height <= self.texture_limit
        });
        if let Some((serial, frame)) = valid {
            if self.texture.is_none() || self.shown_serial != *serial {
                let image = ColorImage::from_rgba_premultiplied(
                    [frame.width as usize, frame.height as usize],
                    &frame.rgba,
                );
                match &mut self.texture {
                    Some(texture) => texture.set(image, TextureOptions::LINEAR),
                    None => {
                        self.texture = Some(ctx.load_texture(
                            "outgoing-recording-review",
                            image,
                            TextureOptions::LINEAR,
                        ))
                    }
                }
                self.shown_serial = *serial;
            }
        } else {
            self.texture = None;
        }
        if self.status.busy
            || self.status.playing
            || (self.texture.is_none() && self.status.error.is_none())
        {
            ctx.request_repaint_after(POLL);
        }
    }

    pub fn texture(&self) -> Option<&TextureHandle> {
        self.texture.as_ref()
    }
    #[cfg(test)]
    pub(super) fn diagnostic(&self) -> String {
        let request = requested(&self.shared);
        let shared = self.shared.status.lock().unwrap_or_else(|e| e.into_inner());
        format!(
            "ui_rev={} request_rev={} request_size={:?} ui_size={:?} ui_busy={} shared_rev={} shared_busy={} shared_frame={:?} closed={}",
            self.revision,
            request.revision,
            request.size,
            self.size,
            self.status.busy,
            shared.revision,
            shared.busy,
            shared
                .frame
                .as_ref()
                .map(|(id, f)| (*id, f.width, f.height)),
            self.shared.closed.load(Ordering::Acquire)
        )
    }
    pub fn position(&self) -> Time {
        self.status.position
    }
    pub fn duration(&self) -> Time {
        self.duration
    }
    pub fn is_playing(&self) -> bool {
        self.status.playing
    }
    pub fn busy(&self) -> bool {
        self.status.busy
    }
    pub fn sound_enabled(&self) -> bool {
        self.status.sound
    }
    pub fn has_audio(&self) -> bool {
        self.has_audio
    }
    pub fn error(&self) -> Option<&PreviewError> {
        self.action_error.as_ref().or(self.status.error.as_ref())
    }

    pub fn seek(&mut self, position: Time) {
        let position = position.clamp(Time::ZERO, self.duration);
        self.change(|r| {
            r.seek = position;
            r.seek_id = r.revision;
        });
        self.status.position = position;
        self.status.frame = None;
        self.texture = None;
    }
    pub fn play(&mut self) {
        if self.status.error.is_none() {
            self.change(|r| {
                r.playing = true;
                r.play_id = r.revision;
            });
        }
    }
    pub fn pause(&mut self) {
        self.change(|r| {
            r.playing = false;
            r.play_id = r.revision;
        });
        self.status.playing = false;
    }
    pub fn request_size(&mut self, width: u32, height: u32) {
        self.requested = (width.max(1), height.max(1));
        self.apply_size();
    }
    /// Explicit user action; opening the native output happens on its owner thread.
    pub fn enable_sound(&mut self, ctx: &Context) {
        if matches!(
            self.status.error,
            Some(PreviewError::InvalidMedia | PreviewError::WorkerUnavailable)
        ) {
            return;
        }
        if !self.has_audio {
            self.action_error = Some(PreviewError::NoAudio);
            return;
        }
        self.change_sound(true);
        ctx.request_repaint();
    }
    pub fn disable_sound(&mut self) {
        self.change_sound(false);
    }

    fn change_sound(&mut self, sound: bool) {
        if matches!(
            self.status.error,
            Some(PreviewError::InvalidMedia | PreviewError::WorkerUnavailable)
        ) {
            return;
        }
        self.action_error = None;
        self.change(|r| {
            r.sound = sound;
            r.sound_id = r.revision;
        });
        self.status.busy = true;
        self.status.playing = false;
        self.status.sound = false;
        self.status.frame = None;
        self.status.error = None;
        self.texture = None;
    }
    fn apply_size(&mut self) {
        let size = bounded_size(self.requested, self.texture_limit);
        if self.size != size {
            self.size = size;
            self.change(|r| r.size = size);
            self.status.frame = None;
            self.texture = None;
        }
        if self
            .texture
            .as_ref()
            .is_some_and(|t| t.size().iter().any(|n| *n > self.texture_limit as usize))
        {
            self.texture = None;
        }
    }
    fn change(&mut self, f: impl FnOnce(&mut Request)) {
        if self.shared.closed.load(Ordering::Acquire) {
            return;
        }
        // The worker only copies this small state while locked; it never holds
        // this mutex while decoding, opening audio, retiring players or repainting.
        let mut request = self
            .shared
            .request
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        request.revision = request.revision.wrapping_add(1);
        f(&mut request);
        self.revision = request.revision;
        drop(request);
        let _ = self.wake.try_send(());
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Release);
        let _ = self.wake.try_send(());
    }
}

fn limit(ctx: &Context) -> u32 {
    u32::try_from(ctx.input(|i| i.max_texture_side)).unwrap_or(u32::MAX)
}
fn bounded_size(requested: (u32, u32), limit: u32) -> (u32, u32) {
    let edge = limit.clamp(1, MAX_EDGE);
    (requested.0.clamp(1, edge), requested.1.clamp(1, edge))
}
fn requested(shared: &Shared) -> Request {
    shared
        .request
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}
fn publish(shared: &Shared, state: &Status, ctx: &Context) {
    let mut current = shared.status.lock().unwrap_or_else(|e| e.into_inner());
    if current.revision == state.revision
        && current.position == state.position
        && current.playing == state.playing
        && current.sound == state.sound
        && current.busy == state.busy
        && current.error == state.error
        && current.frame.as_ref().map(|(s, _)| s) == state.frame.as_ref().map(|(s, _)| s)
    {
        return;
    }
    *current = state.clone();
    drop(current);
    ctx.request_repaint();
}

fn run(path: PathBuf, info: MediaInfo, shared: &Shared, wake: &Receiver<()>, ctx: &Context) {
    // Never block UI or start a new player while a prior review still owns its
    // native teardown. A closed waiter retires without ever opening the file.
    let _owner = loop {
        if shared.closed.load(Ordering::Acquire) {
            return;
        }
        match OWNER.try_lock() {
            Ok(guard) => break guard,
            Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                let _ = wake.recv_timeout(POLL);
            }
        }
    };
    let mut state = shared
        .status
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let mut player: Option<MediaPlayer> = None;
    let mut sound_id = None;
    let mut seek_id = 0;
    let mut play_id = 0;
    let mut size = (0, 0);
    let mut seen = 0;
    let mut serial = 0u64;
    let mut resume_after_restart = false;
    while !shared.closed.load(Ordering::Acquire) {
        let mut request = requested(shared);
        if sound_id != Some(request.sound_id) {
            let mut resume = resume_after_restart;
            if let Some(mut old) = player.take() {
                resume = old.is_playing();
                old.pause();
                state.position = old.position();
                state.playing = false;
                state.sound = false;
                state.busy = true;
                state.frame = None;
                state.revision = request.revision;
                publish(shared, &state, ctx);
                drop(old); // Joins decoder/native teardown on this owner thread only.
            }
            if shared.closed.load(Ordering::Acquire) {
                break;
            }
            request = requested(shared); // Coalesce toggles/seeks made during retirement.
            if seek_id != request.seek_id {
                state.position = request.seek;
            }
            if play_id != request.play_id {
                resume = request.playing;
            }
            resume_after_restart = resume;
            state.error = None;
            state.revision = request.revision;
            let audio = if request.sound {
                match ct_audio::open_default_output() {
                    Ok(audio) => Some(audio),
                    Err(error) => {
                        resume_after_restart = false;
                        state.error = Some(PreviewError::Output(error.to_string()));
                        state.busy = false;
                        state.sound = false;
                        state.playing = false;
                        sound_id = Some(request.sound_id);
                        seek_id = request.seek_id;
                        play_id = request.play_id;
                        publish(shared, &state, ctx);
                        continue;
                    }
                }
            } else {
                None
            };
            if shared.closed.load(Ordering::Acquire) {
                drop(audio);
                break;
            }
            let latest = requested(shared);
            if latest.sound_id != request.sound_id {
                // The user changed their choice while a native open was pending.
                // Retire that still-paused output before creating any decoder.
                drop(audio);
                continue;
            }
            request = latest;
            if seek_id != request.seek_id {
                state.position = request.seek;
            }
            if play_id != request.play_id {
                resume = request.playing;
            }
            let repaint = ctx.clone();
            let mut next =
                MediaPlayer::open(&path, &info, audio, move || repaint.request_repaint());
            next.set_max_frame_size(Some(request.size));
            next.seek(state.position);
            if resume {
                next.play();
            }
            sound_id = Some(request.sound_id);
            seek_id = request.seek_id;
            play_id = request.play_id;
            size = request.size;
            seen = 0;
            state.sound = request.sound;
            state.busy = false;
            state.frame = None;
            player = Some(next);
        }
        if let Some(player) = &mut player {
            if seek_id != request.seek_id {
                player.seek(request.seek);
                seek_id = request.seek_id;
                seen = player.current_frame().map_or(0, |(_, s)| s);
                state.frame = None;
            }
            if size != request.size {
                player.set_max_frame_size(Some(request.size));
                size = request.size;
                seen = player.current_frame().map_or(0, |(_, s)| s);
                state.frame = None;
            }
            if play_id != request.play_id {
                if request.playing {
                    player.play();
                } else {
                    player.pause();
                }
                play_id = request.play_id;
            }
            for event in player.update() {
                let PlayerEvent::Error(error) = event;
                player.pause();
                state.error = Some(PreviewError::Decode(error));
                state.frame = None;
            }
            if let Some((frame, id)) = player.current_frame()
                && id != seen
            {
                seen = id;
                let len = u64::from(frame.width)
                    .checked_mul(u64::from(frame.height))
                    .and_then(|n| n.checked_mul(4));
                if frame.width == 0 || frame.height == 0 || len != Some(frame.rgba.len() as u64) {
                    state.error = Some(PreviewError::InvalidFrame);
                    state.frame = None;
                    player.pause();
                } else if frame.width <= size.0 && frame.height <= size.1 {
                    serial = serial.wrapping_add(1);
                    state.frame = Some((serial, Arc::new(frame.clone())));
                }
            }
            state.position = player.position();
            state.playing = player.is_playing();
        }
        state.revision = request.revision;
        publish(shared, &state, ctx);
        let _ = wake.recv_timeout(POLL);
    }
    if let Some(mut player) = player {
        player.pause();
        drop(player);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_size_never_exceeds_requested_or_advertised_edges() {
        assert_eq!(bounded_size((400, 225), 8192), (400, 225));
        assert_eq!(bounded_size((9999, 9999), 1023), (1023, 1023));
        assert_eq!(bounded_size((u32::MAX, 40), u32::MAX), (MAX_EDGE, 40));
        assert_eq!(bounded_size((0, 0), 0), (1, 1));
    }
    #[test]
    fn invalid_media_opens_no_worker_and_stays_silent() {
        let info = MediaInfo {
            duration: Time::ZERO,
            container: String::new(),
            video: vec![],
            audio: vec![],
            file_size: 0,
            is_still_image: false,
        };
        let ctx = Context::default();
        let mut preview = Preview::open(PathBuf::from("never-opened.mp4"), info, &ctx);
        assert_eq!(preview.error(), Some(&PreviewError::InvalidMedia));
        assert!(!preview.busy());
        assert!(!preview.sound_enabled());
        assert!(!preview.is_playing());
        preview.enable_sound(&ctx);
        preview.disable_sound();
        assert_eq!(preview.error(), Some(&PreviewError::InvalidMedia));
    }
    #[test]
    fn dropping_a_waiting_review_does_not_wait_for_the_previous_owner() {
        use ct_model::VideoStreamInfo;
        // Hold the real review lifecycle gate. The new worker must not open any
        // decoder while another review is retiring; this fixture opens no device.
        let owner = OWNER.lock().unwrap_or_else(|e| e.into_inner());
        let info = MediaInfo {
            duration: Time::from_seconds(1.0),
            container: "mov,mp4".into(),
            video: vec![VideoStreamInfo {
                index: 0,
                width: 16,
                height: 16,
                frame_rate: None,
                codec: "h264".into(),
                pixel_format: "yuv420p".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
            audio: vec![],
            file_size: 1,
            is_still_image: false,
        };
        let preview = Preview::open(
            PathBuf::from("must-not-be-opened.mp4"),
            info,
            &Context::default(),
        );
        let shared = Arc::clone(&preview.shared);
        assert!(preview.busy());
        let (sent, received) = std::sync::mpsc::channel();
        let dropping = std::thread::spawn(move || {
            drop(preview);
            let _ = sent.send(());
        });
        let closed_without_retirement = received.recv_timeout(Duration::from_secs(2)).is_ok();
        let requested_close = shared.closed.load(Ordering::Acquire);
        // Release the owner before asserting, so a regressed join cannot strand
        // the fixture's threads or global lifecycle gate on a failed assertion.
        drop(owner);
        dropping.join().unwrap();
        assert!(closed_without_retirement);
        assert!(requested_close);
    }
}
