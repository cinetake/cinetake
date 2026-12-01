//! Bounded admission for the ordinary global time-insertion operations, never a retimer.
use ct_model::animation::Animatable;
use ct_model::timeline::MIN_CLIP_DURATION;
use ct_model::{Clip, ClipId, ClipSource, Edge, EditError, FrameRate, Project, Time, Timeline};
use std::collections::HashSet;

const MAX_ROOT_CLIPS: usize = 64;
fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "frame holds require bounded ordinary root media and safe global insertion clocks".into(),
    )
}
fn checked(value: i128) -> ct_model::EditResult<i64> {
    i64::try_from(value).map_err(|_| EditError::InvalidTime)
}
fn observe(time: Time, largest: &mut i128) {
    *largest = (*largest).max(i128::from(time.ticks()).abs());
}
fn keys<T>(value: &Animatable<T>, largest: &mut i128) {
    for key in &value.keyframes {
        observe(key.time, largest);
    }
}
fn channels(value: &ct_model::timed_layout::Channels, largest: &mut i128) {
    keys(&value.position, largest);
    keys(&value.scale, largest);
    keys(&value.opacity, largest);
    keys(&value.crop, largest);
}
fn curve_times(clip: &Clip, largest: &mut i128) {
    let transform = &clip.transform;
    keys(&transform.position, largest);
    keys(&transform.scale, largest);
    keys(&transform.rotation, largest);
    keys(&transform.opacity, largest);
    keys(&transform.crop, largest);
    keys(&clip.audio.volume, largest);
    for behavior in &transform.behaviors {
        keys(&behavior.progress, largest);
    }
    if let Some(path) = &transform.motion_path {
        keys(&path.progress, largest);
    }
    if let Some(pin) = &transform.corner_pin {
        for point in &pin.points {
            keys(point, largest);
        }
    }
    if let ClipSource::Annotation(annotation) = &clip.source
        && let Some(sketch) = &annotation.sketch
    {
        keys(&sketch.progress, largest);
    }
    if let Some(recipe) = &clip.timed_layout {
        observe(recipe.local_start, largest);
        observe(recipe.sequence.duration, largest);
        for segment in &recipe.sequence.segments {
            observe(segment.start, largest);
            observe(segment.transition, largest);
        }
        observe(recipe.guard.source_in, largest);
        observe(recipe.guard.duration, largest);
        if let Some(length) = recipe.guard.source_len {
            observe(length, largest);
        }
        keys(&recipe.guard.rotation, largest);
        channels(&recipe.baseline, largest);
        channels(&recipe.expected, largest);
    }
}
fn metadata(project: &Project, clip: &Clip) -> ct_model::EditResult<()> {
    let ClipSource::Media {
        media,
        video_stream,
        audio_stream,
    } = clip.source
    else {
        return Ok(());
    };
    let mut matches = project.media.iter().filter(|item| item.id == media);
    let item = matches.next().ok_or(EditError::NotFound)?;
    if media.0 == 0
        || matches.next().is_some()
        || (video_stream.is_none() && audio_stream.is_none())
    {
        return Err(unsupported());
    }
    let info = &item.info;
    let mut indices = HashSet::new();
    for video in &info.video {
        if !indices.insert(video.index)
            || video.width == 0
            || video.height == 0
            || video
                .frame_rate
                .is_some_and(|rate| rate.num == 0 || rate.den == 0)
        {
            return Err(unsupported());
        }
    }
    for audio in &info.audio {
        if !indices.insert(audio.index) || audio.sample_rate == 0 || audio.channels == 0 {
            return Err(unsupported());
        }
    }
    if let Some(video) = video_stream {
        info.video_stream(video).ok_or_else(unsupported)?;
    }
    if let Some(audio) = audio_stream
        && !info.audio.iter().any(|stream| stream.index == audio)
    {
        return Err(unsupported());
    }
    if info.is_still_image {
        if info.video.len() != 1
            || !info.audio.is_empty()
            || video_stream.is_none()
            || audio_stream.is_some()
        {
            return Err(unsupported());
        }
    } else {
        let length = clip.source_len.ok_or_else(unsupported)?;
        if length <= Time::ZERO || length > info.duration {
            return Err(unsupported());
        }
    }
    Ok(())
}
fn picture(project: &Project, clip: &Clip) -> ct_model::EditResult<()> {
    metadata(project, clip)?;
    if !clip.can_hold_frame() {
        return Err(unsupported());
    }
    Ok(())
}
fn frame_rate(rate: FrameRate, envelope: i128) -> ct_model::EditResult<i128> {
    if rate.num == 0 || rate.den == 0 {
        return Err(EditError::InvalidTime);
    }
    let numerator = i128::from(ct_model::time::TICKS_PER_SECOND) * i128::from(rate.den);
    let period = (numerator + i128::from(rate.num) / 2) / i128::from(rate.num);
    if period == 0 {
        return Err(EditError::InvalidTime);
    }
    checked(period)?;
    // Protect the old frame_at narrowing and its neighbouring-frame +/-1 before
    // edge_time uses them. i128 also covers time_of_frame's rational product.
    let index = envelope * i128::from(rate.num) / numerator;
    checked(index + 2)?;
    checked(((index + 2) * numerator + i128::from(rate.num) / 2) / i128::from(rate.num))?;
    Ok(period)
}
pub(super) fn admit(
    project: &Project,
    length: Time,
    groups: usize,
    at: Option<Time>,
    rate: Option<FrameRate>,
) -> ct_model::EditResult<()> {
    if length < MIN_CLIP_DURATION || at.is_some_and(|time| time < Time::ZERO) {
        return Err(EditError::InvalidTime);
    }
    let timeline = &project.timeline;
    let mut clip_ids = HashSet::new();
    let mut track_ids = HashSet::new();
    let mut largest = i128::from(ct_model::time::TICKS_PER_SECOND);
    observe(length, &mut largest);
    if let Some(at) = at {
        observe(at, &mut largest);
    }
    let insertion = i128::from(length.ticks()) * groups as i128;
    checked(insertion)?;
    for track in &timeline.tracks {
        if track.id.0 == 0 || !track_ids.insert(track.id) {
            return Err(unsupported());
        }
        if track.locked && !track.clips.is_empty() {
            return Err(EditError::Locked);
        }
        for clip in &track.clips {
            if clip.id.0 == 0
                || !clip_ids.insert(clip.id)
                || clip_ids.len() > MAX_ROOT_CLIPS
                || matches!(clip.source, ClipSource::Group(_) | ClipSource::Lottie(_))
            {
                return Err(unsupported());
            }
            if clip.start < Time::ZERO
                || clip.source_in < Time::ZERO
                || clip.duration < MIN_CLIP_DURATION
            {
                return Err(EditError::InvalidTime);
            }
            for time in [
                clip.start,
                clip.duration,
                clip.source_in,
                clip.audio.fade_in,
                clip.audio.fade_out,
            ] {
                observe(time, &mut largest);
            }
            let end = i128::from(clip.start.ticks()) + i128::from(clip.duration.ticks());
            checked(end)?;
            checked(end + insertion)?;
            let span = (i128::from(clip.duration.ticks()) * i128::from(clip.speed.ppm()))
                .div_euclid(1_000_000);
            checked(span)?;
            checked(i128::from(clip.source_in.ticks()) + span)?;
            if let Some(length) = clip.source_len {
                observe(length, &mut largest);
                let available = i128::from(length.ticks()) - i128::from(clip.source_in.ticks());
                if length < Time::ZERO || available < 0 {
                    return Err(EditError::SourceTooShort);
                }
                checked(available)?;
                if clip.speed.ppm() != 0 {
                    checked(
                        ((available + 1) * 1_000_000 - 1).div_euclid(i128::from(clip.speed.ppm())),
                    )?;
                }
            }
            for transition in [clip.transitions.start, clip.transitions.end]
                .into_iter()
                .flatten()
            {
                observe(transition.duration, &mut largest);
                if transition.duration < Time::ZERO || transition.duration > clip.duration {
                    return Err(EditError::InvalidTime);
                }
            }
            for marker in &clip.markers {
                observe(marker.source_time, &mut largest);
            }
            curve_times(clip, &mut largest);
            metadata(project, clip)?;
        }
    }
    for marker in &timeline.markers {
        observe(marker.time, &mut largest);
    }
    for cue in &timeline.captions.cues {
        observe(cue.start, &mut largest);
        observe(cue.end, &mut largest);
        if cue.start < Time::ZERO || cue.end <= cue.start {
            return Err(EditError::InvalidTime);
        }
        checked(i128::from(cue.end.ticks()) + insertion)?;
        for fade in cue.visual_curves() {
            keys(&fade.opacity, &mut largest);
        }
    }
    if let Some(camera) = &timeline.camera {
        keys(&camera.view, &mut largest);
    }
    let period = rate
        .map(|rate| frame_rate(rate, largest + insertion))
        .transpose()?
        .unwrap_or(0);
    // A representability margin, not a media-duration policy: <=64 insertion
    // groups, <=64 original clips, speed<=10 and signed relative-clock work.
    // Reserve per-clip packing/follower room plus source/relative arithmetic.
    let envelope = (largest + insertion + period + 1) * (clip_ids.len() as i128 + 1) * 32;
    checked(envelope)?;
    if let Some(rate) = rate {
        frame_rate(rate, envelope)?;
    }
    timeline.validate().map_err(|_| EditError::InvalidTime)?;
    Ok(())
}
fn publish(
    project: &mut Project,
    candidate: Timeline,
    created: Vec<ClipId>,
    expected: usize,
) -> ct_model::EditResult<Vec<ClipId>> {
    let mut ids = HashSet::new();
    if created.len() != expected
        || created.is_empty()
        || created.iter().any(|id| {
            id.0 == 0
                || !ids.insert(*id)
                || project.timeline.find(*id).is_some()
                || candidate.clip(*id).is_none_or(|clip| !clip.is_still())
        })
    {
        return Err(unsupported());
    }
    candidate.validate().map_err(|_| EditError::InvalidTime)?;
    project.timeline = candidate;
    Ok(created)
}
pub(super) fn freeze(
    project: &mut Project,
    at: Time,
    length: Time,
) -> ct_model::EditResult<Vec<ClipId>> {
    admit(project, length, 1, Some(at), None)?;
    let mut expected = 0;
    for clip in project
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
    {
        if clip.contains(at) && clip.can_hold_frame() {
            picture(project, clip)?;
            expected += 1;
        }
    }
    let mut candidate = project.timeline.clone();
    let created = candidate.freeze_frame(at, length)?;
    publish(project, candidate, created, expected)
}
pub(super) fn hold(
    project: &mut Project,
    ids: &[ClipId],
    edge: Edge,
    length: Time,
    rate: FrameRate,
) -> ct_model::EditResult<Vec<ClipId>> {
    let mut requested = HashSet::new();
    if !(1..=MAX_ROOT_CLIPS).contains(&ids.len())
        || ids.iter().any(|id| id.0 == 0 || !requested.insert(*id))
    {
        return Err(unsupported());
    }
    let count = project
        .timeline
        .tracks
        .iter()
        .try_fold(0usize, |count, track| {
            count
                .checked_add(track.clips.len())
                .filter(|count| *count <= MAX_ROOT_CLIPS)
        })
        .ok_or_else(unsupported)?;
    admit(project, length, count, None, Some(rate))?;
    for id in ids {
        picture(
            project,
            project.timeline.clip(*id).ok_or(EditError::NotFound)?,
        )?;
    }
    let expanded = project.timeline.edit_linked_ids(ids);
    let mut expected = 0;
    for id in expanded {
        let clip = project.timeline.clip(id).ok_or(EditError::NotFound)?;
        if clip.source.has_video() {
            picture(project, clip)?;
            expected += 1;
        }
    }
    let mut candidate = project.timeline.clone();
    let created = candidate.hold_frames(ids, edge, length, rate)?;
    publish(project, candidate, created, expected)
}

#[cfg(test)]
#[path = "frame_holds/tests.rs"]
mod tests;
