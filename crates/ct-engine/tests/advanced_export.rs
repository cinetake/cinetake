//! Reference exports exercise actual encoder opens, pass cancellation and framing.

use ct_engine::export::{
    ExportError, ExportJob, ExportKind, OutputFit, PassMode, VideoEncoding, export,
};
use ct_media::{Container, MuxOptions, RateControl, VideoDecoder};
use ct_model::{Annotation, Clip, ClipSource, FrameRate, Project, Time, annotation::ShapeKind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

fn workspace(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("advanced-export-{name}-{stamp}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn project() -> Project {
    let mut project = Project::default();
    project.settings.canvas = [160, 90];
    project.settings.background = [0, 0, 0, 255];
    let mut annotation = Annotation::shape(ShapeKind::Ellipse, [255, 0, 0, 255]);
    annotation.size = [40.0, 40.0];
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
}

fn job(path: PathBuf) -> ExportJob {
    ExportJob {
        path,
        range: (Time::ZERO, Time::from_seconds(1.0)),
        size: [160, 90],
        frame_rate: FrameRate::new(10, 1),
        mux: MuxOptions {
            container: Container::Matroska,
            fast_start: false,
        },
        fit: OutputFit::Contain,
        captions: Default::default(),
        chapters: true,
        kind: ExportKind::Video {
            encoder: "libx264".into(),
            rate: RateControl::Vbr {
                average: 150_000,
                max: 300_000,
                buffer: 600_000,
            },
            preset: Some("veryfast".into()),
            keyframe_interval: Some(10),
            audio: None,
            passes: PassMode::Two,
            software_fallback: None,
        },
        mark_synthetic: true,
    }
}

#[test]
fn two_pass_unicode_paths_decode_all_frames_and_leave_no_statistics() {
    let dir = workspace("Zwei Durchgänge Кириллица");
    let gpu = ct_render::headless_device().unwrap();
    for encoder in ["libx264", "libx265", "libvpx-vp9"] {
        let path = dir.join(format!("{encoder}.mkv"));
        let mut job = job(path.clone());
        if let ExportKind::Video {
            encoder: name,
            preset,
            ..
        } = &mut job.kind
        {
            *name = encoder.into();
            *preset = None;
        }
        let mut progress = Vec::new();
        export(&project(), &job, Some(&gpu), &AtomicBool::new(false), |p| {
            progress.push((p.done, p.total));
        })
        .unwrap();
        assert_eq!(progress.len(), 20);
        assert_eq!(progress[0], (1, 20));
        assert_eq!(progress[19], (20, 20));
        let mut decoder = VideoDecoder::open(&path, None).unwrap();
        let mut count = 0;
        while let Some(frame) = decoder.next_frame().unwrap() {
            assert!(frame.pixel(80, 45)[0] > 220, "{encoder}");
            assert!(frame.pixel(5, 5)[0] < 20, "{encoder}");
            count += 1;
        }
        assert_eq!(count, 10, "{encoder}");
    }
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), 3);
}

#[test]
fn cancelling_either_pass_preserves_destination_and_cleans_all_stats() {
    let gpu = ct_render::headless_device().unwrap();
    for stop in [1, 10, 11] {
        let dir = workspace(&format!("cancel-{stop}"));
        let path = dir.join("keep.mkv");
        std::fs::write(&path, b"previous successful output").unwrap();
        let cancel = AtomicBool::new(false);
        let result = export(&project(), &job(path.clone()), Some(&gpu), &cancel, |p| {
            if p.done == stop {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        assert!(matches!(result, Err(ExportError::Cancelled)), "{result:?}");
        assert_eq!(std::fs::read(path).unwrap(), b"previous successful output");
        assert_eq!(std::fs::read_dir(dir).unwrap().count(), 1);
    }
}

#[test]
fn writer_open_failure_uses_separate_software_quality_and_preserves_old_output_on_error() {
    let dir = workspace("fallback");
    let path = dir.join("output.mkv");
    std::fs::write(&path, b"keep on failure").unwrap();
    let mut job = job(path.clone());
    if let ExportKind::Video {
        encoder,
        preset,
        passes,
        rate,
        ..
    } = &mut job.kind
    {
        *encoder = "h264_nvenc".into();
        *preset = Some("invalid-preset-for-open-regression".into());
        *passes = PassMode::Single;
        *rate = RateControl::Quality(28);
    }
    let gpu = ct_render::headless_device().unwrap();
    assert!(
        export(
            &project(),
            &job,
            Some(&gpu),
            &AtomicBool::new(false),
            |_| {}
        )
        .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"keep on failure");
    if let ExportKind::Video {
        software_fallback, ..
    } = &mut job.kind
    {
        *software_fallback = Some(VideoEncoding {
            encoder: "libx264".into(),
            rate: RateControl::Quality(16),
            preset: Some("veryfast".into()),
        });
    }
    export(
        &project(),
        &job,
        Some(&gpu),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(ct_media::probe(&path).unwrap().video[0].codec, "h264");
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), 1);
}

#[test]
fn contain_and_cover_preserve_round_objects_while_stretch_is_explicit() {
    let dir = workspace("fit");
    let gpu = ct_render::headless_device().unwrap();
    for fit in [OutputFit::Contain, OutputFit::Cover, OutputFit::Stretch] {
        let path = dir.join(format!("{fit:?}.mkv"));
        let mut job = job(path.clone());
        job.size = [90, 160];
        job.fit = fit;
        if let ExportKind::Video {
            encoder,
            passes,
            preset,
            rate,
            ..
        } = &mut job.kind
        {
            *encoder = "ffv1".into();
            *passes = PassMode::Single;
            *preset = None;
            *rate = RateControl::Quality(0);
        }
        export(
            &project(),
            &job,
            Some(&gpu),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let frame = VideoDecoder::open(&path, None)
            .unwrap()
            .next_frame()
            .unwrap()
            .unwrap();
        let width = (0..90).filter(|x| frame.pixel(*x, 80)[0] > 180).count();
        let height = (0..160).filter(|y| frame.pixel(45, *y)[0] > 180).count();
        let preview = ct_engine::export::render_frame_with_fit(
            &project(),
            Time::ZERO,
            job.size,
            fit,
            Some(&gpu),
        )
        .unwrap();
        let preview_width = (0..90).filter(|x| preview[(80 * 90 + x) * 4] > 180).count();
        let preview_height = (0..160)
            .filter(|y| preview[(y * 90 + 45) * 4] > 180)
            .count();
        assert!(width.abs_diff(preview_width) <= 2, "{fit:?}");
        assert!(height.abs_diff(preview_height) <= 2, "{fit:?}");
        if fit == OutputFit::Stretch {
            assert!(height > width * 2, "{width}x{height}");
        } else {
            assert!(width.abs_diff(height) <= 2, "{fit:?}: {width}x{height}");
        }
        assert_eq!(frame.pixel(0, 0)[0], 0);
    }
}

#[test]
fn constant_rate_targets_export_complete_decodable_video() {
    let dir = workspace("cbr");
    let gpu = ct_render::headless_device().unwrap();
    for encoder in ["libx264", "libx265", "libvpx-vp9"] {
        let path = dir.join(format!("{encoder}.mkv"));
        let mut job = job(path.clone());
        if let ExportKind::Video {
            encoder: name,
            rate,
            preset,
            passes,
            ..
        } = &mut job.kind
        {
            *name = encoder.into();
            *rate = RateControl::Cbr {
                bitrate: 150_000,
                buffer: 300_000,
            };
            *preset = None;
            *passes = PassMode::Single;
        }
        export(
            &project(),
            &job,
            Some(&gpu),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let mut decoder = VideoDecoder::open(&path, None).unwrap();
        let mut count = 0;
        while let Some(frame) = decoder.next_frame().unwrap() {
            assert!(frame.pixel(80, 45)[0] > 220, "{encoder}");
            assert!(frame.pixel(5, 5)[0] < 20, "{encoder}");
            count += 1;
        }
        assert_eq!(count, 10, "{encoder}");
        assert!((ct_media::probe(&path).unwrap().duration.as_seconds() - 1.0).abs() < 0.02);
    }
}
