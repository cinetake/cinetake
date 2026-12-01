//! All visualizer kinds retain actual stored bands/source without ID validation.
use super::*;
use ct_model::{
    Annotation, Time, TrackId,
    annotation::{AnnotationKind, SpectrumBandCount},
};
use serde_json::json;

#[test]
fn annotation_audio_read_copies_all_visualizer_sources_and_saved_bands_without_lookup_or_writes() {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    assert_eq!(inspect(&clip), RawAnnotationAudio::None {});
    clip.source = ClipSource::Annotation(Box::new(Annotation::text("literal")));
    let ClipSource::Annotation(a) = &mut clip.source else {
        unreachable!()
    };
    a.audio_source = AudioVisualizerSource::TrackPreMaster(TrackId(u64::MAX));
    assert_eq!(inspect(&clip), RawAnnotationAudio::None {});
    for (kind, source, bands, expected_source, expected_bands) in [
        (
            AnnotationKind::AudioLevelBars,
            AudioVisualizerSource::Composition,
            SpectrumBandCount::Eight,
            json!({"state":"composition"}),
            8,
        ),
        (
            AnnotationKind::AudioWaveform,
            AudioVisualizerSource::Unbound,
            SpectrumBandCount::Sixteen,
            json!({"state":"unbound"}),
            16,
        ),
        (
            AnnotationKind::AudioSpectrum,
            AudioVisualizerSource::TrackPreMaster(TrackId(u64::MAX)),
            SpectrumBandCount::ThirtyTwo,
            json!({"state":"track","track":"18446744073709551615"}),
            32,
        ),
    ] {
        let ClipSource::Annotation(a) = &mut clip.source else {
            unreachable!()
        };
        a.kind = kind;
        a.audio_source = source;
        a.spectrum_bands = bands;
        let before = serde_json::to_vec(&clip).unwrap();
        assert_eq!(
            serde_json::to_value(inspect(&clip)).unwrap(),
            json!({"state":"stored","source":expected_source,"bands":expected_bands})
        );
        assert_eq!(serde_json::to_vec(&clip).unwrap(), before);
    }
}
