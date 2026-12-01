//! Canvas crop fractions follow the existing composition path through export.
use ct_app::ui::stage::crop::{self, Grab};
use ct_engine::export::{ExportJob, ExportKind, export, render_frame};
use ct_model::{Clip, ClipSource, FrameRate, Project, Time};
use std::sync::atomic::AtomicBool;

#[test]
fn cropped_rotated_group_with_perspective_matches_encoded_pixels() {
    let mut project = Project::default();
    project.settings.canvas = [160, 120];
    project.settings.background = [0, 0, 0, 255];
    let id = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Color([30, 180, 240, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let group = project.timeline.group_clips(&[id]).unwrap();
    let at = project.timeline.find(group).unwrap();
    let transform = &mut project.timeline.tracks[at.track].clips[at.index].transform;
    transform.scale.value = 0.8;
    transform.rotation.value = 18.0;
    transform.crop =
        ct_model::Animatable::constant(crop::drag([0.0; 4], Grab::Corner(0), [0.25, 0.2]));
    let mut pin = ct_model::motion::CornerPin::default();
    pin.points[1].value = [0.9, 0.1];
    transform.corner_pin = Some(pin);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("crop.mkv");
    let gpu = ct_render::headless_device().unwrap();
    let time = Time::from_seconds(0.5);
    let expected = render_frame(&project, time, [160, 120], Some(&gpu)).unwrap();
    let job = ExportJob {
        path: path.clone(),
        range: (Time::ZERO, Time::from_seconds(1.0)),
        size: [160, 120],
        frame_rate: FrameRate::new(2, 1),
        mux: ct_media::MuxOptions {
            container: ct_media::Container::Matroska,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        chapters: true,
        kind: ExportKind::Video {
            encoder: "ffv1".into(),
            rate: ct_media::RateControl::Quality(0),
            preset: None,
            keyframe_interval: None,
            audio: None,
            passes: Default::default(),
            software_fallback: None,
        },
        mark_synthetic: true,
    };
    export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    let mut decoder = ct_media::VideoDecoder::open(&path, None).unwrap();
    let actual = decoder.frame_at(time).unwrap().unwrap();
    let error = actual
        .rgba
        .iter()
        .zip(&expected)
        .map(|(a, b)| f64::from(a.abs_diff(*b)))
        .sum::<f64>()
        / expected.len() as f64;
    assert!(error < 1.0, "preview/export difference {error}");
    let pixels = expected.as_chunks::<4>().0;
    assert!(pixels.iter().any(|p| p[1] > 170 && p[2] > 230));
    assert!(pixels.iter().filter(|p| p[..3] == [0, 0, 0]).count() > pixels.len() / 2);
}
