//! Format 47: caption entrance motion is written only when used, keeps its phase
//! through timing edits and groups, and older files load unchanged.

use ct_model::{
    Clip, ClipSource, Group, Project, ProjectError, Time,
    captions::{CaptionMotion, CaptionMotionStyle},
};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

#[test]
fn format_47_only_when_a_cue_has_motion_and_unused_files_keep_their_bytes() {
    let mut project = Project::default();
    let id = project
        .timeline
        .captions
        .add(ms(100), ms(1100), "Moving cue".into());
    let default_bytes = project.to_json(None).unwrap();
    assert_eq!(project.required_version(), 3);
    assert!(!default_bytes.contains("motion"));

    for style in CaptionMotionStyle::ALL {
        let mut moving = project.clone();
        moving.timeline.captions.cue_mut(id).unwrap().motion =
            Some(CaptionMotion::preset(style, ms(1000)));
        assert_eq!(moving.required_version(), 47, "{style:?}");
        let json = moving.to_json(None).unwrap();
        assert!(json.contains("\"version\": 47,"), "{json}");
        let loaded = Project::from_json(&json, None).unwrap();
        assert_eq!(loaded, moving);
        assert_eq!(loaded.to_json(None).unwrap(), json, "save/reopen is stable");

        // Removing the motion writes exactly the older bytes again.
        let mut removed = loaded;
        removed.timeline.captions.cue_mut(id).unwrap().motion = None;
        assert_eq!(removed.to_json(None).unwrap(), default_bytes);

        // A format 46 file cannot hold it.
        let mut old: serde_json::Value = serde_json::from_str(&json).unwrap();
        old["version"] = 46.into();
        assert!(matches!(
            Project::from_json(&old.to_string(), None),
            Err(ProjectError::Invalid(message))
                if message.contains("caption entrance motion requires format 47")
        ));
    }

    // Older files without motion load unchanged and stay old.
    let loaded = Project::from_json(&default_bytes, None).unwrap();
    assert_eq!(loaded.required_version(), 3);
    assert_eq!(loaded.to_json(None).unwrap(), default_bytes);
}

#[test]
fn nested_group_motion_needs_format_47_and_round_trips() {
    let mut inner = Project::default();
    let id = inner
        .timeline
        .captions
        .add(Time::ZERO, ms(2000), "Grouped".into());
    inner.timeline.captions.cue_mut(id).unwrap().motion = Some(CaptionMotion::new(
        CaptionMotionStyle::Rise,
        ms(2000),
        ms(600),
        true,
    ));
    let mut nested = Project::default();
    nested
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(2000),
                ClipSource::Group(Box::new(Group::new(inner.timeline))),
                Time::ZERO,
                Some(ms(2000)),
            ),
        )
        .unwrap();
    assert!(nested.timeline.uses_caption_motion());
    assert_eq!(nested.required_version(), 47);
    let json = nested.to_json(None).unwrap();
    assert_eq!(Project::from_json(&json, None).unwrap(), nested);
    let mut old: serde_json::Value = serde_json::from_str(&json).unwrap();
    old["version"] = 46.into();
    assert!(Project::from_json(&old.to_string(), None).is_err());
}

#[test]
fn motion_keeps_its_phase_through_split_retime_and_invalid_keys_are_refused() {
    let mut project = Project::default();
    let track = &mut project.timeline.captions;
    let id = track.add(ms(100), ms(1100), "Whole cue".into());
    track.cue_mut(id).unwrap().motion = Some(CaptionMotion::new(
        CaptionMotionStyle::Pop,
        ms(1000),
        ms(400),
        false,
    ));
    track.split_at(ms(300));
    let tail = &track.cues[1];
    assert_eq!(tail.start, ms(300));
    let motion = tail.motion.as_ref().unwrap();
    assert_eq!(motion.style, CaptionMotionStyle::Pop);
    assert_eq!(
        motion.progress_at(Time::ZERO),
        0.5,
        "continues mid-entrance"
    );
    assert_eq!(motion.progress_at(ms(200)), 1.0);
    // A head without the second half keeps its own (unfinished) entrance.
    assert_eq!(
        track.cues[0].motion.as_ref().unwrap().progress_at(ms(199)),
        0.4975
    );
    track.map_times(|t| Time(t.ticks() * 2));
    let tail = &track.cues[1];
    assert_eq!(tail.start, ms(600));
    assert_eq!(tail.motion.as_ref().unwrap().progress_at(ms(200)), 0.75);
    assert!(tail.has_visual_animation());
    project.timeline.validate().unwrap();

    // Keys out of the time range refuse the timeline like the other curves.
    let mut broken = project.clone();
    let cue = &mut broken.timeline.captions.cues[1];
    cue.motion.as_mut().unwrap().progress.opacity.keyframes[0].time = Time(i64::MAX);
    assert!(broken.timeline.validate().is_err());
}
