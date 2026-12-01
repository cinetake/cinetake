//! Native subtitle streams, output-relative cue times, chapters and burn-in parity.

use std::path::{Path, PathBuf};
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod ffmpeg_tools;
use std::process::Command;
use std::sync::atomic::AtomicBool;

use ct_engine::captions::CaptionExport;
use ct_engine::composition::build_scene;
use ct_engine::export::{ExportJob, ExportKind, export, render_frame};
use ct_engine::scene_cache::SceneCache;
use ct_media::{RateControl, VideoDecoder};
use ct_model::captions::{CaptionFormat, CaptionTrack};
use ct_model::{Clip, ClipSource, FrameRate, Project, Time};
use ct_render::{Compositor, RenderTarget, headless_device};

fn command(program: &str, path: &Path, args: &[&str]) -> String {
    let output = Command::new(ffmpeg_tools::tool(program))
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{program}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn project() -> Project {
    let mut p = Project::default();
    p.settings.canvas = [320, 180];
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(3.0),
                ClipSource::Color([0, 0, 0, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    for (start, end, text) in [
        (0, 1250, "Grüße Привет\nSecond line"),
        (1500, 2500, "Next cue"),
        (2500, 3000, "Outside"),
    ] {
        p.timeline.captions.add(
            Time::from_millis(start),
            Time::from_millis(end),
            text.into(),
        );
    }
    for cue in &mut p.timeline.captions.cues {
        cue.style.text.size = 20.0;
        cue.style.margin = 12.0;
    }
    p.timeline.add_marker(Time::from_millis(500), "Chapter α");
    p.timeline.add_marker(Time::from_millis(1500), "Chapter Б");
    p
}

fn job(name: &str, mode: CaptionExport) -> ExportJob {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("caption-exports")
        .join(name);
    let mp4 = name.ends_with("mp4");
    ExportJob {
        path,
        mux: ct_media::MuxOptions {
            container: if mp4 {
                ct_media::Container::Mp4
            } else if name.ends_with("webm") {
                ct_media::Container::WebM
            } else {
                ct_media::Container::Matroska
            },
            fast_start: false,
        },
        fit: Default::default(),
        captions: mode,
        range: (Time::from_millis(500), Time::from_millis(2000)),
        size: [320, 180],
        frame_rate: FrameRate::FPS_30,
        chapters: true,
        kind: ExportKind::Video {
            passes: Default::default(),
            software_fallback: None,
            encoder: if mp4 { "libx264" } else { "ffv1" }.into(),
            rate: RateControl::Quality(18),
            preset: mp4.then(|| "ultrafast".into()),
            keyframe_interval: None,
            audio: None,
        },
        mark_synthetic: true,
    }
}

#[test]
fn mp4_and_mkv_soft_captions_preserve_unicode_ranges_and_chapters_without_burning() {
    let project = project();
    let gpu = headless_device().unwrap();
    for (name, mode, codec) in [
        ("captions.mp4", CaptionExport::Soft, "mov_text"),
        ("captions-srt.mkv", CaptionExport::Soft, "subrip"),
        ("captions-ass.mkv", CaptionExport::Ass, "ass"),
    ] {
        let job = job(name, mode);
        export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
        let streams = command(
            "ffprobe",
            &job.path,
            &[
                "-show_entries",
                "stream=codec_name,codec_type",
                "-of",
                "default=noprint_wrappers=1",
            ],
        );
        assert!(
            streams.contains(&format!("codec_name={codec}")),
            "{streams}"
        );
        let chapters = command(
            "ffprobe",
            &job.path,
            &["-show_chapters", "-of", "default=noprint_wrappers=1"],
        );
        assert!(
            chapters.contains("Chapter α") && chapters.contains("Chapter Б"),
            "{chapters}"
        );
        assert!(
            chapters.contains("start_time=0.000000") && chapters.contains("start_time=1.000000"),
            "{chapters}"
        );
        let srt = command(
            "ffmpeg",
            &job.path,
            &["-map", "0:s:0", "-c:s", "srt", "-f", "srt", "-"],
        );
        let track = CaptionTrack::parse(&srt, CaptionFormat::Srt).unwrap();
        assert_eq!(track.cues.len(), 2, "{name}: {srt}");
        let first = &track.cues[0];
        assert_eq!(
            (first.start, first.end),
            (Time::ZERO, Time::from_millis(750)),
            "{name}: {srt}"
        );
        assert!(
            first.text.contains("Grüße Привет") && first.text.contains("Second line"),
            "{srt}"
        );
        assert_eq!(
            (track.cues[1].start, track.cues[1].end),
            (Time::from_millis(1000), Time::from_millis(1500)),
            "{name}: {srt}"
        );
        let mut decoder = VideoDecoder::open(&job.path, None).unwrap();
        let frame = decoder.frame_at(Time::from_millis(100)).unwrap().unwrap();
        assert!(
            frame
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[0] < 10 && p[1] < 10 && p[2] < 10),
            "soft captions must not be burned into {name}"
        );
    }
}

#[test]
fn burned_captions_use_the_preview_scene_and_off_has_no_subtitle_stream() {
    let project = project();
    let gpu = headless_device().unwrap();
    let mut cache = SceneCache::new();
    let time = Time::from_millis(750);
    let scene = build_scene(&project, time, 1.0, &mut cache, |_| None);
    let target = RenderTarget::new(&gpu.device, [320, 180]);
    Compositor::new(&gpu.device, &gpu.queue).render(&scene, &target);
    let preview = target.read_rgba(&gpu.device, &gpu.queue);
    let frame_export = render_frame(&project, time, [320, 180], Some(&gpu)).unwrap();
    assert_eq!(preview, frame_export);
    let ink = |rgba: &[u8]| {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] > 80 && p[1] > 80 && p[2] > 80)
            .count()
    };
    assert!(ink(&preview) > 200);
    for (name, mode) in [
        ("burned.mkv", CaptionExport::BurnIn),
        ("off.mkv", CaptionExport::Off),
    ] {
        let job = job(name, mode);
        export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
        let streams = command(
            "ffprobe",
            &job.path,
            &[
                "-show_entries",
                "stream=codec_type",
                "-of",
                "default=noprint_wrappers=1",
            ],
        );
        assert!(!streams.contains("subtitle"));
        let mut decoder = VideoDecoder::open(&job.path, None).unwrap();
        let frame = decoder.frame_at(Time::from_millis(250)).unwrap().unwrap();
        if mode == CaptionExport::BurnIn {
            assert!(ink(&frame.rgba) > 200);
        } else {
            assert_eq!(ink(&frame.rgba), 0);
        }
    }
}

#[test]
fn incompatible_soft_subtitles_fail_before_creating_output() {
    let project = project();
    for invalid in [
        job("unsupported.webm", CaptionExport::Soft),
        job("unsupported-ass.mp4", CaptionExport::Ass),
    ] {
        assert!(export(&project, &invalid, None, &AtomicBool::new(false), |_| {}).is_err());
        assert!(!invalid.path.exists());
    }
}

#[test]
fn overlapping_mp4_captions_keep_all_active_text() {
    let mut project = project();
    project.timeline.captions = CaptionTrack::default();
    project
        .timeline
        .captions
        .add(Time::ZERO, Time::from_millis(1000), "First".into());
    project.timeline.captions.add(
        Time::from_millis(500),
        Time::from_millis(1500),
        "Second".into(),
    );
    let mut job = job("overlap.mp4", CaptionExport::Soft);
    job.range = (Time::ZERO, Time::from_millis(1500));
    export(&project, &job, None, &AtomicBool::new(false), |_| {}).unwrap();
    let srt = command(
        "ffmpeg",
        &job.path,
        &["-map", "0:s:0", "-c:s", "srt", "-f", "srt", "-"],
    );
    let track = CaptionTrack::parse(&srt, CaptionFormat::Srt).unwrap();
    let middle: String = track
        .cues
        .iter()
        .filter(|cue| cue.contains(Time::from_millis(750)))
        .map(|cue| cue.text.as_str())
        .collect();
    assert!(
        middle.contains("First") && middle.contains("Second"),
        "{srt}"
    );
}
