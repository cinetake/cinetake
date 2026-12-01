//! Root-only saved-binding detachment through the ordinary model, without I/O.
use super::super::protocol::MAX_EDIT_CLIPS;
use ct_model::{Clip, ClipId, ClipSource, EditError, Project, Time, Timeline, TrackId};
use std::collections::HashSet;

fn unsupported() -> EditError {
    EditError::UnsupportedGroup("automation detach requires valid bound media, ordinary unlocked partners and an existing free track".into())
}
fn ticks(value: i128) -> ct_model::EditResult<i64> {
    i64::try_from(value).map_err(|_| EditError::InvalidTime)
}
fn clocks(timeline: &Timeline, depth: usize) -> ct_model::EditResult<()> {
    if depth > ct_model::timeline::MAX_GROUP_DEPTH {
        return Err(unsupported());
    }
    let mut track_ids = HashSet::new();
    for track in &timeline.tracks {
        if track.id.0 == 0 || !track_ids.insert(track.id) {
            return Err(unsupported());
        }
        for clip in &track.clips {
            if clip.start < Time::ZERO
                || clip.source_in < Time::ZERO
                || clip.duration < ct_model::timeline::MIN_CLIP_DURATION
            {
                return Err(EditError::InvalidTime);
            }
            ticks(i128::from(clip.start.ticks()) + i128::from(clip.duration.ticks()))?;
            let span = ticks(
                (i128::from(clip.duration.ticks()) * i128::from(clip.speed.ppm()))
                    .div_euclid(1_000_000),
            )?;
            let out = ticks(i128::from(clip.source_in.ticks()) + i128::from(span))?;
            if let Some(len) = clip.source_len {
                let available = i128::from(len.ticks()) - i128::from(clip.source_in.ticks());
                if len <= Time::ZERO || available < 0 || out > len.ticks() {
                    return Err(EditError::SourceTooShort);
                }
                ticks(available)?;
                if clip.speed.ppm() != 0 {
                    ticks(
                        ((available + 1) * 1_000_000 - 1).div_euclid(i128::from(clip.speed.ppm())),
                    )?;
                }
            }
            for transition in [clip.transitions.start, clip.transitions.end]
                .into_iter()
                .flatten()
            {
                if transition.duration <= Time::ZERO || transition.duration > clip.duration {
                    return Err(EditError::InvalidTime);
                }
            }
            if let ClipSource::Group(group) = &clip.source {
                clocks(&group.timeline, depth + 1)?;
            }
        }
    }
    for cue in &timeline.captions.cues {
        if cue.start < Time::ZERO || cue.end <= cue.start {
            return Err(EditError::InvalidTime);
        }
        ticks(i128::from(cue.end.ticks()) - i128::from(cue.start.ticks()))?;
    }
    Ok(())
}
fn unique(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<(usize, usize)> {
    if id.0 == 0 {
        return Err(EditError::NotFound);
    }
    let mut matches = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let at = matches.next().ok_or(EditError::NotFound)?;
    if matches.next().is_some() {
        return Err(unsupported());
    }
    if timeline.tracks[at.0].locked {
        return Err(EditError::Locked);
    }
    Ok(at)
}
fn closure(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<()> {
    let at = unique(timeline, id)?;
    let link = timeline.tracks[at.0].clips[at.1].edit_link;
    let mut ids = HashSet::new();
    for clip in timeline.tracks.iter().flat_map(|track| &track.clips) {
        if clip.id == id || link.is_some_and(|link| clip.edit_link == Some(link)) {
            if !ids.insert(clip.id) || ids.len() > MAX_EDIT_CLIPS {
                return Err(unsupported());
            }
            let at = unique(timeline, clip.id)?;
            if timeline.tracks[at.0].clips[at.1].sync_group.is_some() {
                return Err(unsupported());
            }
        }
    }
    if ids
        .len()
        .checked_add(1)
        .is_none_or(|count| count > MAX_EDIT_CLIPS)
    {
        return Err(unsupported());
    }
    Ok(())
}
fn binding(
    project: &Project,
    clip: &Clip,
) -> ct_model::EditResult<(ct_model::MediaId, usize, usize)> {
    let ClipSource::Media {
        media,
        video_stream: Some(video),
        audio_stream: Some(audio),
    } = clip.source
    else {
        return Err(EditError::Nothing);
    };
    if clip.is_still() || clip.link.is_some() || clip.sync_group.is_some() {
        return Err(unsupported());
    }
    let mut found = project.media.iter().filter(|item| item.id == media);
    let item = found.next().ok_or(EditError::NotFound)?;
    if media.0 == 0
        || found.next().is_some()
        || item.info.is_still_image
        || item.info.duration <= Time::ZERO
    {
        return Err(unsupported());
    }
    let mut indices = HashSet::new();
    for stream in &item.info.video {
        if !indices.insert(stream.index)
            || stream.width == 0
            || stream.height == 0
            || stream
                .frame_rate
                .is_some_and(|rate| rate.num == 0 || rate.den == 0)
        {
            return Err(unsupported());
        }
    }
    for stream in &item.info.audio {
        if !indices.insert(stream.index) || stream.sample_rate == 0 || stream.channels == 0 {
            return Err(unsupported());
        }
    }
    item.info.video_stream(video).ok_or_else(unsupported)?;
    let sound = item
        .info
        .audio
        .iter()
        .find(|stream| stream.index == audio)
        .ok_or_else(unsupported)?;
    if !(1..=2).contains(&sound.channels) {
        return Err(unsupported());
    }
    let len = clip.source_len.ok_or_else(unsupported)?;
    if len <= Time::ZERO || len > item.info.duration {
        return Err(unsupported());
    }
    Ok((media, video, audio))
}

pub(super) fn detach(project: &mut Project, id: ClipId) -> ct_model::EditResult<(ClipId, TrackId)> {
    let timeline = &project.timeline;
    clocks(timeline, 0)?;
    timeline.validate().map_err(|_| EditError::InvalidTime)?;
    let at = unique(timeline, id)?;
    closure(timeline, id)?;
    let source = &timeline.tracks[at.0].clips[at.1];
    let (media, video, audio) = binding(project, source)?;
    let end = Time(ticks(
        i128::from(source.start.ticks()) + i128::from(source.duration.ticks()),
    )?);
    let target = (0..at.0)
        .rev()
        .chain((at.0 + 1)..timeline.tracks.len())
        .find(|index| {
            let track = &timeline.tracks[*index];
            !track.locked && !track.magnetic && track.is_free(source.start, end, &[])
        })
        .ok_or_else(|| {
            if timeline
                .tracks
                .iter()
                .enumerate()
                .any(|(index, track)| index != at.0 && track.locked)
            {
                EditError::Locked
            } else {
                unsupported()
            }
        })?;
    let mut candidate = timeline.clone();
    let created = candidate.detach_audio(id)?;
    // The expected copy reserves exactly the ordinary new ClipId, then describes
    // only the documented video/audio changes. Model normalization is not adopted.
    let mut expected = timeline.clone();
    let allocated = expected.new_clip_id();
    if created != allocated || created.0 == 0 || timeline.find(created).is_some() {
        return Err(unsupported());
    }
    let mut sound = source.clone();
    sound.id = created;
    sound.source = ClipSource::Media {
        media,
        video_stream: None,
        audio_stream: Some(audio),
    };
    sound.markers.clear();
    sound.transitions = ct_model::transition::EdgeTransitions::default();
    sound.effects.motion_blur = None;
    expected.tracks[at.0].clips[at.1].source = ClipSource::Media {
        media,
        video_stream: Some(video),
        audio_stream: None,
    };
    expected.tracks[target].clips.push(sound);
    expected.tracks[target].clips.sort_by_key(|clip| clip.start);
    if candidate != expected {
        return Err(unsupported());
    }
    candidate.validate().map_err(|_| EditError::InvalidTime)?;
    let located = unique(&candidate, created)?;
    if located.0 != target {
        return Err(unsupported());
    }
    let track = candidate.tracks[target].id;
    project.timeline = candidate;
    Ok((created, track))
}

#[cfg(test)]
#[path = "detach_audio/tests.rs"]
mod tests;
