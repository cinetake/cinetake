//! Actual visual export paths against an independent reduction of generated PCM.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ct_draw::{WaveformBucket, WaveformWindow};
use ct_engine::audio_levels::{LevelError, MAX_ENVELOPE_BUCKETS};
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
    let mut waveform = Annotation::audio_waveform();
    waveform.size = [120.0, 72.0];
    waveform.style.fill = Some([255; 4]);
    let mut bars = Annotation::audio_level_bars();
    bars.size = [24.0, 24.0];
    bars.style.fill = Some([255; 4]);
    for (index, annotation) in [waveform, bars].into_iter().enumerate() {
        let track = project.timeline.tracks.len();
        project.timeline.add_track(track);
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(2.0),
            ClipSource::Annotation(Box::new(annotation)),
            Time::ZERO,
            None,
        );
        clip.transform.position.value[1] = if index == 0 { -16.0 } else { 40.0 };
        project.timeline.insert_clip(track, clip).unwrap();
    }
    let project = wrap(project);
    project.timeline.validate().unwrap();
    project
}

/// This oracle reduces independent 137-frame mixer pulls, not the production
/// evaluator/window helper. The shared raster is intentionally the pixel oracle.
fn reference(project: &Project, at: Time) -> (WaveformWindow, [f32; 2]) {
    let count = (at.to_samples(RATE).max(0) as usize) / BUCKET;
    let pcm = reference_pcm(Arc::new(project.clone()), 0, count * BUCKET, 137);
    let mut window = [WaveformBucket::default(); 100];
    let from = count.saturating_sub(100);
    let retained = count - from;
    for (slot, bucket) in pcm
        .as_chunks::<{ BUCKET * 2 }>()
        .0
        .iter()
        .skip(from)
        .enumerate()
    {
        let mut envelope = WaveformBucket {
            min: [f32::INFINITY; 2],
            max: [f32::NEG_INFINITY; 2],
        };
        for stereo in bucket.as_chunks::<2>().0 {
            for (channel, &sample) in stereo.iter().enumerate() {
                assert!(sample.is_finite());
                envelope.min[channel] = envelope.min[channel].min(sample);
                envelope.max[channel] = envelope.max[channel].max(sample);
            }
        }
        window[100 - retained + slot] = envelope;
    }
    let peak = peaks(&pcm).last().copied().unwrap_or([0.0; 2]);
    (window, peak)
}

fn expected(project: &Project, at: Time, gpu: &GpuContext) -> Vec<u8> {
    let (window, peak) = reference(project, at);
    let mut cache = SceneCache::new();
    let scene = build_scene_with_options(
        project,
        at,
        1.0,
        &mut cache,
        |_| None,
        SceneOptions {
            audio_levels: Some(peak),
            audio_waveform: Some(&window),
            ..Default::default()
        },
    );
    let target = RenderTarget::new(&gpu.device, project.settings.canvas);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    compositor.render(&scene, &target);
    let pixels = target.read_rgba(&gpu.device, &gpu.queue);
    // The waveform sits above the small bar control. A missing waveform must not
    // make the reference vacuously pass merely because bars still draw below it.
    assert!(
        pixels.as_chunks::<4>().0[..160 * 70]
            .iter()
            .any(|pixel| pixel[0] > 20),
        "reference must visibly contain waveform history"
    );
    pixels
}

fn same(actual: &[u8], expected: &[u8], context: &str) {
    assert_eq!(actual.len(), expected.len(), "{context}: size");
    let mismatch = actual
        .iter()
        .zip(expected)
        .position(|(left, right)| left != right);
    assert!(
        mismatch.is_none(),
        "{context}: first different byte {mismatch:?}"
    );
}

#[test]
fn single_png_render_path_matches_stateful_history_and_shared_nested_scene() {
    let fixture = Fixture::new(2);
    let project = project(&fixture);
    let at = at_bucket_end(100);
    let full = peaks(&reference_pcm(
        Arc::new(project.clone()),
        0,
        100 * BUCKET,
        137,
    ))[99];
    let seek = peaks(&reference_pcm(
        Arc::new(project.clone()),
        99 * BUCKET,
        BUCKET,
        137,
    ))[0];
    assert!(
        (full[0] - seek[0]).abs() > 0.01,
        "fixture must expose DSP prefix loss"
    );
    let (window, peak) = reference(&project, at);
    near(peak, full, "latest reference peak");
    let last = window[99];
    near(
        std::array::from_fn(|channel| last.min[channel].abs().max(last.max[channel].abs())),
        full,
        "signed reference peak projection",
    );
    let gpu = ct_render::headless_device().unwrap();
    let actual = render_frame(&project, at, project.settings.canvas, Some(&gpu)).unwrap();
    same(&actual, &expected(&project, at, &gpu), "frame path");
    let zero = render_frame(&project, Time::ZERO, project.settings.canvas, Some(&gpu)).unwrap();
    same(
        &zero,
        &expected(&project, Time::ZERO, &gpu),
        "known zero trace",
    );
}

#[test]
fn late_video_silent_video_and_gif_include_history_before_the_export_range() {
    let fixture = Fixture::new(2);
    let project = project(&fixture);
    let directory = Directory::new();
    let gpu = ct_render::headless_device().unwrap();
    for (name, kind, audio_count) in [
        ("wave-silent.mkv", video(None), 0),
        (
            "wave-audio.mkv",
            video(Some(AudioSettings {
                encoder: "pcm_s16le".into(),
                sample_rate: 44_100,
                channels: 1,
                bitrate: None,
            })),
            1,
        ),
        ("wave.gif", ExportKind::Gif, 0),
    ] {
        let job = job(directory.0.join(name), kind);
        export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
        let info = ct_media::probe(&job.path).unwrap();
        assert_eq!(info.audio.len(), audio_count, "{name}");
        if audio_count != 0 {
            assert_eq!(info.audio[0].sample_rate, 44_100);
        }
        // palettegen's global optimized palette plus Sierra error diffusion has
        // no small pointwise rounding bound. Encode independent canonical frames
        // through the same GIF codec, then compare decoded pixels exactly. This
        // tests signal routing/sequence, not independent GIF quantization quality.
        let mut reference_gif = if matches!(&job.kind, ExportKind::Gif) {
            let path = directory.0.join("canonical-reference.gif");
            assert!(!path.exists());
            let mut writer =
                ct_media::GifWriter::create(&path, job.size[0], job.size[1], job.frame_rate)
                    .unwrap();
            for index in 0..3 {
                let at = job.range.0 + job.frame_rate.time_of_frame(index);
                writer.write_frame(&expected(&project, at, &gpu)).unwrap();
            }
            writer.finish().unwrap();
            Some(VideoDecoder::open(&path, None).unwrap())
        } else {
            None
        };
        let mut decoder = VideoDecoder::open(&job.path, None).unwrap();
        for index in 0..3 {
            let frame = decoder.next_frame().unwrap().expect("exported frame");
            assert_eq!([frame.width, frame.height], job.size);
            let at = job.range.0 + job.frame_rate.time_of_frame(index);
            let expected = if let Some(reference) = &mut reference_gif {
                let frame = reference
                    .next_frame()
                    .unwrap()
                    .expect("canonical GIF frame");
                assert_eq!([frame.width, frame.height], job.size);
                frame.rgba
            } else {
                expected(&project, at, &gpu)
            };
            same(&frame.rgba, &expected, &format!("{name} frame {index}"));
        }
        assert!(decoder.next_frame().unwrap().is_none());
        if let Some(reference) = &mut reference_gif {
            assert!(reference.next_frame().unwrap().is_none());
        }
    }
}

#[test]
fn waveform_budget_and_cancellation_preserve_existing_output_and_remove_staging() {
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
        |progress| {
            if progress.done == 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(matches!(result, Err(ExportError::Cancelled)));
    assert_eq!(std::fs::read(&path).unwrap(), b"previous output");
    let mut over = job(path.clone(), video(None));
    // Above the waveform payload budget, but still within the old bars budget.
    over.range = (Time::from_seconds(50_000.0), Time::from_seconds(50_000.1));
    let result = export(&project, &over, Some(&gpu), &AtomicBool::new(false), |_| {});
    assert!(matches!(
        result,
        Err(ExportError::AudioLevels(LevelError::CacheLimit {
            limit: MAX_ENVELOPE_BUCKETS,
            ..
        }))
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
