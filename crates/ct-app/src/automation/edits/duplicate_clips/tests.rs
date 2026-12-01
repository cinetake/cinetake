//! Generated metadata only; Root owns the connected actual MCP/render route.
use super::*;
use ct_model::{Clip, MediaId, Speed, Timeline};

fn fixture() -> (Project, Vec<ClipId>) {
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(3);
    let mut ids = Vec::new();
    for (track, duration) in [(0, 2000), (1, 1500)] {
        ids.push(
            project
                .timeline
                .insert_clip(
                    track,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(duration),
                        ClipSource::Media {
                            media: MediaId(track as u64 + 1),
                            video_stream: Some(0),
                            audio_stream: None,
                        },
                        Time::ZERO,
                        Some(Time::from_millis(4000)),
                    ),
                )
                .unwrap(),
        );
    }
    project.timeline.link_clips(&ids).unwrap();
    project
        .timeline
        .insert_clip(
            2,
            Clip::new(
                Time::from_millis(500),
                Time::from_millis(500),
                ClipSource::Color([7, 11, 13, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.captions.add(
        Time::ZERO,
        Time::from_millis(1000),
        "Retained caption".into(),
    );
    project
        .timeline
        .add_marker(Time::from_millis(500), "Retained marker");
    (project, ids)
}

#[test]
fn duplicate_uses_the_ordinary_route_closure_pending_ids_and_neutral_fallback_exactly() {
    let (mut project, ids) = fixture();
    project.timeline.tracks[1].magnetic = true;
    let pending = project.timeline.new_clip_id();
    let before = project.clone();
    let mut expected = before.clone();
    let expected_created = crate::duplication::duplicate(&mut expected, &[ids[0]]).unwrap();
    let created = duplicate(&mut project, &[U64(ids[0].0)]).unwrap();
    assert_eq!(created, expected_created);
    assert_eq!(
        project, expected,
        "the UI route owns copy/relationship/track semantics"
    );
    assert_eq!(
        created.len(),
        2,
        "an explicit partner is copied without UI selection rewriting"
    );
    assert!(project.timeline.tracks.len() > before.timeline.tracks.len());
    assert!(project.timeline.tracks.len() <= before.timeline.tracks.len() + MAX_EDIT_CLIPS);
    for (source, copy) in ids.iter().zip(&created) {
        let old = before.timeline.clip(*source).unwrap();
        let new = project.timeline.clip(*copy).unwrap();
        assert_eq!(new.start, Time::from_millis(2000));
        assert_eq!(new.source, old.source);
        assert_eq!(new.duration, old.duration);
        assert_ne!(
            *copy, pending,
            "the model retains pending runtime ID custody"
        );
        assert_eq!(project.timeline.clip(*source), Some(old));
    }
    assert_eq!(
        &project.timeline.tracks[..before.timeline.tracks.len()],
        &before.timeline.tracks
    );
    assert_eq!(project.timeline.captions, before.timeline.captions);
    assert_eq!(project.timeline.markers, before.timeline.markers);
    project.timeline.validate().unwrap();
}

#[test]
fn unsafe_missing_duplicate_locked_nested_or_unrepresentable_requests_refuse_unchanged() {
    let (baseline, ids) = fixture();
    for reason in 0..8 {
        let mut project = baseline.clone();
        let mut requested = vec![U64(ids[0].0)];
        match reason {
            0 => requested.clear(),
            1 => requested.push(requested[0]),
            2 => requested = vec![U64(u64::MAX)],
            3 => project.timeline.tracks[1].locked = true,
            4 => {
                // Saved sync custody is discovered even when the ordinary helper
                // filters a locked track; no partial original group is copied.
                let group = project.timeline.new_sync_group_id();
                project.timeline.tracks[0].clips[0].sync_group = Some(group);
                project.timeline.tracks[1].clips[0].sync_group = Some(group);
                project.timeline.tracks[0].clips[0].edit_link = None;
                project.timeline.tracks[1].clips[0].edit_link = None;
                project.timeline.tracks[1].locked = true;
            }
            5 => {
                project.timeline.tracks[0].clips[0].source_len = Some(Time::MAX);
                project.timeline.tracks[0].clips[0].speed = Speed::from_ppm(100_000);
            }
            6 => project.timeline.tracks[0].clips[0].start = Time::MAX,
            _ => {
                project.timeline.tracks[0].clips[0].source =
                    ClipSource::Group(Box::new(ct_model::Group::new(Timeline::with_tracks(1))))
            }
        }
        let before = project.clone();
        assert!(
            duplicate(&mut project, &requested).is_err(),
            "reason {reason}"
        );
        assert_eq!(
            project, before,
            "reason {reason} must preserve the complete project"
        );
        let mut expected = before.timeline.clone();
        assert_eq!(
            project.timeline.new_clip_id(),
            expected.new_clip_id(),
            "failed admission must retain pending allocation lineage"
        );
    }
}
