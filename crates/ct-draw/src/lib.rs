//! Draws annotations (shapes, lines and arrows, text) and device frames into RGBA
//! images on the CPU.
//!
//! The compositor places the image with the clip's transform, so an annotation only
//! has to be redrawn when its content or its pixel scale changes.

mod audio_levels;
mod audio_spectrum;
mod audio_spectrum_styles;
mod audio_waveform;
mod device;
mod fonts;
pub mod lottie_import;
mod mask;
mod shape;
mod sketch;
pub mod svg;
pub mod svg_import;
mod svg_xml_guard;
mod text;

use ct_model::annotation::{Annotation, AnnotationKind};
use tiny_skia::{Pixmap, Transform};

pub use audio_levels::heights as audio_level_heights;
pub use audio_spectrum::{SpectrumDisplay, normalized_spectrum};
pub use audio_waveform::{WAVEFORM_BUCKETS, WaveformBucket, WaveformWindow, normalized_waveform};
pub use device::{
    DeviceRaster, device_margins, device_screen_radius, device_screen_size, draw_device,
};
pub use fonts::{font_families, preload_fonts, write_font_environment};
pub use text::{em_size as text_em_size, last_baseline_above_text_bottom};

/// Largest raster edge in pixels (the usual GPU texture size limit).
const MAX_EDGE: f32 = 8192.0;
/// Largest raster area in pixels (4096², twice a 4K UHD frame). Drawing takes several
/// full-size buffers (outline, shadow), so this bounds the memory and time of one draw.
const MAX_PIXELS: f32 = 16_777_216.0;

/// A drawn annotation.
#[derive(Clone)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    /// Premultiplied RGBA, tightly packed.
    pub rgba: Vec<u8>,
    /// Extra border around the annotation box (stroke, shadow) in canvas pixels before
    /// scaling; the image covers the box grown by this margin on every side.
    pub margin: f32,
}

impl std::fmt::Debug for Raster {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Raster")
            .field("size", &(self.width, self.height))
            .field("margin", &self.margin)
            .finish()
    }
}

impl Raster {
    /// Premultiplied pixel at `(x, y)`.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }
}

/// Border the drawing needs outside the box, in canvas pixels.
pub fn margin(annotation: &Annotation) -> f32 {
    let style = &annotation.style;
    let mut m = 2.0;
    if let Some(stroke) = &style.stroke {
        m += stroke.width / 2.0;
    }
    if let Some(outline) = annotation.text.as_ref().and_then(|t| t.outline) {
        m = m.max(2.0 + outline.width);
    }
    if let Some(shadow) = &style.shadow {
        m += shadow.offset[0].abs().max(shadow.offset[1].abs()) + 2.0 * shadow.blur;
    }
    m.ceil()
}

/// Scale `rasterize` actually draws at for a requested `scale`: lowered where needed so
/// the image stays within `MAX_EDGE` per side and `MAX_PIXELS` in total. Requests that
/// map to the same raster scale give the same image, so caches can key on this.
pub fn raster_scale(annotation: &Annotation, scale: f32) -> f32 {
    limit_scale(annotation.size, margin(annotation), scale)
}

fn limit_scale(size: [f32; 2], margin: f32, scale: f32) -> f32 {
    let [w, h] = size.map(|s| s + 2.0 * margin);
    scale
        .min(MAX_EDGE / w.max(h))
        .min((MAX_PIXELS / (w * h)).sqrt())
}

/// Draws `annotation` at `scale` (raster pixels per canvas pixel; limited, see
/// `raster_scale`). Effects are not drawn (the compositor computes them) and return
/// `None`, as do empty boxes.
pub fn rasterize(annotation: &Annotation, scale: f32) -> Option<Raster> {
    rasterize_progress(annotation, scale, 1.0, None, None, None, None)
}

/// Draws a text annotation using its complete layout while revealing only glyph
/// clusters ending at or before `byte_end` in the original UTF-8 text. Callers
/// choose grapheme boundaries; a shaped ligature remains hidden until complete.
/// The background, box, wrapping and alignment retain the full-text geometry.
pub fn rasterize_text_reveal(
    annotation: &Annotation,
    scale: f32,
    byte_end: usize,
) -> Option<Raster> {
    let text = &annotation.text.as_ref()?.text;
    if byte_end > text.len() || !text.is_char_boundary(byte_end) {
        return None;
    }
    let reveal = (byte_end < text.len()).then_some(byte_end);
    rasterize_progress(annotation, scale, 1.0, None, None, None, reveal)
}

/// Draws an annotation at clip-relative time `local`, including sketch progress.
pub fn rasterize_at(annotation: &Annotation, scale: f32, local: ct_model::Time) -> Option<Raster> {
    rasterize_at_with_levels(annotation, scale, local, None)
}

/// Draws runtime stereo bars as well as ordinary annotations. Missing levels are
/// unknown, not silence; level bars return None until their input is available.
pub fn rasterize_at_with_levels(
    annotation: &Annotation,
    scale: f32,
    local: ct_model::Time,
    audio_levels: Option<[f32; 2]>,
) -> Option<Raster> {
    rasterize_at_with_audio(annotation, scale, local, audio_levels, None)
}

/// Draws canonical runtime audio annotations; missing input remains unknown.
pub fn rasterize_at_with_audio(
    annotation: &Annotation,
    scale: f32,
    local: ct_model::Time,
    audio_levels: Option<[f32; 2]>,
    audio_waveform: Option<&WaveformWindow>,
) -> Option<Raster> {
    rasterize_with_audio_signals(annotation, scale, local, audio_levels, audio_waveform, None)
}

/// Draws all canonical audio visualizers without changing legacy entry points.
/// Spectrum values are already normalized display heights, not linear amplitudes.
pub fn rasterize_with_audio_signals(
    annotation: &Annotation,
    scale: f32,
    local: ct_model::Time,
    audio_levels: Option<[f32; 2]>,
    audio_waveform: Option<&WaveformWindow>,
    audio_spectrum: Option<&SpectrumDisplay>,
) -> Option<Raster> {
    rasterize_progress(
        annotation,
        scale,
        annotation.sketch.as_ref().map_or(1.0, |s| s.at(local)),
        audio_levels,
        audio_waveform,
        audio_spectrum,
        None,
    )
}

fn rasterize_progress(
    annotation: &Annotation,
    scale: f32,
    progress: f32,
    audio_levels: Option<[f32; 2]>,
    audio_waveform: Option<&WaveformWindow>,
    audio_spectrum: Option<&SpectrumDisplay>,
    text_reveal: Option<usize>,
) -> Option<Raster> {
    // Unscoped runtime inputs only describe the enclosing Composition source.
    if !annotation.audio_source.is_composition() {
        return None;
    }
    if !annotation.is_drawn() {
        return None;
    }
    let is_levels = matches!(annotation.kind, AnnotationKind::AudioLevelBars);
    let is_waveform = matches!(annotation.kind, AnnotationKind::AudioWaveform);
    let is_spectrum = matches!(annotation.kind, AnnotationKind::AudioSpectrum);
    if (is_levels || is_waveform || is_spectrum)
        && (!scale.is_finite()
            || annotation
                .size
                .iter()
                .any(|value| !value.is_finite() || *value <= 0.0))
    {
        return None;
    }
    let heights = if is_levels {
        Some(audio_level_heights(audio_levels?))
    } else {
        None
    };
    let waveform = if is_waveform {
        Some(normalized_waveform(audio_waveform?))
    } else {
        None
    };
    let spectrum = if is_spectrum {
        Some(normalized_spectrum(audio_spectrum?))
    } else {
        None
    };
    let [w, h] = annotation.size;
    if w <= 0.0 || h <= 0.0 || scale <= 0.0 {
        return None;
    }
    let margin = margin(annotation);
    let scale = limit_scale(annotation.size, margin, scale);
    // Clamped too: rounding can lift a limited edge a hair above `MAX_EDGE`.
    let width = ((w + 2.0 * margin) * scale).ceil().clamp(1.0, MAX_EDGE) as u32;
    let height = ((h + 2.0 * margin) * scale).ceil().clamp(1.0, MAX_EDGE) as u32;
    let mut pixmap = Pixmap::new(width, height)?;
    // Box coordinates in canvas pixels -> raster pixels.
    let to_raster = Transform::from_translate(margin, margin).post_scale(scale, scale);

    if let Some(heights) = heights {
        audio_levels::draw(&mut pixmap, annotation, heights, to_raster);
    } else if let Some(waveform) = waveform.as_ref() {
        audio_waveform::draw(&mut pixmap, annotation, waveform, to_raster, scale);
    } else if let Some(spectrum) = spectrum.as_ref() {
        audio_spectrum::draw(&mut pixmap, annotation, spectrum, to_raster, scale);
    } else if annotation.sketch.is_some() || annotation.freehand.is_some() {
        sketch::draw(&mut pixmap, annotation, progress, to_raster);
    } else {
        match annotation.kind {
            AnnotationKind::Shape(kind) => {
                shape::draw_shape(&mut pixmap, kind, annotation, to_raster)
            }
            AnnotationKind::Line { start, end } => {
                shape::draw_line(&mut pixmap, start, end, annotation, to_raster)
            }
            AnnotationKind::Effect(_)
            | AnnotationKind::AudioLevelBars
            | AnnotationKind::AudioWaveform
            | AnnotationKind::AudioSpectrum => return None,
        }
    }
    if !is_levels
        && !is_waveform
        && !is_spectrum
        && let Some(block) = &annotation.text
        && !block.text.trim().is_empty()
    {
        text::draw_text(
            &mut pixmap,
            block,
            annotation.size,
            margin,
            scale,
            text_reveal,
        );
    }
    if let Some(shadow) = &annotation.style.shadow {
        mask::drop_shadow(&mut pixmap, shadow, scale);
    }
    Some(Raster {
        width,
        height,
        rgba: pixmap.take(),
        margin,
    })
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod audio_binding_tests;

#[cfg(test)]
mod audio_levels_tests;

#[cfg(test)]
mod audio_waveform_tests;

#[cfg(test)]
mod audio_spectrum_tests;

#[cfg(test)]
mod text_reveal_tests;
