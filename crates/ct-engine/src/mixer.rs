//! Timeline audio mixer: decodes every audible clip around the playhead, maps its
//! channels, runs its effects (noise removal, equalizer, leveling or normalization,
//! compressor, limiter), plays it at the clip's speed and pitch
//! ([`crate::timed_voice`]), applies the volume envelope, fades and track volume,
//! lowers ducked tracks under speech, limits the sum to full scale and feeds the
//! output ring buffer.
//!
//! Playback ([`run`]) and export use the same [`OfflineMixer`]. All processing keeps
//! its state from chunk to chunk and works per sample (effects in fixed blocks counted
//! from where a clip started playing), so the output does not depend on the chunk
//! size: exports render exactly what playback plays.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crossbeam_channel::{Receiver, RecvTimeoutError};
use ct_audio::dsp::{self, Ducker, EffectChain, KeyDetector, Limiter, Loudness, catmull_rom};
use ct_audio::{AudioSink, ENGINE_CHANNELS};
use ct_media::AudioDecoder;
use ct_model::audio::{ChannelMode, db_to_gain};
use ct_model::{AudioProps, Clip, ClipId, ClipSource, Project, Time, TrackId};

use crate::audio_analysis::{AnalysisKey, AudioAnalysis};
use crate::timed_voice::{self, Edges, Layout, TimedVoice};

mod commands;
use commands::RenderCommands;
mod source_buffer;
use source_buffer::SourceBuffer;
mod checked;
use checked::Health;
pub use checked::{CheckedMixError, CheckedMixer};
mod track_bus;
pub use track_bus::{TrackBusError, TrackBusMixer};

pub(crate) mod interrupt;
use interrupt::RenderControl;
pub use interrupt::RenderInterrupted;

/// Frames rendered per mixing step (≈10 ms at 48 kHz).
pub const CHUNK_FRAMES: usize = 480;
const IDLE_WAIT: Duration = Duration::from_millis(3);
/// A clip asked for audio this far past its last position skips ahead instead of
/// reopening its file.
pub(crate) const MAX_SKIP_SECONDS: i64 = 1;
/// Playback asks for the loudness measurements of the clips this far ahead, so that
/// leveling is usually ready before a clip starts playing.
const MEASURE_AHEAD: Time = Time::from_millis(30_000);
/// How often playback looks for clips to measure while it plays.
const MEASURE_EVERY: Time = Time::from_millis(1_000);

pub enum MixerCmd {
    /// New project contents; mixing restarts at the given playback position when
    /// clips or tracks changed, or anything audible changed while the output is
    /// paused (see [`AudioChange`]).
    Project(Arc<Project>, Time),
    /// An accepted source reload owns a new analysis context even if the model
    /// and paths are unchanged. This command always discards buffered output.
    ReloadSources {
        project: Arc<Project>,
        at: Time,
        analysis: AudioAnalysis,
    },
    Seek(Time),
    Quit,
}

/// Sample index of `t` at `rate`, rounded to the nearest sample.
pub(crate) fn nearest_sample(t: Time, rate: u32) -> i64 {
    (t + Time::from_rational(1, 1, 2 * rate as i64)).to_samples(rate)
}

/// Index of the first sample at or after `t`.
pub(crate) fn first_sample_from(t: Time, rate: u32) -> i64 {
    -(-t).to_samples(rate)
}

#[cfg(test)]
thread_local! {
    /// Source readers opened on this thread (tests check that edits do not reopen files).
    static SOURCES_OPENED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Decoded source audio addressed by sample index (source time × rate).
struct SourceReader {
    group: Option<Box<OfflineMixer>>,
    /// `None` when the file could not be opened: the clip stays silent.
    decoder: Option<AudioDecoder>,
    rate: u32,
    buffer: SourceBuffer,
    /// Only the opt-in analysis path latches source/numeric failures.
    health: Option<Health>,
    required: Option<(i64, i64)>,
}

impl SourceReader {
    /// Opens `stream` of `path` for reading from sample `at` (negative indices read as
    /// silence before the start of the file).
    fn open(path: &Path, stream: usize, rate: u32, at: i64) -> Self {
        #[cfg(test)]
        SOURCES_OPENED.set(SOURCES_OPENED.get() + 1);
        let decoder = AudioDecoder::open(path, Some(stream), rate, ENGINE_CHANNELS)
            .and_then(|mut decoder| {
                if at > 0 {
                    decoder.seek(Time::from_samples(at, rate))?;
                }
                Ok(decoder)
            })
            .map_err(|e| log::warn!("audio for {}: {e}", path.display()))
            .ok();
        Self {
            group: None,
            decoder,
            rate,
            buffer: SourceBuffer::default(),
            health: None,
            required: None,
        }
    }

    /// Writes the frames from `start` on into `out` (interleaved stereo). Missing data
    /// is silent. Calls never go back in time.
    fn read(&mut self, start: i64, out: &mut [f32], control: &RenderControl<'_>) {
        if control.poll() {
            out.fill(0.0);
            return;
        }
        if let Some(group) = &mut self.group {
            // Only the outer mixer limits the sum. Group boundaries do not change
            // the sound of an otherwise unchanged composition.
            group.mix_controlled(start, out, control);
            return;
        }
        if let Some(health) = self.health.clone() {
            self.read_checked(start, out, control, &health);
            return;
        }
        let decoder = &mut self.decoder;
        let result = self
            .buffer
            .read_from(start, out, self.rate, control, || match decoder {
                Some(decoder) => decoder.next_chunk_interruptible(|| control.poll()),
                None => Ok(None),
            });
        match result {
            Ok(()) => {}
            Err(ct_media::MediaError::Cancelled) => control.cancel(),
            Err(error) => log::warn!("audio decoding stopped: {error}"),
        }
    }
}

/// One clip's audio after its channel mapping and effects, addressed by source sample
/// index at the output rate.
pub(crate) struct ClipVoice {
    reader: SourceReader,
    /// Applied to the source frames as they are read, before the effects.
    channels: ChannelMode,
    pub(crate) chain: Option<EffectChain>,
    /// Rate of the reader and the chain (48 kHz for noise removal), and the output rate.
    proc_rate: u32,
    rate: u32,
    /// Chain output not yet used; `processed_start` is the source index (at
    /// `proc_rate`) of its first frame.
    processed: VecDeque<f32>,
    processed_start: i64,
    /// Next frame the reader delivers (at `proc_rate`).
    raw_next: i64,
    /// Chain output frames still to drop (they precede the clip's position by the
    /// chain's latency).
    discard: usize,
    block: Vec<f32>,
    /// Next output frame (source index at `rate`).
    pub(crate) next: i64,
    /// What leveling and normalization measure, and the result once known.
    pub(crate) key: Option<AnalysisKey>,
    pub(crate) loudness: Option<Loudness>,
    /// The static gain waits for the measurement (playback only).
    pub(crate) pending: bool,
}

impl ClipVoice {
    /// A voice delivering source frames from `at` (at the output `rate`), mapped and
    /// processed by the clip's `audio` settings.
    pub(crate) fn new(
        path: &Path,
        stream: usize,
        audio: &AudioProps,
        rate: u32,
        at: i64,
        gain_db: Option<f32>,
    ) -> Self {
        Self::from_reader(audio, rate, at, gain_db, |proc_rate, first| {
            SourceReader::open(path, stream, proc_rate, first)
        })
    }

    pub(crate) fn group(
        project: Arc<Project>,
        audio: &AudioProps,
        rate: u32,
        at: i64,
        gain_db: Option<f32>,
        blocking: bool,
        analysis: AudioAnalysis,
    ) -> Self {
        Self::from_reader(audio, rate, at, gain_db, |proc_rate, _first| {
            let mixer = if blocking {
                OfflineMixer::new(project, proc_rate)
            } else {
                OfflineMixer::for_playback(project, proc_rate)
            }
            .with_analysis(analysis);
            SourceReader {
                group: Some(Box::new(mixer)),
                decoder: None,
                rate: proc_rate,
                buffer: SourceBuffer::default(),
                health: None,
                required: None,
            }
        })
    }

    fn from_reader(
        audio: &AudioProps,
        rate: u32,
        at: i64,
        gain_db: Option<f32>,
        reader: impl FnOnce(u32, i64) -> SourceReader,
    ) -> Self {
        let effects = &audio.effects;
        let chain = EffectChain::is_needed(effects).then(|| {
            EffectChain::new(
                effects,
                EffectChain::processing_rate(effects, rate),
                gain_db,
            )
        });
        let proc_rate = if chain.is_some() {
            EffectChain::processing_rate(effects, rate)
        } else {
            rate
        };
        // Resampling needs one frame before the first position.
        let first = if proc_rate == rate {
            at
        } else {
            (at as i128 * proc_rate as i128).div_euclid(rate as i128) as i64 - 1
        };
        Self {
            reader: reader(proc_rate, first),
            channels: audio.channels,
            discard: chain.as_ref().map_or(0, EffectChain::latency),
            chain,
            proc_rate,
            rate,
            processed: VecDeque::new(),
            processed_start: first,
            raw_next: first,
            block: vec![0.0; EffectChain::BLOCK * 2],
            next: at,
            key: None,
            loudness: None,
            pending: false,
        }
    }

    /// Takes over a changed channel mapping and effect settings, keeping the effects'
    /// states. `false` when the voice must be rebuilt (an effect was added or
    /// removed). `key` is what leveling and normalization measure now (it changes with
    /// the channel mapping, noise removal and equalizer).
    pub(crate) fn update(&mut self, audio: &AudioProps, key: Option<AnalysisKey>) -> bool {
        // Stateless: frames already processed keep the old mapping, like the effects.
        self.channels = audio.channels;
        let effects = &audio.effects;
        let Some(chain) = &mut self.chain else {
            return !EffectChain::is_needed(effects);
        };
        if !EffectChain::is_needed(effects)
            || EffectChain::processing_rate(effects, self.rate) != self.proc_rate
            || !chain.update(effects)
        {
            return false;
        }
        if key != self.key {
            // The old gain stays until the new measurement is done, then glides.
            self.key = key;
            self.loudness = None;
        }
        if !EffectChain::needs_analysis(effects) {
            chain.set_gain_db(0.0);
            self.pending = false;
        } else if let Some(loudness) = self.loudness {
            chain.set_gain_db(loudness.gain_db(effects));
        } else {
            self.pending = self.key.is_some();
        }
        true
    }

    /// Runs the reader and the chain until `until` (exclusive, at `proc_rate`) is
    /// processed.
    fn fill(&mut self, until: i64, control: &RenderControl<'_>) {
        while self.processed_start + ((self.processed.len() / 2) as i64) < until {
            if control.poll() {
                return;
            }
            self.reader.read(self.raw_next, &mut self.block, control);
            if control.poll() {
                return;
            }
            self.raw_next += EffectChain::BLOCK as i64;
            dsp::map_channels(self.channels, &mut self.block);
            if let Some(chain) = &mut self.chain {
                chain.process_block(&mut self.block);
            }
            if let Some(health) = &self.reader.health
                && !health.samples(&self.block, "processed source", control)
            {
                return;
            }
            let skip = self.discard.min(EffectChain::BLOCK);
            self.discard -= skip;
            self.processed.extend(&self.block[skip * 2..]);
        }
    }

    /// Drops processed frames before `index` (at `proc_rate`).
    fn release_before(&mut self, index: i64) {
        let drop = ((index - self.processed_start).max(0) as usize * 2).min(self.processed.len());
        self.processed.drain(..drop);
        self.processed_start += (drop / 2) as i64;
    }

    /// Output frames from source index `at` (at the output rate) that do not fully have
    /// the static gain just set: what the reader has delivered so far keeps its old
    /// gain, and the new one glides in after it.
    pub(crate) fn gain_settling(&self, at: i64) -> i64 {
        let Some(chain) = &self.chain else {
            return 0;
        };
        // First processed frame (at `proc_rate`) with the final gain.
        let settled = self.raw_next + chain.gain_ramp_frames() as i64;
        let settled = if self.proc_rate == self.rate {
            settled
        } else {
            // Output frame n interpolates processed frames from n · proc_rate / rate - 1.
            let (from, to) = (self.proc_rate as i128, self.rate as i128);
            ((settled as i128 + 1) * to + from - 1).div_euclid(from) as i64
        };
        (settled - at).max(0)
    }

    /// The static gain of its leveling or normalization (linear; 1 without).
    pub(crate) fn static_gain(&self) -> f32 {
        self.chain.as_ref().map_or(1.0, EffectChain::gain)
    }

    fn processed_frame(&self, index: i64) -> [f32; 2] {
        let i = (index - self.processed_start) as usize * 2;
        [self.processed[i], self.processed[i + 1]]
    }

    /// Writes the frames from source index `at` (at the output rate) into `out`.
    pub(crate) fn render(&mut self, at: i64, out: &mut [f32], control: &RenderControl<'_>) {
        if control.poll() {
            out.fill(0.0);
            return;
        }
        let frames = (out.len() / 2) as i64;
        if self.proc_rate == self.rate {
            self.release_before(at);
            self.fill(at + frames, control);
            if control.poll() {
                out.fill(0.0);
                return;
            }
            for (i, frame) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let [l, r] = self.processed_frame(at + i as i64);
                frame[0] = l;
                frame[1] = r;
            }
        } else {
            // Output frame n sits at n · proc_rate / rate in the processed stream.
            let (from, to) = (self.proc_rate as i128, self.rate as i128);
            let position = |n: i64| {
                let x = n as i128 * from;
                (
                    (x.div_euclid(to)) as i64,
                    (x.rem_euclid(to)) as f32 / to as f32,
                )
            };
            let (first, _) = position(at);
            let (last, _) = position(at + frames - 1);
            self.release_before(first - 1);
            self.fill(last + 3, control);
            if control.poll() {
                out.fill(0.0);
                return;
            }
            for (i, frame) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let (index, t) = position(at + i as i64);
                let p = [
                    self.processed_frame(index - 1),
                    self.processed_frame(index),
                    self.processed_frame(index + 1),
                    self.processed_frame(index + 2),
                ];
                for (c, sample) in frame.iter_mut().enumerate() {
                    *sample = catmull_rom(p[0][c], p[1][c], p[2][c], p[3][c], t);
                }
            }
        }
        self.next = at + frames;
    }
}

/// Renders timeline audio without a device (export, tests) and inside the mixer thread.
pub struct OfflineMixer {
    health: Option<Health>,
    checked_scope: Vec<ClipId>,
    checked_prepass: bool,
    click_audio: crate::click_audio::ClickAudio,
    project: Arc<Project>,
    rate: u32,
    voices: HashMap<ClipId, TimedVoice>,
    analysis: AudioAnalysis,
    /// Measure loudness synchronously when a clip needs it (exports: the result is
    /// always the same) instead of in the background (playback).
    blocking: bool,
    key_detector: KeyDetector,
    duckers: HashMap<TrackId, Ducker>,
    /// Safety limiter on the sum. It looks ahead, so the mix runs its latency ahead
    /// of the output.
    master: Limiter,
    /// Output frame the limiter continues with (`None`: it starts over).
    master_next: Option<i64>,
    /// Measurements that clips were mixed without (playback renders those clips
    /// unleveled until the measurement is done), each with the end (timeline sample,
    /// exclusive) of the audio that lacks it. Entries go once that audio has played.
    provisional: Vec<(AnalysisKey, i64)>,
    // Scratch buffers, kept to avoid allocating per chunk.
    clip_buffer: Vec<f32>,
    track_buffer: Vec<f32>,
    key_buffer: Vec<f32>,
    lead_buffer: Vec<f32>,
    ducked: Vec<(TrackId, Vec<f32>)>,
}

impl OfflineMixer {
    /// A mixer for exports and tests: loudness is measured when needed, before the
    /// clip plays.
    pub fn new(project: Arc<Project>, rate: u32) -> Self {
        Self {
            health: None,
            checked_scope: Vec::new(),
            checked_prepass: false,
            click_audio: Default::default(),
            project,
            rate,
            voices: HashMap::new(),
            analysis: AudioAnalysis::shared().clone(),
            blocking: true,
            key_detector: KeyDetector::new(rate),
            duckers: HashMap::new(),
            master: dsp::master_limiter(rate),
            master_next: None,
            provisional: Vec::new(),
            clip_buffer: Vec::new(),
            track_buffer: Vec::new(),
            key_buffer: Vec::new(),
            lead_buffer: Vec::new(),
            ducked: Vec::new(),
        }
    }

    /// A mixer for playback: loudness is measured in the background, and leveling
    /// starts once the measurement is done.
    pub fn for_playback(project: Arc<Project>, rate: u32) -> Self {
        Self {
            blocking: false,
            ..Self::new(project, rate)
        }
    }

    /// Uses `analysis` instead of the shared cache.
    pub fn with_analysis(mut self, analysis: AudioAnalysis) -> Self {
        self.analysis = analysis;
        self
    }

    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    pub fn project(&self) -> &Arc<Project> {
        &self.project
    }

    pub fn set_project(&mut self, project: Arc<Project>) {
        self.project = project;
        self.reset();
    }

    /// Forgets decoder positions and effect states (after a jump).
    pub fn reset(&mut self) {
        self.click_audio.invalidate();
        self.voices.clear();
        self.duckers.clear();
        self.key_detector = KeyDetector::new(self.rate);
        self.master_next = None;
        self.provisional.clear();
    }

    /// The clips overlapping `range` whose leveling or normalization needs a
    /// measurement, nearest first.
    fn keys_to_measure(&self, range: (Time, Time)) -> Vec<AnalysisKey> {
        if self.health.is_some() {
            return Vec::new(); // checked jobs prepare only their exact private keys
        }
        let project = &self.project;
        let mut clips: Vec<(Time, AnalysisKey)> = project
            .timeline
            .tracks
            .iter()
            .filter(|t| !t.muted)
            .flat_map(|t| &t.clips)
            .filter(|c| {
                c.overlaps(range.0, range.1) && EffectChain::needs_analysis(&c.audio.effects)
            })
            .filter_map(|c| AnalysisKey::of(project, c).map(|key| (c.start, key)))
            .collect();
        clips.sort_by_key(|(start, _)| *start);
        clips.into_iter().map(|(_, key)| key).collect()
    }

    /// Measures every clip in `range` that needs its loudness (before an export).
    pub fn prepare(&mut self, range: (Time, Time)) {
        for key in self.keys_to_measure(range) {
            self.analysis.get_blocking(&key);
        }
    }

    /// Asks in the background for the measurements of the clips in `range` (playback),
    /// so that they are usually done before the clips play.
    pub fn request_measurements(&self, range: (Time, Time)) {
        // The latest request is measured first: the nearest clip comes last.
        for key in self.keys_to_measure(range).iter().rev() {
            self.analysis.get_or_request(key);
        }
    }

    /// Playback's bookkeeping before each mixing step, `unplayed` being where the audio
    /// not yet played starts: forgets what the played audio was mixed without (so the
    /// list stays short while a slider is dragged during playback), and tells whether
    /// the buffered audio must be mixed again. Only while `paused`, when it lacks a
    /// measurement that has arrived: Play would start with it unleveled. While
    /// playing, it is heard within half a second anyway, and mixing it again would
    /// cause a gap.
    pub fn must_remix(&mut self, unplayed: Time, paused: bool) -> bool {
        let mut arrived = if paused {
            self.measurements_arrived(unplayed)
        } else {
            self.forget_played(unplayed);
            false
        };
        // A child may have leveled audio even when its group wrapper has none.
        // Its newly measured gain also invalidates the paused root audio buffer.
        for (id, voice) in &mut self.voices {
            if let Some(child) = &mut voice.voice.reader.group
                && let Some(clip) = self.project.timeline.clip(*id)
            {
                arrived |= child.must_remix(clip.source_time(unplayed), paused);
            }
        }
        arrived
    }

    /// Whether audio from `from` (where the audio not yet played starts) on was mixed
    /// without a measurement that has arrived since: mixing it again would sound
    /// different (leveled). Forgets what the audio before `from` lacked.
    fn measurements_arrived(&mut self, from: Time) -> bool {
        self.forget_played(from);
        self.provisional
            .iter()
            .any(|(key, _)| self.analysis.get(key).is_some())
    }

    /// Forgets which measurements the audio before `before` was mixed without: it has
    /// been played, so their arrival changes nothing still to be heard.
    fn forget_played(&mut self, before: Time) {
        let before = before.to_samples(self.rate);
        self.provisional.retain(|(_, end)| *end > before);
    }

    /// Notes that the audio up to `end` (timeline sample, exclusive) lacks the
    /// measurement `key`.
    fn mixed_without(provisional: &mut Vec<(AnalysisKey, i64)>, key: &AnalysisKey, end: i64) {
        match provisional.iter_mut().find(|(k, _)| k == key) {
            Some((_, until)) => *until = (*until).max(end),
            None => provisional.push((key.clone(), end)),
        }
    }

    /// Renders audio, polling between decoded packets and processing blocks.
    /// On interruption the entire output is cleared and all voice/effect history
    /// is reset. Callers must discard the block and handle their next command.
    /// Individual native I/O calls and synchronous loudness analysis can still block.
    pub fn render_interruptible(
        &mut self,
        position: Time,
        out: &mut [f32],
        interrupted: impl Fn() -> bool,
    ) -> Result<(), RenderInterrupted> {
        let control = RenderControl::new(&interrupted);
        self.render_controlled(position, out, &control);
        if control.poll() {
            out.fill(0.0);
            self.reset();
            Err(RenderInterrupted)
        } else {
            Ok(())
        }
    }

    /// Mixes interleaved stereo for `out.len() / 2` frames starting at `position`.
    pub fn render(&mut self, position: Time, out: &mut [f32]) {
        self.render_controlled(position, out, &RenderControl::never());
    }

    fn render_controlled(&mut self, position: Time, out: &mut [f32], control: &RenderControl<'_>) {
        out.fill(0.0);
        if control.poll() {
            return;
        }
        let frames = out.len() / 2;
        if frames == 0 {
            return;
        }
        let start = position.to_samples(self.rate);
        let lookahead = self.master.latency() as i64;
        if self.master_next != Some(start) {
            // A jump (or the start): the limiter starts over with the frames it looks
            // ahead at.
            self.master = dsp::master_limiter(self.rate);
            let mut lead = std::mem::take(&mut self.lead_buffer);
            lead.resize(lookahead as usize * 2, 0.0);
            self.mix_output(start, &mut lead, control);
            if !control.poll() {
                self.master.process(&mut lead);
            }
            if let Some(health) = &self.health {
                health.samples(&lead, "master lookahead", control);
            }
            self.lead_buffer = lead;
            if control.poll() {
                return;
            }
        }
        self.mix_output(start + lookahead, out, control);
        if control.poll() {
            return;
        }
        self.master.process(out);
        if let Some(health) = &self.health
            && !health.samples(out, "master output", control)
        {
            return;
        }
        self.master_next = Some(start + frames as i64);
    }

    /// Synthetic feedback enters only at the output clock, after source pitch and
    /// effects (including nested mixers), before the shared safety limiter.
    fn mix_output(&mut self, start: i64, out: &mut [f32], control: &RenderControl<'_>) {
        self.mix_controlled(start, out, control);
        if control.poll() {
            return;
        }
        if let Some(health) = &self.health {
            if let Err(error) = self.click_audio.mix_checked(start, self.rate, out, control) {
                health.fail_group(error);
                control.cancel();
                out.fill(0.0);
                return;
            }
        } else {
            self.click_audio.mix(&self.project, start, self.rate, out);
        }
        if let Some(health) = &self.health {
            health.samples(out, "pre-master output", control);
        }
    }

    /// Mixes all tracks for `out.len() / 2` frames from timeline sample `start`.
    pub(crate) fn mix(&mut self, start: i64, out: &mut [f32]) {
        self.mix_controlled(start, out, &RenderControl::never());
    }

    fn mix_controlled(&mut self, start: i64, out: &mut [f32], control: &RenderControl<'_>) {
        if self.checked_prepass
            && let Some(health) = &self.health
        {
            if control.poll() {
                out.fill(0.0);
                return;
            }
            if let Err(error) = health.group_mixed(out.len() / 2) {
                health.fail_group(error);
                out.fill(0.0);
                control.cancel();
                return;
            }
        }
        self.mix_with_track_tap(start, out, control, None);
    }

    fn mix_with_track_tap(
        &mut self,
        start: i64,
        out: &mut [f32],
        control: &RenderControl<'_>,
        mut tap: Option<track_bus::TrackTap<'_>>,
    ) {
        out.fill(0.0);
        if let Some(tap) = &mut tap {
            debug_assert_eq!(tap.output.len(), out.len());
            tap.output.fill(0.0);
        }
        if control.poll() {
            return;
        }
        let frames = out.len() / 2;
        if frames == 0 {
            return;
        }
        let project = self.project.clone();
        let rate = self.rate;
        let end = start + frames as i64;
        self.track_buffer.resize(out.len(), 0.0);
        self.key_buffer.clear();
        self.key_buffer.resize(out.len(), 0.0);
        let mut ducked_count = 0;
        let mut active = Vec::new();

        // Clips crossing over with a neighbour sound this far beyond their own samples.
        let reach = (timed_voice::JOINT_FADE_MS * 0.001 * rate as f64).round() as i64;
        let frame = project.settings.frame_rate.frame_duration();
        for track in project.timeline.tracks.iter().filter(|t| !t.muted) {
            if control.poll() {
                return;
            }
            self.track_buffer.fill(0.0);
            for (index, clip) in track.clips.iter().enumerate() {
                if control.poll() {
                    return;
                }
                if !clip.source.has_audio()
                    || first_sample_from(clip.end(), rate) + reach <= start
                    || first_sample_from(clip.start, rate) - reach >= end
                {
                    continue;
                }
                let layout = timed_voice::layout(&track.clips, index, rate, frame);
                let (from, to) = layout.sounds;
                if to <= start || from >= end {
                    continue;
                }
                active.push(clip.id);
                self.mix_clip(
                    &project,
                    clip,
                    &layout,
                    (from.max(start), to.min(end)),
                    start,
                    control,
                );
                if control.poll() {
                    return;
                }
            }
            let volume = track.volume.max(0.0);
            if volume != 1.0 {
                for s in &mut self.track_buffer {
                    *s *= volume;
                }
            }
            if let Some(health) = &self.health
                && !health.samples(&self.track_buffer, "track gain", control)
            {
                return;
            }
            if track.ducking.is_some() {
                if self.ducked.len() <= ducked_count {
                    self.ducked.push((track.id, Vec::new()));
                }
                let (id, buffer) = &mut self.ducked[ducked_count];
                *id = track.id;
                buffer.clear();
                buffer.extend_from_slice(&self.track_buffer);
                ducked_count += 1;
            } else {
                if let Some(tap) = &mut tap
                    && tap.target == track.id
                {
                    tap.output.copy_from_slice(&self.track_buffer);
                }
                for (k, s) in self.key_buffer.iter_mut().zip(&self.track_buffer) {
                    *k += s;
                }
                if let Some(health) = &self.health
                    && !health.samples(&self.key_buffer, "key track sum", control)
                {
                    return;
                }
            }
        }
        self.voices.retain(|id, _| active.contains(id));

        // Ducked tracks follow the level of all other tracks.
        if ducked_count > 0 {
            for (id, _) in &self.ducked[..ducked_count] {
                if let Some(settings) = project
                    .timeline
                    .tracks
                    .iter()
                    .find(|t| t.id == *id)
                    .and_then(|t| t.ducking)
                {
                    self.duckers
                        .entry(*id)
                        .or_insert_with(|| Ducker::new(&settings, rate));
                }
            }
            for i in 0..frames {
                let level = self
                    .key_detector
                    .next(self.key_buffer[i * 2], self.key_buffer[i * 2 + 1]);
                for (id, buffer) in &self.ducked[..ducked_count] {
                    let gain = self.duckers.get_mut(id).map_or(1.0, |d| d.next(level));
                    out[i * 2] += buffer[i * 2] * gain;
                    out[i * 2 + 1] += buffer[i * 2 + 1] * gain;
                    if let Some(tap) = &mut tap
                        && tap.target == *id
                    {
                        tap.output[i * 2] = buffer[i * 2] * gain;
                        tap.output[i * 2 + 1] = buffer[i * 2 + 1] * gain;
                    }
                }
            }
        }
        for (o, k) in out.iter_mut().zip(&self.key_buffer) {
            *o += k;
        }
        if let Some(health) = &self.health {
            health.samples(out, "track sum", control);
        }
    }

    /// Adds frames `first..last` (timeline sample indices) of `clip`, laid out by
    /// `layout`, to the track buffer, which starts at `chunk_start`.
    fn mix_clip(
        &mut self,
        project: &Project,
        clip: &Clip,
        layout: &Layout,
        range: (i64, i64),
        chunk_start: i64,
        control: &RenderControl<'_>,
    ) {
        let (first, last) = range;
        if clip.is_still() {
            // Stills show one frame: they have no sound.
            self.voices.remove(&clip.id);
            return;
        }
        let rate = self.rate;
        let playing = |v: &TimedVoice| v.continues_at(first, rate) && v.plays(&layout.timing);
        if !self.voices.get(&clip.id).is_some_and(playing) {
            // A clip continuing its neighbour takes over the neighbour's voice where it
            // stops, with this clip's effect settings.
            let handed = layout
                .continues
                .filter(|left| {
                    first == layout.sounds.0 && self.voices.get(left).is_some_and(playing)
                })
                .and_then(|left| self.voices.remove(&left))
                .and_then(|mut voice| {
                    let key = if self.health.is_some() {
                        None
                    } else {
                        AnalysisKey::of(project, clip)
                    };
                    voice.update(clip, layout.timing, key).then_some(voice)
                });
            let Some(voice) = handed.or_else(|| self.open_voice(project, clip, layout, first))
            else {
                return;
            };
            self.voices.insert(clip.id, voice);
        }
        // The gains of the neighbours whose media it plays while crossing over.
        let neighbours = [layout.beyond.0, layout.beyond.1].map(|id| {
            id.and_then(|id| project.timeline.clip(id))
                .and_then(|c| self.static_gain(project, c))
        });
        let Some(timed) = self.voices.get_mut(&clip.id) else {
            return;
        };
        let voice = &mut timed.voice;
        if voice.pending
            && let Some(key) = voice.key.clone()
        {
            let measured = if let Some(health) = &self.health {
                let measured = health.loudness(project, clip, &self.checked_scope);
                if measured.is_none() {
                    control.cancel();
                }
                measured
            } else if self.blocking {
                Some(self.analysis.get_blocking(&key))
            } else {
                self.analysis.get_or_request(&key)
            };
            let unleveled_until = if let Some(loudness) = measured {
                if let Some(chain) = &mut voice.chain {
                    chain.set_gain_db(loudness.gain_db(&clip.audio.effects));
                }
                voice.loudness = Some(loudness);
                voice.pending = false;
                timed.settled_from(first)
            } else {
                last
            };
            Self::mixed_without(&mut self.provisional, &key, unleveled_until);
        }
        // Set every time: the neighbours, their gains and its own may change while it
        // plays (unknown ones play at its own).
        let own = timed.voice.static_gain();
        let [before, after] = neighbours.map(|gain| gain.map_or(1.0, |g| g / own));
        timed.set_edges(Edges {
            lo: layout.own.0,
            before,
            hi: layout.own.1,
            after,
        });
        let count = (last - first) as usize;
        self.clip_buffer.resize(count * 2, 0.0);
        timed.render_controlled(first, &mut self.clip_buffer, control);
        if control.poll() {
            return;
        }
        if let Some(health) = &self.health
            && !health.samples(&self.clip_buffer, "retimed source", control)
        {
            return;
        }

        let audio = &clip.audio;
        let into = &mut self.track_buffer[(first - chunk_start) as usize * 2..][..count * 2];
        let constant = !audio.volume.is_animated()
            && audio.fade_in == Time::ZERO
            && audio.fade_out == Time::ZERO
            && !layout.fades_within(first, last);
        if constant {
            let gain = audio.volume.value.max(0.0);
            for (o, s) in into.iter_mut().zip(&self.clip_buffer) {
                *o += s * gain;
            }
        } else {
            for (i, (o, s)) in into
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(self.clip_buffer.as_chunks::<2>().0.iter())
                .enumerate()
            {
                let n = first + i as i64;
                // Crossing over beyond its ends, it keeps the level it has there.
                let t = (Time::from_samples(n, rate) - clip.start).clamp(Time::ZERO, clip.duration);
                let gain = dsp::clip_gain(audio, clip.duration, t) * layout.share(n);
                o[0] += s[0] * gain;
                o[1] += s[1] * gain;
            }
        }
        if let Some(health) = &self.health {
            health.samples(&self.track_buffer, "clip gain/sum", control);
        }
    }

    /// The static gain (linear) that `clip` plays at by its leveling or normalization
    /// (1 without), once known.
    fn static_gain(&self, project: &Project, clip: &Clip) -> Option<f32> {
        let effects = &clip.audio.effects;
        if !EffectChain::needs_analysis(effects) {
            return Some(1.0);
        }
        if let Some(health) = &self.health {
            return health
                .loudness(project, clip, &self.checked_scope)
                .map(|l| db_to_gain(l.gain_db(effects)));
        }
        let key = AnalysisKey::of(project, clip)?;
        let loudness = if self.blocking {
            Some(self.analysis.get_blocking(&key))
        } else {
            // Until measured, as its own voice plays it meanwhile.
            self.analysis
                .get(&key)
                .or_else(|| self.analysis.closest(&key))
        };
        loudness.map(|l| db_to_gain(l.gain_db(effects)))
    }

    /// A voice of `clip` laid out by `layout`, rendering from timeline sample `at` on.
    fn open_voice(
        &self,
        project: &Project,
        clip: &Clip,
        layout: &Layout,
        at: i64,
    ) -> Option<TimedVoice> {
        if let Some(health) = &self.health {
            return self.open_checked_voice(project, clip, layout, at, health.clone());
        }
        if let ClipSource::Group(group) = &clip.source {
            let child = Arc::new(crate::nested::child_project(project, group));
            let key = AnalysisKey::of(project, clip);
            let loudness = key
                .as_ref()
                .filter(|_| EffectChain::needs_analysis(&clip.audio.effects))
                .and_then(|key| {
                    if self.blocking {
                        Some(self.analysis.get_blocking(key))
                    } else {
                        self.analysis.get_or_request(key)
                    }
                });
            let gain_db = loudness.map(|loudness| loudness.gain_db(&clip.audio.effects));
            let mut timed = TimedVoice::from_reader(clip, layout.timing, self.rate, at, |first| {
                ClipVoice::group(
                    child,
                    &clip.audio,
                    self.rate,
                    first,
                    gain_db,
                    self.blocking,
                    self.analysis.clone(),
                )
            });
            timed.voice.loudness = loudness;
            timed.voice.pending =
                EffectChain::needs_analysis(&clip.audio.effects) && loudness.is_none();
            timed.voice.key = key;
            return Some(timed);
        }
        let ClipSource::Media {
            media,
            audio_stream: Some(stream),
            ..
        } = clip.source
        else {
            return None;
        };
        let item = project.media(media)?;
        let effects = &clip.audio.effects;
        let key = AnalysisKey::of(project, clip);
        let loudness = match &key {
            Some(key) if EffectChain::needs_analysis(effects) => {
                if self.blocking {
                    Some(self.analysis.get_blocking(key))
                } else {
                    self.analysis.get_or_request(key)
                }
            }
            _ => None,
        };
        // Until its own range is measured, it plays at the gain measured for the same
        // audio before (the clip before it was trimmed or split).
        let provisional = || {
            key.as_ref()
                .filter(|_| EffectChain::needs_analysis(effects))
                .and_then(|key| self.analysis.closest(key))
        };
        let gain_db = loudness.or_else(provisional).map(|l| l.gain_db(effects));
        let mut timed = TimedVoice::new(
            &item.path,
            stream,
            clip,
            layout.timing,
            self.rate,
            at,
            gain_db,
        );
        let voice = &mut timed.voice;
        voice.pending = EffectChain::needs_analysis(effects) && loudness.is_none();
        voice.key = key;
        voice.loudness = loudness;
        Some(timed)
    }

    /// Takes over changed levels and effect settings ([`AudioChange::Settings`])
    /// without starting over: playing clips keep their effects' states, so adjusting
    /// a slider during playback causes no gap. A new pitch replaces only a clip's
    /// retiming where the mixer is (its file stays open). A clip whose effects were
    /// added or removed is rebuilt there.
    pub fn update_project(&mut self, project: Arc<Project>) {
        if let Some(health) = &self.health {
            health.fail_immutable_update();
            return;
        }
        self.click_audio.invalidate();
        let rate = self.rate;
        self.voices.retain(|id, voice| {
            let Some(r) = project.timeline.find(*id) else {
                return false;
            };
            let clips = &project.timeline.tracks[r.track].clips;
            let frame = project.settings.frame_rate.frame_duration();
            let layout = timed_voice::layout(clips, r.index, rate, frame);
            let clip = &clips[r.index];
            voice.update(clip, layout.timing, AnalysisKey::of(&project, clip))
        });
        self.duckers.retain(|id, ducker| {
            let settings = project
                .timeline
                .tracks
                .iter()
                .find(|t| t.id == *id)
                .and_then(|t| t.ducking);
            if let Some(settings) = settings {
                ducker.set(&settings, rate);
            }
            settings.is_some()
        });
        self.project = project;
    }
}

/// How a new version of the project differs in what the mixer plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioChange {
    /// Nothing audible (e.g. an annotation moved).
    None,
    /// Only levels, envelopes, fades, effect settings, pitch or ducking.
    Settings,
    /// Clips, their timing (speed included) or sources, or tracks.
    Layout,
}

/// What changed for the mixer between project versions `a` and `b`.
pub fn audio_change(a: &Project, b: &Project) -> AudioChange {
    if !same_audio(a, b, false) {
        AudioChange::Layout
    } else if !same_audio(a, b, true) {
        AudioChange::Settings
    } else {
        AudioChange::None
    }
}

/// Whether both projects play the same clips at the same times from the same files
/// (and, with `settings`, at the same levels with the same effects).
fn same_audio(a: &Project, b: &Project, settings: bool) -> bool {
    if a.media != b.media
        && a.timeline
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .any(|clip| matches!(clip.source, ClipSource::Group(_)))
    {
        // A group's source contains IDs, not the resolved paths held by its child
        // mixer. Relinking nested media must rebuild those readers too.
        return false;
    }
    if a.timeline.tracks.len() != b.timeline.tracks.len() {
        return false;
    }
    fn audible(track: &ct_model::Track) -> Vec<&Clip> {
        track
            .clips
            .iter()
            .filter(|c| c.source.has_audio() || crate::click_audio::has_click_audio(c))
            .collect()
    }
    let path = |p: &Project, clip: &Clip| {
        clip.source.media_id().and_then(|m| p.media(m)).map(|m| {
            (
                m.path.clone(),
                crate::click_audio::has_click_audio(clip)
                    .then(|| p.cursor_path(clip).map(std::path::Path::to_path_buf)),
            )
        })
    };
    a.timeline
        .tracks
        .iter()
        .zip(&b.timeline.tracks)
        .all(|(x, y)| {
            let (cx, cy) = (audible(x), audible(y));
            x.id == y.id
                && x.muted == y.muted
                && (!settings || (x.volume == y.volume && x.ducking == y.ducking))
                && cx.len() == cy.len()
                && cx.iter().zip(&cy).all(|(p, q)| {
                    p.id == q.id
                        && p.start == q.start
                        && p.duration == q.duration
                        && p.source == q.source
                        && p.source_in == q.source_in
                        && p.speed == q.speed
                        && (!matches!(p.source, ClipSource::Group(_))
                            || p.audio.effects == q.audio.effects)
                        && (!settings || p.audio == q.audio)
                        && (!settings || p.cursor.click_sound == q.cursor.click_sound)
                        && path(a, p) == path(b, q)
                })
        })
}

/// Mixer thread: renders ahead of playback into `sink` until told to quit.
///
/// While the output is paused, the buffered audio is what Play starts with. It is
/// mixed again whenever it would sound different: after an edit, and when a leveling
/// measurement it was mixed without arrives.
pub fn run(project: Arc<Project>, position: Time, sink: AudioSink, commands: Receiver<MixerCmd>) {
    run_with_analysis(
        project,
        position,
        sink,
        commands,
        AudioAnalysis::shared().clone(),
    );
}

pub(crate) fn run_with_analysis(
    project: Arc<Project>,
    mut position: Time,
    mut sink: AudioSink,
    commands: Receiver<MixerCmd>,
    analysis: AudioAnalysis,
) {
    let rate = sink.sample_rate();
    let mut mixer = OfflineMixer::for_playback(project, rate).with_analysis(analysis);
    let mut buffer = vec![0.0f32; CHUNK_FRAMES * 2];
    // When to ask for the measurements of the clips ahead next.
    let mut measure_at = position;
    let mut pending = VecDeque::new();
    loop {
        let room = sink.free_frames() >= CHUNK_FRAMES;
        let cmd = match pending.pop_front() {
            Some(cmd) => Some(cmd),
            None if room => commands.try_recv().ok(),
            None => match commands.recv_timeout(IDLE_WAIT) {
                Ok(cmd) => Some(cmd),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
        };
        match cmd {
            Some(MixerCmd::ReloadSources {
                project,
                at,
                analysis,
            }) => {
                // Mark queued samples stale before closing any native readers.
                sink.clear();
                mixer.reset();
                mixer.analysis = analysis;
                mixer.project = project;
                position = at;
                measure_at = position;
                continue;
            }
            Some(MixerCmd::Project(p, t)) => {
                match audio_change(mixer.project(), &p) {
                    AudioChange::None => mixer.project = p,
                    // While playing, heard once the buffered audio has played (at most
                    // half a second), but without a gap: smooth while a slider is
                    // dragged.
                    AudioChange::Settings if !sink.is_paused() => mixer.update_project(p),
                    // While paused (`t` is where Play starts) or after clips changed.
                    AudioChange::Settings | AudioChange::Layout => {
                        mixer.set_project(p);
                        position = t;
                        sink.clear();
                    }
                }
                measure_at = position;
                continue;
            }
            Some(MixerCmd::Seek(t)) => {
                position = t;
                mixer.reset();
                sink.clear();
                measure_at = position;
                continue;
            }
            Some(MixerCmd::Quit) => return,
            None => {}
        }
        // Where the audio not yet played starts.
        let unplayed = position - Time::from_samples(sink.buffered_frames() as i64, rate);
        if mixer.must_remix(unplayed, sink.is_paused()) {
            // Play would start with clips mixed before their leveling was measured.
            position = unplayed;
            mixer.reset();
            sink.clear();
            measure_at = position;
        }
        if position >= measure_at {
            mixer.request_measurements((position, position + MEASURE_AHEAD));
            measure_at = position + MEASURE_EVERY;
        }
        if !room {
            continue;
        }
        let requests = RenderCommands::new(
            &commands,
            &mut pending,
            mixer.project().clone(),
            sink.is_paused(),
        );
        render_to_sink(&mut mixer, &mut position, &mut sink, &mut buffer, || {
            requests.poll()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_index_rounding() {
        let rate = 48_000;
        assert_eq!(nearest_sample(Time::from_samples(10, rate), rate), 10);
        assert_eq!(first_sample_from(Time::from_samples(10, rate), rate), 10);
        // 29.97 fps frame 1 lies between samples 1601 and 1602.
        let t = ct_model::FrameRate::FPS_29_97.time_of_frame(1);
        assert_eq!(first_sample_from(t, rate), 1602);
        assert_eq!(nearest_sample(t, rate), 1602);
        assert_eq!(t.to_samples(rate), 1601);
        assert_eq!(first_sample_from(-t, rate), -1601);
    }

    #[test]
    fn edits_are_told_apart() {
        let mut a = Project::default();
        a.timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(1.0),
                    ClipSource::Color([0, 0, 0, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let mut b = a.clone();
        b.timeline.tracks[0].clips[0].transform.opacity.value = 0.5;
        assert_eq!(audio_change(&a, &b), AudioChange::None);
        b.timeline.tracks[0].volume = 0.5;
        assert_eq!(audio_change(&a, &b), AudioChange::Settings);
        let mut c = a.clone();
        c.timeline.tracks[0].ducking = Some(Default::default());
        assert_eq!(audio_change(&a, &c), AudioChange::Settings);
        c.timeline.tracks[0].muted = true;
        assert_eq!(audio_change(&a, &c), AudioChange::Layout);
        let mut d = a.clone();
        d.timeline.add_track(1);
        assert_eq!(audio_change(&a, &d), AudioChange::Layout);

        // An audio clip: its speed changes when and how long it plays, its pitch only
        // how it sounds.
        let a = leveled_clip(None);
        let mut b = a.clone();
        b.timeline.tracks[0].clips[0].speed = ct_model::Speed::from_factor(2.0);
        assert_eq!(audio_change(&a, &b), AudioChange::Layout);
        let mut c = a.clone();
        c.timeline.tracks[0].clips[0].audio.pitch = 2.0;
        assert_eq!(audio_change(&a, &c), AudioChange::Settings);
        let mut d = a.clone();
        d.timeline.tracks[0].clips[0].audio.keep_pitch = false;
        assert_eq!(audio_change(&a, &d), AudioChange::Settings);
    }

    /// Writes `seconds` of a 440 Hz stereo tone at 48 kHz as a 16-bit WAV file.
    fn write_tone(path: &std::path::Path, seconds: f64) {
        let rate = 48_000_u32;
        let frames = (seconds * rate as f64) as u32;
        let data = frames * 4;
        let mut bytes = Vec::with_capacity(44 + data as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 4).to_le_bytes());
        bytes.extend_from_slice(&4_u16.to_le_bytes());
        bytes.extend_from_slice(&16_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        for i in 0..frames {
            let phase = 2.0 * std::f64::consts::PI * 440.0 * i as f64 / rate as f64;
            let sample = (phase.sin() * 0.5 * i16::MAX as f64) as i16;
            bytes.extend_from_slice(&sample.to_le_bytes());
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        std::fs::write(path, bytes).unwrap();
    }

    /// A project with one 440 Hz tone clip of 1 s (from a 2 s file) on track 0.
    fn tone_clip(dir: &std::path::Path) -> Project {
        use ct_model::{MediaId, MediaInfo, MediaItem};
        let path = dir.join("tone.wav");
        write_tone(&path, 2.0);
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: MediaId(1),
            path: path.clone(),
            name: "tone.wav".into(),
            info: MediaInfo {
                duration: Time::from_seconds(2.0),
                container: "wav".into(),
                video: vec![],
                audio: vec![],
                file_size: 0,
                is_still_image: false,
            },
            cursor: None,
            provenance: None,
        });
        let clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(1.0),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: None,
                audio_stream: Some(0),
            },
            Time::ZERO,
            Some(Time::from_seconds(2.0)),
        );
        project.timeline.insert_clip(0, clip).unwrap();
        project
    }

    #[test]
    fn retimed_audio_plays() {
        use ct_model::Speed;
        let dir = std::env::temp_dir().join(format!("ct-mixer-speed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let project = tone_clip(&dir);
        let render = |change: &dyn Fn(&mut Clip)| {
            let mut p = project.clone();
            change(&mut p.timeline.tracks[0].clips[0]);
            let mut mixer = OfflineMixer::new(Arc::new(p), 48_000);
            let mut out = vec![0.0f32; 36_000 * 2];
            mixer.render(Time::ZERO, &mut out);
            out
        };
        let loudness =
            |out: &[f32]| (out.iter().map(|s| s * s).sum::<f32>() / out.len() as f32).sqrt();
        let plain = render(&|_| {});
        assert!(loudness(&plain) > 0.2, "the tone plays");
        // Tape-like pitch at normal speed changes nothing: still the plain path.
        assert_eq!(render(&|c| c.audio.keep_pitch = false), plain);
        // Faster, and at another pitch.
        let faster = render(&|c: &mut Clip| {
            c.speed = Speed::from_factor(2.0);
            c.duration = Time::from_seconds(0.5);
        });
        assert!(loudness(&faster[..24_000 * 2]) > 0.2);
        assert!(
            faster[24_000 * 2..].iter().all(|s| *s == 0.0),
            "ends at 0.5 s"
        );
        let higher = render(&|c| c.audio.pitch = 3.0);
        assert!(loudness(&higher) > 0.2);
        assert_ne!(higher, plain);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pitch_changes_keep_the_voices_and_their_files_open() {
        use ct_model::Speed;
        let dir = std::env::temp_dir().join(format!("ct-mixer-pitch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut project = tone_clip(&dir);
        project.timeline.add_track(1);
        let mut other = project.timeline.tracks[0].clips[0].clone();
        other.speed = Speed::from_factor(1.5);
        other.duration = Time::from_seconds(0.5);
        project.timeline.insert_clip(1, other).unwrap();
        let ids = [0, 1].map(|t| project.timeline.tracks[t].clips[0].id);
        let mut mixer = OfflineMixer::new(Arc::new(project.clone()), 48_000);
        let mut out = vec![0.0f32; 480 * 2];
        let mut at = 0;
        let mut play = |mixer: &mut OfflineMixer| {
            mixer.render(Time::from_samples(at, 48_000), &mut out);
            at += 480;
        };
        play(&mut mixer);
        assert_eq!(mixer.voices.len(), 2);
        let opened = SOURCES_OPENED.get();

        // A pitch dragged on the first clip, through no change at all (0 st), then
        // keeping the pitch or not on both: every voice plays on with its file open.
        let mut changed = project.clone();
        for semitones in [2.0, 2.1, -0.4, 0.0, 0.3, 7.0] {
            changed.timeline.tracks[0].clips[0].audio.pitch = semitones;
            mixer.update_project(Arc::new(changed.clone()));
            play(&mut mixer);
        }
        for keep_pitch in [false, true] {
            for track in 0..2 {
                changed.timeline.tracks[track].clips[0].audio.keep_pitch = keep_pitch;
                mixer.update_project(Arc::new(changed.clone()));
                play(&mut mixer);
            }
        }
        assert!(ids.iter().all(|id| mixer.voices.contains_key(id)));
        assert_eq!(SOURCES_OPENED.get(), opened, "no file was opened again");
        assert!(out.iter().any(|s| s.abs() > 0.1), "still playing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A project with one leveled audio clip of 10 s (its file is never read: the clip
    /// plays silence, which is all the bookkeeping needs).
    fn leveled_clip(noise_removal: Option<f32>) -> Project {
        use ct_model::audio::{Leveling, NoiseRemoval};
        use ct_model::{MediaId, MediaInfo, MediaItem};
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: MediaId(1),
            path: "missing-voice.wav".into(),
            name: "missing-voice.wav".into(),
            info: MediaInfo {
                duration: Time::from_seconds(10.0),
                container: "wav".into(),
                video: vec![],
                audio: vec![],
                file_size: 0,
                is_still_image: false,
            },
            cursor: None,
            provenance: None,
        });
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(10.0),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: None,
                audio_stream: Some(0),
            },
            Time::ZERO,
            Some(Time::from_seconds(10.0)),
        );
        clip.audio.effects.leveling = Some(Leveling { target_lufs: -16.0 });
        clip.audio.effects.noise_removal = noise_removal.map(|amount| NoiseRemoval { amount });
        project.timeline.insert_clip(0, clip).unwrap();
        project
    }

    fn analysis_key(project: &Project) -> AnalysisKey {
        AnalysisKey::of(project, &project.timeline.tracks[0].clips[0]).unwrap()
    }

    /// Renders like playback, in chunks of [`CHUNK_FRAMES`], from `from` until `to`
    /// (milliseconds).
    fn play(mixer: &mut OfflineMixer, from: i64, to: i64) {
        let rate = mixer.sample_rate();
        let mut buffer = vec![0.0f32; CHUNK_FRAMES * 2];
        let mut at = Time::from_millis(from).to_samples(rate);
        while at < Time::from_millis(to).to_samples(rate) {
            mixer.render(Time::from_samples(at, rate), &mut buffer);
            at += CHUNK_FRAMES as i64;
        }
    }

    #[test]
    fn only_unplayed_audio_waits_for_its_measurement() {
        // With noise removal the chain runs at 48 kHz: at 96 kHz the end of the glide
        // is converted to the output rate.
        for (rate, noise_removal) in [(48_000, None), (96_000, Some(0.5))] {
            let project = leveled_clip(noise_removal);
            let key = analysis_key(&project);
            let analysis = AudioAnalysis::new();
            analysis.hold(&key);
            let mut mixer =
                OfflineMixer::for_playback(Arc::new(project), rate).with_analysis(analysis.clone());
            play(&mut mixer, 0, 500);
            assert!(!mixer.must_remix(Time::ZERO, true), "still measuring");

            // Paused with the first half second buffered: it is mixed again. Playing,
            // it is not (it is heard soon anyway).
            analysis.finish(
                &key,
                Loudness {
                    integrated_lufs: Some(-30.0),
                    peak: 0.1,
                },
            );
            assert!(!mixer.must_remix(Time::ZERO, false), "{rate} Hz");
            assert!(mixer.must_remix(Time::ZERO, true), "{rate} Hz");

            // Playing on, the clip gets the gain at 0.505 s (the master limiter looks
            // 5 ms ahead) and glides to it over 50 ms after the audio its reader has
            // delivered already: it has the gain from about 0.56 s on.
            play(&mut mixer, 500, 1_000);
            assert!(
                mixer.must_remix(Time::from_millis(530), true),
                "{rate} Hz: the buffered audio from 0.53 s still glides to the new gain"
            );
            assert!(
                !mixer.must_remix(Time::from_millis(700), true),
                "{rate} Hz: the buffered audio from 0.7 s is leveled: pausing there keeps it"
            );
            assert!(
                mixer.provisional.is_empty(),
                "{rate} Hz: the played audio is forgotten"
            );
        }
    }

    #[test]
    fn measurements_dragged_past_while_playing_are_forgotten() {
        // Every noise removal amount is another measurement. Dragging the slider while
        // playing mixes the clip without each of them for a moment; once that audio has
        // played, the mixer no longer keeps track of them.
        let rate = 48_000;
        let analysis = AudioAnalysis::new();
        let first = leveled_clip(Some(0.05));
        analysis.hold(&analysis_key(&first));
        let mut mixer =
            OfflineMixer::for_playback(Arc::new(first), rate).with_analysis(analysis.clone());
        play(&mut mixer, 0, 100);
        let mut at = 100;
        for step in 2..=20 {
            let dragged = leveled_clip(Some(step as f32 * 0.05));
            analysis.hold(&analysis_key(&dragged));
            mixer.update_project(Arc::new(dragged));
            play(&mut mixer, at, at + 20);
            at += 20;
        }
        assert_eq!(mixer.provisional.len(), 20, "one per amount");
        // Played up to 0.3 s: the amounts mixed only before that are forgotten while
        // playback goes on (playback does this before every mixing step).
        assert!(!mixer.must_remix(Time::from_millis(300), false));
        assert!(mixer.provisional.len() < 20);
        assert!(!mixer.must_remix(Time::from_millis(at + 100), false));
        assert!(mixer.provisional.is_empty());
        assert!(!mixer.must_remix(Time::from_millis(at + 100), true));
    }

    #[test]
    fn group_measurements_use_the_background_queue_and_remix_paused_audio() {
        let mut project = leveled_clip(None);
        project.timeline.tracks[0].clips[0].audio.effects = Default::default();
        let id = project.timeline.tracks[0].clips[0].id;
        let group = project.timeline.group_clips(&[id]).unwrap();
        let at = project.timeline.find(group).unwrap();
        project.timeline.tracks[at.track].clips[at.index]
            .audio
            .effects
            .leveling = Some(ct_model::audio::Leveling { target_lufs: -16.0 });
        let key = AnalysisKey::of(&project, project.timeline.clip(group).unwrap())
            .expect("groups use the same asynchronous analysis queue as media");
        let analysis = AudioAnalysis::new();
        analysis.hold(&key);
        let mut mixer =
            OfflineMixer::for_playback(Arc::new(project), 48_000).with_analysis(analysis.clone());
        play(&mut mixer, 0, 500);
        assert!(mixer.voices[&group].voice.pending);
        assert!(!mixer.must_remix(Time::ZERO, true));
        analysis.finish(
            &key,
            Loudness {
                integrated_lufs: Some(-30.0),
                peak: 0.1,
            },
        );
        assert!(mixer.must_remix(Time::ZERO, true));
        play(&mut mixer, 500, 1_000);
        assert!(!mixer.voices[&group].voice.pending);
        assert!(!mixer.must_remix(Time::from_millis(900), true));
    }

    #[test]
    fn nested_child_measurement_arrival_remixes_the_root_buffer() {
        let mut project = leveled_clip(None);
        let child_key = analysis_key(&project);
        let id = project.timeline.tracks[0].clips[0].id;
        let group = project.timeline.group_clips(&[id]).unwrap();
        let analysis = AudioAnalysis::new();
        analysis.hold(&child_key);
        let mut mixer =
            OfflineMixer::for_playback(Arc::new(project), 48_000).with_analysis(analysis.clone());
        play(&mut mixer, 0, 500);
        assert!(
            mixer.voices[&group]
                .voice
                .reader
                .group
                .as_ref()
                .unwrap()
                .voices[&id]
                .voice
                .pending
        );
        assert!(!mixer.must_remix(Time::ZERO, true));
        analysis.finish(
            &child_key,
            Loudness {
                integrated_lufs: Some(-30.0),
                peak: 0.1,
            },
        );
        assert!(mixer.must_remix(Time::ZERO, true));
        play(&mut mixer, 500, 1_000);
        assert!(!mixer.must_remix(Time::from_millis(900), true));
    }
}

/// Publishes one complete mixing step to the playback sink.
fn render_to_sink(
    mixer: &mut OfflineMixer,
    position: &mut Time,
    sink: &mut AudioSink,
    buffer: &mut [f32],
    interrupted: impl Fn() -> bool,
) -> bool {
    // A disruptive command can be observed inside native decoding. Mark old
    // output discarded before render_interruptible resets/closes its readers.
    // The callback is synchronous, never retained or invoked with a sink borrow.
    let sink = std::cell::RefCell::new(sink);
    let requested = || {
        let interrupted = interrupted();
        if interrupted {
            sink.borrow_mut().clear();
        }
        interrupted
    };
    if mixer
        .render_interruptible(*position, buffer, requested)
        .is_err()
    {
        return false;
    }
    if requested() {
        buffer.fill(0.0);
        mixer.reset();
        return false;
    }
    sink.into_inner().push(buffer);
    *position += Time::from_samples((buffer.len() / 2) as i64, mixer.sample_rate());
    true
}

#[cfg(test)]
#[path = "mixer/interrupt_tests.rs"]
mod interrupt_tests;

#[cfg(test)]
#[path = "mixer/command_tests.rs"]
mod command_tests;

#[cfg(test)]
#[path = "mixer/reload_command_tests.rs"]
mod reload_command_tests;

#[cfg(test)]
#[path = "mixer/channel_eq_tests.rs"]
mod channel_eq_tests;
