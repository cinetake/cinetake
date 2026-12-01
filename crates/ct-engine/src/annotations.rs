//! Drawn annotation images, cached per clip until their content or pixel scale changes.

use std::collections::HashMap;
use std::sync::Arc;

use ct_model::{Annotation, ClipId, Time};
use ct_render::ImageData;

/// Texture keys of annotations live in their own range (media frames use clip ids).
const KEY_BIT: u64 = 1 << 62;
/// Frames an unused entry is kept.
const EVICT_AFTER_FRAMES: u64 = 300;

struct Entry {
    fingerprint: u64,
    /// Byte boundary in complete shaped text; None is the legacy full draw.
    text_reveal: Option<usize>,
    levels: Option<[u32; 2]>,
    waveform: Option<Box<ct_draw::WaveformWindow>>,
    spectrum: Option<Box<ct_draw::SpectrumDisplay>>,
    /// Scale the image is drawn at (after ct-draw's size limit).
    scale: f32,
    /// `None` when the annotation draws nothing (empty box).
    image: Option<(ImageData, f32)>,
    last_used: u64,
}

#[derive(Default)]
pub struct AnnotationCache {
    entries: HashMap<ClipId, Entry>,
    frame: u64,
}

/// Requested raster scale for a display scale: rounded up to quarter steps so that
/// small scale changes (animations, zooming) reuse the image.
pub fn quantize_scale(scale: f32) -> f32 {
    // Composition cameras can magnify a small caption beyond the old 8x limit.
    // ct-draw bounds the actual raster dimensions after this scale quantization.
    if !scale.is_finite() {
        return 1.0;
    }
    ((scale * 4.0).ceil() / 4.0).max(0.25)
}

impl AnnotationCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// The drawn image of `annotation` (premultiplied) and its margin in canvas pixels.
    pub fn image(
        &mut self,
        clip: ClipId,
        annotation: &Annotation,
        scale: f32,
    ) -> Option<(ImageData, f32)> {
        self.image_at(clip, annotation, scale, Time(i64::MAX))
    }

    /// Reveals a prefix of the complete shaped text without changing its layout,
    /// wrapping, background, or annotation dimensions. None retains the full draw.
    pub fn image_with_text_reveal(
        &mut self,
        clip: ClipId,
        annotation: &Annotation,
        scale: f32,
        byte_end: Option<usize>,
    ) -> Option<(ImageData, f32)> {
        self.image_with_signals_and_text_reveal(
            clip,
            annotation,
            scale,
            Time(i64::MAX),
            None,
            None,
            None,
            byte_end,
        )
    }

    /// Draws the time-varying part before caching, so an unchanged completed sketch
    /// shares a raster while every different drawing progress gets fresh pixels.
    pub fn image_at(
        &mut self,
        clip: ClipId,
        annotation: &Annotation,
        scale: f32,
        local: Time,
    ) -> Option<(ImageData, f32)> {
        self.image_at_with_levels(clip, annotation, scale, local, None)
    }

    /// The supplied levels belong to the enclosing rendered composition, not the
    /// annotation's local clock. Equal normalized heights share the current image.
    pub fn image_at_with_levels(
        &mut self,
        clip: ClipId,
        annotation: &Annotation,
        scale: f32,
        local: Time,
        audio_levels: Option<[f32; 2]>,
    ) -> Option<(ImageData, f32)> {
        self.image_at_with_audio(clip, annotation, scale, local, audio_levels, None)
    }

    /// Runtime audio belongs to the enclosing composition. Only waveform entries
    /// own a window; bars and other annotations retain their compact cache key.
    pub fn image_at_with_audio(
        &mut self,
        clip: ClipId,
        annotation: &Annotation,
        scale: f32,
        local: Time,
        audio_levels: Option<[f32; 2]>,
        audio_waveform: Option<&ct_draw::WaveformWindow>,
    ) -> Option<(ImageData, f32)> {
        self.image_at_with_audio_signals(
            clip,
            annotation,
            scale,
            local,
            audio_levels,
            audio_waveform,
            None,
        )
    }

    /// Only spectrum annotations retain all canonical display heights in the key.
    #[allow(clippy::too_many_arguments)]
    pub fn image_at_with_audio_signals(
        &mut self,
        clip: ClipId,
        annotation: &Annotation,
        scale: f32,
        local: Time,
        audio_levels: Option<[f32; 2]>,
        audio_waveform: Option<&ct_draw::WaveformWindow>,
        audio_spectrum: Option<&ct_draw::SpectrumDisplay>,
    ) -> Option<(ImageData, f32)> {
        self.image_with_signals_and_text_reveal(
            clip,
            annotation,
            scale,
            local,
            audio_levels,
            audio_waveform,
            audio_spectrum,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn image_with_signals_and_text_reveal(
        &mut self,
        clip: ClipId,
        annotation: &Annotation,
        scale: f32,
        local: Time,
        audio_levels: Option<[f32; 2]>,
        audio_waveform: Option<&ct_draw::WaveformWindow>,
        audio_spectrum: Option<&ct_draw::SpectrumDisplay>,
        text_reveal: Option<usize>,
    ) -> Option<(ImageData, f32)> {
        // A saved local source cannot consume this unscoped composition signal.
        // Return before touching an earlier valid composition cache entry.
        if !annotation.audio_source.is_composition() {
            return None;
        }
        let spectrum = if matches!(
            annotation.kind,
            ct_model::annotation::AnnotationKind::AudioSpectrum
        ) {
            Some(ct_draw::normalized_spectrum(audio_spectrum?))
        } else {
            None
        };
        let waveform = if matches!(
            annotation.kind,
            ct_model::annotation::AnnotationKind::AudioWaveform
        ) {
            Some(ct_draw::normalized_waveform(audio_waveform?))
        } else {
            None
        };
        let levels = if matches!(
            annotation.kind,
            ct_model::annotation::AnnotationKind::AudioLevelBars
        ) {
            Some(ct_draw::audio_level_heights(audio_levels?).map(f32::to_bits))
        } else {
            None
        };
        let mut evaluated;
        let annotation = if annotation.sketch.is_some() {
            evaluated = annotation.baked_at(local);
            &mut evaluated
        } else {
            annotation
        };
        // Requests above ct-draw's size limit all get the same, limited raster.
        let scale = ct_draw::raster_scale(annotation, quantize_scale(scale));
        let fingerprint = annotation.fingerprint();
        let frame = self.frame;
        if let Some(entry) = self.entries.get_mut(&clip)
            && entry.fingerprint == fingerprint
            && entry.text_reveal == text_reveal
            && entry.levels == levels
            && entry.waveform.as_deref() == waveform.as_ref()
            && entry.spectrum.as_deref() == spectrum.as_ref()
            && entry.scale == scale
        {
            entry.last_used = frame;
            return entry.image.clone();
        }
        let raster = if let Some(byte_end) = text_reveal {
            ct_draw::rasterize_text_reveal(annotation, scale, byte_end)
        } else {
            ct_draw::rasterize_with_audio_signals(
                annotation,
                scale,
                local,
                audio_levels,
                waveform.as_ref(),
                spectrum.as_ref(),
            )
        };
        let image = raster.map(|raster| {
            (
                ImageData {
                    key: clip.0 | KEY_BIT,
                    // Clip ids restart in every project (and with them the keys) while
                    // the compositor keeps its textures.
                    serial: ImageData::next_serial(),
                    width: raster.width,
                    height: raster.height,
                    rgba: Arc::new(raster.rgba),
                },
                raster.margin,
            )
        });
        self.entries.insert(
            clip,
            Entry {
                fingerprint,
                text_reveal,
                levels,
                waveform: waveform.map(Box::new),
                spectrum: spectrum.map(Box::new),
                scale,
                image: image.clone(),
                last_used: frame,
            },
        );
        image
    }

    /// Call once per rendered frame; forgets images of clips no longer shown.
    pub fn end_frame(&mut self) {
        self.frame += 1;
        let frame = self.frame;
        self.entries
            .retain(|_, e| frame.saturating_sub(e.last_used) <= EVICT_AFTER_FRAMES);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::annotation::ShapeKind;

    #[test]
    fn images_are_reused_until_content_or_scale_changes() {
        let mut cache = AnnotationCache::new();
        let mut a = Annotation::shape(ShapeKind::Rectangle, [255, 0, 0, 255]);
        let (first, margin) = cache.image(ClipId(1), &a, 1.0).unwrap();
        assert_eq!(margin, 2.0);
        assert_eq!(first.key, 1 | KEY_BIT);
        let (same, _) = cache.image(ClipId(1), &a, 1.0).unwrap();
        assert_eq!(same.serial, first.serial, "cached");
        let (finer, _) = cache.image(ClipId(1), &a, 1.1).unwrap();
        assert_ne!(finer.serial, first.serial, "1.1 needs the 1.25 raster");
        let (again, _) = cache.image(ClipId(1), &a, 1.2).unwrap();
        assert_eq!(again.serial, finer.serial, "same quarter step");
        a.size[0] += 10.0;
        let (changed, _) = cache.image(ClipId(1), &a, 1.2).unwrap();
        assert_ne!(changed.serial, again.serial);
        assert_eq!(quantize_scale(0.01), 0.25);
    }

    #[test]
    fn requests_beyond_the_raster_limit_share_one_image() {
        let mut cache = AnnotationCache::new();
        // So wide that ct-draw limits every scale above about 1.
        let mut a = Annotation::shape(ShapeKind::Rectangle, [255, 0, 0, 255]);
        a.size = [8000.0, 10.0];
        assert!(ct_draw::raster_scale(&a, 2.0) < 1.1);
        let (first, _) = cache.image(ClipId(1), &a, 2.0).unwrap();
        for scale in [2.6, 4.0, 8.0] {
            let (same, _) = cache.image(ClipId(1), &a, scale).unwrap();
            assert_eq!(same.serial, first.serial, "scale {scale}: same raster");
        }
        let (smaller, _) = cache.image(ClipId(1), &a, 0.5).unwrap();
        assert_ne!(smaller.serial, first.serial);
        assert!(smaller.width < first.width);
    }

    #[test]
    fn serials_are_unique_across_caches() {
        // The editor starts a new cache for every project, whose clip ids start at 1
        // again, while the compositor keeps its textures by key: a new image under an
        // old key must have a new serial or the old pixels stay on screen.
        let red = Annotation::shape(ShapeKind::Rectangle, [255, 0, 0, 255]);
        let blue = Annotation::shape(ShapeKind::Rectangle, [0, 0, 255, 255]);
        let (old, _) = AnnotationCache::new().image(ClipId(1), &red, 1.0).unwrap();
        let (new, _) = AnnotationCache::new().image(ClipId(1), &blue, 1.0).unwrap();
        assert_eq!(
            (new.key, new.width, new.height),
            (old.key, old.width, old.height)
        );
        assert_ne!(new.serial, old.serial);
    }

    #[test]
    fn unused_entries_are_evicted() {
        let mut cache = AnnotationCache::new();
        let a = Annotation::shape(ShapeKind::Ellipse, [0, 0, 255, 255]);
        cache.image(ClipId(1), &a, 1.0);
        for _ in 0..=EVICT_AFTER_FRAMES {
            cache.end_frame();
        }
        assert!(cache.is_empty());
    }

    #[test]
    fn animated_sketch_reuses_only_equal_drawing_progress() {
        let mut cache = AnnotationCache::new();
        let mut a = Annotation::arrow([255, 0, 0, 255]);
        a.sketch = Some(ct_model::sketch::Sketch::default());
        let (first, _) = cache.image_at(ClipId(1), &a, 1.0, Time::ZERO).unwrap();
        let (half, _) = cache
            .image_at(ClipId(1), &a, 1.0, Time::from_millis(500))
            .unwrap();
        let (full, _) = cache
            .image_at(ClipId(1), &a, 1.0, Time::from_millis(1000))
            .unwrap();
        let (held, _) = cache
            .image_at(ClipId(1), &a, 1.0, Time::from_millis(2000))
            .unwrap();
        assert_ne!(first.serial, half.serial);
        assert_ne!(half.serial, full.serial);
        assert_eq!(full.serial, held.serial);
        assert_ne!(first.rgba, half.rgba);
        assert_ne!(half.rgba, full.rgba);
        assert!(first.rgba.iter().all(|value| *value == 0));
    }
}
