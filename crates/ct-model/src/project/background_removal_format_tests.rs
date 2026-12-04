//! Format 52: background removal is written only when used; older files load and save
//! unchanged, and a clip inside a group raises the version too.

use super::*;
use crate::effects::BackgroundRemoval;
use crate::{Clip, ClipSource, Group, MediaId, Time};

fn video_clip(removal: Option<BackgroundRemoval>) -> Clip {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_seconds(2.0),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        Time::ZERO,
        None,
    );
    clip.effects.background_removal = removal;
    clip
}

fn project(clip: Clip) -> Project {
    let mut project = Project::default();
    project.timeline.insert_clip(0, clip).unwrap();
    project
}

#[test]
fn unused_background_removal_keeps_the_older_version_and_bytes() {
    let plain = project(video_clip(None));
    assert!(plain.required_version() < BACKGROUND_REMOVAL_VERSION);
    let json = plain.to_json(None).unwrap();
    assert!(!json.contains("background_removal"), "{json}");
}

#[test]
fn background_removal_needs_format_52_and_round_trips() {
    let removal = BackgroundRemoval {
        edge: 0.25,
        softness: 0.4,
    };
    let project = project(video_clip(Some(removal)));
    assert_eq!(project.required_version(), 52);
    let json = project.to_json(None).unwrap();
    assert!(json.contains("\"version\": 52,"), "{json}");
    assert!(json.contains("background_removal"), "{json}");
    let restored = Project::from_json(&json, None).unwrap();
    assert_eq!(restored.timeline, project.timeline);
}

#[test]
fn background_removal_inside_a_group_needs_format_52() {
    // A default project's timeline has the default tracks to insert into.
    let mut inner = Project::default().timeline;
    inner
        .insert_clip(0, video_clip(Some(BackgroundRemoval::default())))
        .unwrap();
    let group = Clip::new(
        Time::ZERO,
        Time::from_seconds(2.0),
        ClipSource::Group(Box::new(Group::new(inner))),
        Time::ZERO,
        None,
    );
    assert_eq!(project(group).required_version(), 52);
}
