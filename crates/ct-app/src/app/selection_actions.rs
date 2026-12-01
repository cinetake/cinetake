//! Lock policy shared by palette, shortcuts and a clip's effective context selection.
use crate::actions::Action;
use ct_model::{ClipId, ClipSource, Time, Timeline, timeline::MIN_CLIP_DURATION};

fn unlocked(timeline: &Timeline, ids: &[ClipId]) -> bool {
    !ids.is_empty()
        && ids.iter().all(|id| {
            timeline
                .find(*id)
                .is_some_and(|at| !timeline.tracks[at.track].locked)
        })
}

pub(super) fn enabled(
    timeline: &Timeline,
    action: Action,
    selected: &[ClipId],
    range: Option<(Time, Time)>,
    time: Time,
) -> Option<bool> {
    Some(match action {
        Action::Cut | Action::Delete | Action::RippleDelete if range.is_none() => {
            unlocked(timeline, &timeline.edit_group_ids(selected))
        }
        Action::GroupSelection => unlocked(timeline, selected),
        Action::HoldFirstFrame | Action::HoldLastFrame => {
            let videos: Vec<_> = selected
                .iter()
                .copied()
                .filter(|id| {
                    timeline
                        .clip(*id)
                        .is_some_and(ct_model::Clip::can_hold_frame)
                })
                .collect();
            let mut ids = timeline.edit_group_ids(&videos);
            ids.extend(timeline.linked_partners(&ids));
            unlocked(timeline, &ids)
        }
        Action::Ungroup => {
            matches!(selected, [id] if timeline.clip(*id)
            .is_some_and(|clip| matches!(clip.source, ClipSource::Group(_))))
                && unlocked(timeline, selected)
        }
        Action::Split => {
            let candidates = if selected.is_empty() {
                timeline.clips_at(time)
            } else {
                selected.to_vec()
            };
            let ids = timeline.edit_group_ids(&candidates);
            let explicit = ids.iter().any(|id| {
                timeline
                    .clip(*id)
                    .is_some_and(|clip| clip.edit_link.is_some())
            });
            // Legacy sync groups permit a locked part to stay uncut. Explicit edit
            // links require atomic validation of all members before any split.
            (!explicit || unlocked(timeline, &ids))
                && ids.iter().any(|id| {
                    timeline.find(*id).is_some_and(|at| {
                        let track = &timeline.tracks[at.track];
                        let clip = &track.clips[at.index];
                        !track.locked
                            && clip.start + MIN_CLIP_DURATION <= time
                            && time + MIN_CLIP_DURATION <= clip.end()
                    })
                })
        }
        _ => return None,
    })
}
