//! Generated output entry points use the same canonical enclosing-composition signal.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ct_engine::audio_levels::{LevelError, LevelEvaluator, MAX_BUCKETS};
use ct_engine::composition::{SceneOptions, build_scene_with_options};
use ct_engine::export::{
    ExportError, ExportKind, OutputFit, export, render_frame, render_frame_with_fit_interruptible,
};
use ct_engine::scene_cache::SceneCache;
use ct_media::{AudioSettings, VideoDecoder};
use ct_model::{Annotation, Clip, ClipSource, Project, Time};
use ct_render::{Compositor, GpuContext, RenderTarget};

#[path = "audio_levels_integration/support.rs"]
mod audio;
#[path = "export_audio_levels/support.rs"]
mod output;
use audio::{BUCKET, Fixture, RATE, at_bucket_end, near, peaks, reference_pcm, wrap};
use output::{Directory, job, video};

fn project(fixture: &Fixture) -> Project {
    let mut project = fixture.project();
    project.settings.canvas = [160, 120];
    project.settings.background = [0, 0, 0, 255];
    project.timeline.tracks[0].clips[0].audio.effects.compressor =
        Some(ct_model::audio::Compressor {
            threshold_db: -18.0,
            ratio: 10.0,
            attack_ms: 1.0,
            release_ms: 1800.0,
            makeup_db: 0.0,
            knee_db: 0.0,
        });
    let mut bars = Annotation::audio_level_bars();
    bars.size = [96.0, 96.0];
    bars.style.fill = Some([255; 4]);
    project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(bars)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let project = wrap(project);
    project.timeline.validate().unwrap();
    project
}

fn expected(project: &Project, t: Time, gpu: &GpuContext) -> Vec<u8> {
    let mut levels = LevelEvaluator::new(Arc::new(project.clone()), MAX_BUCKETS).unwrap();
    let peak = levels.evaluate(t, || false).unwrap();
    let mut cache = SceneCache::new();
    let scene = build_scene_with_options(
        project,
        t,
        1.0,
        &mut cache,
        |_| None,
        SceneOptions {
            audio_levels: Some(peak.0),
            ..Default::default()
        },
    );
    let target = RenderTarget::new(&gpu.device, project.settings.canvas);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    compositor.render(&scene, &target);
    let rgba = target.read_rgba(&gpu.device, &gpu.queue);
    assert!(
        rgba.as_chunks::<4>().0.iter().any(|pixel| pixel[0] > 220),
        "reference scene must visibly contain bars"
    );
    rgba
}

fn same_pixels(actual: &[u8], expected: &[u8], context: &str) {
    assert_eq!(actual.len(), expected.len(), "{context}: byte count");
    let mismatch = actual.iter().zip(expected).position(|(a, b)| a != b);
    assert!(
        mismatch.is_none(),
        "{context}: first differing byte {mismatch:?}"
    );
}

#[test]
fn single_frame_uses_canonical_history_and_shared_nested_bar_scene() {
    let fixture = Fixture::new(2);
    let project = project(&fixture);
    let t = at_bucket_end(100);
    let reference = peaks(&reference_pcm(
        Arc::new(project.clone()),
        0,
        100 * BUCKET,
        137,
    ))[99];
    let fresh = peaks(&reference_pcm(
        Arc::new(project.clone()),
        99 * BUCKET,
        BUCKET,
        137,
    ))[0];
    assert!(
        (reference[0] - fresh[0]).abs() > 0.01,
        "fixture lost its DSP-history contrast"
    );
    let mut levels = LevelEvaluator::new(Arc::new(project.clone()), 200).unwrap();
    near(
        levels.evaluate(t, || false).unwrap().0,
        reference,
        "reference levels",
    );
    assert_eq!(t.to_samples(RATE), 48_000);
    let gpu = ct_render::headless_device().unwrap();
    let actual = render_frame(&project, t, project.settings.canvas, Some(&gpu)).unwrap();
    same_pixels(&actual, &expected(&project, t, &gpu), "single frame");
}

#[test]
fn late_video_with_or_without_encoded_audio_and_gif_share_canonical_levels() {
    let fixture = Fixture::new(2);
    let project = project(&fixture);
    let directory = Directory::new();
    let gpu = ct_render::headless_device().unwrap();
    for (name, kind, audio_count) in [
        ("silent.mkv", video(None), 0),
        (
            "audio.mkv",
            video(Some(AudioSettings {
                encoder: "pcm_s16le".into(),
                sample_rate: 44_100,
                channels: 1,
                bitrate: None,
            })),
            1,
        ),
        ("silent.gif", ExportKind::Gif, 0),
    ] {
        let job = job(directory.0.join(name), kind);
        export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
        let info = ct_media::probe(&job.path).unwrap();
        assert_eq!(info.audio.len(), audio_count, "{name}");
        if audio_count != 0 {
            assert_eq!(info.audio[0].sample_rate, 44_100);
        }
        let mut decoder = VideoDecoder::open(&job.path, None).unwrap();
        for index in 0..3 {
            let actual = decoder.next_frame().unwrap().expect("exported frame");
            assert_eq!(
                [actual.width, actual.height],
                job.size,
                "{name} frame{index}: dimensions"
            );
            let t = job.range.0 + job.frame_rate.time_of_frame(index);
            let expected = expected(&project, t, &gpu);
            assert_eq!(
                actual.rgba.len(),
                expected.len(),
                "{name} frame{index}: byte count"
            );
            if name.ends_with("gif") {
                // Palette quantization may round antialiasing coverage slightly.
                let worst = actual
                    .rgba
                    .iter()
                    .zip(&expected)
                    .map(|(a, b)| a.abs_diff(*b))
                    .max()
                    .unwrap();
                assert!(worst <= 4, "{name} frame{index}: palette error {worst}");
            } else {
                same_pixels(&actual.rgba, &expected, &format!("{name} frame{index}"));
            }
        }
        assert!(decoder.next_frame().unwrap().is_none());
    }
}

#[test]
fn cancelled_and_over_budget_analysis_do_not_replace_existing_output_or_leave_staging() {
    let fixture = Fixture::new(2);
    let project = project(&fixture);
    let directory = Directory::new();
    let gpu = ct_render::headless_device().unwrap();
    let path = directory.0.join("protected.mkv");
    std::fs::write(&path, b"previous output").unwrap();
    let cancel = AtomicBool::new(false);
    let result = export(
        &project,
        &job(path.clone(), video(None)),
        Some(&gpu),
        &cancel,
        |p| {
            if p.done == 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(matches!(result, Err(ExportError::Cancelled)));
    assert_eq!(std::fs::read(&path).unwrap(), b"previous output");
    let mut over = job(path.clone(), video(None));
    over.range = (Time::from_seconds(100_000.0), Time::from_seconds(100_000.1));
    let result = export(&project, &over, Some(&gpu), &AtomicBool::new(false), |_| {});
    assert!(matches!(
        result,
        Err(ExportError::AudioLevels(LevelError::CacheLimit { .. }))
    ));
    assert_eq!(std::fs::read(&path).unwrap(), b"previous output");
    assert_eq!(std::fs::read_dir(&directory.0).unwrap().count(), 1);
    assert!(matches!(
        render_frame_with_fit_interruptible(
            &project,
            Time::ZERO,
            project.settings.canvas,
            OutputFit::Contain,
            None,
            &AtomicBool::new(true)
        ),
        Err(ExportError::Cancelled)
    ));
}
