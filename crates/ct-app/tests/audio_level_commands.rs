//! The level-bars preset is reachable through the same drawer and palette catalog.

use ct_app::{
    palette_commands,
    ui::annotations::{Category, presets},
};
use ct_model::annotation::AnnotationKind;

#[test]
fn level_bar_preset_contains_editable_geometry_without_baked_samples() {
    let items = presets(Category::Visualizers);
    assert_eq!(
        items.len(),
        5,
        "existing bars, waveform and spectrum indices stay stable before the spectrum styles"
    );
    let bars = &items[0];
    assert!(matches!(bars.kind, AnnotationKind::AudioLevelBars));
    assert!(bars.style.fill.is_some());
    assert!(bars.text.is_none() && bars.sketch.is_none());
    assert!(
        bars.size
            .iter()
            .all(|dimension| dimension.is_finite() && *dimension > 0.0)
    );
}

#[test]
fn palette_contains_the_named_preset_and_category_navigation() {
    let ids: Vec<_> = palette_commands::all()
        .into_iter()
        .map(|command| command.stable_id())
        .collect();
    for expected in [
        "annotation.open.annotations-visualizers",
        "annotation.preset.annotations-visualizers.0",
        "annotation.preset.annotations-visualizers.1",
        "annotation.preset.annotations-visualizers.2",
        "annotation.preset.annotations-visualizers.3",
        "annotation.preset.annotations-visualizers.4",
    ] {
        assert_eq!(
            ids.iter().filter(|id| id.as_str() == expected).count(),
            1,
            "missing or duplicated discrete visualizer operation: {expected}"
        );
    }
}

#[test]
fn waveform_preset_keeps_runtime_samples_out_of_the_editable_annotation() {
    let items = presets(Category::Visualizers);
    let waveform = &items[1];
    assert!(matches!(waveform.kind, AnnotationKind::AudioWaveform));
    assert_eq!(waveform.size, [640.0, 240.0]);
    assert!(waveform.style.fill.is_some());
    assert!(waveform.text.is_none() && waveform.sketch.is_none());
    let serialized = serde_json::to_value(waveform).unwrap();
    assert_eq!(serialized["kind"], "AudioWaveform");
    assert!(serialized.get("samples").is_none());
    assert!(serialized.get("window").is_none());
}

#[test]
fn spectrum_preset_keeps_band_history_out_of_saved_geometry() {
    let items = presets(Category::Visualizers);
    let spectrum = &items[2];
    assert!(matches!(spectrum.kind, AnnotationKind::AudioSpectrum));
    assert_eq!(spectrum.size, [640.0, 240.0]);
    assert!(spectrum.style.fill.is_some());
    assert!(spectrum.text.is_none() && spectrum.sketch.is_none());
    let serialized = serde_json::to_value(spectrum).unwrap();
    assert_eq!(serialized["kind"], "AudioSpectrum");
    for runtime in ["samples", "window", "spectrum", "bands", "cache"] {
        assert!(serialized.get(runtime).is_none());
    }
}

#[test]
fn radial_and_line_presets_are_appended_spectrum_styles_with_saved_geometry_only() {
    use ct_model::annotation::SpectrumStyle;
    let items = presets(Category::Visualizers);
    assert_eq!(items[2].spectrum_style, SpectrumStyle::Bars);
    for (index, style, size) in [
        (3, SpectrumStyle::RADIAL, [360.0, 360.0]),
        (4, SpectrumStyle::LINE, [640.0, 240.0]),
    ] {
        let preset = &items[index];
        assert!(matches!(preset.kind, AnnotationKind::AudioSpectrum));
        assert_eq!(preset.spectrum_style, style);
        assert_eq!(preset.size, size);
        assert!(preset.style.fill.is_some());
        assert!(preset.audio_source.is_composition());
        assert!(preset.spectrum_bands.is_default());
        let serialized = serde_json::to_value(preset).unwrap();
        assert!(serialized.get("spectrum_style").is_some());
        for runtime in ["samples", "window", "spectrum", "bands", "cache"] {
            assert!(serialized.get(runtime).is_none());
        }
    }
}
