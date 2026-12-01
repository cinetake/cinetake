//! Previewing a single media item on the canvas (before it is placed on the timeline).

use std::path::PathBuf;
use std::sync::Arc;

use ct_engine::{MediaPlayer, PlayerEvent};
use ct_media::Waveform;
use ct_model::{FrameRate, MediaId, MediaInfo, MediaItem, Time};
use egui::{ColorImage, Context, TextureHandle, TextureOptions};

use crate::media_library::MediaEntry;

mod size;

pub struct Preview {
    pub media: MediaId,
    pub name: String,
    pub frame_rate: FrameRate,
    pub waveform: Option<Arc<Waveform>>,
    pub error: Option<String>,
    player: MediaPlayer,
    texture: Option<TextureHandle>,
    shown_serial: u64,
    requested_size: Option<(u32, u32)>,
    texture_limit: u32,
    source_path: PathBuf,
    source_info: MediaInfo,
}

impl Preview {
    /// Starts playback infrastructure for an analyzed media entry.
    pub fn open(entry: &MediaEntry, ctx: &Context) -> Option<Self> {
        let info = entry.info.as_ref()?;
        let audio = if info.audio.is_empty() {
            None
        } else {
            match ct_audio::open_default_output() {
                Ok(output) => Some(output),
                Err(err) => {
                    log::warn!("preview without sound: {err}");
                    None
                }
            }
        };
        let repaint_ctx = ctx.clone();
        let mut player = MediaPlayer::open(&entry.path, info, audio, move || {
            repaint_ctx.request_repaint()
        });
        let texture_limit = size::limit(ctx);
        player.set_max_frame_size(Some(size::bounded(None, texture_limit)));
        Some(Self {
            media: entry.id,
            name: entry.name.clone(),
            frame_rate: info
                .video
                .first()
                .and_then(|v| v.frame_rate)
                .unwrap_or(FrameRate::FPS_30),
            waveform: entry.waveform.clone(),
            error: None,
            player,
            texture: None,
            shown_serial: 0,
            requested_size: None,
            texture_limit,
            source_path: entry.path.clone(),
            source_info: info.clone(),
        })
    }

    /// A bin preview owns independent decoders and must not outlive a replacement
    /// or its undo, even though the media ID remains the same.
    pub fn matches(&self, item: &MediaItem) -> bool {
        self.source_path == item.path && self.source_info == item.info
    }

    pub fn player(&self) -> &MediaPlayer {
        &self.player
    }

    pub fn player_mut(&mut self) -> &mut MediaPlayer {
        &mut self.player
    }

    /// Pulls the next frame from the player and uploads it. Call once per frame.
    pub fn update(&mut self, ctx: &Context) {
        let texture_limit = size::limit(ctx);
        if self.texture_limit != texture_limit {
            self.texture_limit = texture_limit;
            self.apply_size();
        }
        for event in self.player.update() {
            match event {
                PlayerEvent::Error(err) => {
                    log::warn!("preview error: {err}");
                    self.error = Some(err);
                }
            }
        }
        let oversized = self.player.current_frame().is_some_and(|(frame, _)| {
            frame.width > self.texture_limit || frame.height > self.texture_limit
        });
        if oversized {
            // A queued picture, or a caller using player_mut, may retain an old
            // size until the bounded generation arrives. Never upload it.
            self.apply_size();
        }
        if self.player.current_frame().is_none()
            || oversized
            || self.texture.as_ref().is_some_and(|texture| {
                texture
                    .size()
                    .into_iter()
                    .any(|side| side > self.texture_limit as usize)
            })
        {
            // A representation switch retires the old frame immediately, including
            // its GPU texture. The new worker will publish a fresh monotone serial.
            self.texture = None;
        }
        if let Some((frame, serial)) = self.player.current_frame()
            && !oversized
            && (self.texture.is_none() || serial != self.shown_serial)
        {
            let image = ColorImage::from_rgba_premultiplied(
                [frame.width as usize, frame.height as usize],
                &frame.rgba,
            );
            match &mut self.texture {
                Some(texture) => texture.set(image, TextureOptions::LINEAR),
                None => {
                    self.texture = Some(ctx.load_texture("preview", image, TextureOptions::LINEAR))
                }
            }
            self.shown_serial = serial;
        }
        if self.player.is_playing() {
            ctx.request_repaint();
        }
    }

    pub fn texture(&self) -> Option<&TextureHandle> {
        // A command may replace the representation after this pass's update.
        // Never paint the retired GPU image while its new video request is pending.
        let (frame, _) = self.player.current_frame()?;
        if frame.width > self.texture_limit || frame.height > self.texture_limit {
            return None;
        }
        self.texture.as_ref().filter(|texture| {
            texture
                .size()
                .into_iter()
                .all(|side| side <= self.texture_limit as usize)
        })
    }

    /// Asks the decoder for frames no larger than the canvas area (physical pixels).
    pub fn request_size(&mut self, width: u32, height: u32) {
        // Round up to steps of 64 px so resizing the window does not re-create the scaler
        // on every pixel.
        let size = (size::rounded(width), size::rounded(height));
        if self.requested_size != Some(size) {
            // Keep the requested viewport independent of the advertised cap so
            // a later cap increase can restore the same desired picture size.
            self.requested_size = Some(size);
            self.apply_size();
        }
    }

    fn apply_size(&mut self) {
        self.player
            .set_max_frame_size(Some(size::bounded(self.requested_size, self.texture_limit)));
    }

    pub fn step(&mut self, frames: i64) {
        let t = self
            .frame_rate
            .offset_frames(self.player.position(), frames);
        self.player
            .seek(self.frame_rate.snap_nearest(t.clamp_min(Time::ZERO)));
    }
}
