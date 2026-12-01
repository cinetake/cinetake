use ct_model::cursor::{Click, CursorSample, CursorTrack, MouseButton};
use ct_model::cursor_edit::{BuiltInCursor, CursorPathEdits, CursorReplacement};
use ct_model::{Clip, ClipSource, MediaId, Project, Time};

fn t(s: f64) -> Time {
    Time::from_seconds(s)
}
fn track() -> CursorTrack {
    CursorTrack {
        size: [100, 100],
        samples: vec![
            CursorSample {
                t: t(0.0),
                x: 10.0,
                y: 10.0,
                image: 1,
                visible: true,
            },
            CursorSample {
                t: t(1.0),
                x: 50.0,
                y: 90.0,
                image: 2,
                visible: false,
            },
            CursorSample {
                t: t(2.0),
                x: 90.0,
                y: 10.0,
                image: 3,
                visible: true,
            },
        ],
        clicks: vec![Click {
            t: t(1.0),
            x: 51.0,
            y: 91.0,
            button: MouseButton::Left,
            down: true,
        }],
        ..Default::default()
    }
}

#[test]
fn moving_deleting_and_straightening_are_source_time_edits() {
    let raw = track();
    let original = raw.clone();
    let mut edits = CursorPathEdits::default();
    edits.set_point(t(1.0), Some([0.3, 0.4])).unwrap();
    let moved = edits.apply(&raw);
    assert!((moved.at(t(1.0)).unwrap().x - 30.0).abs() < 0.0001);
    assert!((moved.at(t(1.0)).unwrap().y - 40.0).abs() < 0.0001);
    assert!((moved.clicks[0].x - 31.0).abs() < 0.0001);
    assert!((moved.clicks[0].y - 41.0).abs() < 0.0001);
    assert_eq!(moved.at(t(1.0)).unwrap().image, 2);
    assert!(!moved.at(t(1.0)).unwrap().visible);
    edits.set_point(t(1.0), None).unwrap();
    assert_eq!(edits.apply(&raw).at(t(1.0)).unwrap().y, 10.0);
    edits = CursorPathEdits::default();
    edits.straighten(&raw, t(0.0), t(2.0)).unwrap();
    assert_eq!(edits.control_points(&raw).len(), 2);
    assert_eq!(edits.apply(&raw).at(t(1.0)).unwrap().image, 2);
    assert!(!edits.apply(&raw).at(t(1.0)).unwrap().visible);
    assert_eq!(edits.apply(&raw).at(t(1.0)).unwrap().y, 10.0);
    edits.set_point(t(1.0), Some([0.5, 0.6])).unwrap();
    assert!((edits.apply(&raw).at(t(1.0)).unwrap().y - 60.0).abs() < 0.0001);
    assert_eq!(raw, original, "the recording log is immutable");
}

#[test]
fn invalid_points_and_ranges_are_rejected_atomically() {
    let mut edits = CursorPathEdits::default();
    for position in [
        [f32::NAN, 0.0],
        [f32::INFINITY, 0.0],
        [-0.1, 0.0],
        [0.0, 1.1],
    ] {
        assert!(edits.set_point(t(1.0), Some(position)).is_err());
        assert!(edits.is_empty());
    }
    assert!(edits.set_point(t(-1.0), None).is_err());
    assert!(edits.set_point(t(604_801.0), None).is_err());
    assert!(edits.straighten(&track(), t(2.0), t(1.0)).is_err());
    assert!(edits.is_empty());
}

#[test]
fn unused_fields_are_omitted_and_used_nested_features_require_six() {
    let mut p = Project::default();
    let mut clip = Clip::new(
        Time::ZERO,
        t(2.0),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        Time::ZERO,
        Some(t(8.0)),
    );
    clip.cursor.scale = 1.5;
    let id = p.timeline.insert_clip(0, clip).unwrap();
    let old = p.to_json(None).unwrap();
    assert!(!old.contains("replacement"));
    assert!(!old.contains("\"path\""));
    assert_eq!(p.required_version(), 1);
    p.timeline.tracks[0].clips[0].cursor.replacement =
        Some(CursorReplacement::BuiltIn(BuiltInCursor::Arrow));
    assert_eq!(p.required_version(), 6);
    let group = p.timeline.group_clips(&[id]).unwrap();
    assert_eq!(p.required_version(), 6);
    let json = p.to_json(None).unwrap();
    assert_eq!(Project::from_json(&json, None).unwrap(), p);
    p.timeline.at_path_mut(&[group]).unwrap().tracks[0].clips[0]
        .cursor
        .replacement = None;
    assert_eq!(p.required_version(), 4);
}

#[test]
fn split_speed_freeze_and_group_clocks_keep_source_positions() {
    let mut p = Project::default();
    let mut clip = Clip::new(
        Time::ZERO,
        t(2.0),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: None,
        },
        Time::ZERO,
        Some(t(8.0)),
    );
    clip.cursor
        .path
        .set_point(t(1.0), Some([0.3, 0.4]))
        .unwrap();
    let id = p.timeline.insert_clip(0, clip).unwrap();
    let before = p.timeline.clip(id).unwrap().cursor.clone();
    p.timeline.split(&[id], t(1.0)).unwrap();
    for c in &p.timeline.tracks[0].clips {
        assert_eq!(c.cursor, before);
    }
    let ids: Vec<_> = p.timeline.tracks[0].clips.iter().map(|c| c.id).collect();
    p.timeline
        .set_speed(&ids, ct_model::Speed::from_factor(2.0), None)
        .unwrap();
    p.timeline.freeze_frame(t(0.25), t(0.5)).unwrap();
    p.timeline
        .hold_frame(
            id,
            ct_model::Edge::Start,
            t(0.25),
            ct_model::FrameRate::FPS_30,
        )
        .unwrap();
    for c in &p.timeline.tracks[0].clips {
        assert_eq!(c.cursor, before);
    }
    let ids: Vec<_> = p.timeline.tracks[0].clips.iter().map(|c| c.id).collect();
    let group = p.timeline.group_clips(&ids).unwrap();
    for c in &p.timeline.at_path(&[group]).unwrap().tracks[0].clips {
        assert_eq!(c.cursor, before);
    }
}

#[test]
fn custom_images_participate_in_nested_dependency_rebasing() {
    let mut p = Project::default();
    let dir = std::env::temp_dir().join("cursor-project");
    let path = dir.join("cursor.png");
    let mut clip = Clip::new(
        Time::ZERO,
        t(2.0),
        ClipSource::Color([0, 0, 0, 255]),
        Time::ZERO,
        None,
    );
    clip.cursor.replacement = Some(CursorReplacement::Custom {
        path: path.clone(),
        hotspot: [0.2, 0.4],
    });
    let id = p.timeline.insert_clip(0, clip).unwrap();
    p.timeline.group_clips(&[id]).unwrap();
    let mut dependencies = Vec::new();
    p.for_each_path_mut(|p| dependencies.push(p.clone()));
    assert_eq!(dependencies, vec![path]);
    let json = p.to_json(Some(&dir)).unwrap();
    assert!(json.contains("cursor.png"));
    assert_eq!(Project::from_json(&json, Some(&dir)).unwrap(), p);
    let invalid = json.replace("0.2", "1.2");
    assert!(Project::from_json(&invalid, Some(&dir)).is_err());
}
