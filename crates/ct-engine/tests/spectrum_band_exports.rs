//! Generated tones exercise the shared frame/video/GIF paths and visual cache.
use ct_engine::annotations::AnnotationCache;
use ct_engine::audio_levels::scopes::compatible;
use ct_engine::export::{ExportKind, export, render_frame};
use ct_media::VideoDecoder;
use ct_model::annotation::SpectrumBandCount;
use ct_model::{Annotation, Clip, ClipId, ClipSource, Time};
use std::sync::atomic::AtomicBool;

#[path = "export_audio_levels/support.rs"]
mod output;
#[path = "audio_spectrum_integration/fixture.rs"]
mod tones;

#[test]
fn changing_band_count_replaces_pixels_but_keeps_audio_analysis_compatible() {
    let fixture = tones::ToneFixture::new(2, false);
    let mut project = fixture.project();
    let id = project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(Annotation::audio_spectrum())),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let original = project.clone();
    let mut cache = AnnotationCache::new();
    let mut signal = [[0.0; 32]; 2];
    signal[0][16] = 0.75;
    let mut images = Vec::new();
    for bands in SpectrumBandCount::ALL {
        let at = project.timeline.find(id).unwrap();
        let ClipSource::Annotation(annotation) =
            &mut project.timeline.tracks[at.track].clips[at.index].source
        else {
            panic!("annotation");
        };
        annotation.spectrum_bands = bands;
        let (image, _) = cache
            .image_at_with_audio_signals(
                ClipId(7),
                annotation,
                1.0,
                Time::ZERO,
                None,
                None,
                Some(&signal),
            )
            .unwrap();
        let (again, _) = cache
            .image_at_with_audio_signals(
                ClipId(7),
                annotation,
                1.0,
                Time::ZERO,
                None,
                None,
                Some(&signal),
            )
            .unwrap();
        assert_eq!(image.serial, again.serial);
        assert!(
            compatible(&original, &project),
            "visual geometry does not change audio inputs"
        );
        images.push(image);
    }
    for pair in images.windows(2) {
        assert_ne!(pair[0].serial, pair[1].serial);
        assert_ne!(pair[0].rgba, pair[1].rgba);
    }
}

fn assert_columns(pixels: &[u8], bands: SpectrumBandCount) {
    let red = |x: usize, y: usize| pixels[(y * 320 + x) * 4];
    // 843.75 Hz is bin 36, in the fixed source band 16. At 0.2 seconds it
    // occupies group 4/8, 8/16 or 16/32, independently of production reduction.
    let filled = match bands {
        SpectrumBandCount::Eight => 180,
        SpectrumBandCount::Sixteen => 170,
        SpectrumBandCount::ThirtyTwo => 165,
    };
    assert!(
        red(filled, 30) > 240,
        "expected wide left-channel column at {filled}"
    );
    assert!(red(160, 30) < 10, "the column boundary remains a gap");
    assert!(red(40, 30) < 10, "no invented low-frequency peak");
    assert!(red(filled, 60) < 10, "the stereo lane gap stays empty");
}

#[test]
fn saved_choices_reach_frame_lossless_video_and_gif_with_original_source_unchanged() {
    let fixture = tones::ToneFixture::new(2, false);
    let original = fixture.project();
    let bytes = std::fs::read(&original.media[0].path).unwrap();
    let directory = output::Directory::new();
    let gpu = ct_render::headless_device().unwrap();
    for bands in SpectrumBandCount::ALL {
        let mut project = original.clone();
        project.settings.canvas = [320, 120];
        let mut annotation = Annotation::audio_spectrum();
        annotation.size = [320.0, 100.0];
        annotation.style.fill = Some([255; 4]);
        annotation.spectrum_bands = bands;
        project
            .timeline
            .insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(2.0),
                    ClipSource::Annotation(Box::new(annotation)),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let project = ct_model::Project::from_json(&project.to_json(None).unwrap(), None).unwrap();
        let at = Time::from_millis(200);
        let frame = render_frame(&project, at, [320, 120], Some(&gpu)).unwrap();
        assert_columns(&frame, bands);
        for (extension, kind) in [("mkv", output::video(None)), ("gif", ExportKind::Gif)] {
            let mut job = output::job(
                directory
                    .0
                    .join(format!("bands-{}.{}", bands.count(), extension)),
                kind,
            );
            job.size = [320, 120];
            job.range = (at, Time::from_millis(300));
            export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
            let mut decoder = VideoDecoder::open(&job.path, None).unwrap();
            let decoded = decoder.next_frame().unwrap().unwrap();
            assert_eq!([decoded.width, decoded.height], [320, 120]);
            assert_columns(&decoded.rgba, bands);
            assert!(decoder.next_frame().unwrap().is_none());
        }
    }
    assert_eq!(std::fs::read(&original.media[0].path).unwrap(), bytes);
}
