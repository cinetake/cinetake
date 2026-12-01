//! Generated metadata and exact ordinary-model comparison; no media file is opened.
use super::*;
use ct_model::{
    Editor, FrameRate, MediaId, MediaInfo, MediaItem, Speed, SyncGroupId,
    media::{AudioStreamInfo, VideoStreamInfo},
};
use std::path::PathBuf;

fn fixture() -> (Project, ClipId, ClipId, ClipId) {
    let mut project = Project::default();
    project.settings.frame_rate = FrameRate::new(10, 1);
    project.media.push(MediaItem {
        id: MediaId(17),
        path: PathBuf::from("declared-unopened-media.bin"),
        name: "Metadata-only fixture".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_millis(8000),
            container: "declared metadata".into(),
            file_size: 0,
            is_still_image: false,
            video: vec![VideoStreamInfo {
                index: 3,
                width: 32,
                height: 24,
                frame_rate: Some(FrameRate::FPS_60),
                codec: "fixture".into(),
                pixel_format: "fixture".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
            audio: vec![AudioStreamInfo {
                index: 11,
                sample_rate: 48000,
                channels: 2,
                codec: "fixture".into(),
                bit_rate: None,
                title: None,
            }],
        },
        provenance: None,
    });
    project.timeline = Timeline::with_tracks(3);
    let mut picture = Clip::new(
        Time::from_millis(50),
        Time::from_millis(2000),
        ClipSource::Media {
            media: MediaId(17),
            video_stream: Some(3),
            audio_stream: None,
        },
        Time::from_millis(1000),
        Some(Time::from_millis(8000)),
    );
    picture.speed = Speed::from_ppm(2_000_000);
    picture
        .transform
        .position
        .set_at(Time::ZERO, [0.0, 0.0], true);
    picture
        .transform
        .position
        .set_at(Time::from_millis(1000), [100.0, 0.0], true);
    let video = project.timeline.insert_clip(0, picture.clone()).unwrap();
    let mut sound = picture;
    sound.source = ClipSource::Media {
        media: MediaId(17),
        video_stream: None,
        audio_stream: Some(11),
    };
    let audio = project.timeline.insert_clip(1, sound).unwrap();
    project.timeline.tracks[0].clips[0].sync_group = Some(SyncGroupId(90));
    project.timeline.tracks[1].clips[0].sync_group = Some(SyncGroupId(90));
    let mut color = Clip::new(
        Time::ZERO,
        Time::from_millis(3000),
        ClipSource::Color([20, 40, 60, 255]),
        Time::ZERO,
        None,
    );
    color.transform.scale.set_at(Time::ZERO, 1.0, true);
    color
        .transform
        .scale
        .set_at(Time::from_millis(3000), 2.0, true);
    let static_clip = project.timeline.insert_clip(2, color).unwrap();
    project
        .timeline
        .add_marker(Time::from_millis(600), "Retained shifted marker");
    project.timeline.captions.add(
        Time::from_millis(100),
        Time::from_millis(1200),
        "Retained manual cue".into(),
    );
    (project, video, audio, static_clip)
}
fn bytes(project: &Project) -> Vec<u8> {
    serde_json::to_vec(project).unwrap()
}

#[test]
fn freeze_frame_matches_ordinary_pause_still_clocks_keys_and_one_undo() {
    let (original, video, audio, static_clip) = fixture();
    let at = Time::from_millis(550);
    let length = Time::from_millis(250);
    let mut expected = original.clone();
    let expected_ids = expected.timeline.freeze_frame(at, length).unwrap();
    let mut editor = Editor::new(original.clone());
    let ids = editor
        .apply("explicit freeze", |project| freeze(project, at, length))
        .unwrap();
    assert_eq!(ids, expected_ids);
    assert_eq!(editor.project(), &expected);
    assert_eq!(ids.len(), 1);
    let still = editor.project().timeline.clip(ids[0]).unwrap();
    assert_eq!(
        (still.start, still.duration, still.source_in, still.speed),
        (at, length, Time::from_millis(2000), Speed::STILL)
    );
    assert_eq!(still.transform.position.value, [50.0, 0.0]);
    assert!(matches!(
        still.source,
        ClipSource::Media {
            video_stream: Some(3),
            audio_stream: None,
            ..
        }
    ));
    let left = editor.project().timeline.clip(video).unwrap();
    assert_eq!(
        (left.start, left.duration, left.source_in),
        (
            Time::from_millis(50),
            Time::from_millis(500),
            Time::from_millis(1000)
        )
    );
    let right = editor.project().timeline.tracks[0]
        .clips
        .iter()
        .find(|clip| clip.id != video && !clip.is_still())
        .unwrap();
    assert_eq!(
        (right.start, right.duration, right.source_in, right.speed),
        (
            Time::from_millis(800),
            Time::from_millis(1500),
            Time::from_millis(2000),
            Speed::from_ppm(2_000_000)
        )
    );
    let paused_left = editor.project().timeline.clip(audio).unwrap();
    assert_eq!(paused_left.duration, Time::from_millis(500));
    let paused_right = editor.project().timeline.tracks[1]
        .clips
        .iter()
        .find(|clip| clip.id != audio)
        .unwrap();
    assert_eq!(
        (paused_right.start, paused_right.source_in),
        (Time::from_millis(800), Time::from_millis(2000))
    );
    let color = editor.project().timeline.clip(static_clip).unwrap();
    assert_eq!(color.duration, Time::from_millis(3250));
    assert_eq!(
        color.transform.scale.keyframes.last().unwrap().time,
        Time::from_millis(3250)
    );
    assert_eq!(
        editor.project().timeline.markers[0].time,
        Time::from_millis(850)
    );
    assert!(editor.undo());
    assert_eq!(editor.project(), &original);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &expected);
}

#[test]
fn hold_frame_uses_saved_project_grid_with_trimmed_double_speed_source_frames() {
    let (original, video, _, _) = fixture();
    let rate = original.settings.frame_rate;
    let length = Time::from_millis(200);
    for (edge, source, start) in [
        (Edge::Start, Time::from_millis(1100), Time::from_millis(50)),
        (Edge::End, Time::from_millis(4900), Time::from_millis(2050)),
    ] {
        let mut expected = original.clone();
        let normal = expected
            .timeline
            .hold_frames(&[video], edge, length, rate)
            .unwrap();
        let mut actual = original.clone();
        let ids = hold(&mut actual, &[video], edge, length, rate).unwrap();
        assert_eq!(ids, normal);
        assert_eq!(actual, expected);
        assert_eq!(ids.len(), 1);
        let still = actual.timeline.clip(ids[0]).unwrap();
        assert_eq!(
            (still.start, still.duration, still.source_in, still.speed),
            (start, length, source, Speed::STILL)
        );
        assert_eq!(actual.media, original.media);
        assert_eq!(actual.settings, original.settings);
    }
}

#[test]
fn frame_holds_refuse_locked_partial_targets_bad_binding_and_unsafe_clocks_without_publication() {
    let (original, video, audio, color) = fixture();
    for reason in 0..6 {
        let mut actual = original.clone();
        match reason {
            0 => actual.timeline.tracks[1].locked = true,
            1 => actual.timeline.tracks[2].clips[0].id = video,
            2 => actual.media[0].info.video[0].index = 0,
            3 => actual.timeline.tracks[0].clips[0].source_in = Time(i64::MAX),
            4 => {
                actual.timeline.tracks[2].clips[0].transform.scale.keyframes[1].time =
                    Time(i64::MAX)
            }
            5 => actual.timeline.tracks[0].clips[0].source_len = None,
            _ => unreachable!(),
        }
        let before = bytes(&actual);
        assert!(freeze(&mut actual, Time::from_millis(550), Time::from_millis(250)).is_err());
        assert!(
            hold(
                &mut actual,
                &[video],
                Edge::End,
                Time::from_millis(200),
                FrameRate::new(10, 1)
            )
            .is_err()
        );
        assert_eq!(bytes(&actual), before);
    }
    for requested in [
        vec![],
        vec![video, video],
        vec![ClipId(0)],
        vec![audio],
        vec![color],
    ] {
        let mut actual = original.clone();
        assert!(
            hold(
                &mut actual,
                &requested,
                Edge::Start,
                Time::from_millis(200),
                original.settings.frame_rate
            )
            .is_err()
        );
        assert_eq!(actual, original);
    }
    for (at, length) in [
        (Time(-1), Time::from_millis(1)),
        (Time::ZERO, Time(1)),
        (Time::ZERO, Time(i64::MAX)),
    ] {
        let mut actual = original.clone();
        assert!(freeze(&mut actual, at, length).is_err());
        assert_eq!(actual, original);
    }
    let mut actual = original.clone();
    assert!(
        hold(
            &mut actual,
            &[video],
            Edge::End,
            Time::from_millis(200),
            FrameRate { num: 0, den: 1 }
        )
        .is_err()
    );
    assert_eq!(actual, original);
    actual.timeline.add_track(3);
    actual.timeline.tracks[3].locked = true;
    assert!(
        freeze(&mut actual, Time::from_millis(550), Time::from_millis(250)).is_ok(),
        "an empty locked track does not own material to shift"
    );
}
