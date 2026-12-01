//! Read-only admission for a local edit whose ScopedEditor merge refreshes Root.
use super::{
    protocol::{Code, Failure, TimelineEndInfo},
    session::timeline_end,
};
use ct_model::{
    ClipId, ClipSource, Time, Timeline,
    timeline::{MAX_GROUP_DEPTH, MIN_CLIP_DURATION},
};

fn invalid(reason: &str) -> Failure {
    Failure::new(Code::InvalidEdit, reason)
}
fn end(timeline: &Timeline) -> Result<Time, Failure> {
    match timeline_end::inspect(timeline) {
        TimelineEndInfo::Known { time } => Ok(Time(time.0)),
        TimelineEndInfo::Invalid {} => Err(invalid("the composition end is unrepresentable")),
    }
}

/// Mirrors only refresh_group_lengths' evaluated arithmetic and writes, without
/// calling its unchecked operations, cloning cached clips, or normalizing data.
fn fixed_point(timeline: &Timeline, depth: usize) -> Result<Time, Failure> {
    if depth > MAX_GROUP_DEPTH {
        return Err(invalid("group nesting exceeds the supported depth"));
    }
    for track in &timeline.tracks {
        for (index, clip) in track.clips.iter().enumerate() {
            let ClipSource::Group(group) = &clip.source else {
                continue;
            };
            let child_end = fixed_point(&group.timeline, depth + 1)?.max(MIN_CLIP_DURATION);
            let full = clip.source_in == Time::ZERO
                && clip.speed.is_normal()
                && clip.source_len == Some(clip.duration);
            // Preserve evaluated order: with a next sibling this addition is
            // evaluated for a full wrapper BEFORE the !magnetic condition.
            let room = if full {
                if let Some(next) = track.clips.get(index + 1) {
                    clip.start
                        .ticks()
                        .checked_add(child_end.ticks())
                        .ok_or_else(|| invalid("a group sibling boundary is unrepresentable"))?
                        <= next.start.ticks()
                } else {
                    true
                }
            } else {
                false
            };
            if full && room && !track.magnetic && clip.duration != child_end {
                return Err(invalid(
                    "a group wrapper duration is not a refresh fixed point",
                ));
            }
            // source_len uses floor before its old narrowing cast, including
            // negative durations. Never accept a wrapped source_span/source_out.
            let span = i128::from(clip.duration.ticks())
                .checked_mul(i128::from(clip.speed.ppm()))
                .ok_or_else(|| invalid("a group source span is unrepresentable"))?
                .div_euclid(1_000_000);
            let span = i64::try_from(span)
                .map_err(|_| invalid("a group source span is unrepresentable"))?;
            let source_out = Time(
                clip.source_in
                    .ticks()
                    .checked_add(span)
                    .ok_or_else(|| invalid("a group source end is unrepresentable"))?,
            );
            let previous = if full {
                Time::ZERO
            } else {
                clip.source_len.unwrap_or(Time::ZERO)
            };
            if clip.source_len != Some(previous.max(child_end).max(source_out)) {
                return Err(invalid(
                    "a group source length is not a refresh fixed point",
                ));
            }
        }
    }
    end(timeline)
}

/// Admit a fresh incoming clip wholly inside an existing focused composition.
/// This grants no source authority and writes no editor, wrapper, or old content.
pub(super) fn admit(root: &Timeline, path: &[ClipId], incoming_end: Time) -> Result<(), Failure> {
    if path.is_empty() || path.len() > MAX_GROUP_DEPTH || incoming_end < Time::ZERO {
        return Err(invalid(
            "placement requires a bounded non-root composition path",
        ));
    }
    let mut timeline = root;
    for id in path {
        let mut matching = timeline.tracks.iter().flat_map(|track| {
            track
                .clips
                .iter()
                .filter(move |clip| clip.id == *id)
                .map(move |clip| (track.locked, clip))
        });
        let (locked, clip) = matching.next().ok_or_else(|| {
            Failure::new(
                Code::NotFound,
                "a focused group is absent from its containing composition",
            )
        })?;
        if matching.next().is_some() {
            return Err(invalid("a focused group identity is ambiguous"));
        }
        if locked {
            return Err(Failure::new(
                Code::Locked,
                "an enclosing group track is locked",
            ));
        }
        let ClipSource::Group(group) = &clip.source else {
            return Err(invalid("the focused path does not identify a Group"));
        };
        timeline = &group.timeline;
    }
    let current_end = end(timeline)?;
    if incoming_end > current_end {
        return Err(invalid(
            "incoming media exceeds the existing composition end",
        ));
    }
    fixed_point(root, 0)?;
    Ok(())
}

#[cfg(test)]
#[path = "focused_scope/tests.rs"]
mod tests;
