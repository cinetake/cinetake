//! GPU compositor.
//!
//! A [`Scene`] is a list of layers in canvas pixel coordinates, drawn bottom to top.
//! The same compositor renders the editor preview and the exported frames, so what you
//! see is what you export.
//!
//! Compositing happens in gamma-encoded RGBA8 space with premultiplied alpha (the same
//! space the UI toolkit and most screencast material use).

mod compositor;
pub mod custom_color;
mod exposure;
mod exposure_transform;
pub use exposure_transform::ExposureTransform;
mod matte;
pub use matte::{LayerMatte, MatteMode};
mod device;
mod perspective;
mod procedural;
pub use perspective::Projective2;
mod style;
mod target;

pub use compositor::Compositor;
pub use device::{GpuContext, HeadlessError, headless_device};
pub use style::{
    AlphaMaskStyle, BorderStyle, ChromaKeyStyle, ColorStyle, CustomColor, CustomColorError,
    GlowStyle, LayerStyle, LutData, LutStyle, MaskData, MaskStyle, ShadowStyle, SpotlightStyle,
};
pub use target::{ReadbackError, RenderTarget};

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub use wgpu;

/// Texture format used for layers and render targets.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// 2D affine transform mapping the unit square (layer space, `u, v ∈ [0, 1]`) to
/// canvas pixels: `x = a·u + c·v + tx`, `y = b·u + d·v + ty`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine2 {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Affine2 {
    /// A rectangle of `size` centred at `center`, rotated clockwise by `degrees`.
    pub fn rect(center: [f32; 2], size: [f32; 2], degrees: f32) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        // Columns: the rotated u axis (width) and v axis (height).
        let (a, b) = (size[0] * cos, size[0] * sin);
        let (c, d) = (-size[1] * sin, size[1] * cos);
        Self {
            a,
            b,
            c,
            d,
            tx: center[0] - 0.5 * (a + c),
            ty: center[1] - 0.5 * (b + d),
        }
    }

    /// Canvas position of layer coordinates `(u, v)`.
    pub fn apply(&self, u: f32, v: f32) -> [f32; 2] {
        [
            self.a * u + self.c * v + self.tx,
            self.b * u + self.d * v + self.ty,
        ]
    }

    /// Layer coordinates of canvas point `p`, or `None` for degenerate transforms.
    pub fn invert(&self, p: [f32; 2]) -> Option<[f32; 2]> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-12 {
            return None;
        }
        let x = p[0] - self.tx;
        let y = p[1] - self.ty;
        Some([
            (self.d * x - self.c * y) / det,
            (-self.b * x + self.a * y) / det,
        ])
    }

    /// The four corners in drawing order: top-left, top-right, bottom-right, bottom-left.
    pub fn corners(&self) -> [[f32; 2]; 4] {
        [
            self.apply(0.0, 0.0),
            self.apply(1.0, 0.0),
            self.apply(1.0, 1.0),
            self.apply(0.0, 1.0),
        ]
    }
}

/// Pixels of a layer image (RGBA8, straight alpha, tightly packed).
#[derive(Clone)]
pub struct ImageData {
    /// Identifies the texture slot (e.g. a clip id); textures are reused per key.
    pub key: u64,
    /// Changes whenever the pixels change; equal serials skip the upload. Producers
    /// whose keys can repeat with other pixels (ids restart in every project) take
    /// serials from [`ImageData::next_serial`].
    pub serial: u64,
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
}

impl ImageData {
    /// A serial no other image of this process has had: compositors live longer than
    /// the caches that produce images, so a texture cached under the same key never
    /// passes for these pixels.
    pub fn next_serial() -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }
}

impl std::fmt::Debug for ImageData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageData")
            .field("key", &self.key)
            .field("serial", &self.serial)
            .field("size", &(self.width, self.height))
            .finish()
    }
}

#[derive(Debug, Clone)]
pub enum LayerContent {
    /// A nested composition, rendered offscreen before applying this layer's warp.
    Composition(Box<Scene>),
    /// Equal-weight exposure of one center-time picture, rendered offscreen.
    Exposure(Box<Exposure>),
    /// A GPU-resident premultiplied intermediate produced by scene preparation.
    Rendered { key: u64, texture: wgpu::Texture },
    /// Straight-alpha image (cursor shapes). The compositor premultiplies it when
    /// uploading, so filtering never mixes in the color of transparent texels.
    Image(ImageData),
    /// Premultiplied-alpha image (drawn annotations with soft edges).
    PremultipliedImage(ImageData),
    /// Straight-alpha RGBA in 0..=1.
    Solid([f32; 4]),
    /// Changes what is already drawn inside (or, for a spotlight, outside) the layer's
    /// rectangle.
    Effect(Effect),
    /// A gradient or pattern computed on the GPU (animated backgrounds).
    Procedural(Procedural),
}

/// Content computed per pixel from a few parameters. Patterns are laid out in the
/// layer's own space (its full height is 1, `uv` crops it), so they look the same at
/// every output size; they move with `time × speed` only, so a frame renders the
/// same in the preview and in the export.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Procedural {
    pub kind: ProceduralKind,
    /// Straight-alpha RGBA in 0..=1; patterns blend between them.
    pub colors: [[f32; 4]; 3],
    /// Seconds since the content started.
    pub time: f32,
    /// Animation speed: 0 = still, 1 = normal.
    pub speed: f32,
    /// Pattern size: 1 = normal.
    pub scale: f32,
    /// Direction of gradients, waves and stripes in degrees (clockwise from the x axis).
    pub angle: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProceduralKind {
    /// Linear gradient through the three colors, slowly turning.
    Gradient,
    /// Radial gradient from the centre outwards, slowly pulsing.
    Radial,
    /// Soft color clouds drifting over each other.
    Flow,
    /// Layered waves.
    Waves,
    /// Stripes of the three colors, moving sideways.
    Stripes,
    /// Blurred circles floating upwards over a gradient.
    Bokeh,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Effect {
    pub kind: EffectKind,
    /// Elliptical instead of rectangular area.
    pub ellipse: bool,
    /// Soft edge width in target pixels.
    pub feather: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EffectKind {
    /// Gaussian blur; `radius` in target pixels (about three standard deviations).
    Blur { radius: f32 },
    /// Square blocks of `block` target pixels.
    Pixelate { block: f32 },
    /// Multiplies with `color` (straight RGB) like a highlighter; `strength` in 0..=1.
    Highlight { color: [f32; 3], strength: f32 },
    /// Darkens everything outside the area by `dim` (0..=1). (A spotlight on a single
    /// layer is part of its [`LayerStyle`].)
    Spotlight { dim: f32 },
    /// Shows what is below magnified by `zoom` around the area's centre.
    Magnify { zoom: f32 },
}

#[derive(Debug, Clone)]
pub struct Layer {
    pub content: LayerContent,
    pub transform: Affine2,
    /// Overrides the affine quad with a projective unit-square mapping.
    pub perspective: Option<Projective2>,
    /// Origin of a region effect's logical pixel grid, in target pixels. A camera
    /// translates the grid with its owner instead of anchoring it to the viewport.
    pub effect_origin: [f32; 2],
    pub matte: Option<Box<crate::matte::LayerMatte>>,
    /// Replaces the target pixels (a backdrop effect already blended with its matte).
    pub replace: bool,
    pub opacity: f32,
    /// Visible part of the image in texture coordinates: `[u0, v0, u1, v1]`.
    pub uv: [f32; 4],
    /// Mixes the layer's color towards `rgb` by `a` (straight RGBA; fades through
    /// black or white).
    pub fade: [f32; 4],
    /// Color, shape, shadow and glow effects of image and solid layers. Layers without
    /// one take the plain (faster) path.
    pub style: Option<Box<LayerStyle>>,
    /// The picture this layer is part of (see [`LayerGroup`]); `None` for most layers.
    pub group: Option<LayerGroup>,
}

/// Layers that fade as one picture. Consecutive layers with the same group are drawn
/// into an offscreen texture (each with its own opacity), which is then drawn with the
/// group's opacity: what they cover of each other stays covered at any opacity, as in
/// a device frame whose bezel overlaps the clip's edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerGroup {
    /// Tells neighbouring groups apart.
    pub id: u64,
    /// Opacity of the whole picture (0..=1).
    pub opacity: f32,
}

impl Layer {
    pub const FULL_UV: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

    /// An opaque, unfaded layer showing all of `content`.
    pub fn new(content: LayerContent, transform: Affine2) -> Self {
        Self {
            content,
            transform,
            perspective: None,
            effect_origin: [0.0; 2],
            matte: None,
            replace: false,
            opacity: 1.0,
            uv: Self::FULL_UV,
            fade: [0.0; 4],
            style: None,
            group: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Scene {
    /// Canvas size in pixels.
    pub size: [u32; 2],
    /// Straight-alpha RGBA in 0..=1.
    pub background: [f32; 4],
    pub layers: Vec<Layer>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
    }

    #[test]
    fn unrotated_rect_corners() {
        let t = Affine2::rect([100.0, 50.0], [40.0, 20.0], 0.0);
        let [tl, tr, br, bl] = t.corners();
        assert!(close(tl, [80.0, 40.0]));
        assert!(close(tr, [120.0, 40.0]));
        assert!(close(br, [120.0, 60.0]));
        assert!(close(bl, [80.0, 60.0]));
    }

    #[test]
    fn rotation_is_clockwise_about_the_center() {
        let t = Affine2::rect([0.0, 0.0], [40.0, 20.0], 90.0);
        // Top-left of the layer goes to the top-right after a quarter turn clockwise
        // (screen y points down).
        assert!(close(t.apply(0.0, 0.0), [10.0, -20.0]));
        assert!(close(t.apply(0.5, 0.5), [0.0, 0.0]));
    }

    #[test]
    fn inversion_roundtrip() {
        let t = Affine2::rect([300.0, 200.0], [160.0, 90.0], 33.0);
        for (u, v) in [(0.0, 0.0), (0.25, 0.75), (1.0, 1.0)] {
            let p = t.apply(u, v);
            let back = t.invert(p).unwrap();
            assert!(close(back, [u, v]), "{back:?}");
        }
        assert!(
            Affine2::rect([0.0, 0.0], [0.0, 10.0], 0.0)
                .invert([1.0, 1.0])
                .is_none()
        );
    }
}

/// Fixed work per exposure output pixel; singular samples keep their zero contribution.
pub const EXPOSURE_SAMPLES: usize = 9;

/// Complete premultiplied pictures sampled through nine transforms and averaged.
///
/// With empty `samples`, `source` is one center-time picture rendered once and read
/// by all nine samples. Otherwise `samples` holds exactly eight further pictures:
/// sample `i < 4` reads `samples[i]`, sample 4 reads `source` and sample `i > 4`
/// reads `samples[i - 1]` (see [`Exposure::sample_source`]). Each transform maps
/// its unit square into `size` pixels. A caller must bound source/output dimensions
/// to its admitted render target limits. This is a representation of
/// already-resolved pictures and geometry, not a source-time decoder.
#[derive(Debug, Clone)]
pub struct Exposure {
    pub source: Box<Scene>,
    pub samples: Vec<Scene>,
    pub transforms: [ExposureTransform; EXPOSURE_SAMPLES],
    pub size: [u32; 2],
    /// Admitted texture edge retained through later camera/output resizing.
    pub max_dimension: u32,
}

impl Exposure {
    /// The picture read by sample `index`; the center source when no distinct
    /// per-sample pictures exist (or their count is malformed).
    pub fn sample_source(&self, index: usize) -> &Scene {
        if self.samples.len() != EXPOSURE_SAMPLES - 1 || index == EXPOSURE_SAMPLES / 2 {
            return &self.source;
        }
        let slot = if index < EXPOSURE_SAMPLES / 2 {
            index
        } else {
            index - 1
        };
        self.samples.get(slot).unwrap_or(&self.source)
    }

    /// Every distinct picture, center first.
    pub fn sources(&self) -> impl Iterator<Item = &Scene> {
        std::iter::once(&*self.source).chain(&self.samples)
    }

    /// Every distinct picture, center first.
    pub fn sources_mut(&mut self) -> impl Iterator<Item = &mut Scene> {
        std::iter::once(&mut *self.source).chain(&mut self.samples)
    }
}
