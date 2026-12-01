//! Pure density references cover stream geometry and nested clocks independently
//! of decoder metadata and GPU rasterization.
use super::*;
use ct_engine::media_demand::{MAX_EDGE, MAX_PIXELS, for_project};
use ct_model::{Group, MediaInfo, Timeline, VideoStreamInfo};

fn project() -> Project {
    let mut project = Project::default();
    project.settings.canvas = [160, 80];
    let media = project.new_media_id();
    let stream = |index, width, height| VideoStreamInfo {
        index,
        width,
        height,
        frame_rate: None,
        codec: "test".into(),
        pixel_format: "rgba".into(),
        rotation: 0,
        bit_rate: None,
        title: None,
    };
    project.media.push(MediaItem {
        id: media,
        path: "not-opened.ppm".into(),
        name: "Selected stream".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_seconds(10.0),
            container: "test".into(),
            video: vec![stream(0, 128, 64), stream(7, 2560, 1280)],
            audio: vec![],
            file_size: 0,
            is_still_image: true,
        },
        provenance: None,
    });
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(10.0),
                ClipSource::Media {
                    media,
                    video_stream: Some(7),
                    audio_stream: None,
                },
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.camera = Some(CompositionCamera {
        view: Animatable::constant(CameraView {
            center: [0.5; 2],
            extent: 0.5,
        }),
    });
    project
}

fn sizes(project: &Project, time: Time) -> Vec<(u32, u32)> {
    let mut values: Vec<_> = for_project(project, time, [1.0; 2], (160, 160), MAX_EDGE)
        .into_values()
        .collect();
    values.sort_unstable();
    values
}

#[test]
fn rotated_selected_stream_and_crop_use_raw_decoder_axes() {
    let mut project = project();
    assert_eq!(sizes(&project, Time::ZERO), vec![(320, 160)]);
    for rotation in [90, 180, 270] {
        project.media[0].info.video[1].rotation = rotation;
        project.settings.canvas = if rotation == 180 {
            [160, 80]
        } else {
            [80, 160]
        };
        // Crop changes the visible region, not its source pixel density.
        project.timeline.tracks[0].clips[0].transform.crop.value = [0.1, 0.2, 0.3, 0.4];
        assert_eq!(
            sizes(&project, Time::ZERO),
            vec![(320, 160)],
            "rotation {rotation}"
        );
    }
}

#[test]
fn absent_identity_exempt_hidden_and_inactive_cameras_keep_legacy_policy() {
    let mut project = project();
    project.timeline.tracks[0].camera_exempt = true;
    assert!(sizes(&project, Time::ZERO).is_empty());
    project.timeline.tracks[0].camera_exempt = false;
    project.timeline.tracks[0].hidden = true;
    assert!(sizes(&project, Time::ZERO).is_empty());
    project.timeline.tracks[0].hidden = false;
    assert!(sizes(&project, Time::from_seconds(11.0)).is_empty());
    project.timeline.camera = Some(CompositionCamera::default());
    assert!(sizes(&project, Time::ZERO).is_empty());
    project.timeline.camera = None;
    assert!(sizes(&project, Time::ZERO).is_empty());
}

#[test]
fn nested_canvas_fit_parent_scale_and_both_cameras_compose_before_density() {
    let mut project = project();
    let mut child = project.timeline.clone();
    child.tracks[0].clips[0].transform.crop.value = [0.1, 0.2, 0.3, 0.4];
    project.timeline = Timeline::with_tracks(1);
    project.timeline.camera = Some(CompositionCamera {
        view: Animatable::constant(CameraView {
            center: [0.5; 2],
            extent: 0.5,
        }),
    });
    let mut wrapper = Clip::new(
        Time::ZERO,
        Time::from_seconds(10.0),
        ClipSource::Group(Box::new(Group {
            timeline: child,
            canvas: Some([320, 160]),
        })),
        Time::ZERO,
        None,
    );
    wrapper.transform.scale.value = 2.0;
    wrapper.transform.crop.value = [0.1, 0.2, 0.3, 0.4];
    project.timeline.insert_clip(0, wrapper).unwrap();
    assert_eq!(sizes(&project, Time::ZERO), vec![(1280, 640)]);
}

#[test]
fn nested_camera_samples_wrapper_source_clock_including_frozen_groups() {
    let mut project = project();
    let mut child = project.timeline.clone();
    let view = &mut child.camera.as_mut().unwrap().view;
    view.set_at(Time::ZERO, CameraView::default(), true);
    view.set_at(
        Time::from_seconds(2.0),
        CameraView {
            center: [0.5; 2],
            extent: 0.25,
        },
        true,
    );
    project.timeline = Timeline::with_tracks(1);
    let mut wrapper = Clip::new(
        Time::ZERO,
        Time::from_seconds(4.0),
        ClipSource::Group(Box::new(Group::new(child))),
        Time::from_seconds(2.0),
        None,
    );
    wrapper.speed = ct_model::Speed::STILL;
    project.timeline.insert_clip(0, wrapper).unwrap();
    assert_eq!(sizes(&project, Time::ZERO), vec![(640, 320)]);
    assert_eq!(sizes(&project, Time::from_seconds(3.0)), vec![(640, 320)]);
}

#[test]
fn native_pixel_and_gpu_limits_bound_all_overrides() {
    let mut project = project();
    project.media[0].info.video[1].width = 16384;
    project.media[0].info.video[1].height = 8192;
    project.timeline.camera.as_mut().unwrap().view.value.extent = 0.05;
    project.timeline.tracks[0].clips[0].transform.scale.value = 100.0;
    for gpu_limit in [2048, MAX_EDGE, 16384] {
        let values = for_project(&project, Time::ZERO, [1.0; 2], (160, 80), gpu_limit);
        let &(w, h) = values.values().next().unwrap();
        assert!(w <= gpu_limit.min(MAX_EDGE) && h <= gpu_limit.min(MAX_EDGE));
        assert!(u64::from(w) * u64::from(h) <= MAX_PIXELS);
    }
}
