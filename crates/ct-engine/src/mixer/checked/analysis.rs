//! Job-private exact keys, strict origin reads and fallible loudness measurement.
use super::*;
use crate::audio_analysis::{MIN_LEVELED, Measurement, Shaping, surroundings, with_surroundings};
use std::collections::HashSet;

const MAX_KEYS: usize = 512;

pub(super) fn key(project: &Project, clip: &Clip) -> Result<Option<AnalysisKey>, CheckedMixError> {
    if !EffectChain::needs_analysis(&clip.audio.effects) {
        return Ok(None);
    }
    let ClipSource::Media {
        media,
        audio_stream: Some(stream),
        ..
    } = clip.source
    else {
        return Err(CheckedMixError::Unsupported(
            "group-wrapper loudness measurement",
        ));
    };
    let item = project
        .media(media)
        .ok_or(CheckedMixError::MissingMedia(media))?;
    let end = i128::from(clip.source_in.ticks())
        + i128::from(clip.duration.ticks()) * i128::from(clip.speed.ppm()) / 1_000_000;
    let end = Time(i64::try_from(end).map_err(|_| CheckedMixError::PositionOverflow)?);
    if clip.source_in < Time::ZERO || end <= clip.source_in {
        return Err(CheckedMixError::Unsupported(
            "invalid measurement source range",
        ));
    }
    Ok(Some(AnalysisKey {
        group: None,
        path: item.path.clone(),
        stream,
        range: (clip.source_in, end),
        noise_removal: clip
            .audio
            .effects
            .noise_removal
            .filter(|n| n.amount > 0.0)
            .map(|n| n.amount.to_bits()),
        shaping: Shaping::of(&clip.audio),
        // Exact private cache: no frame-grid/snap arithmetic or approximate reuse.
        snap: Time::ZERO,
    }))
}

pub(super) enum Task {
    Media(AnalysisKey),
    Group(GroupTask),
}

pub(super) struct GroupTask {
    pub(super) path: Vec<ClipId>,
    pub(super) project: Arc<Project>,
    pub(super) range: (Time, Time),
    pub(super) noise: Option<u32>,
    pub(super) shaping: Shaping,
}

pub(super) fn keys(project: &Project) -> Result<Vec<Task>, CheckedMixError> {
    fn collect(
        project: &Project,
        timeline: &ct_model::Timeline,
        scope: &[ClipId],
        seen: &mut HashSet<AnalysisKey>,
        out: &mut Vec<Task>,
    ) -> Result<(), CheckedMixError> {
        for track in timeline.tracks.iter().filter(|t| !t.muted) {
            for clip in track.clips.iter().filter(|c| !c.is_still()) {
                if let ClipSource::Group(group) = &clip.source {
                    let mut path = scope.to_vec();
                    path.push(clip.id);
                    // Dependencies complete before this wrapper's cold raw prepass.
                    collect(project, &group.timeline, &path, seen, out)?;
                    if clip.source.has_audio() && EffectChain::needs_analysis(&clip.audio.effects) {
                        if out.len() == MAX_KEYS {
                            return Err(CheckedMixError::Unsupported(
                                "checked measurement key limit",
                            ));
                        }
                        let end = i128::from(clip.source_in.ticks())
                            + i128::from(clip.duration.ticks()) * i128::from(clip.speed.ppm())
                                / 1_000_000;
                        let end = Time(
                            i64::try_from(end).map_err(|_| CheckedMixError::PositionOverflow)?,
                        );
                        if clip.source_in < Time::ZERO || end <= clip.source_in {
                            return Err(CheckedMixError::Unsupported(
                                "invalid measurement source range",
                            ));
                        }
                        out.push(Task::Group(GroupTask {
                            path,
                            project: Arc::new(crate::nested::child_project(project, group)),
                            range: (clip.source_in, end),
                            noise: clip
                                .audio
                                .effects
                                .noise_removal
                                .filter(|n| n.amount > 0.0)
                                .map(|n| n.amount.to_bits()),
                            shaping: Shaping::of(&clip.audio),
                        }));
                    }
                } else if clip.source.has_audio()
                    && let Some(key) = key(project, clip)?
                    && seen.insert(key.clone())
                {
                    if out.len() == MAX_KEYS {
                        return Err(CheckedMixError::Unsupported(
                            "checked measurement key limit",
                        ));
                    }
                    out.push(Task::Media(key));
                }
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    collect(
        project,
        &project.timeline,
        &[],
        &mut HashSet::new(),
        &mut out,
    )?;
    Ok(out)
}

pub(super) fn measure(
    task: &Task,
    health: &Health,
    control: &RenderControl<'_>,
) -> Result<(), CheckedMixError> {
    match task {
        Task::Media(key) => measure_media(key, health, control),
        Task::Group(task) => measure_group(task, health, control),
    }
}

fn measure_group(
    task: &GroupTask,
    health: &Health,
    control: &RenderControl<'_>,
) -> Result<(), CheckedMixError> {
    if health
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .groups
        .contains_key(&task.path)
    {
        return Ok(());
    }
    let observe = &mut |samples: &[f32]| {
        if control.poll() {
            return Err(health.failure().unwrap_or(CheckedMixError::Interrupted));
        }
        if health.samples(samples, "group loudness measurement", control) {
            Ok(())
        } else {
            Err(health.failure().expect("latched group measurement samples"))
        }
    };
    observe(&[])?;
    let own = measure_group_range(task, task.range, health, control, observe)?;
    // A range too short for a loudness of its own takes that of the mix around it,
    // as the ordinary measurement does.
    let media_end = Some(task.project.timeline.end());
    let loudness = with_surroundings(own, task.range, media_end, |range| {
        measure_group_range(task, range, health, control, observe).map(Some)
    })?;
    let mut state = health.0.lock().unwrap_or_else(|e| e.into_inner());
    if state.measurements.len() + state.groups.len() >= MAX_KEYS {
        return Err(CheckedMixError::Unsupported(
            "checked measurement key limit",
        ));
    }
    state.groups.insert(task.path.clone(), loudness);
    Ok(())
}

/// Mixes `range` of a group's timeline as its measurement hears it and measures it.
fn measure_group_range(
    task: &GroupTask,
    range: (Time, Time),
    health: &Health,
    control: &RenderControl<'_>,
    observe: &mut impl FnMut(&[f32]) -> Result<(), CheckedMixError>,
) -> Result<Loudness, CheckedMixError> {
    let mut mixer = OfflineMixer::new(task.project.clone(), RATE);
    mixer.health = Some(health.clone());
    mixer.checked_scope = task.path.clone();
    mixer.checked_prepass = true;
    let mut meter = Measurement::new_checked(task.noise.map(f32::from_bits), task.shaping)?;
    // This intentionally matches group_audio::measure: cold, source-window floor
    // clock, raw pre-master mix. Warming from zero would change ducking/effects.
    let mut position = range.0.to_samples(RATE);
    let end = range.1.to_samples(RATE);
    let mut buffer = vec![0.0; EffectChain::BLOCK * 2];
    while position < end {
        observe(&[])?;
        let count = (end - position).min(EffectChain::BLOCK as i64) as usize;
        mixer.mix_controlled(position, &mut buffer[..count * 2], control);
        observe(&buffer[..count * 2])?;
        meter.add_checked(&buffer[..count * 2], observe)?;
        position += count as i64;
    }
    meter.finish_checked(observe)
}

fn measure_media(
    key: &AnalysisKey,
    health: &Health,
    control: &RenderControl<'_>,
) -> Result<(), CheckedMixError> {
    if health
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .measurements
        .contains_key(key)
    {
        return Ok(());
    }
    let observe = &mut |samples: &[f32]| {
        if control.poll() {
            return Err(CheckedMixError::Interrupted);
        }
        if health.samples(samples, "loudness measurement", control) {
            Ok(())
        } else {
            Err(health.failure().expect("latched measurement samples"))
        }
    };
    observe(&[])?;
    let mut decoder = AudioDecoder::open_with_policy(
        &key.path,
        Some(key.stream),
        RATE,
        ENGINE_CHANNELS,
        ct_media::AudioDecodePolicy::RequireContinuousTiming,
    )
    .map_err(|e| CheckedMixError::Source(e.to_string()))?;
    // The range and, for one too short for a loudness of its own, the stretches
    // around it whose loudness it then takes (as the ordinary measurement does),
    // measured in one pass of the decoder.
    let (start, end) = key.range;
    let mut ranges = vec![key.range];
    if end - start < MIN_LEVELED {
        ranges.extend(surroundings(key.range, None));
    }
    let mut windows = ranges
        .into_iter()
        .map(|range| Window::new(range, key.noise_removal.map(f32::from_bits), key.shaping))
        .collect::<Result<Vec<_>, _>>()?;
    while let Some(chunk) = decoder
        .next_chunk_interruptible(|| control.poll())
        .map_err(|e| match e {
            ct_media::MediaError::Cancelled => CheckedMixError::Interrupted,
            e => CheckedMixError::Source(e.to_string()),
        })?
    {
        if chunk.samples.is_empty() || !chunk.samples.len().is_multiple_of(2) {
            return Err(CheckedMixError::MalformedSource);
        }
        // Validate/count the complete chunk before discarding the prefix or tail.
        observe(&chunk.samples)?;
        health.decoded(chunk.samples.len() / 2)?;
        for window in windows.iter_mut().filter(|window| !window.done) {
            window.add(&chunk.samples, chunk.pts, observe)?;
        }
        if windows.iter().all(|window| window.done) {
            break;
        }
    }
    let mut windows = windows.into_iter();
    let own = windows.next().expect("the range's own window");
    if own.accepted == 0 {
        return Err(CheckedMixError::EmptySourceWindow);
    }
    let own = own.meter.finish_checked(observe)?;
    let loudness = with_surroundings(own, key.range, None, |range| {
        windows
            .find(|window| window.range == range)
            .map(|window| window.meter.finish_checked(observe))
            .transpose()
    })?;
    let mut state = health.0.lock().unwrap_or_else(|e| e.into_inner());
    if state.measurements.len() + state.groups.len() >= MAX_KEYS {
        return Err(CheckedMixError::Unsupported(
            "checked measurement key limit",
        ));
    }
    state.measurements.insert(key.clone(), loudness);
    Ok(())
}

/// A source range measured from the chunks of one decoder pass.
struct Window {
    range: (Time, Time),
    meter: Measurement,
    /// Frames measured.
    accepted: usize,
    /// Whether the decoder has passed the end of the range.
    done: bool,
}

impl Window {
    fn new(
        range: (Time, Time),
        noise: Option<f32>,
        shaping: Shaping,
    ) -> Result<Self, CheckedMixError> {
        Ok(Self {
            range,
            meter: Measurement::new_checked(noise, shaping)?,
            accepted: 0,
            done: false,
        })
    }

    /// Measures what lies in the range of a validated chunk starting at `pts`.
    fn add(
        &mut self,
        samples: &[f32],
        pts: Time,
        observe: &mut impl FnMut(&[f32]) -> Result<(), CheckedMixError>,
    ) -> Result<(), CheckedMixError> {
        let (start, end) = self.range;
        let (mut samples, mut pts) = (samples, pts);
        if pts < start {
            // Match AudioChunk::trim_before's floor membership and assigned PTS,
            // with wide arithmetic even for a corrupt/extreme native timestamp.
            let skip = (i128::from(start.ticks()) - i128::from(pts.ticks())) * i128::from(RATE)
                / i128::from(TICKS_PER_SECOND);
            if skip >= (samples.len() / 2) as i128 {
                return Ok(());
            }
            let skip = usize::try_from(skip).map_err(|_| CheckedMixError::PositionOverflow)?;
            samples = &samples[skip * 2..];
            pts = start;
        }
        if pts >= end {
            self.done = true;
            return Ok(());
        }
        let frames = (i128::from(end.ticks()) - i128::from(pts.ticks())) * i128::from(RATE)
            / i128::from(TICKS_PER_SECOND);
        let frames = usize::try_from(frames).map_err(|_| CheckedMixError::PositionOverflow)?;
        let count = samples.len().min(frames * usize::from(ENGINE_CHANNELS));
        self.meter.add_checked(&samples[..count], observe)?;
        self.accepted = self
            .accepted
            .checked_add(count / 2)
            .ok_or(CheckedMixError::PositionOverflow)?;
        if count < samples.len() {
            self.done = true;
        }
        Ok(())
    }
}

impl Health {
    pub(in crate::mixer) fn loudness(
        &self,
        project: &Project,
        clip: &Clip,
        scope: &[ClipId],
    ) -> Option<Loudness> {
        if matches!(clip.source, ClipSource::Group(_)) {
            let mut path = scope.to_vec();
            path.push(clip.id);
            let value = self
                .0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .groups
                .get(&path)
                .copied();
            if value.is_none() {
                self.fail(CheckedMixError::Source(
                    "missing scoped group loudness measurement".into(),
                ));
            }
            return value;
        }
        let result = key(project, clip).and_then(|key| {
            let key = key.ok_or(CheckedMixError::Unsupported(
                "missing checked measurement key",
            ))?;
            self.0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .measurements
                .get(&key)
                .copied()
                .ok_or_else(|| {
                    CheckedMixError::Source("missing job-private loudness measurement".into())
                })
        });
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                self.fail(error);
                None
            }
        }
    }
}
