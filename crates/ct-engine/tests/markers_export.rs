//! Actual containers retain nested, retimed clip markers as range-relative chapters.

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
use ct_engine::export::{ExportJob, ExportKind, export};
use ct_media::{Container, MuxOptions, RateControl};
use ct_model::{Clip, ClipSource, FrameRate, Group, Project, Speed, Time, Timeline};
use std::{path::PathBuf, process::Command, sync::atomic::AtomicBool};

fn s(t: f64) -> Time {
    Time::from_seconds(t)
}

#[test]
fn mp4_and_mkv_export_nested_source_markers_with_chapter_titles_and_ranges() {
    let mut child = Timeline::with_tracks(1);
    let id = child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                s(4.0),
                ClipSource::Color([30, 80, 160, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    child.add_clip_marker(id, s(1.0), "Grüße α").unwrap();
    child.add_clip_marker(id, s(3.0), "Привет Б").unwrap();
    let mut wrapper = Clip::new(
        s(1.0),
        s(2.0),
        ClipSource::Group(Box::new(Group::new(child))),
        Time::ZERO,
        Some(s(4.0)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    let mut project = Project::default();
    project.settings.canvas = [64, 64];
    project.timeline.insert_clip(0, wrapper).unwrap();
    project.timeline.add_marker(s(1.5), "Grüße α");
    project.timeline.add_marker(s(3.0), "Excluded");
    let gpu = ct_render::headless_device().unwrap();
    for (extension, container) in [("mp4", Container::Mp4), ("mkv", Container::Matroska)] {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("nested-clip-markers.{extension}"));
        if path.exists() {
            std::fs::remove_file(&path).unwrap();
        }
        let job = ExportJob {
            path: path.clone(),
            range: (s(1.5), s(3.0)),
            size: [64, 64],
            frame_rate: FrameRate::FPS_25,
            kind: ExportKind::Video {
                passes: Default::default(),
                software_fallback: None,
                encoder: "libx264".into(),
                rate: RateControl::Quality(24),
                preset: Some("ultrafast".into()),
                keyframe_interval: None,
                audio: None,
            },
            chapters: true,
            mux: MuxOptions {
                container,
                fast_start: false,
            },
            fit: Default::default(),
            captions: Default::default(),
            mark_synthetic: true,
        };
        export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
        let output = Command::new(ffmpeg_tools::tool("ffprobe"))
            .args([
                "-v",
                "error",
                "-show_chapters",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(&path)
            .output()
            .unwrap();
        assert!(output.status.success());
        let chapters = String::from_utf8(output.stdout).unwrap();
        assert_eq!(chapters.matches("TAG:title=").count(), 2, "{chapters}");
        assert!(
            chapters.contains("TAG:title=Grüße α") && chapters.contains("TAG:title=Привет Б"),
            "{chapters}"
        );
        assert!(
            chapters.contains("start_time=0.000000") && chapters.contains("start_time=1.000000"),
            "{chapters}"
        );
        assert!(chapters.contains("end_time=1.500000"), "{chapters}");
        assert!(!chapters.contains("Excluded"));
    }
}
