//! Portable single-owner mux scheduler. Native capture and synthetic tests supply
//! timestamped pictures/audio; optional sources never block a different source.

use std::sync::Arc;

use ct_media::{MediaError, MediaWriter, RecordingProgress};
use ct_model::{FrameRate, Time};

use crate::{RecordingClock, audio::AudioBlock};

mod audio_grid;
mod audio_track;
pub(crate) use audio_track::AudioTrack;

#[derive(Clone)]
pub struct VideoSample {
    pub at: Time,
    pub pixels: Arc<Vec<u8>>,
    pub width: u32,
    pub height: u32,
}

struct VideoTrack {
    rate: FrameRate,
    next: i64,
    frames: u64,
    latest: Option<VideoSample>,
}

pub struct SessionMux {
    writer: MediaWriter,
    videos: Vec<VideoTrack>,
    audio: Vec<AudioTrack>,
}

impl SessionMux {
    pub fn new(writer: MediaWriter, video_rates: Vec<FrameRate>, audio_rates: Vec<u32>) -> Self {
        Self {
            writer,
            videos: video_rates
                .into_iter()
                .map(|rate| VideoTrack {
                    rate,
                    next: 0,
                    frames: 0,
                    latest: None,
                })
                .collect(),
            audio: audio_rates.into_iter().map(AudioTrack::new).collect(),
        }
    }

    /// A source owns its time. Dropped/late pictures extend the previous picture;
    /// processing queued pictures cannot stretch the clock or reorder timestamps.
    pub fn video(&mut self, index: usize, sample: VideoSample) -> Result<bool, MediaError> {
        let track = self
            .videos
            .get_mut(index)
            .ok_or(MediaError::BadStream(index))?;
        let slot = track.rate.frame_at(sample.at);
        if slot < track.next || sample.at < Time::ZERO {
            return Ok(false);
        }
        let needed = (sample.width as usize)
            .checked_mul(sample.height as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        if needed.is_none_or(|needed| needed != sample.pixels.len()) {
            return Err(MediaError::Unsupported(
                "invalid recording picture dimensions".into(),
            ));
        }
        self.writer
            .skip_video_frames(index, (slot - track.next) as u64);
        self.writer
            .write_video_to(index, &sample.pixels, sample.width, sample.height)?;
        track.next = slot + 1;
        track.frames += 1;
        track.latest = Some(sample);
        Ok(true)
    }

    /// Stereo samples at a source-clock start, with silence for dropped blocks and
    /// overlap removed. A bounded capture queue therefore never compresses time.
    pub fn audio(&mut self, index: usize, start: Time, samples: &[f32]) -> Result<(), MediaError> {
        let track = self
            .audio
            .get_mut(index)
            .ok_or(MediaError::BadStream(index))?;
        track.write_at(&mut self.writer, index, start, samples)
    }

    /// Splits a callback block at completed/current pauses and the frozen stop.
    /// Its arrival denotes the last sample; queued blocks keep historical mapping.
    pub fn captured_audio(
        &mut self,
        index: usize,
        clock: &RecordingClock,
        block: &AudioBlock,
    ) -> Result<(), MediaError> {
        let track = self
            .audio
            .get_mut(index)
            .ok_or(MediaError::BadStream(index))?;
        track.write_captured(&mut self.writer, index, clock, block)
    }

    pub fn frames(&self) -> u64 {
        self.videos.first().map_or(0, |track| track.frames)
    }

    pub fn checkpoint(&mut self) -> Result<RecordingProgress, MediaError> {
        self.writer.checkpoint_recording()
    }

    /// Holds the final picture and pads missing audio to the same frozen stop. A
    /// camera failure is separately reported; it cannot shorten the screen/audio.
    pub fn finish(mut self, end: Time) -> Result<(), MediaError> {
        for index in 0..self.videos.len() {
            let track = &self.videos[index];
            let Some(mut latest) = track.latest.clone() else {
                continue;
            };
            let last = track
                .rate
                .frame_at((end - Time::from_ticks(1)).max(Time::ZERO));
            if last >= track.next {
                latest.at = track.rate.time_of_frame(last);
                self.video(index, latest)?;
            }
        }
        for (index, track) in self.audio.iter_mut().enumerate() {
            track.pad_until(&mut self.writer, index, end)?;
        }
        self.writer.finish()
    }
}
