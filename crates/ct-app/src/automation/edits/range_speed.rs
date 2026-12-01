//! Range tempo through the existing model; exact saved source material is required.
use super::super::{protocol::TimelineEndInfo, session::timeline_end};
use ct_model::{Clip, ClipId, ClipSource, EditError, Project, Speed, Time};
use std::collections::HashSet;

fn unsupported() -> EditError {
    EditError::UnsupportedGroup(
        "range speed requires whole moving media and exact material/identity preservation".into(),
    )
}
fn checked(value: i128) -> ct_model::EditResult<i64> {
    i64::try_from(value).map_err(|_| EditError::InvalidTime)
}
fn source_end(clip: &Clip) -> ct_model::EditResult<i64> {
    let span = i128::from(clip.duration.ticks()) * i128::from(clip.speed.ppm()) / 1_000_000;
    checked(span)?;
    checked(i128::from(clip.source_in.ticks()) + span)
}
fn moving(clip: &Clip) -> bool {
    matches!(clip.source, ClipSource::Media { .. }) && !clip.is_still()
}

pub(super) fn change(
    project: &mut Project,
    start: Time,
    end: Time,
    factor_ppm: u64,
) -> ct_model::EditResult<(Time, Time)> {
    if start < Time::ZERO || end <= start || !(100_000..=10_000_000).contains(&factor_ppm) {
        return Err(EditError::InvalidTime);
    }
    let rate = project.settings.frame_rate;
    if rate.num == 0 || rate.den == 0 {
        return Err(EditError::InvalidTime);
    }
    let old = i128::from(end.ticks()) - i128::from(start.ticks());
    let frame = (i128::from(ct_model::time::TICKS_PER_SECOND) * i128::from(rate.den)
        + i128::from(rate.num) / 2)
        / i128::from(rate.num);
    // Lower bound0.1x plus either neighbouring project frame: this is checked
    // representability headroom, not a replacement for normal frame snapping.
    let budget = if factor_ppm == 1_000_000 {
        ct_model::timeline::MIN_CLIP_DURATION.ticks()
    } else {
        checked(old * 10 + frame * 2 + i128::from(ct_model::timeline::MIN_CLIP_DURATION.ticks()))?
    };
    super::frame_holds::admit(project, Time(budget), 1, Some(start), Some(rate))?;
    let root_end = match timeline_end::inspect(&project.timeline) {
        TimelineEndInfo::Known { time } => time.0,
        TimelineEndInfo::Invalid {} => return Err(EditError::InvalidTime),
    };
    if end.ticks() > root_end {
        return Err(EditError::InvalidTime);
    }
    // Full common guards precede equality; do not snap or cut an unchanged range.
    if factor_ppm == 1_000_000 {
        return Ok((start, end));
    }
    for clip in project
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
    {
        let clip_end = checked(i128::from(clip.start.ticks()) + i128::from(clip.duration.ticks()))?;
        if moving(clip)
            && clip.start < end
            && start.ticks() < clip_end
            && (clip.start < start || clip_end > end.ticks())
        {
            return Err(unsupported());
        }
    }
    let original_ids: HashSet<ClipId> = project
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .map(|clip| clip.id)
        .collect();
    let mut candidate = project.clone();
    let result = candidate.timeline.speed_range(
        start,
        end,
        Speed::from_ppm(factor_ppm as u32),
        Some(rate),
        None,
    )?;
    let candidate_ids: HashSet<ClipId> = candidate
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .map(|clip| clip.id)
        .collect();
    let candidate_count: usize = candidate
        .timeline
        .tracks
        .iter()
        .map(|track| track.clips.len())
        .sum();
    if candidate_ids != original_ids || candidate_count != original_ids.len() {
        return Err(unsupported());
    }
    for old in project
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| moving(clip))
    {
        let new = candidate.timeline.clip(old.id).ok_or_else(unsupported)?;
        if new.source != old.source
            || new.source_in != old.source_in
            || new.source_len != old.source_len
            || new.is_still()
            || source_end(new)? != source_end(old)?
        {
            return Err(unsupported());
        }
    }
    // Reuse the checked inventory before its ordinary validation path is entered
    // on generated clocks; no source metadata or other Project fields are adopted.
    super::frame_holds::admit(
        &candidate,
        ct_model::timeline::MIN_CLIP_DURATION,
        0,
        Some(result.0),
        Some(rate),
    )?;
    project.timeline = candidate.timeline;
    Ok(result)
}

#[cfg(test)]
#[path = "range_speed/tests.rs"]
mod tests;
