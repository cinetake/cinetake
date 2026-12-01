use super::*;
use ct_engine::composition::placement;
use ct_model::media::{AudioStreamInfo, MediaInfo, MediaItem, VideoStreamInfo};
use ct_model::{Editor, MediaId, Speed};

fn seconds(value: i64) -> Time {
    Time(value * 705_600_000)
}

fn fixture() -> (Project, ClipId, ClipId) {
    let mut project = Project::default();
    project.settings.canvas = [1920, 1080];
    for (id, width, height, rotation) in [(1, 1920, 1080, 0), (2, 1080, 1920, 90)] {
        project.media.push(MediaItem {
            id: MediaId(id),
            path: format!("generated-{id}.mkv").into(),
            name: format!("Video {id}"),
            cursor: None,
            info: MediaInfo {
                duration: seconds(30),
                container: "generated".into(),
                file_size: 0,
                is_still_image: false,
                video: vec![VideoStreamInfo {
                    index: 0,
                    width,
                    height,
                    rotation,
                    frame_rate: None,
                    codec: "generated".into(),
                    pixel_format: "rgba".into(),
                    bit_rate: None,
                    title: None,
                }],
                audio: vec![AudioStreamInfo {
                    index: 1,
                    sample_rate: 48_000,
                    channels: 2,
                    codec: "generated".into(),
                    bit_rate: None,
                    title: None,
                }],
            },
            provenance: None,
        });
    }
    let clip = |media| {
        Clip::new(
            seconds(2),
            seconds(8),
            ClipSource::Media {
                media: MediaId(media),
                video_stream: Some(0),
                audio_stream: Some(1),
            },
            seconds(1),
            Some(seconds(30)),
        )
    };
    let screen = project.timeline.insert_clip(0, clip(1)).unwrap();
    let mut camera = clip(2);
    camera.speed = Speed::from_factor(2.0);
    let camera = project.timeline.insert_clip(1, camera).unwrap();
    (project, screen, camera)
}

fn bounds(project: &Project, id: ClipId, at: Time) -> [f32; 4] {
    let location = project.timeline.find(id).unwrap();
    let clip = project.timeline.clip(id).unwrap();
    let corners = placement(project, clip, location.track, at)
        .unwrap()
        .transform
        .corners();
    [
        corners.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min),
        corners.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min),
        corners
            .iter()
            .map(|p| p[0])
            .fold(f32::NEG_INFINITY, f32::max),
        corners
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max),
    ]
}

#[test]
fn renderer_placement_fits_asymmetric_crop_and_rotated_camera_in_literal_slots() {
    let (mut project, screen, camera) = fixture();
    let at = project.timeline.find(camera).unwrap();
    project.timeline.tracks[at.track].clips[at.index]
        .transform
        .opacity
        .value = 0.4;
    let mut request = new_request(&project, screen, camera).unwrap();
    request.sequence.options.padding = 0.0;
    request.sequence.options.screen_crop = [0.25, 0.0, 0.0, 0.0];
    request.sequence.segments[0].preset = Preset::SideBySide;
    let output = prepare(&project, &request).unwrap().project;
    for (id, expected) in [
        (screen, [0.0, 185.0625, 946.5, 894.9375]),
        (camera, [973.5, 273.79688, 1920.0, 806.2031]),
    ] {
        let actual = bounds(&output, id, seconds(3));
        for (actual, expected) in actual.into_iter().zip(expected) {
            assert!(
                (actual - expected).abs() < 0.002,
                "{id:?}: {actual} vs {expected}"
            );
        }
    }
    assert_eq!(
        placement(
            &output,
            output.timeline.clip(camera).unwrap(),
            at.track,
            seconds(3)
        )
        .unwrap()
        .opacity,
        0.4
    );
    assert_eq!(output.settings, project.settings);
    assert_eq!(output.media, project.media);
}

#[test]
fn short_boundaries_use_composition_ticks_preserve_audio_and_one_undo() {
    let (project, screen, camera) = fixture();
    let mut request = new_request(&project, screen, camera).unwrap();
    request.begin = seconds(3);
    request.sequence.duration = seconds(4);
    request.sequence.segments = vec![
        Segment {
            start: Time::ZERO,
            preset: Preset::ScreenOnly,
            transition: Time::ZERO,
            easing: Easing::Linear,
        },
        Segment {
            start: seconds(1),
            preset: Preset::CameraOnly,
            transition: Time::MAX,
            easing: Easing::Linear,
        },
        Segment {
            start: Time(seconds(1).ticks() + 2),
            preset: Preset::SideBySide,
            transition: Time::ZERO,
            easing: Easing::Hold,
        },
    ];
    let mut editor = Editor::new(project.clone());
    assert!(
        editor
            .apply("Timed layout", |project| apply(project, &request))
            .unwrap()
    );
    let applied = editor.project().clone();
    let screen_clip = applied.timeline.clip(screen).unwrap();
    let camera_clip = applied.timeline.clip(camera).unwrap();
    assert_eq!(screen_clip.transform.opacity.at(seconds(2)), 1.0);
    assert_eq!(camera_clip.transform.opacity.at(seconds(2)), 0.0);
    assert_eq!(
        screen_clip
            .transform
            .opacity
            .at(Time(seconds(2).ticks() + 1)),
        0.0
    );
    assert_eq!(
        camera_clip
            .transform
            .opacity
            .at(Time(seconds(2).ticks() + 1)),
        1.0
    );
    assert_eq!(
        screen_clip
            .transform
            .opacity
            .at(Time(seconds(2).ticks() + 2)),
        1.0
    );
    for id in [screen, camera] {
        let before = project.timeline.clip(id).unwrap();
        let after = applied.timeline.clip(id).unwrap();
        assert_eq!(after.audio, before.audio);
        assert_eq!(
            (&after.source, after.source_in, after.speed),
            (&before.source, before.source_in, before.speed)
        );
        assert_eq!(
            after.transform.position.at(Time::ZERO),
            before.transform.position.value
        );
        assert_eq!(
            after.transform.position.at(seconds(5)),
            before.transform.position.value
        );
        assert!(
            after
                .transform
                .position
                .keyframes
                .windows(2)
                .all(|keys| keys[0].time < keys[1].time)
        );
    }
    assert_eq!(
        reopen(&applied, screen, camera).unwrap(),
        Some(request.clone())
    );
    assert!(
        !editor
            .apply("Same layout", |project| apply(project, &request))
            .unwrap()
    );
    assert!(editor.undo());
    assert_eq!(editor.project(), &project);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &applied);
}

#[test]
fn circle_is_a_literal_square_and_stale_recipe_detaches_without_changing_keys() {
    let (project, screen, camera) = fixture();
    let mut request = new_request(&project, screen, camera).unwrap();
    request.sequence.options.padding = 0.0;
    request.sequence.options.camera_shape = CameraShape::Circle;
    request.sequence.segments[0].preset = Preset::CameraOnly;
    let mut output = prepare(&project, &request).unwrap().project;
    let rect = bounds(&output, camera, seconds(3));
    for (actual, expected) in rect.into_iter().zip([420.0, 0.0, 1500.0, 1080.0]) {
        assert!((actual - expected).abs() < 0.002);
    }
    let at = output.timeline.find(camera).unwrap();
    let clip = &mut output.timeline.tracks[at.track].clips[at.index];
    assert_eq!(clip.effects.mask.unwrap().shape, MaskShape::Ellipse);
    clip.transform.position.keyframes[0].value[0] += 1.0;
    let manual = Channels::capture(clip);
    assert_eq!(reopen(&output, screen, camera), Err(Error::StaleRecipe));
    let before = output.clone();
    assert_eq!(apply(&mut output, &request), Err(Error::StaleRecipe));
    assert_eq!(output, before);
    assert!(detach(&mut output, screen, camera).unwrap());
    assert_eq!(
        Channels::capture(output.timeline.clip(camera).unwrap()),
        manual
    );
    assert!(output.timeline.clip(camera).unwrap().timed_layout.is_none());
    assert_eq!(
        new_request(&output, screen, camera),
        Err(Error::ManualAnimation)
    );
}
