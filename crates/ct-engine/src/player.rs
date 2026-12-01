//! Single-file media player (media bin preview): one video worker, one audio thread.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, unbounded};
use ct_audio::{AudioOutput, AudioSink};
use ct_media::{AudioChunk, AudioDecoder, VideoFrame};
use ct_model::{MediaInfo, Time};

use crate::clock::PlaybackClock;
use crate::video_worker::{QueuedFrame, Repaint, VideoWorker};

mod preview;
#[cfg(test)]
mod proxy_tests;

const IDLE_WAIT: Duration = Duration::from_millis(4);

/// Notifications for the UI.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    Error(String),
}

enum AudioCmd {
    Seek(Time),
    Quit,
}

pub struct MediaPlayer {
    duration: Time,
    clock: PlaybackClock,
    audio_out: Option<AudioOutput>,
    video: Option<VideoWorker>,
    audio_tx: Option<Sender<AudioCmd>>,
    audio_errors: Option<Receiver<String>>,
    audio_thread: Option<JoinHandle<()>>,
    generation: u64,
    current: Option<VideoFrame>,
    next: Option<QueuedFrame>,
    /// Incremented whenever `current` changes, so the UI uploads textures only then.
    frame_serial: u64,
    max_frame_size: Option<(u32, u32)>,
    preview: preview::State,
}

impl MediaPlayer {
    /// Starts decoder threads for `path`. `audio` is the output to play sound through;
    /// `None` plays silently with a wall clock. `repaint` is called from worker
    /// threads when a new frame becomes available while paused.
    pub fn open(
        path: &Path,
        info: &MediaInfo,
        audio: Option<(AudioOutput, AudioSink)>,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let repaint: Repaint = Arc::new(repaint);
        let video = (!info.video.is_empty()).then(|| {
            VideoWorker::spawn(
                path.to_owned(),
                info.video.first().map(|v| v.index),
                repaint.clone(),
            )
        });

        let (audio_out, audio_tx, audio_errors, audio_thread) = match (info.audio.first(), audio) {
            (Some(stream), Some((output, sink))) => {
                let (cmd_tx, cmd_rx) = unbounded();
                let (err_tx, err_rx) = unbounded();
                let path = path.to_owned();
                let index = stream.index;
                let thread = std::thread::Builder::new()
                    .name("audio-decoder".into())
                    .spawn(move || audio_thread(path, index, sink, cmd_rx, err_tx))
                    .expect("spawning the audio decoder thread");
                (Some(output), Some(cmd_tx), Some(err_rx), Some(thread))
            }
            _ => (None, None, None, None),
        };

        let clock = PlaybackClock::new(audio_out.as_ref().map(AudioOutput::sample_rate));
        let mut player = Self {
            duration: info.duration,
            clock,
            audio_out,
            video,
            audio_tx,
            audio_errors,
            audio_thread,
            generation: 0,
            current: None,
            next: None,
            frame_serial: 0,
            max_frame_size: None,
            preview: preview::State::new(path.to_owned(), info.clone(), repaint),
        };
        player.seek(Time::ZERO);
        player
    }

    pub fn duration(&self) -> Time {
        self.duration
    }

    pub fn has_video(&self) -> bool {
        self.video.is_some()
    }

    pub fn is_playing(&self) -> bool {
        self.clock.is_playing()
    }

    fn played_frames(&self) -> u64 {
        self.audio_out
            .as_ref()
            .map_or(0, AudioOutput::played_frames)
    }

    /// Current playback position.
    pub fn position(&self) -> Time {
        self.clock
            .now(self.played_frames())
            .min(self.duration.max(Time::ZERO))
    }

    pub fn play(&mut self) {
        if self.is_playing() {
            return;
        }
        if self.duration > Time::ZERO && self.position() >= self.duration {
            self.seek(Time::ZERO);
        }
        let played = self.played_frames();
        self.clock.play(played);
        if let Some(out) = &self.audio_out {
            out.set_paused(false);
        }
        if let Some(video) = &self.video {
            video.play();
        }
    }

    pub fn pause(&mut self) {
        let played = self.played_frames();
        self.clock.pause(played);
        if let Some(out) = &self.audio_out {
            out.set_paused(true);
        }
        if let Some(video) = &self.video {
            video.pause();
        }
    }

    pub fn toggle(&mut self) {
        if self.is_playing() {
            self.pause()
        } else {
            self.play()
        }
    }

    pub fn seek(&mut self, t: Time) {
        let t = t.clamp(Time::ZERO, self.duration.max(Time::ZERO));
        self.generation += 1;
        self.next = None;
        let played = self.played_frames();
        self.clock.seek(t, played);
        if let Some(video) = &self.video {
            video.seek(t, self.generation);
        }
        if let Some(tx) = &self.audio_tx {
            let _ = tx.send(AudioCmd::Seek(t));
        }
    }

    /// Limits decoded frame size (e.g. to the canvas size in physical pixels).
    /// A changed limit refreshes the current picture without seeking the audio or
    /// changing the playback clock. Equivalent limits do not restart decoding.
    pub fn set_max_frame_size(&mut self, size: Option<(u32, u32)>) {
        let size = size.map(|(w, h)| (w.max(1), h.max(1)));
        if self.max_frame_size == size {
            return;
        }
        self.max_frame_size = size;
        let at = self.position();
        if let Some(video) = &self.video {
            self.generation += 1;
            self.next = None;
            video.set_max_size(size);
            video.seek(at, self.generation);
        }
    }

    /// Advances to the frame due at the current clock time. Call once per UI frame.
    /// Returns events that occurred since the last call.
    pub fn update(&mut self) -> Vec<PlayerEvent> {
        if self.is_playing() && self.duration > Time::ZERO && self.position() >= self.duration {
            self.pause();
            let end = self.duration;
            let played = self.played_frames();
            self.clock.seek(end, played);
        }
        self.update_preview_source();
        let now = self.position();
        let mut events = Vec::new();
        if let Some(video) = &self.video {
            loop {
                if self.next.is_none() {
                    self.next = video.try_recv();
                }
                let Some(queued) = self.next.as_ref() else {
                    break;
                };
                if queued.generation != self.generation {
                    self.next = None;
                    continue;
                }
                if queued.exact || queued.frame.pts <= now {
                    let queued = self.next.take().expect("checked above");
                    self.current = Some(queued.frame);
                    self.frame_serial += 1;
                    continue;
                }
                break;
            }
            if let Some(err) = video.take_error() {
                events.push(PlayerEvent::Error(err));
            }
        }
        if let Some(err) = self.audio_errors.as_ref().and_then(|rx| rx.try_recv().ok()) {
            events.push(PlayerEvent::Error(err));
        }
        self.update_preview_source();
        events
    }

    /// The frame to display (premultiplied alpha) and its serial number.
    pub fn current_frame(&self) -> Option<(&VideoFrame, u64)> {
        self.current.as_ref().map(|f| (f, self.frame_serial))
    }
}

impl Drop for MediaPlayer {
    fn drop(&mut self) {
        if let Some(video) = &mut self.video {
            video.stop();
        }
        for video in &mut self.preview.closing {
            video.stop();
        }
        if let Some(tx) = &self.audio_tx {
            let _ = tx.send(AudioCmd::Quit);
        }
        if let Some(thread) = self.audio_thread.take() {
            let _ = thread.join();
        }
    }
}

fn audio_thread(
    path: PathBuf,
    stream: usize,
    mut sink: AudioSink,
    commands: Receiver<AudioCmd>,
    errors: Sender<String>,
) {
    let rate = sink.sample_rate();
    let mut decoder = match AudioDecoder::open(&path, Some(stream), rate, ct_audio::ENGINE_CHANNELS)
    {
        Ok(d) => d,
        Err(err) => {
            let _ = errors.send(err.to_string());
            return;
        }
    };
    let mut pending: Option<AudioChunk> = None;
    let mut trim_to: Option<Time> = None;
    let mut eof = false;
    loop {
        let full = eof || sink.free_frames() == 0;
        let cmd = if full {
            match commands.recv_timeout(IDLE_WAIT) {
                Ok(cmd) => Some(cmd),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            commands.try_recv().ok()
        };
        match cmd {
            Some(AudioCmd::Seek(t)) => {
                // Coalesce rapid seeks (scrubbing).
                let mut t = t;
                while let Ok(next) = commands.try_recv() {
                    match next {
                        AudioCmd::Seek(n) => t = n,
                        AudioCmd::Quit => return,
                    }
                }
                if let Err(err) = decoder.seek(t) {
                    log::warn!("audio seek failed: {err}");
                }
                sink.clear();
                pending = None;
                trim_to = Some(t);
                eof = false;
                continue;
            }
            Some(AudioCmd::Quit) => return,
            None => {}
        }
        if full {
            continue;
        }
        match audio_step(&mut decoder, &mut pending, &mut trim_to, &mut sink, || {
            !commands.is_empty()
        }) {
            Ok(true) => {}
            Ok(false) => eof = true,
            Err(ct_media::MediaError::Cancelled) => continue,
            Err(err) => {
                log::warn!("audio decoding stopped: {err}");
                eof = true;
            }
        }
    }
}

/// Decodes, trims and publishes one chunk, retaining any unwritten remainder.
fn audio_step(
    decoder: &mut AudioDecoder,
    pending: &mut Option<AudioChunk>,
    trim_to: &mut Option<Time>,
    sink: &mut AudioSink,
    interrupted: impl Fn() -> bool,
) -> ct_media::Result<bool> {
    if interrupted() {
        return Err(ct_media::MediaError::Cancelled);
    }
    let mut chunk = match pending.take() {
        Some(chunk) => chunk,
        None => match decoder.next_chunk_interruptible(&interrupted)? {
            Some(chunk) => chunk,
            None => return Ok(false),
        },
    };
    if interrupted() {
        *pending = Some(chunk);
        return Err(ct_media::MediaError::Cancelled);
    }
    if let Some(t) = *trim_to {
        if !chunk.trim_before(t, sink.sample_rate(), ct_audio::ENGINE_CHANNELS) {
            return Ok(true);
        }
        *trim_to = None;
    }
    let written = sink.push(&chunk.samples);
    let consumed = written * ct_audio::ENGINE_CHANNELS as usize;
    if consumed < chunk.samples.len() {
        chunk.samples.drain(..consumed);
        *pending = Some(chunk);
    }
    Ok(true)
}

#[cfg(test)]
#[path = "player/audio_interrupt_tests.rs"]
mod audio_interrupt_tests;

#[cfg(test)]
#[path = "player/resize_tests.rs"]
mod resize_tests;
