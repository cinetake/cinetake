//! Nonstandard output aspect ratios preserve scoped mattes and group composition.

use ct_engine::export::{ExportJob, ExportKind, OutputFit, export, render_frame_with_fit};
use ct_media::{Container, MuxOptions, RateControl, VideoDecoder};
use ct_model::{
    Annotation, Clip, ClipSource, FrameRate, Group, Project, Time,
    annotation::ShapeKind,
    matte::{Matte, MatteMode, MatteSource},
};
use std::sync::atomic::AtomicBool;

fn clip(source: ClipSource) -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_seconds(1.0),
        source,
        Time::ZERO,
        None,
    )
}

fn project() -> Project {
    let mut project = Project::default();
    project.settings.canvas = [128, 64];
    project.settings.background = [0, 0, 255, 255];
    let mut child = project.timeline.clone();
    let mut green = clip(ClipSource::Color([0, 255, 0, 255]));
    green.effects.matte = Some(Matte {
        source: MatteSource::Track(child.tracks[1].id),
        mode: MatteMode::Alpha,
    });
    child.insert_clip(0, green).unwrap();
    let mut rectangle = Annotation::shape(ShapeKind::Rectangle, [255; 4]);
    rectangle.size = [64.0, 64.0];
    let mut mask = clip(ClipSource::Annotation(Box::new(rectangle)));
    mask.transform.position.value = [-32.0, 0.0];
    child.insert_clip(1, mask).unwrap();
    child.tracks[1].hidden = true;
    let mut outer = project.timeline.clone();
    outer
        .insert_clip(
            0,
            clip(ClipSource::Group(Box::new(Group {
                timeline: child,
                canvas: Some([128, 64]),
            }))),
        )
        .unwrap();
    project
        .timeline
        .insert_clip(
            0,
            clip(ClipSource::Group(Box::new(Group {
                timeline: outer,
                canvas: None,
            }))),
        )
        .unwrap();
    project
}

#[test]
fn portrait_fit_preserves_nested_hidden_mattes_and_matches_exported_video() {
    let gpu = ct_render::headless_device().unwrap();
    let project = project();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("group-fit-{stamp}"));
    std::fs::create_dir_all(&dir).unwrap();
    for fit in [OutputFit::Contain, OutputFit::Cover, OutputFit::Stretch] {
        let path = dir.join(format!("{fit:?}.mkv"));
        let rgba = render_frame_with_fit(&project, Time::ZERO, [64, 128], fit, Some(&gpu)).unwrap();
        let pixel = |x: usize, y: usize| &rgba[(y * 64 + x) * 4..(y * 64 + x) * 4 + 3];
        assert_eq!(
            pixel(16, 64),
            &[0, 255, 0],
            "{fit:?}: green passes left mask"
        );
        assert_eq!(
            pixel(48, 64),
            &[0, 0, 255],
            "{fit:?}: right mask reveals background"
        );
        assert_eq!(
            pixel(16, 4),
            if fit == OutputFit::Contain {
                &[0, 0, 255]
            } else {
                &[0, 255, 0]
            }
        );
        let job = ExportJob {
            path: path.clone(),
            range: (Time::ZERO, Time::from_seconds(0.2)),
            size: [64, 128],
            frame_rate: FrameRate::new(10, 1),
            fit,
            mux: MuxOptions {
                container: Container::Matroska,
                fast_start: false,
            },
            captions: Default::default(),
            chapters: false,
            kind: ExportKind::Video {
                encoder: "ffv1".into(),
                rate: RateControl::Quality(0),
                preset: None,
                keyframe_interval: None,
                audio: None,
                passes: Default::default(),
                software_fallback: None,
            },
            mark_synthetic: true,
        };
        export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
        let frame = VideoDecoder::open(&path, None)
            .unwrap()
            .next_frame()
            .unwrap()
            .unwrap();
        for (x, y) in [(16, 64), (48, 64), (16, 4)] {
            let expected = pixel(x as usize, y as usize);
            let actual = frame.pixel(x, y);
            assert!(
                actual[..3]
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(*b) <= 3),
                "{fit:?}: {actual:?} vs {expected:?}"
            );
        }
    }
}
