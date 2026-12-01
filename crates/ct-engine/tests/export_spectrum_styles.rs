//! Radial and line spectra through the actual export paths (single frame and
//! lossless video) against the preview scene path fed with an independent
//! reduction of the same generated PCM: identical pixels, same analysis timing.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use ct_engine::composition::{SceneOptions, build_scene_with_options};
use ct_engine::export::{export, render_frame};
use ct_engine::scene_cache::SceneCache;
use ct_media::VideoDecoder;
use ct_model::annotation::{SpectrumBandCount, SpectrumInnerRadius, SpectrumStyle};
use ct_model::{Annotation, Clip, ClipSource, Project, Time};
use ct_render::{Compositor, GpuContext, RenderTarget};

#[allow(dead_code)]
#[path = "audio_levels_integration/support.rs"]
mod audio;
#[path = "export_audio_levels/support.rs"]
mod output;
#[path = "audio_spectrum_integration/fixture.rs"]
mod tones;
use audio::{BUCKET, RATE, peaks, reference_pcm, wrap};
#[allow(dead_code)]
#[path = "export_audio_spectrum/reference.rs"]
mod reference;
use reference::{reference, same};

const CANVAS: [u32; 2] = [320, 160];
/// Canvas columns of the radial (left) and line (right) annotation boxes.
const RADIAL_X: std::ops::Range<usize> = 5..155;
const LINE_X: std::ops::Range<usize> = 165..315;

fn styled(style: SpectrumStyle, position: [f32; 2], bands: SpectrumBandCount) -> Clip {
    let mut annotation = Annotation::audio_spectrum();
    annotation.size = [150.0, 150.0];
    annotation.style.fill = Some([255; 4]);
    annotation.spectrum_style = style;
    annotation.spectrum_bands = bands;
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_seconds(2.0),
        ClipSource::Annotation(Box::new(annotation)),
        Time::ZERO,
        None,
    );
    clip.transform.position.value = position;
    clip
}

/// Generated stereo tones with a radial spectrum on the left and a filled line
/// spectrum on the right, nested in a group like the other export oracles.
fn project(fixture: &tones::ToneFixture, line: SpectrumStyle) -> Project {
    let mut project = fixture.project();
    project.settings.canvas = CANVAS;
    project.settings.background = [0, 0, 0, 255];
    for clip in [
        styled(
            SpectrumStyle::Radial {
                inner_radius: SpectrumInnerRadius::Quarter,
            },
            [-80.0, 0.0],
            SpectrumBandCount::ThirtyTwo,
        ),
        styled(line, [80.0, 0.0], SpectrumBandCount::Sixteen),
    ] {
        let track = project.timeline.tracks.len();
        project.timeline.add_track(track);
        project.timeline.insert_clip(track, clip).unwrap();
    }
    let project = wrap(project);
    // Persistence is part of the route: the saved file is what gets exported.
    assert_eq!(project.required_version(), 48);
    Project::from_json(&project.to_json(None).unwrap(), None).unwrap()
}

/// The preview route: the scene builder with runtime signals from an independent
/// reduction of the mixed PCM up to `at`.
fn preview(project: &Project, at: Time, gpu: &GpuContext) -> Vec<u8> {
    let signal = reference(project, at);
    let mut cache = SceneCache::new();
    let scene = build_scene_with_options(
        project,
        at,
        1.0,
        &mut cache,
        |_| None,
        SceneOptions {
            audio_levels: Some(signal.peak),
            audio_waveform: Some(&signal.window),
            audio_spectrum: signal.spectrum.as_ref(),
            ..Default::default()
        },
    );
    let target = RenderTarget::new(&gpu.device, project.settings.canvas);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    compositor.render(&scene, &target);
    target.read_rgba(&gpu.device, &gpu.queue)
}

/// Whether any pixel in the canvas columns `columns` and rows `rows` is lit.
fn lit(pixels: &[u8], columns: std::ops::Range<usize>, rows: std::ops::Range<usize>) -> bool {
    rows.into_iter().any(|y| {
        columns.clone().any(|x| {
            pixels[(y * CANVAS[0] as usize + x) * 4..][..3]
                .iter()
                .any(|&c| c > 20)
        })
    })
}

#[test]
fn frame_export_matches_the_preview_scene_for_radial_and_line_styles() {
    let fixture = tones::ToneFixture::new(2, false);
    let gpu = ct_render::headless_device().unwrap();
    for line in [SpectrumStyle::LINE, SpectrumStyle::Line { fill: false }] {
        let project = project(&fixture, line);
        let mut frames = Vec::new();
        for at in [Time::ZERO, Time::from_millis(100), Time::from_millis(1_200)] {
            let actual = render_frame(&project, at, CANVAS, Some(&gpu)).unwrap();
            same(
                &actual,
                &preview(&project, at, &gpu),
                &format!("{line:?} at {at:?}"),
            );
            frames.push(actual);
        }
        // Warm-up draws neither style; measured tones draw both.
        assert!(!lit(&frames[0], 0..320, 0..160), "warm-up stays empty");
        for frame in &frames[1..] {
            assert!(lit(frame, RADIAL_X, 5..155), "radial spectrum is visible");
            assert!(lit(frame, LINE_X, 5..155), "line spectrum is visible");
        }
        assert_ne!(frames[1], frames[2], "the tones change both drawings");
        // Nothing outside the two boxes.
        assert!(!lit(&frames[2], 0..320, 0..5) && !lit(&frames[2], 0..320, 155..160));
        assert!(!lit(&frames[2], 155..165, 0..160), "gap between the boxes");

        // Measured silence: no radial bars, but the line rests on both baselines.
        let mut muted = project.clone();
        muted.timeline.tracks[0].muted = true;
        let at = Time::from_millis(1_200);
        let silent = render_frame(&muted, at, CANVAS, Some(&gpu)).unwrap();
        same(&silent, &preview(&muted, at, &gpu), "muted");
        assert!(
            !lit(&silent, RADIAL_X, 0..160),
            "silence draws no radial bars"
        );
        assert!(lit(&silent, LINE_X, 68..73), "left baseline");
        assert!(lit(&silent, LINE_X, 151..155), "right baseline");
        assert!(
            !lit(&silent, LINE_X, 5..66),
            "nothing above the left baseline"
        );
    }
}

#[test]
fn the_style_reaches_the_frame_while_the_audio_analysis_stays_the_same() {
    let fixture = tones::ToneFixture::new(2, false);
    let gpu = ct_render::headless_device().unwrap();
    let at = Time::from_millis(1_200);
    let styled = project(&fixture, SpectrumStyle::LINE);
    let mut bars = styled.clone();
    // The same composition with plain bars: the analysis input is unchanged.
    fn reset(timeline: &mut ct_model::Timeline) {
        for track in &mut timeline.tracks {
            for clip in &mut track.clips {
                match &mut clip.source {
                    ClipSource::Annotation(annotation) => {
                        annotation.spectrum_style = SpectrumStyle::Bars
                    }
                    ClipSource::Group(group) => reset(&mut group.timeline),
                    _ => {}
                }
            }
        }
    }
    reset(&mut bars.timeline);
    assert!(bars.required_version() < 48);
    assert!(ct_engine::audio_levels::scopes::compatible(&styled, &bars));
    assert_eq!(
        reference(&styled, at).spectrum,
        reference(&bars, at).spectrum
    );
    let styled_frame = render_frame(&styled, at, CANVAS, Some(&gpu)).unwrap();
    let bars_frame = render_frame(&bars, at, CANVAS, Some(&gpu)).unwrap();
    assert_ne!(styled_frame, bars_frame, "the style changes the pixels");
    same(&bars_frame, &preview(&bars, at, &gpu), "bars");
}

#[test]
fn lossless_video_frames_match_the_preview_scene() {
    let fixture = tones::ToneFixture::new(2, false);
    let project = project(&fixture, SpectrumStyle::LINE);
    let directory = output::Directory::new();
    let gpu = ct_render::headless_device().unwrap();
    let mut job = output::job(directory.0.join("spectrum-styles.mkv"), output::video(None));
    job.size = CANVAS;
    export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    let mut decoder = VideoDecoder::open(&job.path, None).unwrap();
    for index in 0..3 {
        let frame = decoder.next_frame().unwrap().expect("exported frame");
        assert_eq!([frame.width, frame.height], CANVAS);
        let at = job.range.0 + job.frame_rate.time_of_frame(index);
        let expected = preview(&project, at, &gpu);
        assert!(lit(&expected, RADIAL_X, 5..155) && lit(&expected, LINE_X, 5..155));
        same(&frame.rgba, &expected, &format!("video frame {index}"));
    }
    assert!(decoder.next_frame().unwrap().is_none());
}
