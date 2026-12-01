//! Actual visual export paths against an independent reduction of generated PCM.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ct_engine::audio_levels::{LevelError, MAX_SPECTRUM_BUCKETS};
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
#[path = "audio_spectrum_integration/fixture.rs"]
mod tones;
use audio::{BUCKET, Fixture, RATE, at_bucket_end, near, peaks, reference_pcm, wrap};
use output::{Directory, job, video};
#[path = "export_audio_spectrum/reference.rs"]
mod reference;
use reference::{expected, from_pcm, reference, same};

fn project(fixture: &Fixture) -> Project {
    visual_project(fixture.project())
}

fn visual_project(mut project: Project) -> Project {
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
    let mut spectrum = Annotation::audio_spectrum();
    spectrum.size = [144.0, 60.0];
    spectrum.style.fill = Some([255; 4]);
    let mut waveform = Annotation::audio_waveform();
    waveform.size = [60.0, 28.0];
    waveform.style.fill = Some([255; 4]);
    let mut bars = Annotation::audio_level_bars();
    bars.size = [24.0, 24.0];
    bars.style.fill = Some([255; 4]);
    for (index, annotation) in [spectrum, waveform, bars].into_iter().enumerate() {
        let track = project.timeline.tracks.len();
        project.timeline.add_track(track);
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(3.0),
            ClipSource::Annotation(Box::new(annotation)),
            Time::ZERO,
            None,
        );
        clip.transform.position.value = match index {
            0 => [0.0, -22.0],
            1 => [-35.0, 38.0],
            _ => [50.0, 38.0],
        };
        project.timeline.insert_clip(track, clip).unwrap();
    }
    let project = wrap(project);
    project.timeline.validate().unwrap();
    project
}

#[test]
fn single_png_render_path_matches_stateful_spectrum_and_known_startup_or_silence() {
    let fixture = Fixture::new(2);
    let project = project(&fixture);
    let at = at_bucket_end(100);
    let canonical = reference(&project, at);
    let last = canonical.window.last().unwrap();
    near(
        std::array::from_fn(|channel| last.min[channel].abs().max(last.max[channel].abs())),
        canonical.peak,
        "independently reduced reference projections agree",
    );
    let mut reset_pcm = vec![0.0; 352 * 2];
    reset_pcm.extend(reference_pcm(
        Arc::new(project.clone()),
        100 * BUCKET - 2_048,
        2_048,
        137,
    ));
    let reset = from_pcm(&reset_pcm);
    assert!(
        (canonical.spectrum.unwrap()[0][17] - reset.spectrum.unwrap()[0][17]).abs() > 0.001,
        "fixture must expose canonical compressor prefix loss"
    );
    let gpu = ct_render::headless_device().unwrap();
    for at in [
        Time::ZERO,
        Time::from_millis(40),
        Time::from_millis(50),
        at,
        Time::from_millis(2_200),
    ] {
        let actual = render_frame(&project, at, project.settings.canvas, Some(&gpu)).unwrap();
        same(
            &actual,
            &expected(&project, at, &gpu),
            &format!("frame at {at:?}"),
        );
    }
    let mut muted = project.clone();
    muted.timeline.tracks[0].muted = true;
    same(
        &render_frame(&muted, at, muted.settings.canvas, Some(&gpu)).unwrap(),
        &expected(&muted, at, &gpu),
        "muted known silence",
    );
}

#[test]
fn late_video_silent_video_and_gif_include_spectrum_before_the_export_range() {
    let fixture = Fixture::new(2);
    let project = project(&fixture);
    let directory = Directory::new();
    let gpu = ct_render::headless_device().unwrap();
    for (name, kind, audio_count) in [
        ("spectrum-silent.mkv", video(None), 0),
        (
            "spectrum-audio.mkv",
            video(Some(AudioSettings {
                encoder: "pcm_s16le".into(),
                sample_rate: 44_100,
                channels: 1,
                bitrate: None,
            })),
            1,
        ),
        ("spectrum.gif", ExportKind::Gif, 0),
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
fn spectrum_budget_and_cancellation_preserve_existing_output_and_remove_staging() {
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
    // Above the spectrum payload budget, but still within both older mode budgets.
    over.range = (Time::from_seconds(5_000.0), Time::from_seconds(5_000.1));
    let result = export(&project, &over, Some(&gpu), &AtomicBool::new(false), |_| {});
    assert!(matches!(
        result,
        Err(ExportError::AudioLevels(LevelError::CacheLimit {
            limit: MAX_SPECTRUM_BUCKETS,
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

#[test]
fn actual_generated_tones_change_frequency_geometry_in_both_stereo_lanes() {
    let fixture = tones::ToneFixture::new(2, false);
    let project = visual_project(fixture.project());
    let gpu = ct_render::headless_device().unwrap();
    let mut frames = Vec::new();
    for (at, dominant) in [
        (Time::from_millis(100), [16, 20]),
        (Time::from_millis(1_200), [24, 31]),
    ] {
        let signal = reference(&project, at).spectrum.unwrap();
        for channel in 0..2 {
            let maximum = signal[channel]
                .iter()
                .enumerate()
                .max_by(|(_, a), (_, b)| a.total_cmp(b))
                .unwrap()
                .0;
            assert_eq!(maximum, dominant[channel], "generated frequency contract");
        }
        let actual = render_frame(&project, at, project.settings.canvas, Some(&gpu)).unwrap();
        same(
            &actual,
            &expected(&project, at, &gpu),
            "generated frequency geometry",
        );
        frames.push(actual);
    }
    assert_ne!(
        &frames[0][..160 * 75 * 4],
        &frames[1][..160 * 75 * 4],
        "both frames must expose changed spectrum pixels"
    );
}
