use super::*;
use ct_model::TrackId;
use ct_model::annotation::AudioVisualizerSource;

#[test]
fn nondefault_visualizer_sources_never_use_unscoped_composition_inputs() {
    let waveform = [WaveformBucket {
        min: [-0.5, -0.25],
        max: [0.75, 0.5],
    }; WAVEFORM_BUCKETS];
    let spectrum = [[0.75; 32]; 2];
    for mut annotation in [
        Annotation::audio_level_bars(),
        Annotation::audio_waveform(),
        Annotation::audio_spectrum(),
        Annotation::shape(
            ct_model::annotation::ShapeKind::Rectangle,
            [240, 30, 90, 255],
        ),
    ] {
        let ordinary = rasterize_with_audio_signals(
            &annotation,
            1.0,
            ct_model::Time::ZERO,
            Some([0.5, 0.25]),
            Some(&waveform),
            Some(&spectrum),
        )
        .unwrap();
        assert!(
            ordinary
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] > 0),
            "control must visibly render"
        );
        for source in [
            AudioVisualizerSource::TrackPreMaster(TrackId(1)),
            AudioVisualizerSource::Unbound,
        ] {
            annotation.audio_source = source;
            assert!(
                rasterize_with_audio_signals(
                    &annotation,
                    1.0,
                    ct_model::Time::ZERO,
                    Some([0.5, 0.25]),
                    Some(&waveform),
                    Some(&spectrum)
                )
                .is_none()
            );
            assert!(
                rasterize_at_with_audio(
                    &annotation,
                    1.0,
                    ct_model::Time::ZERO,
                    Some([0.5; 2]),
                    Some(&waveform)
                )
                .is_none()
            );
            assert!(
                rasterize_at_with_levels(&annotation, 1.0, ct_model::Time::ZERO, Some([0.5; 2]))
                    .is_none()
            );
            assert!(rasterize(&annotation, 1.0).is_none());
        }
        annotation.audio_source = AudioVisualizerSource::Composition;
        let restored = rasterize_with_audio_signals(
            &annotation,
            1.0,
            ct_model::Time::ZERO,
            Some([0.5, 0.25]),
            Some(&waveform),
            Some(&spectrum),
        )
        .unwrap();
        assert!(
            restored.rgba == ordinary.rgba,
            "default source behavior must remain unchanged"
        );
    }
}
