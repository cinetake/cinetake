use super::{Error, MAX_CLIPS, MAX_GROUP_DEPTH, MAX_SECONDS, MAX_SOURCE_FILES};
use ct_model::{Clip, ClipSource, MediaId, Project, Time, Timeline};
use std::collections::BTreeSet;
use std::path::PathBuf;

const END: Time = Time::from_millis(MAX_SECONDS as i64 * 1000);

pub(super) struct Plan {
    pub end: Time,
    pub media: Vec<MediaId>,
    pub paths: Vec<PathBuf>,
}

fn checked(value: i128) -> Result<Time, Error> {
    i64::try_from(value)
        .map(Time)
        .map_err(|_| Error::Unsupported)
}

fn clocks(timeline: &Timeline, depth: usize, count: &mut usize) -> Result<Time, Error> {
    if depth > MAX_GROUP_DEPTH {
        return Err(Error::Limit);
    }
    let mut end = Time::ZERO;
    for cue in &timeline.captions.cues {
        if cue.start < Time::ZERO || cue.end <= cue.start {
            return Err(Error::Unsupported);
        }
        end = end.max(cue.end);
    }
    for track in &timeline.tracks {
        for clip in &track.clips {
            *count += 1;
            if *count > MAX_CLIPS {
                return Err(Error::Limit);
            }
            if clip.start < Time::ZERO || clip.duration < ct_model::timeline::MIN_CLIP_DURATION {
                return Err(Error::Unsupported);
            }
            let clip_end =
                checked(i128::from(clip.start.ticks()) + i128::from(clip.duration.ticks()))?;
            let span = checked(
                i128::from(clip.duration.ticks()) * i128::from(clip.speed.ppm()) / 1_000_000,
            )?;
            checked(i128::from(clip.source_in.ticks()) + i128::from(span.ticks()))?;
            end = end.max(clip_end);
            if let ClipSource::Group(group) = &clip.source {
                clocks(&group.timeline, depth + 1, count)?;
            }
        }
    }
    Ok(end)
}

pub(super) fn scope_end(project: &Project) -> Result<Time, Error> {
    let end = clocks(&project.timeline, 0, &mut 0)?;
    if end <= Time::ZERO {
        return Err(Error::NoAudio);
    }
    if end > END {
        return Err(Error::Limit);
    }
    Ok(end)
}

fn audible_clock(clip: &Clip) -> Result<(), Error> {
    if clip.source_in < Time::ZERO
        || clip.source_in > END
        || clip
            .source_len
            .is_some_and(|length| length < Time::ZERO || length > END)
        || checked(
            i128::from(clip.source_in.ticks())
                + i128::from(clip.duration.ticks()) * i128::from(clip.speed.ppm()) / 1_000_000,
        )? > END
    {
        return Err(Error::Limit);
    }
    let effects = &clip.audio.effects;
    if effects
        .leveling
        .is_some_and(|l| !l.target_lufs.is_finite() || !(-200.0..=0.0).contains(&l.target_lufs))
        || effects
            .normalize
            .is_some_and(|n| !n.peak_db.is_finite() || !(-200.0..=0.0).contains(&n.peak_db))
    {
        return Err(Error::Unsupported);
    }
    Ok(())
}

fn inventory(
    project: &Project,
    timeline: &Timeline,
    media: &mut BTreeSet<MediaId>,
    paths: &mut BTreeSet<PathBuf>,
) -> Result<bool, Error> {
    let mut audible = false;
    for track in timeline.tracks.iter().filter(|track| !track.muted) {
        for clip in &track.clips {
            if clip.is_still() {
                continue;
            }
            let clicks = crate::click_audio::checked::binding(project, clip)
                .map_err(|_| Error::Unsupported)?;
            match &clip.source {
                ClipSource::Group(group) => {
                    if inventory(project, &group.timeline, media, paths)? {
                        audible_clock(clip)?;
                        audible = true;
                    }
                }
                ClipSource::Media {
                    media: id,
                    audio_stream,
                    ..
                } if audio_stream.is_some() || clicks.is_some() => {
                    audible_clock(clip)?;
                    let mut items = project.media.iter().filter(|item| item.id == *id);
                    let item = items.next().ok_or(Error::Unsupported)?;
                    if items.next().is_some()
                        || item.info.is_still_image
                        || item.info.duration <= Time::ZERO
                        || item.info.duration > END
                    {
                        return Err(Error::Unsupported);
                    }
                    if let Some(index) = audio_stream {
                        if item.info.video.iter().any(|stream| stream.index == *index) {
                            return Err(Error::Unsupported);
                        }
                        let mut streams = item
                            .info
                            .audio
                            .iter()
                            .filter(|stream| stream.index == *index);
                        let stream = streams.next().ok_or(Error::Unsupported)?;
                        if streams.next().is_some()
                            || stream.sample_rate == 0
                            || stream.channels == 0
                        {
                            return Err(Error::Unsupported);
                        }
                    }
                    media.insert(*id);
                    paths.insert(item.path.clone());
                    if let Some((_, path)) = clicks {
                        paths.insert(path.to_owned());
                    }
                    if media.len() > MAX_SOURCE_FILES || paths.len() > MAX_SOURCE_FILES {
                        return Err(Error::Limit);
                    }
                    audible = true;
                }
                _ => {}
            }
        }
    }
    Ok(audible)
}

pub(super) fn plan(project: &Project) -> Result<Plan, Error> {
    let end = scope_end(project)?;
    // All recursive clock/depth/count checks above precede this existing validator,
    // whose ordinary overlap/source helpers contain unchecked Time additions.
    project
        .timeline
        .validate()
        .map_err(|_| Error::Unsupported)?;
    let mut media = BTreeSet::new();
    let mut paths = BTreeSet::new();
    if !inventory(project, &project.timeline, &mut media, &mut paths)? {
        return Err(Error::NoAudio);
    }
    Ok(Plan {
        end,
        media: media.into_iter().collect(),
        paths: paths.into_iter().collect(),
    })
}
