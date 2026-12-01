//! Narration shares the recorder's source-clock placement and active intervals.

use ct_media::{MediaError, MediaWriter};

use super::AudioBlock;
use crate::{RecordingClock, session::AudioTrack};

#[derive(Debug, Default)]
pub(crate) struct TrackWriter {
    track: Option<AudioTrack>,
}

impl TrackWriter {
    pub(crate) fn write(
        &mut self,
        writer: &mut MediaWriter,
        stream: usize,
        sample_rate: u32,
        clock: &RecordingClock,
        block: &AudioBlock,
    ) -> Result<(), MediaError> {
        // VoiceRecorder fixes the stream's rate when opening its encoder. Its
        // producer quiesces before queue draining; no extra host-time stop cut
        // or final padding is introduced here.
        self.track
            .get_or_insert_with(|| AudioTrack::new(sample_rate))
            .write_captured(writer, stream, clock, block)
    }

    /// Sample frames actually written, including gaps before accepted payload.
    pub(crate) fn frames(&self) -> i64 {
        self.track.as_ref().map_or(0, AudioTrack::frames)
    }
}
