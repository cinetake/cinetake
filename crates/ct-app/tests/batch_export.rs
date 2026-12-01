//! Two real container exports retain independent presets and source project defaults.

use std::process::Command;
use std::sync::atomic::AtomicBool;

use ct_app::batch_export::{Item, Outcome, run};
use ct_app::export_presets::{ExportOptions, Format, Quality};
use ct_engine::captions::CaptionExport;
use ct_media::{VideoDecoder, probe};
use ct_model::{Clip, ClipSource, FrameRate, Project, Time};

#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;

#[test]
fn two_real_exports_keep_dimensions_frame_rates_captions_and_chapters() {
    let directory = tempfile::tempdir().unwrap();
    let mut items = Vec::new();
    let cases = [
        (
            [80, 48],
            FrameRate::FPS_25,
            [255, 0, 0, 255],
            Format::Mp4H264,
            CaptionExport::Soft,
            "mov_text",
        ),
        (
            [48, 80],
            FrameRate::FPS_30,
            [0, 0, 255, 255],
            Format::MkvH264,
            CaptionExport::Ass,
            "ass",
        ),
    ];
    for (index, (size, rate, color, format, captions, _)) in cases.iter().enumerate() {
        let mut project = Project::default();
        project.settings.canvas = *size;
        project.settings.frame_rate = *rate;
        project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(0.4),
                    ClipSource::Color(*color),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        project
            .timeline
            .captions
            .add(Time::ZERO, Time::from_seconds(0.3), "Grüße Привет".into());
        project
            .timeline
            .add_marker(Time::from_seconds(0.1), "Chapter");
        let source = directory.path().join(format!("project-{index}.ctproj"));
        project.save(&source).unwrap();
        items.push(Item {
            delivery: ct_app::export_delivery::Delivery::File,
            project: source,
            output: directory
                .path()
                .join(format!("result-{index}.{}", format.extension())),
            options: ExportOptions {
                format: *format,
                hardware: false,
                quality: Quality::Best,
                captions: *captions,
                ..Default::default()
            },
        });
    }
    assert_eq!(
        run(&items, &AtomicBool::new(false), |_| {}),
        vec![Outcome::Completed, Outcome::Completed]
    );
    for (item, (size, rate, color, _, _, subtitle_codec)) in items.iter().zip(cases) {
        let info = probe(&item.output).unwrap();
        assert_eq!(info.display_size(), Some(size));
        assert_eq!(info.video[0].frame_rate, Some(rate));
        let mut decoder = VideoDecoder::open(&item.output, None).unwrap();
        let frame = decoder.frame_at(Time::from_seconds(0.1)).unwrap().unwrap();
        for (actual, expected) in frame.pixel(size[0] / 2, size[1] / 2).iter().zip(color) {
            assert!(
                actual.abs_diff(expected) <= 8,
                "soft captions must not change the picture"
            );
        }
        let output = Command::new(ffmpeg_tools::tool("ffprobe"))
            .args([
                "-v",
                "error",
                "-show_streams",
                "-show_chapters",
                "-of",
                "json",
            ])
            .arg(&item.output)
            .output()
            .unwrap();
        assert!(output.status.success());
        let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(
            metadata["streams"]
                .as_array()
                .unwrap()
                .iter()
                .any(|stream| stream["codec_name"] == subtitle_codec)
        );
        assert_eq!(metadata["chapters"].as_array().unwrap().len(), 1);
        assert_eq!(Project::load(&item.project).unwrap().settings.canvas, size);
    }
}
