//! Caption portions retain the source clock that produced each destination span.

use super::*;

/// Text and style are cloned only for final output cues, as on the static path.
struct Portion {
    start: Time,
    end: Time,
    fade: Option<CaptionFade>,
    typewriter: Option<CaptionTypewriter>,
    slide_in: Option<CaptionSlideIn>,
    motion: Option<CaptionMotion>,
}

impl CaptionTrack {
    /// Follow the lowest overlapping media track, falling back to the lowest visual
    /// track. Adjacent animated portions join; overlapping portions retain their
    /// separate phases as editable cues. Static cues retain their historical union.
    pub(crate) fn follow_clips(&mut self, before: &[Track], after: &[Track]) {
        let mut next = Vec::new();
        let mut ids = CaptionIds::new(&self.cues);
        for cue in &self.cues {
            let overlaps = |c: &&crate::Clip| c.start < cue.end && cue.start < c.end();
            let track = before
                .iter()
                .find(|track| {
                    track
                        .clips
                        .iter()
                        .filter(overlaps)
                        .any(|c| c.source.media_id().is_some())
                })
                .or_else(|| {
                    before.iter().find(|track| {
                        track
                            .clips
                            .iter()
                            .any(|c| c.start < cue.end && cue.start < c.end())
                    })
                });
            let Some(track) = track else {
                next.push(cue.clone());
                continue;
            };
            let mut parts = Vec::new();
            let mut at = cue.start;
            for (index, old) in track.clips.iter().enumerate().filter(|(_, c)| overlaps(c)) {
                let (from, to) = (cue.start.max(old.start), cue.end.min(old.end()));
                if at < from {
                    let map = gap_map(
                        index.checked_sub(1).map(|i| &track.clips[i]),
                        Some(old),
                        after,
                    );
                    push_part(
                        &mut parts,
                        cue,
                        map(at).max(Time::ZERO),
                        map(from).max(Time::ZERO),
                        map,
                    );
                }
                at = to;
                if let Some(new) = after
                    .iter()
                    .flat_map(|track| &track.clips)
                    .find(|c| c.id == old.id)
                {
                    let map = |time| clip_time(old, new, time);
                    push_part(
                        &mut parts,
                        cue,
                        map(from).max(new.start),
                        map(to).min(new.end()),
                        map,
                    );
                }
            }
            if at < cue.end {
                let index = track.clips.partition_point(|c| c.end() <= at);
                let map = gap_map(
                    index.checked_sub(1).map(|i| &track.clips[i]),
                    track.clips.get(index),
                    after,
                );
                push_part(
                    &mut parts,
                    cue,
                    map(at).max(Time::ZERO),
                    map(cue.end).max(Time::ZERO),
                    map,
                );
            }
            parts.sort_by_key(|part| (part.start, part.end));
            let mut merged: Vec<Portion> = Vec::new();
            for part in parts {
                if let Some(last) = merged.last_mut() {
                    if !cue.has_visual_animation() && part.start <= last.end {
                        last.end = last.end.max(part.end);
                        continue;
                    }
                    if cue.has_visual_animation() && part.start == last.end {
                        let at = part.start - last.start;
                        if let Some(fade) = &mut last.fade {
                            fade::join(fade, part.fade.expect("opacity portion"), at);
                        }
                        if let Some(effect) = &mut last.typewriter {
                            fade::join(
                                &mut effect.reveal,
                                part.typewriter.expect("reveal portion").reveal,
                                at,
                            );
                        }
                        if let Some(effect) = &mut last.slide_in {
                            fade::join(
                                &mut effect.progress,
                                part.slide_in.expect("slide-in portion").progress,
                                at,
                            );
                        }
                        if let Some(effect) = &mut last.motion {
                            fade::join(
                                &mut effect.progress,
                                part.motion.expect("motion portion").progress,
                                at,
                            );
                        }
                        last.end = part.end;
                        continue;
                    }
                }
                merged.push(part);
            }
            for (index, part) in merged.into_iter().enumerate() {
                let mut result = cue.clone();
                result.start = part.start;
                result.end = part.end;
                result.fade = part.fade;
                result.typewriter = part.typewriter;
                result.slide_in = part.slide_in;
                result.motion = part.motion;
                if index > 0 {
                    result.id = ids.fresh();
                }
                next.push(result);
            }
        }
        self.cues = next;
        self.sort();
    }
}

fn push_part(
    parts: &mut Vec<Portion>,
    cue: &Caption,
    from: Time,
    to: Time,
    map: impl Fn(Time) -> Time,
) {
    if from >= to {
        return;
    }
    parts.push(Portion {
        start: from,
        end: to,
        fade: fade::mapped(cue, from, &map, &[]),
        typewriter: cue.mapped_typewriter(from, &map, &[]),
        slide_in: cue.mapped_slide_in(from, &map, &[]),
        motion: cue.mapped_motion(from, map, &[]),
    });
}

/// Wide arithmetic also covers retained keys before and after a trimmed cue.
fn clip_time(old: &crate::Clip, new: &crate::Clip, time: Time) -> Time {
    let offset = i128::from(time.ticks()) - i128::from(old.start.ticks());
    if old.speed.is_still() || new.speed.is_still() {
        return fade::bounded(i128::from(new.start.ticks()) + offset);
    }
    let source = i128::from(old.source_in.ticks())
        + (offset * i128::from(old.speed.ppm())).div_euclid(1_000_000);
    let numerator = (source - i128::from(new.source_in.ticks())) * 1_000_000;
    let denominator = i128::from(new.speed.ppm());
    let scaled = -(-numerator).div_euclid(denominator);
    fade::bounded(i128::from(new.start.ticks()) + scaled)
}

/// A gap follows its neighbouring clips; packing can collapse it completely.
fn gap_map(
    previous: Option<&crate::Clip>,
    following: Option<&crate::Clip>,
    after: &[Track],
) -> impl Fn(Time) -> Time + use<> {
    let find = |old: &crate::Clip| {
        after
            .iter()
            .enumerate()
            .find_map(|(track, t)| t.clips.iter().find(|c| c.id == old.id).map(|c| (track, c)))
    };
    let prev = previous.and_then(|old| find(old).map(|(track, new)| (old.end(), new.end(), track)));
    let next =
        following.and_then(|old| find(old).map(|(track, new)| (old.start, new.start, track)));
    move |time: Time| {
        let t = i128::from(time.ticks());
        fade::bounded(match (prev, next) {
            (Some((old_from, new_from, a)), Some((old_to, new_to, b)))
                if a == b && new_from <= new_to && old_from < old_to =>
            {
                let numerator = (t - i128::from(old_from.ticks()))
                    * (i128::from(new_to.ticks()) - i128::from(new_from.ticks()));
                i128::from(new_from.ticks())
                    + numerator / (i128::from(old_to.ticks()) - i128::from(old_from.ticks()))
            }
            (Some((old, new, _)), None) | (None, Some((old, new, _))) => {
                t + i128::from(new.ticks()) - i128::from(old.ticks())
            }
            _ => t,
        })
    }
}
