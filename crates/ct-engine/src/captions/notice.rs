//! Whether the actual flattened static subtitle output loses caption animation.

use ct_model::{Project, Time};

/// Uses the same visibility, nested clocks and half-open ranges as subtitle_track.
/// Animation is inspected only for presence; its local curve is not sampled on
/// the flattened root interval (which would change nested/trimmed source clocks).
pub fn static_output_omits_animation(project: &Project, range: (Time, Time)) -> bool {
    if range.0 >= range.1 {
        return false;
    }
    let mut omitted = false;
    crate::nested_captions::visit(project, |cue, (start, end)| {
        omitted |= cue.has_visual_animation() && start < range.1 && range.0 < end;
    });
    omitted
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::{Clip, ClipSource, Group, Speed, Timeline, captions::CaptionFade};

    fn ms(value: i64) -> Time {
        Time::from_millis(value)
    }

    #[test]
    fn notice_matches_flattened_visible_trimmed_and_frozen_output() {
        let mut child = Timeline::with_tracks(1);
        let id = child.captions.add(Time::ZERO, ms(1000), "animated".into());
        child.captions.cue_mut(id).unwrap().fade = Some(CaptionFade::preset(ms(1000)));
        let mut project = Project::default();
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    ms(2000),
                    ms(500),
                    ClipSource::Group(Box::new(Group::new(child))),
                    ms(500),
                    Some(ms(1000)),
                ),
            )
            .unwrap();
        assert!(!static_output_omits_animation(
            &project,
            (Time::ZERO, ms(2000))
        ));
        assert!(static_output_omits_animation(
            &project,
            (ms(2000), ms(2100))
        ));
        assert!(!static_output_omits_animation(
            &project,
            (ms(2500), ms(3000))
        ));
        project.timeline.tracks[0].hidden = true;
        assert!(!static_output_omits_animation(
            &project,
            (Time::ZERO, ms(3000))
        ));
        project.timeline.tracks[0].hidden = false;
        project.timeline.tracks[0].clips[0].speed = Speed::STILL;
        assert!(static_output_omits_animation(
            &project,
            (ms(2100), ms(2200))
        ));
        project.timeline.tracks[0].clips[0].source_in = ms(1000);
        assert!(!static_output_omits_animation(
            &project,
            (Time::ZERO, ms(3000))
        ));
    }

    #[test]
    fn static_cues_and_empty_or_touching_ranges_do_not_warn() {
        let mut project = Project::default();
        let id = project
            .timeline
            .captions
            .add(ms(100), ms(200), "cue".into());
        assert!(!static_output_omits_animation(
            &project,
            (Time::ZERO, ms(1000))
        ));
        project.timeline.captions.cue_mut(id).unwrap().fade = Some(CaptionFade::preset(ms(100)));
        assert!(!static_output_omits_animation(&project, (ms(200), ms(300))));
        assert!(!static_output_omits_animation(
            &project,
            (Time::ZERO, ms(100))
        ));
        assert!(!static_output_omits_animation(&project, (ms(150), ms(150))));
        assert!(static_output_omits_animation(&project, (ms(150), ms(151))));
    }
}
