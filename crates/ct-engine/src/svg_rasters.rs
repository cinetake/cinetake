//! Keeps bounded vector artwork rasters per composition. Source identity is shared
//! through project/history clones; an edited artwork uses a new Arc allocation.
use std::collections::HashMap;
use std::sync::Arc;

use ct_model::{ClipId, Time, lottie::LottieArtwork, svg::SvgArtwork};
use ct_render::ImageData;

const KEY_BIT: u64 = 1 << 52;
const MAX_CACHE_BYTES: usize = 64 * 1024 * 1024;
const KEEP_FRAMES: u64 = 120;

struct Entry {
    key: u64,
    raster: Option<CachedRaster>,
    used: u64,
}

struct CachedRaster {
    source: Sample,
    image: ImageData,
}

enum Sample {
    Svg(Arc<SvgArtwork>),
    Lottie(Arc<LottieArtwork>, i32),
}

impl Sample {
    fn same_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Svg(a), Self::Svg(b)) => Arc::ptr_eq(a, b),
            (Self::Lottie(a, fa), Self::Lottie(b, fb)) => fa == fb && Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    fn viewport(&self) -> [u32; 2] {
        match self {
            Self::Svg(source) => source.viewport,
            Self::Lottie(source, _) => source.viewport,
        }
    }

    fn rasterize(&self, size: [u32; 2]) -> Option<ct_draw::Raster> {
        match self {
            Self::Svg(source) => ct_draw::svg::rasterize(source, size),
            Self::Lottie(source, frame) => ct_draw::svg::rasterize_lottie(source, *frame, size),
        }
    }
}

#[derive(Default)]
pub(crate) struct SvgCache {
    entries: HashMap<ClipId, Entry>,
    frame: u64,
    bytes: usize,
    sample_error: Option<crate::scene_cache::LottieSampleError>,
}

impl SvgCache {
    pub(crate) fn begin_scene(&mut self) {
        self.sample_error = None;
    }

    pub(crate) fn sample_error(&self) -> Option<crate::scene_cache::LottieSampleError> {
        self.sample_error
    }

    pub(crate) fn image(
        &mut self,
        clip: ClipId,
        source: &Arc<SvgArtwork>,
        scale: f32,
        texture_limit: u32,
    ) -> Option<ImageData> {
        self.sample(clip, Sample::Svg(source.clone()), scale, texture_limit)
    }

    pub(crate) fn lottie_image(
        &mut self,
        clip: ClipId,
        source: &Arc<LottieArtwork>,
        time: Time,
        scale: f32,
        texture_limit: u32,
    ) -> Option<ImageData> {
        let frame = source.frame_at(time)?;
        if source.uses_group_motion()
            && !ct_draw::svg::lottie_group_motion_sample_valid(source, frame)
        {
            self.sample_error
                .get_or_insert(crate::scene_cache::LottieSampleError {
                    clip,
                    source_frame: frame,
                });
            return None;
        }
        self.sample(
            clip,
            Sample::Lottie(source.clone(), frame),
            scale,
            texture_limit,
        )
    }

    fn sample(
        &mut self,
        clip: ClipId,
        source: Sample,
        scale: f32,
        texture_limit: u32,
    ) -> Option<ImageData> {
        let scale = crate::scene_cache::quarter_octave_ceil(scale);
        let [width, height] = ct_draw::svg::raster_size(source.viewport(), scale, texture_limit)?;
        if let Some(entry) = self.entries.get_mut(&clip)
            && let Some(raster) = &entry.raster
            && raster.source.same_as(&source)
            && (raster.image.width, raster.image.height) == (width, height)
        {
            entry.used = self.frame;
            return Some(raster.image.clone());
        }
        let bytes = width as usize * height as usize * 4;
        if bytes > MAX_CACHE_BYTES {
            return None;
        }
        self.discard_raster(clip);
        while self.bytes + bytes > MAX_CACHE_BYTES {
            let oldest = *self
                .entries
                .iter()
                .filter(|(_, entry)| entry.raster.is_some())
                .min_by_key(|(_, entry)| entry.used)?
                .0;
            self.discard_raster(oldest);
        }
        let raster = source.rasterize([width, height])?;
        let serial = ImageData::next_serial();
        // CPU budget eviction releases pixels and source ownership. The active
        // clip keeps its GPU slot so rerasterizing does not accumulate textures.
        let entry = self.entries.entry(clip).or_insert(Entry {
            key: KEY_BIT | (serial & (KEY_BIT - 1)),
            raster: None,
            used: self.frame,
        });
        let image = ImageData {
            key: entry.key,
            serial,
            width,
            height,
            rgba: Arc::new(raster.rgba),
        };
        self.bytes += bytes;
        entry.used = self.frame;
        entry.raster = Some(CachedRaster {
            source,
            image: image.clone(),
        });
        Some(image)
    }

    fn discard_raster(&mut self, clip: ClipId) {
        if let Some(entry) = self.entries.get_mut(&clip)
            && let Some(raster) = entry.raster.take()
        {
            self.bytes -= raster.image.rgba.len();
        }
    }

    pub(crate) fn end_frame(&mut self) {
        self.frame = self.frame.saturating_add(1);
        let frame = self.frame;
        self.entries.retain(|_, entry| {
            let keep = frame.saturating_sub(entry.used) <= KEEP_FRAMES;
            if !keep && let Some(raster) = &entry.raster {
                self.bytes -= raster.image.rgba.len();
            }
            keep
        });
    }
}
