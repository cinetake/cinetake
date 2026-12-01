//! Opt-in, sequential post-master audio observation with sticky source health.
//! Ordinary playback/export retain the tolerant mixer and decoder policy.
use super::*;
use ct_model::{MediaId, time::TICKS_PER_SECOND};
use std::sync::Mutex;

mod analysis;
mod domain;

const RATE: u32 = 48_000;
const MAX_DECODED_FRAMES: u64 = 16 * 600 * RATE as u64;
const MAX_GROUP_FRAMES: u64 = 16 * 600 * RATE as u64;
/// Conservative numeric domain for this observer, never a sample clamp.
const MAX_SAMPLE: f32 = 16.0;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CheckedMixError {
    #[error("checked mix output must contain complete stereo frames")]
    InvalidBuffer,
    #[error("checked mix requests must be contiguous from frame zero")]
    NonContiguous,
    #[error("checked mix sample position exceeds its time range")]
    PositionOverflow,
    #[error("unsupported checked mix: {0}")]
    Unsupported(&'static str),
    #[error("invalid checked mix project: {0}")]
    InvalidProject(String),
    #[error("checked mix refers to missing media {0:?}")]
    MissingMedia(MediaId),
    #[error("checked mix media {media:?} has no unique global audio stream {stream}")]
    MissingStream { media: MediaId, stream: usize },
    #[error("checked mix source failed: {0}")]
    Source(String),
    #[error("checked mix required source window contains no PCM frame")]
    EmptySourceWindow,
    #[error("checked mix received malformed stereo source data")]
    MalformedSource,
    #[error("checked mix found non-finite samples in {0}")]
    NonFinite(&'static str),
    #[error("checked mix exceeds the conservative numeric range in {0}")]
    NumericRange(&'static str),
    #[error("checked mix exceeded its shared native decoded-frame budget")]
    DecodeLimit,
    #[error("checked mix exceeded its shared synthetic group-prepass frame budget")]
    GroupMixLimit,
    #[error("checked mix render was interrupted")]
    Interrupted,
}

impl CheckedMixError {
    pub fn is_unsupported(&self) -> bool {
        matches!(self, Self::Unsupported(_))
    }
}

#[derive(Default)]
struct State {
    failure: Option<CheckedMixError>,
    decoded: u64,
    measurements: HashMap<AnalysisKey, Loudness>,
    groups: HashMap<Vec<ClipId>, Loudness>,
    group_frames: u64,
}

/// The root and every nested reader share one first-failure/budget collector.
#[derive(Clone, Default)]
pub(super) struct Health(Arc<Mutex<State>>);

impl Health {
    pub(super) fn fail_group(&self, error: CheckedMixError) {
        self.fail(error);
    }

    pub(super) fn group_mixed(&self, frames: usize) -> Result<(), CheckedMixError> {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let total = u64::try_from(frames)
            .ok()
            .and_then(|n| state.group_frames.checked_add(n));
        match total {
            Some(total) if total <= MAX_GROUP_FRAMES => {
                state.group_frames = total;
                Ok(())
            }
            _ => Err(CheckedMixError::GroupMixLimit),
        }
    }
    pub(super) fn fail_immutable_update(&self) {
        self.fail(CheckedMixError::Unsupported(
            "checked project replacement requires a new job",
        ));
    }
    fn fail(&self, error: CheckedMixError) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .failure
            .get_or_insert(error);
    }

    fn failure(&self) -> Option<CheckedMixError> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .failure
            .clone()
    }

    pub(super) fn samples(
        &self,
        samples: &[f32],
        stage: &'static str,
        control: &RenderControl<'_>,
    ) -> bool {
        let error = if samples.iter().any(|sample| !sample.is_finite()) {
            Some(CheckedMixError::NonFinite(stage))
        } else if samples.iter().any(|sample| sample.abs() > MAX_SAMPLE) {
            Some(CheckedMixError::NumericRange(stage))
        } else {
            None
        };
        if let Some(error) = error {
            self.fail(error);
            control.cancel();
            false
        } else {
            true
        }
    }

    fn decoded(&self, frames: usize) -> Result<(), CheckedMixError> {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let total = u64::try_from(frames)
            .ok()
            .and_then(|n| state.decoded.checked_add(n));
        match total {
            Some(total) if total <= MAX_DECODED_FRAMES => {
                state.decoded = total;
                Ok(())
            }
            _ => Err(CheckedMixError::DecodeLimit),
        }
    }
}

/// Immutable 48 kHz stereo observation, contiguous from output frame zero.
///
/// Uses the normal post-master mixer, with strict origin-based native readers.
/// Source failures/cancellation clear provisional output and poison the instance;
/// create a new instance to retry. Invalid request preflights preserve history and
/// output. Observing a window is not a whole-source EOF/completeness claim.
pub struct CheckedMixer {
    mixer: OfflineMixer,
    health: Health,
    next: u64,
    analysis_keys: Vec<analysis::Task>,
    prepared: bool,
    click_sources: Vec<crate::silence_analysis::composition::SourceFile>,
}

impl CheckedMixer {
    pub fn new(project: Arc<Project>) -> Result<Self, CheckedMixError> {
        if project.settings.frame_rate.num == 0 || project.settings.frame_rate.den == 0 {
            return Err(CheckedMixError::InvalidProject(
                "invalid frame-rate clock".into(),
            ));
        }
        // Click-clock/source preflight precedes the ordinary helper path when
        // that optional feedback is configured; no-click admission is unchanged.
        crate::click_audio::checked::validate(&project)?;
        project
            .timeline
            .validate()
            .map_err(CheckedMixError::InvalidProject)?;
        domain::validate(&project, &project.timeline)?;
        let analysis_keys = analysis::keys(&project)?;
        let health = Health::default();
        let mut mixer = OfflineMixer::new(project, RATE);
        mixer.health = Some(health.clone());
        Ok(Self {
            mixer,
            health,
            next: 0,
            analysis_keys,
            prepared: false,
            click_sources: Vec::new(),
        })
    }

    pub fn position(&self) -> u64 {
        self.next
    }

    pub fn render_interruptible(
        &mut self,
        start_frame: u64,
        out: &mut [f32],
        interrupted: impl Fn() -> bool,
    ) -> Result<(), CheckedMixError> {
        if let Some(error) = self.health.failure() {
            out.fill(0.0);
            return Err(error);
        }
        if !out.len().is_multiple_of(2) {
            return Err(CheckedMixError::InvalidBuffer);
        }
        if start_frame != self.next {
            return Err(CheckedMixError::NonContiguous);
        }
        let frames = u64::try_from(out.len() / 2).map_err(|_| CheckedMixError::PositionOverflow)?;
        let end = start_frame
            .checked_add(frames)
            .ok_or(CheckedMixError::PositionOverflow)?;
        let lead = self.mixer.master.latency() as u64;
        let through = end
            .checked_add(lead)
            .ok_or(CheckedMixError::PositionOverflow)?;
        if through > i64::MAX as u64
            || i128::from(through) * i128::from(TICKS_PER_SECOND)
                > i128::from(i64::MAX) * i128::from(RATE)
        {
            return Err(CheckedMixError::PositionOverflow);
        }
        if frames == 0 {
            return Ok(());
        }
        let health = self.health.clone();
        let requested = || interrupted() || health.failure().is_some();
        let control = RenderControl::new(&requested);
        if !self.prepared {
            match self
                .mixer
                .click_audio
                .prepare_checked(&self.mixer.project, &control)
            {
                Ok(sources) => self.click_sources = sources,
                Err(error) => {
                    health.fail(error);
                    control.cancel();
                }
            }
            for key in &self.analysis_keys {
                if control.poll() {
                    break;
                }
                if let Err(error) = analysis::measure(key, &health, &control) {
                    health.fail(error);
                    control.cancel();
                    break;
                }
            }
            self.prepared = !control.poll();
        }
        for source in &self.click_sources {
            if control.poll() {
                break;
            }
            if !source.current() {
                health.fail(CheckedMixError::Source(
                    "cursor log changed after preparation".into(),
                ));
                control.cancel();
            }
        }
        if !control.poll() {
            self.mixer.render_controlled(
                Time::from_samples(start_frame as i64, RATE),
                out,
                &control,
            );
        }
        // Frozen events are job-private, while the declared source identity must
        // still hold on both sides of an accepted render and at app publication.
        for source in &self.click_sources {
            if control.poll() {
                break;
            }
            if !source.current() {
                health.fail(CheckedMixError::Source(
                    "cursor log changed during render".into(),
                ));
                control.cancel();
            }
        }
        if control.poll() || self.health.failure().is_some() {
            self.health.fail(CheckedMixError::Interrupted);
            out.fill(0.0);
            self.mixer.reset();
            self.mixer.clip_buffer.fill(0.0);
            self.mixer.track_buffer.fill(0.0);
            self.mixer.key_buffer.fill(0.0);
            self.mixer.lead_buffer.fill(0.0);
            for (_, buffer) in &mut self.mixer.ducked {
                buffer.fill(0.0);
            }
            return Err(self.health.failure().expect("latched render failure"));
        }
        self.next = end;
        Ok(())
    }
}

impl SourceReader {
    fn open_checked(
        path: &Path,
        stream: usize,
        rate: u32,
        required: (i64, i64),
        health: Health,
    ) -> Self {
        #[cfg(test)]
        SOURCES_OPENED.set(SOURCES_OPENED.get() + 1);
        // This policy deliberately has no seek path: discarded prefix PCM must
        // pass the same health checks as the window that reaches the mixer.
        let decoder = AudioDecoder::open_with_policy(
            path,
            Some(stream),
            rate,
            ENGINE_CHANNELS,
            ct_media::AudioDecodePolicy::RequireContinuousTiming,
        )
        .map_err(|error| {
            health.fail(CheckedMixError::Source(format!(
                "{} (global {stream}): {error}",
                path.display()
            )))
        })
        .ok();
        Self {
            group: None,
            decoder,
            rate,
            buffer: SourceBuffer::default(),
            health: Some(health),
            required: Some(required),
        }
    }

    pub(super) fn read_checked(
        &mut self,
        start: i64,
        out: &mut [f32],
        control: &RenderControl<'_>,
        health: &Health,
    ) {
        let result = self
            .buffer
            .read_checked(start, out, self.rate, control, || {
                let decoder = self
                    .decoder
                    .as_mut()
                    .ok_or_else(|| CheckedMixError::Source("reader did not open".into()))?;
                let chunk = decoder
                    .next_chunk_interruptible(|| control.poll())
                    .map_err(|error| match error {
                        ct_media::MediaError::Cancelled => CheckedMixError::Interrupted,
                        error => CheckedMixError::Source(error.to_string()),
                    })?;
                if let Some(chunk) = &chunk {
                    if chunk.samples.is_empty() || !chunk.samples.len().is_multiple_of(2) {
                        return Err(CheckedMixError::MalformedSource);
                    }
                    if !health.samples(&chunk.samples, "decoded source", control) {
                        return Err(health.failure().expect("latched samples"));
                    }
                    health.decoded(chunk.samples.len() / 2)?;
                }
                Ok(chunk)
            });
        let result = result.and_then(|copied| {
            let end = start
                .checked_add((out.len() / 2) as i64)
                .ok_or(CheckedMixError::PositionOverflow)?;
            if copied == 0 && self.required.is_some_and(|(lo, hi)| start < hi && lo < end) {
                return Err(CheckedMixError::EmptySourceWindow);
            }
            Ok(())
        });
        if let Err(error) = result {
            health.fail(error);
            out.fill(0.0);
            control.cancel();
        }
    }
}

impl OfflineMixer {
    pub(super) fn open_checked_voice(
        &self,
        project: &Project,
        clip: &Clip,
        layout: &Layout,
        at: i64,
        health: Health,
    ) -> Option<TimedVoice> {
        if let ClipSource::Group(group) = &clip.source {
            let child = Arc::new(crate::nested::child_project(project, group));
            let mut scope = self.checked_scope.clone();
            scope.push(clip.id);
            let loudness = if EffectChain::needs_analysis(&clip.audio.effects) {
                Some(health.loudness(project, clip, &self.checked_scope)?)
            } else {
                None
            };
            let gain_db = loudness.map(|l| l.gain_db(&clip.audio.effects));
            let mut timed = TimedVoice::from_reader(clip, layout.timing, self.rate, at, |first| {
                ClipVoice::from_reader(&clip.audio, self.rate, first, gain_db, |rate, _| {
                    let mut mixer = OfflineMixer::new(child, rate);
                    mixer.health = Some(health.clone());
                    mixer.checked_scope = scope;
                    mixer.checked_prepass = self.checked_prepass;
                    SourceReader {
                        group: Some(Box::new(mixer)),
                        decoder: None,
                        rate,
                        buffer: SourceBuffer::default(),
                        health: Some(health),
                        required: None,
                    }
                })
            });
            timed.voice.loudness = loudness;
            timed.voice.pending = false;
            timed.voice.key = None;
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
        let Some(item) = project.media(media) else {
            health.fail(CheckedMixError::MissingMedia(media));
            return None;
        };
        let loudness = if EffectChain::needs_analysis(&clip.audio.effects) {
            Some(health.loudness(project, clip, &self.checked_scope)?)
        } else {
            None
        };
        let gain_db = loudness.map(|l| l.gain_db(&clip.audio.effects));
        let mut timed = TimedVoice::from_reader(clip, layout.timing, self.rate, at, |first| {
            ClipVoice::from_reader(&clip.audio, self.rate, first, gain_db, |rate, _| {
                SourceReader::open_checked(
                    &item.path,
                    stream,
                    rate,
                    (
                        first_sample_from(clip.source_in, rate),
                        first_sample_from(clip.source_out(), rate),
                    ),
                    health,
                )
            })
        });
        timed.voice.loudness = loudness;
        // Checked gains are prepared synchronously; no tolerant pending lookup.
        timed.voice.pending = false;
        timed.voice.key = None;
        Some(timed)
    }
}

#[cfg(test)]
mod tests;
