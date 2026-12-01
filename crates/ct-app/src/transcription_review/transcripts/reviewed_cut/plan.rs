//! Pure admission for an explicitly supplied root-timeline ripple cut.
//! Word points and segment endpoints never choose either boundary here.
use std::collections::{HashMap, HashSet};
use std::ops::Range;

use ct_model::timeline::MIN_CLIP_DURATION;
use ct_model::transcript::SourceTranscript;
use ct_model::{Animatable, Clip, ClipId, ClipSource, EditError, Project, Time, Timeline};

pub(crate) const MAX_WINDOW: Time = Time::from_millis(10_000);
pub(crate) const DEFAULT_CONTEXT: Time = Time::from_millis(250);
const MAX_CONTEXT: Time = Time::from_millis(1_000);
const PPM: i128 = 1_000_000;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Plan {
    pub range: Range<Time>,
    pub source_range: Range<Time>,
    pub clip_bounds: Range<Time>,
    /// Isolated preview only. Apply must revalidate and call delete_range afresh.
    pub after: Timeline,
    /// Original clips changed or removed, counted once; split tails are not extras.
    pub affected_clips: usize,
    pub affected_tracks: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Error {
    InvalidRecord,
    SourceMismatch,
    UnsupportedClip,
    InvalidRange,
    RangeTooLong,
    OutsideClip,
    OutsideAnalysis,
    Locked,
    ShortFragment,
    InvalidTimeline,
    TimeOverflow,
    Model(EditError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::InvalidRecord => "stored transcript changed or is invalid",
            Self::SourceMismatch => "saved media or global audio stream no longer matches",
            Self::UnsupportedClip => "cut requires an ordinary root media occurrence",
            Self::InvalidRange => "cut or audition context is invalid",
            Self::RangeTooLong => "cut or audition exceeds ten seconds",
            Self::OutsideClip => "cut is outside the selected clip",
            Self::OutsideAnalysis => "cut is outside the retained source analysis",
            Self::Locked => "cut would affect a locked track or linked partner",
            Self::ShortFragment => "cut would discard a surviving fragment below one millisecond",
            Self::InvalidTimeline => "timeline cannot safely preserve this cut",
            Self::TimeOverflow => "cut exceeds the supported integer clock",
            Self::Model(error) => return std::fmt::Display::fmt(error, f),
        };
        f.write_str(text)
    }
}
impl std::error::Error for Error {}

impl Plan {
    /// Context is bounded by this occurrence, never used to pad or alter the cut.
    pub fn audition_window(&self, context: Time) -> Result<Range<Time>, Error> {
        if !(Time::ZERO..=MAX_CONTEXT).contains(&context) {
            return Err(Error::InvalidRange);
        }
        let from = (wide(self.range.start) - wide(context)).max(wide(self.clip_bounds.start));
        let to = (wide(self.range.end) + wide(context)).min(wide(self.clip_bounds.end));
        if to - from > wide(MAX_WINDOW) {
            return Err(Error::RangeTooLong);
        }
        Ok(time(from)?..time(to)?)
    }
}

/// The caller separately owns explicit manual confirmation, source-file hash
/// verification, root editor scope and worker retirement. This function performs
/// no I/O and cannot confer any authority to mutate a live editor.
pub(crate) fn prepare(
    project: &Project,
    occurrence: ClipId,
    record: &SourceTranscript,
    range: Range<Time>,
) -> Result<Plan, Error> {
    record.validate().map_err(|_| Error::InvalidRecord)?;
    if project.transcripts.get(&record.id) != Some(record) {
        return Err(Error::InvalidRecord);
    }
    let length = wide(range.end) - wide(range.start);
    if range.start < Time::ZERO || length < wide(MIN_CLIP_DURATION) {
        return Err(Error::InvalidRange);
    }
    if length > wide(MAX_WINDOW) {
        return Err(Error::RangeTooLong);
    }

    // The model uses ordinary Time operators during editing. Admit its root
    // extents and individual scaled intermediates before any model query/edit.
    check_clocks(&project.timeline)?;
    let clip = project
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == occurrence)
        .ok_or(Error::UnsupportedClip)?;
    if !matches!(clip.source,
        ClipSource::Media { media, audio_stream: Some(stream), .. }
            if media == record.media && stream == record.stream.index)
        || clip.is_still()
    {
        return Err(Error::UnsupportedClip);
    }
    let mut media = project.media.iter().filter(|item| item.id == record.media);
    let item = media.next().ok_or(Error::SourceMismatch)?;
    if media.next().is_some()
        || item.info.is_still_image
        || item.info.file_size != record.analysis.fingerprint.bytes
    {
        return Err(Error::SourceMismatch);
    }
    let mut streams = item
        .info
        .audio
        .iter()
        .filter(|s| s.index == record.stream.index);
    if streams.next() != Some(&record.stream) || streams.next().is_some() {
        return Err(Error::SourceMismatch);
    }
    let clip_bounds = clip.start..end(clip)?;
    if range.start < clip_bounds.start || range.end > clip_bounds.end {
        return Err(Error::OutsideClip);
    }
    let source_range = source_at(clip, range.start)?..source_at(clip, range.end)?;
    let timing = &record.analysis.timing;
    let coverage = timing.coverage().map_err(|_| Error::InvalidRecord)?;
    // A non-grid requested start precedes the first actually retained sample.
    let retained = timing.retained_origin().map_err(|_| Error::InvalidRecord)?;
    if source_range.start < coverage.start.max(retained)
        || source_range.end > coverage.end
        || source_range.start >= source_range.end
    {
        return Err(Error::OutsideAnalysis);
    }

    check_locks(&project.timeline, occurrence, range.start)?;
    for clip in project
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
    {
        if end(clip)? <= range.start {
            continue;
        }
        // Nested clocks are deliberately outside this first root-only command.
        if matches!(clip.source, ClipSource::Group(_)) {
            return Err(Error::UnsupportedClip);
        }
        check_fragments(clip, &range)?;
        let clip_end = end(clip)?;
        let shifted_by = [range.start, range.end]
            .into_iter()
            .filter(|at| clip.start < *at && *at < clip_end)
            .map(|at| wide(at) - wide(clip.start))
            .max()
            .unwrap_or(0);
        check_animation_shift(clip, shifted_by)?;
    }
    project
        .timeline
        .validate()
        .map_err(|_| Error::InvalidTimeline)?;
    let mut after = project.timeline.clone();
    after
        .delete_range(range.start, range.end, None, true)
        .map_err(Error::Model)?;
    check_clocks(&after)?;
    after.validate().map_err(|_| Error::InvalidTimeline)?;

    let resulting: HashMap<_, _> = after
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .map(|clip| (clip.id, clip))
        .collect();
    let affected_clips = project
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| resulting.get(&clip.id).copied() != Some(*clip))
        .count();
    let affected_tracks = project
        .timeline
        .tracks
        .iter()
        .zip(&after.tracks)
        .filter(|(before, after)| before != after)
        .count();
    Ok(Plan {
        range,
        source_range,
        clip_bounds,
        after,
        affected_clips,
        affected_tracks,
    })
}

fn wide(time: Time) -> i128 {
    i128::from(time.ticks())
}

fn time(ticks: i128) -> Result<Time, Error> {
    i64::try_from(ticks)
        .map(Time)
        .map_err(|_| Error::TimeOverflow)
}

fn end(clip: &Clip) -> Result<Time, Error> {
    time(wide(clip.start) + wide(clip.duration))
}

fn source_at(clip: &Clip, at: Time) -> Result<Time, Error> {
    let delta = time(wide(at) - wide(clip.start))?;
    let scaled = time((wide(delta) * i128::from(clip.speed.ppm())).div_euclid(PPM))?;
    time(wide(clip.source_in) + wide(scaled))
}

fn check_clocks(timeline: &Timeline) -> Result<(), Error> {
    for track in &timeline.tracks {
        let mut sum = 0_i128;
        for clip in &track.clips {
            if clip.start < Time::ZERO || clip.duration < MIN_CLIP_DURATION {
                return Err(Error::InvalidTimeline);
            }
            let stop = end(clip)?;
            let source_end = source_at(clip, stop)?;
            if clip
                .source_len
                .is_some_and(|limit| !clip.is_still() && source_end > limit)
            {
                return Err(Error::InvalidTimeline);
            }
            sum += wide(clip.duration);
        }
        // Packing a magnetic track must also have representable intermediate ends.
        time(sum)?;
    }
    Ok(())
}

fn check_locks(timeline: &Timeline, selected: ClipId, from: Time) -> Result<(), Error> {
    let clips: Vec<_> = timeline
        .tracks
        .iter()
        .flat_map(|track| track.clips.iter().map(move |clip| (track.locked, clip)))
        .collect();
    let mut reached: HashSet<_> = clips
        .iter()
        .filter(|(_, clip)| clip.id == selected || end(clip).is_ok_and(|end| end > from))
        .map(|(_, clip)| clip.id)
        .collect();
    // Unlike ordinary model queries, locks do not remove saved partners here.
    loop {
        let mut links = HashSet::new();
        let mut sync = HashSet::new();
        let mut edits = HashSet::new();
        for (_, clip) in &clips {
            if reached.contains(&clip.id) {
                links.extend(clip.link);
                sync.extend(clip.sync_group);
                edits.extend(clip.edit_link);
            }
        }
        let mut added = false;
        for (locked, clip) in &clips {
            let touched = reached.contains(&clip.id)
                || clip.link.is_some_and(|id| links.contains(&id))
                || clip.sync_group.is_some_and(|id| sync.contains(&id))
                || clip.edit_link.is_some_and(|id| edits.contains(&id));
            if touched {
                if *locked {
                    return Err(Error::Locked);
                }
                added |= reached.insert(clip.id);
            }
        }
        if !added {
            return Ok(());
        }
    }
}

fn check_fragments(clip: &Clip, cut: &Range<Time>) -> Result<(), Error> {
    let stop = end(clip)?;
    if clip.start < cut.end && cut.start < stop {
        for surviving in [
            wide(cut.start) - wide(clip.start),
            wide(stop) - wide(cut.end),
        ] {
            if surviving > 0 && surviving < wide(MIN_CLIP_DURATION) {
                return Err(Error::ShortFragment);
            }
        }
    }
    Ok(())
}

fn shift_safe<T>(value: &Animatable<T>, delta: i128) -> Result<(), Error> {
    for key in &value.keyframes {
        time(wide(key.time) - delta)?;
    }
    Ok(())
}

fn check_animation_shift(clip: &Clip, delta: i128) -> Result<(), Error> {
    if delta == 0 {
        return Ok(());
    }
    let t = &clip.transform;
    shift_safe(&t.position, delta)?;
    shift_safe(&t.scale, delta)?;
    shift_safe(&t.rotation, delta)?;
    shift_safe(&t.opacity, delta)?;
    shift_safe(&t.crop, delta)?;
    shift_safe(&clip.audio.volume, delta)?;
    for behavior in &t.behaviors {
        shift_safe(&behavior.progress, delta)?;
    }
    if let Some(path) = &t.motion_path {
        shift_safe(&path.progress, delta)?;
    }
    if let Some(pin) = &t.corner_pin {
        for point in &pin.points {
            shift_safe(point, delta)?;
        }
    }
    if let ClipSource::Annotation(annotation) = &clip.source
        && let Some(sketch) = &annotation.sketch
    {
        shift_safe(&sketch.progress, delta)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
