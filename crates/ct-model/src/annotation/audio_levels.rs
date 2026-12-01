//! Persisted level-bar geometry; measured audio remains runtime-only.

use super::{Annotation, AnnotationKind, ShapeStyle};
use crate::{ClipSource, Project, Timeline};

impl Annotation {
    /// Two vertical bars using the enclosing composition's runtime stereo levels.
    pub fn audio_level_bars() -> Self {
        Self {
            kind: AnnotationKind::AudioLevelBars,
            size: [240.0, 240.0],
            style: ShapeStyle {
                corner_radius: 0.0,
                ..ShapeStyle::default()
            },
            text: None,
            sketch: None,
            freehand: None,
            audio_source: Default::default(),
            spectrum_bands: Default::default(),
            waveform_window_ms: Default::default(),
            spectrum_style: Default::default(),
        }
    }

    /// Two signed lanes using the enclosing composition's trailing second.
    pub fn audio_waveform() -> Self {
        Self {
            kind: AnnotationKind::AudioWaveform,
            size: [640.0, 240.0],
            style: ShapeStyle {
                corner_radius: 0.0,
                ..ShapeStyle::default()
            },
            text: None,
            sketch: None,
            freehand: None,
            audio_source: Default::default(),
            spectrum_bands: Default::default(),
            waveform_window_ms: Default::default(),
            spectrum_style: Default::default(),
        }
    }

    /// Thirty-two frequency-ordered bars in each stereo lane.
    pub fn audio_spectrum() -> Self {
        Self {
            kind: AnnotationKind::AudioSpectrum,
            size: [640.0, 240.0],
            style: ShapeStyle {
                corner_radius: 0.0,
                ..ShapeStyle::default()
            },
            text: None,
            sketch: None,
            freehand: None,
            audio_source: Default::default(),
            spectrum_bands: Default::default(),
            waveform_window_ms: Default::default(),
            spectrum_style: Default::default(),
        }
    }

    pub(crate) fn validate_audio_level_dimensions(&self) -> Result<(), &'static str> {
        if !self.spectrum_bands.is_default() && self.kind != AnnotationKind::AudioSpectrum {
            return Err("only spectrum annotations can select a band count");
        }
        if !self.waveform_window_ms.is_default() && self.kind != AnnotationKind::AudioWaveform {
            return Err("only waveform annotations can select a display window");
        }
        if !self.spectrum_style.is_default() && self.kind != AnnotationKind::AudioSpectrum {
            return Err("only spectrum annotations can select a drawing style");
        }
        if matches!(
            self.kind,
            AnnotationKind::AudioLevelBars
                | AnnotationKind::AudioWaveform
                | AnnotationKind::AudioSpectrum
        ) && self
            .size
            .iter()
            .any(|value| !value.is_finite() || *value <= 0.0)
        {
            return Err("audio visualizers require finite positive dimensions");
        }
        Ok(())
    }
}

impl Timeline {
    pub(crate) fn uses_custom_waveform_window(&self) -> bool {
        self.clips_recursive().into_iter().any(|clip| {
            matches!(&clip.source, ClipSource::Annotation(annotation)
                if !annotation.waveform_window_ms.is_default())
        })
    }

    /// Whether any recursive annotation draws its spectrum in a style other than
    /// bars (radial or line, format 48).
    pub fn uses_spectrum_styles(&self) -> bool {
        self.clips_recursive().into_iter().any(|clip| {
            matches!(&clip.source, ClipSource::Annotation(annotation)
                if !annotation.spectrum_style.is_default())
        })
    }

    /// Whether any recursive annotation requires the runtime stereo spectrum.
    pub fn uses_audio_spectrum(&self) -> bool {
        self.clips_recursive().into_iter().any(|clip| {
            matches!(&clip.source, ClipSource::Annotation(annotation)
                if matches!(annotation.kind, AnnotationKind::AudioSpectrum))
        })
    }

    /// Whether a recursive persisted annotation requires signed history.
    pub fn uses_audio_waveform(&self) -> bool {
        self.clips_recursive().into_iter().any(|clip| {
            matches!(&clip.source, ClipSource::Annotation(annotation)
                if matches!(annotation.kind, AnnotationKind::AudioWaveform))
        })
    }
    /// Whether any persisted clip, including a nested/hidden clip, needs levels.
    pub fn uses_audio_levels(&self) -> bool {
        self.clips_recursive().into_iter().any(|clip| {
            matches!(&clip.source, ClipSource::Annotation(annotation)
                if matches!(annotation.kind, AnnotationKind::AudioLevelBars | AnnotationKind::AudioWaveform | AnnotationKind::AudioSpectrum))
        })
    }
}

impl Project {
    pub fn uses_audio_spectrum(&self) -> bool {
        self.timeline.uses_audio_spectrum()
    }

    pub fn uses_audio_waveform(&self) -> bool {
        self.timeline.uses_audio_waveform()
    }
    pub fn uses_audio_levels(&self) -> bool {
        self.timeline.uses_audio_levels()
    }
}
