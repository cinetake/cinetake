//! Generated saved metadata only; the shared renderer/model behavior is unchanged.
use super::*;
use ct_model::{
    Clip, Editor, FrameRate, MediaId, MediaInfo, MediaItem, Speed, Timeline, media::VideoStreamInfo,
};

fn fixture() -> (Project, ClipId, ClipId, ClipId) {
    let mut project = Project::default();
    project.media.push(MediaItem {
        id: MediaId(17),
        path: "unopened-generated-still-length-metadata.bin".into(),
        name: "Declared metadata fixture".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_millis(6000),
            container: "metadata only".into(),
            file_size: 0,
            is_still_image: false,
            video: vec![VideoStreamInfo {
                index: 3,
                width: 32,
                height: 24,
                frame_rate: Some(FrameRate::FPS_60),
                codec: "declared".into(),
                pixel_format: "declared".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
            audio: vec![],
        },
        provenance: None,
    });
    project.timeline = Timeline::with_tracks(3);
    let mut still = Clip::new(
        Time::from_millis(1000),
        Time::from_millis(250),
        ClipSource::Media {
            media: MediaId(17),
            video_stream: Some(3),
            audio_stream: None,
        },
        Time::from_millis(2000),
        Some(Time::from_millis(6000)),
    );
    still.speed = Speed::STILL;
    let first = project.timeline.insert_clip(0, still.clone()).unwrap();
    still.start += Time(1);
    still.source_in = Time::from_millis(3000);
    let second = project.timeline.insert_clip(1, still).unwrap();
    let moving = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(1500),
                Time::from_millis(1000),
                ClipSource::Media {
                    media: MediaId(17),
                    video_stream: Some(3),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(Time::from_millis(6000)),
            ),
        )
        .unwrap();
    project.timeline.captions.add(
        Time::from_millis(1500),
        Time::from_millis(1800),
        "manual cue".into(),
    );
    project
        .timeline
        .add_marker(Time::from_millis(2500), "retained marker");
    (project, first, second, moving)
}

#[test]
fn still_length_grow_shrink_matches_normal_model_source_frames_and_single_history_steps() {
    let (original, first, second, moving) = fixture();
    let mut expected = original.clone();
    expected
        .timeline
        .set_still_length(first, Time::from_millis(500))
        .unwrap();
    let mut editor = Editor::new(original.clone());
    let ids = editor
        .apply("grow existing stills", |project| {
            set(project, first, Time::from_millis(500))
        })
        .unwrap();
    assert_eq!(ids, vec![first, second]);
    assert_eq!(editor.project(), &expected);
    assert_eq!(
        editor.project().timeline.clip(moving).unwrap().start,
        Time::from_millis(1750)
    );
    assert_eq!(
        editor.project().timeline.clip(first).unwrap().source_in,
        Time::from_millis(2000)
    );
    assert_eq!(
        editor.project().timeline.clip(second).unwrap().source_in,
        Time::from_millis(3000)
    );
    assert_eq!(
        (
            editor.project().timeline.captions.cues[0].start,
            editor.project().timeline.captions.cues[0].end
        ),
        (Time::from_millis(1750), Time::from_millis(2050))
    );
    let history = (editor.revision(), editor.undo_id(), editor.redo_id());
    assert_eq!(
        editor
            .apply("unchanged stills", |project| set(
                project,
                first,
                Time::from_millis(500)
            ))
            .unwrap(),
        vec![first, second]
    );
    assert_eq!(
        (editor.revision(), editor.undo_id(), editor.redo_id()),
        history
    );
    assert_eq!(editor.project(), &expected);
    assert!(editor.undo());
    assert_eq!(editor.project(), &original);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &expected);
    expected
        .timeline
        .set_still_length(first, Time::from_millis(100))
        .unwrap();
    editor
        .apply("shrink existing stills", |project| {
            set(project, first, Time::from_millis(100))
        })
        .unwrap();
    assert_eq!(editor.project(), &expected);
    assert_eq!(
        editor.project().timeline.clip(moving).unwrap().start,
        Time::from_millis(1350)
    );
    assert_eq!(
        editor.project().timeline.markers[0].time,
        Time::from_millis(2350)
    );
}

#[test]
fn still_length_bad_target_locks_and_unsafe_clocks_never_publish_or_normalize_noops() {
    let (original, first, _, moving) = fixture();
    for reason in 0..7 {
        let mut project = original.clone();
        let mut target = first;
        let mut length = Time::from_millis(500);
        match reason {
            0 => project.timeline.tracks[0].locked = true,
            1 => project.timeline.tracks[1].locked = true,
            2 => target = moving,
            3 => target = ClipId(0),
            4 => length = Time::ZERO,
            5 => length = Time(i64::MAX),
            6 => project.timeline.tracks[1].clips[0].id = first,
            _ => unreachable!(),
        }
        let before = project.clone();
        assert!(set(&mut project, target, length).is_err(), "reason{reason}");
        assert_eq!(project, before);
        if reason < 2 {
            assert!(set(&mut project, first, Time::from_millis(250)).is_err());
            assert_eq!(project, before);
        }
    }
    let mut project = original;
    let before = project.clone();
    assert_eq!(
        set(&mut project, first, Time::from_millis(250)).unwrap()[0],
        first
    );
    assert_eq!(project, before);
}
