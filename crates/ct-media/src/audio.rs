//! Audio decoding and resampling to interleaved `f32`.

use std::path::{Path, PathBuf};

use ct_model::Time;
use ffmpeg_next as ffmpeg;
use ffmpeg_next::media::Type;
use ffmpeg_next::util::channel_layout::ChannelLayout;
use ffmpeg_next::util::frame;

use crate::error::{MediaError, Result};
use crate::timebase::{is_valid_ts, seek_stream, start_ts};

mod clock;
mod coverage;
pub use coverage::{AudioTimingError, AudioTimingEvidence, AudioTimingPrecision};
mod integrity;
pub use integrity::{AudioDecodeFailure, AudioDecodePolicy};
mod packets;
mod resampler;
use resampler::{Prepared, Produced, Resampler};

/// Interleaved samples at the decoder's output rate and channel count.
#[derive(Debug, Clone)]
pub struct AudioChunk {
    /// Time of the first sample relative to the start of the stream.
    pub pts: Time,
    pub samples: Vec<f32>,
}

impl AudioChunk {
    /// Number of sample frames (samples per channel).
    pub fn frames(&self, channels: u16) -> usize {
        self.samples.len() / channels.max(1) as usize
    }

    /// Drops samples before `t`; returns `false` when the whole chunk lies before `t`.
    pub fn trim_before(&mut self, t: Time, rate: u32, channels: u16) -> bool {
        if self.pts >= t {
            return true;
        }
        let skip = (t - self.pts).to_samples(rate) as usize * channels as usize;
        if skip >= self.samples.len() {
            return false;
        }
        self.samples.drain(..skip);
        self.pts = t;
        true
    }
}

pub struct AudioDecoder {
    path: PathBuf,
    integrity: integrity::Integrity,
    coverage: Option<coverage::Coverage>,
    #[cfg(test)]
    test_fault: Option<integrity_tests::Fault>,
    input: ffmpeg::format::context::Input,
    stream_index: usize,
    time_base: ffmpeg::Rational,
    start_ts: i64,
    decoder: ffmpeg::decoder::Audio,
    resampler: Option<Resampler>,
    /// Received input retained while the preceding conversion segment drains.
    pending: Option<Prepared>,
    out_rate: u32,
    out_channels: u16,
    eof_sent: bool,
    flushed: bool,
    /// End of accepted input, independent of buffered resampler output.
    next_input_pts: Time,
    clock: clock::DecodeClock,
    /// Coarse timestamps need a counted run from the source origin for exact seeks.
    counted_from_origin: bool,
    /// Furthest decoded end, even when a later source timestamp moves backwards.
    decoded_until: Time,
    discard_before: Option<Time>,
    /// Confirm the header's rate against the first nonempty frame after a packet seek.
    packet_seek: Option<Time>,
}

impl AudioDecoder {
    /// Opens an audio stream (best one when `stream_index` is `None`) and converts it to
    /// `out_rate` Hz with `out_channels` interleaved channels.
    pub fn open(
        path: &Path,
        stream_index: Option<usize>,
        out_rate: u32,
        out_channels: u16,
    ) -> Result<Self> {
        Self::open_with_policy(
            path,
            stream_index,
            out_rate,
            out_channels,
            AudioDecodePolicy::Tolerant,
        )
    }

    /// RejectObservedDamage reports damage FFmpeg observes and makes all subsequent
    /// non-cancelled errors terminal. Clean EOF still does not prove source integrity,
    /// expected length, timestamp provenance or complete original-file coverage.
    /// RequireContinuousTiming additionally checks reported frame times and counted
    /// output coverage; it requires reading from origin and rejects all seeks.
    pub fn open_with_policy(
        path: &Path,
        stream_index: Option<usize>,
        out_rate: u32,
        out_channels: u16,
        policy: AudioDecodePolicy,
    ) -> Result<Self> {
        crate::init();
        let input = crate::restricted_input::open(path).map_err(|source| MediaError::Open {
            path: path.to_owned(),
            source,
        })?;
        let stream = match stream_index {
            Some(i) => input
                .stream(i)
                .filter(|s| s.parameters().medium() == Type::Audio)
                .ok_or(MediaError::BadStream(i))?,
            None => input
                .streams()
                .best(Type::Audio)
                .ok_or(MediaError::NoStream("audio"))?,
        };
        let stream_index = stream.index();
        let time_base = stream.time_base();
        let start_ts = start_ts(stream.start_time());
        let context = ffmpeg::codec::context::Context::from_parameters(stream.parameters())?;
        let decoder = context.decoder().audio()?;
        Ok(Self {
            path: path.to_owned(),
            integrity: integrity::Integrity::new(policy),
            coverage: (policy == AudioDecodePolicy::RequireContinuousTiming)
                .then(|| coverage::Coverage::new(time_base, start_ts, out_rate)),
            #[cfg(test)]
            test_fault: None,
            input,
            stream_index,
            time_base,
            start_ts,
            decoder,
            resampler: None,
            pending: None,
            out_rate,
            out_channels,
            eof_sent: false,
            flushed: false,
            next_input_pts: Time::ZERO,
            clock: clock::DecodeClock::new(time_base, start_ts, out_rate),
            counted_from_origin: true,
            decoded_until: Time::ZERO,
            discard_before: None,
            packet_seek: None,
        })
    }

    pub fn decode_policy(&self) -> AudioDecodePolicy {
        self.integrity.policy
    }

    /// A checked output prefix, available only in RequireContinuousTiming mode.
    /// QuantizedConsistent does not detect sub-timestamp loss; neither class
    /// proves original-file completeness. A latched failure clears this view.
    pub fn timing_evidence(&self) -> Option<AudioTimingEvidence> {
        self.integrity.check().ok()?;
        self.coverage.as_ref()?.snapshot()
    }

    pub fn sample_rate(&self) -> u32 {
        self.out_rate
    }

    pub fn channels(&self) -> u16 {
        self.out_channels
    }

    /// Seeks to the packet at or before `t`. Use [`AudioChunk::trim_before`] for
    /// sample accuracy. Coarse input timestamps and rate conversion decode from
    /// a known origin, preserving sample positions and resampling phase. A backward
    /// seek restarts that counted run. The first decoded frame confirms whether
    /// a header-based packet seek actually landed in a matching-rate segment.
    pub fn seek(&mut self, t: Time) -> Result<()> {
        self.integrity.check()?;
        let result = self.seek_inner(t);
        self.integrity.complete(result)
    }

    fn seek_inner(&mut self, t: Time) -> Result<()> {
        if self.coverage.is_some() {
            return Err(MediaError::AudioIntegrity(AudioDecodeFailure::Timing(
                AudioTimingError::SeekUnsupported,
            )));
        }
        if self.clock.needs_counted_origin(self.decoder.rate()) {
            if !self.counted_from_origin || t < self.decoded_until {
                // Reopening preserves the actual first packet, including codec
                // priming. A nominal seek to zero may already skip that packet.
                *self = Self::open_with_policy(
                    &self.path,
                    Some(self.stream_index),
                    self.out_rate,
                    self.out_channels,
                    self.integrity.policy,
                )?;
            }
            // Decode lazily on the existing decoder worker, with bounded memory.
            // Forward seeks can continue an already counted run without reopening.
            self.discard_before = Some(t);
            self.packet_seek = None;
            return Ok(());
        }
        seek_stream(
            &mut self.input,
            self.stream_index,
            self.time_base,
            self.start_ts,
            t,
        )?;
        self.decoder.flush();
        self.resampler = None;
        self.pending = None;
        self.clock.reset();
        self.eof_sent = false;
        self.flushed = false;
        self.next_input_pts = t;
        self.decoded_until = t;
        self.counted_from_origin = false;
        self.discard_before = None;
        self.packet_seek = Some(t);
        Ok(())
    }

    /// Next chunk of converted samples, or `None` at the end of the stream.
    pub fn next_chunk(&mut self) -> Result<Option<AudioChunk>> {
        self.next_chunk_interruptible(|| false)
    }

    /// Cooperatively stops on a positive predicate with `MediaError::Cancelled`.
    /// The decoder can resume afterwards; interruption is neither EOF nor a source
    /// failure. Seeking remains available except in RequireContinuousTiming mode.
    /// Individual native reads/decodes are not preempted.
    pub fn next_chunk_interruptible(
        &mut self,
        interrupted: impl FnMut() -> bool,
    ) -> Result<Option<AudioChunk>> {
        self.integrity.check()?;
        let result = self.next_chunk_inner(interrupted);
        self.integrity.complete(result)
    }

    fn next_chunk_inner(
        &mut self,
        mut interrupted: impl FnMut() -> bool,
    ) -> Result<Option<AudioChunk>> {
        while let Some(chunk) = self.decode_next_chunk(&mut interrupted)? {
            if let Some(target) = self.discard_before
                && chunk.pts
                    + Time::from_samples(chunk.frames(self.out_channels) as i64, self.out_rate)
                    <= target
            {
                continue;
            }
            self.discard_before = None;
            return Ok(Some(chunk));
        }
        self.discard_before = None;
        Ok(None)
    }

    fn decode_next_chunk(
        &mut self,
        interrupted: &mut impl FnMut() -> bool,
    ) -> Result<Option<AudioChunk>> {
        loop {
            if interrupted() {
                return Err(MediaError::Cancelled);
            }
            if self.pending.is_some() {
                // Return the previous segment's delayed samples at its own clock
                // before starting the new frame. Cancellation retains that frame.
                if let Some(chunk) = self.drain_segment()? {
                    return Ok(Some(chunk));
                }
                let input = self.pending.take().expect("pending input was checked");
                if let Some(chunk) = self.convert(input)? {
                    return Ok(Some(chunk));
                }
                continue;
            }
            let mut decoded = frame::Audio::empty();
            match self.decoder.receive_frame(&mut decoded) {
                Ok(()) => {
                    #[cfg(test)]
                    self.test_frame(&mut decoded);
                    if let Some(chunk) = self.resample(decoded)? {
                        return Ok(Some(chunk));
                    }
                    continue;
                }
                Err(ffmpeg::Error::Eof) => return self.flush_resampler(),
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::util::error::EAGAIN => {}
                Err(err) => return Err(err.into()),
            }
            if self.eof_sent {
                return self.flush_resampler();
            }
            self.feed(interrupted)?;
        }
    }

    fn feed(&mut self, interrupted: &mut impl FnMut() -> bool) -> Result<()> {
        loop {
            let packet = packets::selected(
                self.stream_index,
                self.integrity.policy,
                interrupted,
                || self.read_packet(),
            )?;
            let Some(packet) = packet else {
                self.decoder.send_eof()?;
                self.eof_sent = true;
                return Ok(());
            };
            match self.submit_packet(&packet) {
                Ok(()) => return Ok(()),
                Err(ffmpeg::Error::InvalidData) => self
                    .integrity
                    .policy
                    .damage(AudioDecodeFailure::SendInvalidData)?,
                Err(err) => return Err(err.into()),
            }
        }
    }

    fn read_packet(&mut self) -> std::result::Result<ffmpeg::Packet, ffmpeg::Error> {
        #[cfg(test)]
        if let Some(result) = self.test_read() {
            return result;
        }
        let mut packet = ffmpeg::Packet::empty();
        packet.read(&mut self.input)?;
        #[cfg(test)]
        self.test_packet(&mut packet);
        Ok(packet)
    }

    fn submit_packet(&mut self, packet: &ffmpeg::Packet) -> std::result::Result<(), ffmpeg::Error> {
        #[cfg(test)]
        if let Some(result) = self.test_send() {
            return result;
        }
        self.decoder.send_packet(packet)
    }

    fn resample(&mut self, mut decoded: frame::Audio) -> Result<Option<AudioChunk>> {
        self.integrity.frame(&decoded)?;
        if decoded.samples() == 0 {
            return Ok(None);
        }
        if decoded.rate() == 0 || decoded.rate() > i32::MAX as u32 {
            return Err(MediaError::Unsupported("invalid decoded audio rate".into()));
        }
        if let Some(target) = self.packet_seek {
            if self.clock.needs_counted_origin(decoded.rate()) {
                // A header can describe an earlier, matching-rate segment. If a
                // packet seek first reveals conversion, recover its filter history
                // before publishing any samples. Do not seek by the header again.
                let mut origin = Self::open_with_policy(
                    &self.path,
                    Some(self.stream_index),
                    self.out_rate,
                    self.out_channels,
                    self.integrity.policy,
                )?;
                origin.discard_before = Some(target);
                *self = origin;
                return Ok(None);
            }
            self.packet_seek = None;
        }
        if decoded.channel_layout().is_empty() || decoded.channel_layout().channels() == 0 {
            decoded.set_channel_layout(ChannelLayout::default(decoded.channels() as i32));
        }
        let timestamp = decoded
            .timestamp()
            .or_else(|| decoded.pts())
            .filter(|t| is_valid_ts(*t));
        let key = resampler::key(&decoded);
        // A format/layout change starts a new filter without changing its clock.
        // A rate change resets the native sample counter; independently proven
        // boundaries still survive when the next timestamp validates them.
        if self.resampler.as_ref().is_none_or(|r| r.key.2 != key.2) {
            self.clock.reset_rate();
        }
        let pts = self.clock.position(
            timestamp,
            decoded.rate(),
            decoded.samples(),
            self.next_input_pts,
        );
        if let Some(coverage) = &mut self.coverage {
            coverage
                .input(
                    decoded.pts(),
                    decoded.timestamp(),
                    pts,
                    decoded.rate(),
                    decoded.samples(),
                    (decoded.channels() == 1 && decoded.channel_layout() == ChannelLayout::MONO)
                        || (decoded.channels() == 2
                            && decoded.channel_layout() == ChannelLayout::STEREO),
                )
                .map_err(|error| MediaError::AudioIntegrity(AudioDecodeFailure::Timing(error)))?;
        }
        let input = Prepared {
            frame: decoded,
            pts,
        };
        if let Some(resampler) = &self.resampler
            && (self.clock.discontinuity() || !resampler.continues(&input)?)
        {
            // Compute the timestamp exactly once: the input clock already accepted
            // this frame, but the old filter still owns its delayed output.
            self.pending = Some(input);
            return Ok(None);
        }
        self.convert(input)
    }

    fn convert(&mut self, input: Prepared) -> Result<Option<AudioChunk>> {
        if self.resampler.is_none() {
            self.resampler = Some(Resampler::new(&input, self.out_rate, self.out_channels)?);
        }
        let resampler = self.resampler.as_mut().expect("resampler was just created");
        let produced = resampler.run(&input)?;
        self.next_input_pts = resampler.input_end()?;
        produced.map(|output| self.collect(output)).transpose()
    }

    fn drain_segment(&mut self) -> Result<Option<AudioChunk>> {
        let Some(resampler) = &mut self.resampler else {
            return Ok(None);
        };
        match resampler.flush()? {
            Some(output) => self.collect(output).map(Some),
            None => {
                self.resampler = None;
                Ok(None)
            }
        }
    }

    fn flush_resampler(&mut self) -> Result<Option<AudioChunk>> {
        self.packet_seek = None;
        if self.flushed {
            return Ok(None);
        }
        let chunk = self.drain_segment()?;
        self.flushed = chunk.is_none();
        Ok(chunk)
    }

    fn collect(&mut self, output: Produced) -> Result<AudioChunk> {
        #[cfg(test)]
        let output = self.test_output(output);
        if let Some(coverage) = &mut self.coverage {
            coverage
                .output(output.pts, output.end, output.frame.samples())
                .map_err(|error| MediaError::AudioIntegrity(AudioDecodeFailure::Timing(error)))?;
        }
        let Produced {
            frame: out,
            pts,
            end,
        } = output;
        let frames = out.samples();
        let produced = out.channels().max(1) as usize;
        let bytes = &out.data(0)[..frames * produced * 4];
        let (words, _) = bytes.as_chunks::<4>();
        let values = words.iter().map(|b| f32::from_ne_bytes(*b));
        let samples: Vec<f32> = if produced == 1 && self.out_channels > 1 {
            values
                .flat_map(|v| std::iter::repeat_n(v, self.out_channels as usize))
                .collect()
        } else {
            values.collect()
        };
        self.decoded_until = self.decoded_until.max(end);
        Ok(AudioChunk { pts, samples })
    }
}

#[cfg(test)]
mod coverage_tests;
#[cfg(test)]
mod integrity_tests;
#[cfg(test)]
mod late_seek;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_before_drops_leading_samples() {
        let mut chunk = AudioChunk {
            pts: Time::ZERO,
            samples: (0..200).map(|i| i as f32).collect(),
        };
        // 100 stereo frames at 1000 Hz = 0.1 s; trim the first 30 ms (30 frames).
        assert!(chunk.trim_before(Time::from_millis(30), 1000, 2));
        assert_eq!(chunk.pts, Time::from_millis(30));
        assert_eq!(chunk.samples.len(), 140);
        assert_eq!(chunk.samples[0], 60.0);
        assert!(!chunk.clone().trim_before(Time::from_seconds(1.0), 1000, 2));
    }
}
