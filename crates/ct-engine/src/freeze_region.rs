//! The freeze region (V5): part of a clip's picture keeps showing one frame of its
//! media while the rest plays.
//!
//! The frozen frame is pasted into the decoded picture on the CPU, before the picture
//! becomes a layer. Every other effect (crop, mask, keying, colors, corners, shadows,
//! transitions) then treats it as the clip's own picture, and preview workers and
//! export share one function, so both show the same pixels.

use std::path::PathBuf;

use ct_media::{VideoDecoder, VideoFrame};
use ct_model::effects::MaskShape;
use ct_model::{Clip, ClipSource, MediaKind, Project, Time};

use crate::composition::base_size;

/// What to paste where, as fractions of the decoded picture (stored orientation),
/// independent of the decoded size.
#[derive(Debug, Clone, PartialEq)]
pub struct StillPatch {
    /// Media time of the frozen frame.
    pub frame: Time,
    /// `x0, y0, x1, y1` of the region (stored orientation).
    pub rect: [f32; 4],
    pub ellipse: bool,
    /// Corner radius as fractions of the stored width and height.
    pub radius: [f32; 2],
    /// Soft edge width as fractions of the stored width and height.
    pub feather: [f32; 2],
}

impl StillPatch {
    /// The patch of `clip`'s freeze region; `None` without a region or for clips that
    /// do not show a video file.
    pub fn of(project: &Project, clip: &Clip) -> Option<StillPatch> {
        let region = clip.effects.freeze?;
        let ClipSource::Media {
            media,
            video_stream: Some(stream),
            ..
        } = &clip.source
        else {
            return None;
        };
        let item = project.media(*media)?;
        if item.info.kind() != Some(MediaKind::Video) {
            return None;
        }
        let rotation = item.info.video_stream(*stream)?.rotation;
        let [left, top, width, height] = region.rect;
        let a = display_to_stored(rotation, left, top);
        let b = display_to_stored(rotation, left + width, top + height);
        // Canvas pixels at scale 1 as fractions of the picture: the upright picture's
        // size on the canvas, turned like the stored picture.
        let [w, h] = base_size(project, clip)?;
        let stored = if rotation.rem_euclid(180) == 90 {
            [h, w]
        } else {
            [w, h]
        };
        let fractions = |px: f32| {
            let px = px.max(0.0);
            [px / stored[0].max(1.0), px / stored[1].max(1.0)]
        };
        Some(StillPatch {
            frame: region.frame,
            rect: [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)],
            ellipse: region.shape == MaskShape::Ellipse,
            radius: fractions(region.radius),
            feather: fractions(region.feather),
        })
    }
}

/// The frozen frames of one video stream: decoded by a decoder of their own (never the
/// one that plays) the way clip pictures are decoded, and kept while patches ask for
/// the same frame at the same size.
pub struct Stills {
    path: PathBuf,
    stream: Option<usize>,
    cached: Option<CachedStill>,
    conversions: u64,
}

struct CachedStill {
    /// Media time and size limit it was decoded for.
    at: Time,
    max_size: Option<(u32, u32)>,
    /// `None` when there is no frame to decode.
    frame: Option<VideoFrame>,
}

impl Stills {
    pub fn new(path: PathBuf, stream: Option<usize>) -> Self {
        Self {
            path,
            stream,
            cached: None,
            conversions: 0,
        }
    }

    /// Pastes the still of `patch` into `frame`, which was decoded with `max_size`.
    pub fn apply(
        &mut self,
        frame: &mut VideoFrame,
        patch: &StillPatch,
        max_size: Option<(u32, u32)>,
    ) {
        let fresh = self
            .cached
            .as_ref()
            .is_some_and(|c| (c.at, c.max_size) == (patch.frame, max_size));
        if !fresh {
            self.cached = Some(CachedStill {
                at: patch.frame,
                max_size,
                frame: self.decode(patch.frame, max_size),
            });
        }
        let Some(still) = self.cached.as_ref().and_then(|c| c.frame.as_ref()) else {
            return;
        };
        if (still.width, still.height) != (frame.width, frame.height) {
            log::warn!(
                "freeze region: the still is {}×{}, the picture {}×{}",
                still.width,
                still.height,
                frame.width,
                frame.height
            );
            return;
        }
        apply_still(
            &mut frame.rgba,
            [frame.width, frame.height],
            &still.rgba,
            patch,
        );
    }

    /// Number of stills converted so far (diagnostics).
    pub fn conversions(&self) -> u64 {
        self.conversions
    }

    fn decode(&mut self, at: Time, max_size: Option<(u32, u32)>) -> Option<VideoFrame> {
        let decoded = VideoDecoder::open(&self.path, self.stream).and_then(|mut decoder| {
            decoder.set_premultiplied(true);
            decoder.set_max_output_size(max_size);
            decoder.frame_at(at)
        });
        match decoded {
            Ok(frame) => {
                self.conversions += u64::from(frame.is_some());
                frame
            }
            Err(err) => {
                log::warn!("freeze region: {}: {err}", self.path.display());
                None
            }
        }
    }
}

/// The point of the decoded picture (stored orientation) that shows point `x`, `y` of
/// the upright picture (fractions); `rotation` is the media's rotation in degrees.
pub fn display_to_stored(rotation: i32, x: f32, y: f32) -> (f32, f32) {
    match rotation.rem_euclid(360) {
        90 => (y, 1.0 - x),
        180 => (1.0 - x, 1.0 - y),
        270 => (1.0 - y, x),
        _ => (x, y),
    }
}

/// Blends `still` into `frame` inside the patch. Both are premultiplied RGBA of `size`;
/// only the region's bounding box is touched, with a deterministic integer blend.
/// Pictures of another size are left alone.
pub fn apply_still(frame: &mut [u8], size: [u32; 2], still: &[u8], patch: &StillPatch) {
    let [width, height] = size.map(|v| v as usize);
    let len = width * height * 4;
    if frame.len() != len || still.len() != len {
        log::warn!(
            "freeze region: a picture of {} bytes and a still of {} bytes do not match {width}×{height}",
            frame.len(),
            still.len()
        );
        return;
    }
    let (w, h) = (width as f32, height as f32);
    let lo = [patch.rect[0] * w, patch.rect[1] * h];
    let hi = [patch.rect[2] * w, patch.rect[3] * h];
    // In decoded pixels, which are square (the display size is the stored size, turned).
    let radius = (patch.radius[0] * w + patch.radius[1] * h) / 2.0;
    let feather = (patch.feather[0] * w + patch.feather[1] * h) / 2.0;
    let coverage = |x: usize, y: usize| -> u32 {
        let p = [x as f32 + 0.5, y as f32 + 0.5];
        let d = if patch.ellipse {
            ellipse_distance(p, lo, hi)
        } else {
            rounded_box(p, lo, hi, radius)
        };
        let a = if feather > 0.0 {
            // As soft mask edges: centred on the outline.
            (0.5 - d / feather.max(1.0)).clamp(0.0, 1.0)
        } else if d <= 0.0 {
            1.0
        } else {
            0.0
        };
        (a * 256.0).round() as u32
    };
    // Row `y` in spans `[start, full, fall, end]`: `start..full` and `fall..end` are
    // blended pixel by pixel, the fully covered `full..fall` is copied, the rest is
    // left alone.
    let fill = |frame: &mut [u8], y: usize, [start, full, fall, end]: [usize; 4]| {
        let row = y * width * 4;
        let blend = |frame: &mut [u8], x: usize| {
            let a = coverage(x, y);
            let i = row + x * 4;
            for (live, still) in frame[i..i + 4].iter_mut().zip(&still[i..i + 4]) {
                *live = ((*live as u32 * (256 - a) + *still as u32 * a + 128) >> 8) as u8;
            }
        };
        for x in start..full {
            blend(frame, x);
        }
        frame[row + full * 4..row + fall * 4]
            .copy_from_slice(&still[row + full * 4..row + fall * 4]);
        for x in fall..end {
            blend(frame, x);
        }
    };
    if patch.ellipse && feather > 0.0 {
        let ellipse = SoftEllipse::new(lo, hi, feather.max(1.0));
        for y in ellipse.rows(height) {
            if let Some(spans) = ellipse.row(y, width) {
                fill(frame, y, spans);
            }
        }
        return;
    }
    // The bounding box, with the outer half of the soft edge.
    let reach = if feather > 0.0 {
        feather.max(1.0) / 2.0 + 1.0
    } else {
        0.0
    };
    let span = |a: f32, b: f32, n: usize| {
        let from = (a - reach).floor().clamp(0.0, n as f32) as usize;
        let to = (b + reach).ceil().clamp(0.0, n as f32) as usize;
        (from, to)
    };
    let (x0, x1) = span(lo[0], hi[0], width);
    let (y0, y1) = span(lo[1], hi[1], height);
    if x0 >= x1 {
        return;
    }
    // Rounded boxes (whose distance is the true one) and hard-edged ellipses are convex
    // and symmetric: along a row the coverage rises up to the centre column and falls
    // after it. Only the soft edges are evaluated pixel by pixel; the fully covered
    // middle is copied.
    let middle = ((lo[0] + hi[0]) / 2.0 - 0.5)
        .ceil()
        .clamp(x0 as f32, x1 as f32) as usize;
    for y in y0..y1 {
        let start = first(x0, middle, |x| coverage(x, y) > 0);
        let full = first(start, middle, |x| coverage(x, y) == 256);
        let fall = first(middle, x1, |x| coverage(x, y) < 256);
        let end = first(fall, x1, |x| coverage(x, y) == 0);
        fill(frame, y, [start, full, fall, end]);
    }
}

/// Where the soft edge of an ellipse lies. Its approximate distance (as the masks') is
/// not monotonic along a row inside an elongated ellipse, and away from the axes it is
/// shorter than the true distance, so the edge reaches further than `feather / 2`. It
/// is therefore not searched but bounded: with `k` the ellipse's implicit function (1 on
/// the outline), the distance lies between `k - 1` times the smaller and the larger
/// radius. Coverage is full where `k ≤ 1 - margin` and none where `k ≥ 1 + margin`,
/// with `margin = (feather / 2 + 1) / smaller radius` (a pixel to spare); every pixel in
/// between is evaluated.
struct SoftEllipse {
    centre: [f32; 2],
    /// The radii as the distance clamps them.
    radius: [f32; 2],
    margin: f32,
}

impl SoftEllipse {
    fn new(lo: [f32; 2], hi: [f32; 2], feather: f32) -> Self {
        let radius = [
            ((hi[0] - lo[0]) * 0.5).max(1e-3),
            ((hi[1] - lo[1]) * 0.5).max(1e-3),
        ];
        Self {
            centre: [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5],
            margin: (feather / 2.0 + 1.0) / radius[0].min(radius[1]),
            radius,
        }
    }

    /// Indices of the pixels whose centres lie within `half` of `centre` on an axis of
    /// `n` pixels, with one more on either side.
    fn around(centre: f32, half: f32, n: usize) -> (usize, usize) {
        let clamp = |x: f32| x.clamp(0.0, n as f32) as usize;
        (
            clamp((centre - half - 0.5).floor() - 1.0),
            clamp((centre + half - 0.5).floor() + 2.0),
        )
    }

    /// The rows of a picture `height` high that the soft edge may reach.
    fn rows(&self, height: usize) -> std::ops::Range<usize> {
        let (from, to) = Self::around(self.centre[1], self.radius[1] * (1.0 + self.margin), height);
        from..to
    }

    /// The spans of row `y` (as `apply_still` fills them) in a picture `width` wide;
    /// `None` when the soft edge does not reach the row.
    fn row(&self, y: usize, width: usize) -> Option<[usize; 4]> {
        let qy = (y as f32 + 0.5 - self.centre[1]) / self.radius[1];
        // Half the width of the row within `k < scale`, in pixels.
        let half = |scale: f32| {
            let s = scale * scale - qy * qy;
            (scale > 0.0 && s > 0.0).then(|| self.radius[0] * s.sqrt())
        };
        let (start, end) = Self::around(self.centre[0], half(1.0 + self.margin)?, width);
        let (full, fall) = match half(1.0 - self.margin) {
            Some(inner) => {
                // The pixels whose centres lie within, one fewer on either side.
                let clamp = |x: f32| (x.max(0.0) as usize).clamp(start, end);
                let full = clamp((self.centre[0] - inner - 0.5).ceil() + 1.0);
                let fall = clamp((self.centre[0] + inner - 0.5).floor()).max(full);
                (full, fall)
            }
            None => (end, end),
        };
        Some([start, full, fall, end])
    }
}

/// The first `x` in `from..to` for which `pred` holds, given that it holds for every
/// `x` after that one too (`to` if none).
fn first(mut from: usize, mut to: usize, pred: impl Fn(usize) -> bool) -> usize {
    while from < to {
        let mid = from + (to - from) / 2;
        if pred(mid) {
            to = mid;
        } else {
            from = mid + 1;
        }
    }
    from
}

/// Signed distance from `p` to the rectangle `lo`..`hi` with rounded corners (as the
/// compositor's masks).
fn rounded_box(p: [f32; 2], lo: [f32; 2], hi: [f32; 2], radius: f32) -> f32 {
    let half = [
        ((hi[0] - lo[0]) * 0.5).max(0.0),
        ((hi[1] - lo[1]) * 0.5).max(0.0),
    ];
    let r = radius.clamp(0.0, half[0].min(half[1]));
    let q = [
        (p[0] - (lo[0] + hi[0]) * 0.5).abs() - half[0] + r,
        (p[1] - (lo[1] + hi[1]) * 0.5).abs() - half[1] + r,
    ];
    q[0].max(0.0).hypot(q[1].max(0.0)) + q[0].max(q[1]).min(0.0) - r
}

/// Approximate signed distance from `p` to the ellipse inscribed in `lo`..`hi` (as the
/// compositor's masks): close to the true distance near the outline.
fn ellipse_distance(p: [f32; 2], lo: [f32; 2], hi: [f32; 2]) -> f32 {
    let r = [
        ((hi[0] - lo[0]) * 0.5).max(1e-3),
        ((hi[1] - lo[1]) * 0.5).max(1e-3),
    ];
    let q = [p[0] - (lo[0] + hi[0]) * 0.5, p[1] - (lo[1] + hi[1]) * 0.5];
    let k0 = (q[0] / r[0]).hypot(q[1] / r[1]);
    let k1 = (q[0] / (r[0] * r[0])).hypot(q[1] / (r[1] * r[1]));
    if k1 < 1e-6 {
        return -r[0].min(r[1]);
    }
    k0 * (k0 - 1.0) / k1
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::effects::FreezeRegion;
    use ct_model::{Annotation, ClipId, MediaId, MediaInfo, MediaItem, VideoStreamInfo};

    const LIVE: u8 = 10;
    const STILL: u8 = 200;

    /// A `width` × `height` live picture and still, each one flat value.
    fn pictures(width: u32, height: u32) -> (Vec<u8>, Vec<u8>) {
        let n = (width * height * 4) as usize;
        (vec![LIVE; n], vec![STILL; n])
    }

    fn patch(rect: [f32; 4]) -> StillPatch {
        StillPatch {
            frame: Time::ZERO,
            rect,
            ellipse: false,
            radius: [0.0; 2],
            feather: [0.0; 2],
        }
    }

    fn at(frame: &[u8], width: u32, x: u32, y: u32) -> u8 {
        frame[((y * width + x) * 4) as usize]
    }

    /// Rows of the picture as `S` (still) and `.` (live).
    fn drawn(frame: &[u8], [width, height]: [u32; 2]) -> Vec<String> {
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| match at(frame, width, x, y) {
                        LIVE => '.',
                        STILL => 'S',
                        _ => '~',
                    })
                    .collect()
            })
            .collect()
    }

    /// `a` (of 256) of the still over the live picture.
    fn blend(a: u32) -> u8 {
        ((LIVE as u32 * (256 - a) + STILL as u32 * a + 128) >> 8) as u8
    }

    #[test]
    fn rectangles_take_whole_pixels() {
        let (mut frame, still) = pictures(8, 4);
        apply_still(&mut frame, [8, 4], &still, &patch([0.25, 0.25, 0.75, 1.0]));
        assert_eq!(
            drawn(&frame, [8, 4]),
            ["........", "..SSSS..", "..SSSS..", "..SSSS.."]
        );
        // All four channels.
        assert_eq!(frame[(8 + 2) * 4..(8 + 3) * 4], [STILL; 4]);
    }

    #[test]
    fn ellipses_take_the_pixels_inside() {
        let (mut frame, still) = pictures(64, 64);
        let p = StillPatch {
            ellipse: true,
            ..patch([0.0, 0.0, 1.0, 1.0])
        };
        apply_still(&mut frame, [64, 64], &still, &p);
        for (x, y) in [(32, 32), (32, 1), (1, 32), (62, 32), (10, 10)] {
            assert_eq!(at(&frame, 64, x, y), STILL, "{x} {y} inside");
        }
        for (x, y) in [(0, 0), (2, 2), (63, 63), (61, 4), (8, 8)] {
            assert_eq!(at(&frame, 64, x, y), LIVE, "{x} {y} outside");
        }
        // Symmetric about both axes.
        for y in 0..64 {
            for x in 0..64 {
                assert_eq!(at(&frame, 64, x, y), at(&frame, 64, 63 - x, y));
                assert_eq!(at(&frame, 64, x, y), at(&frame, 64, x, 63 - y));
            }
        }
    }

    #[test]
    fn soft_edges_are_half_frozen_on_the_outline() {
        let (mut frame, still) = pictures(64, 4);
        // The outline runs through the centres of column 32; the soft edge is 4 px.
        let p = StillPatch {
            feather: [4.0 / 64.0, 4.0 / 4.0],
            ..patch([-1.0, -1.0, 32.5 / 64.0, 2.0])
        };
        apply_still(&mut frame, [64, 4], &still, &p);
        let row: Vec<u8> = (28..37).map(|x| at(&frame, 64, x, 1)).collect();
        // Coverage 1, 1, 1, 0.75, 0.5 (the outline), 0.25, 0, ...
        assert_eq!(
            row,
            [
                STILL,
                STILL,
                STILL,
                blend(192),
                blend(128),
                blend(64),
                LIVE,
                LIVE,
                LIVE
            ]
        );
        assert_eq!(blend(128), (LIVE + STILL) / 2);
    }

    #[test]
    fn rounded_corners_leave_the_corners_live() {
        let (mut frame, still) = pictures(64, 64);
        let p = StillPatch {
            radius: [16.0 / 64.0; 2],
            ..patch([0.0, 0.0, 1.0, 1.0])
        };
        apply_still(&mut frame, [64, 64], &still, &p);
        for (x, y) in [(0, 0), (1, 1), (4, 4), (63, 0), (59, 59), (0, 62)] {
            assert_eq!(at(&frame, 64, x, y), LIVE, "{x} {y} in a corner");
        }
        for (x, y) in [(5, 5), (16, 0), (32, 0), (0, 32), (58, 58), (32, 32)] {
            assert_eq!(at(&frame, 64, x, y), STILL, "{x} {y} inside");
        }
    }

    #[test]
    fn premultiplied_pixels_blend_channel_by_channel() {
        let mut frame = [100, 50, 0, 128].repeat(4 * 4);
        let still = [0, 0, 200, 255].repeat(4 * 4);
        // A soft edge through the centres of column 2 covers it by half.
        let p = StillPatch {
            feather: [2.0 / 4.0; 2],
            ..patch([-1.0, -1.0, 2.5 / 4.0, 2.0])
        };
        apply_still(&mut frame, [4, 4], &still, &p);
        let i = (4 + 2) * 4;
        assert_eq!(frame[i..i + 4], [50, 25, 100, 192]);
        // Still premultiplied: no color exceeds the alpha.
        for px in frame.chunks(4) {
            assert!(px[..3].iter().all(|&c| c <= px[3]), "{px:?}");
        }
    }

    #[test]
    fn regions_beyond_the_picture_are_clamped() {
        let (mut frame, still) = pictures(16, 8);
        apply_still(&mut frame, [16, 8], &still, &patch([-0.5, -0.5, 2.0, 2.0]));
        assert!(frame.iter().all(|&v| v == STILL));
        let (mut frame, still) = pictures(16, 8);
        apply_still(&mut frame, [16, 8], &still, &patch([1.2, 0.5, 1.5, 3.0]));
        assert!(frame.iter().all(|&v| v == LIVE));
        // An ellipse around the top right corner, with a soft edge of 1 px.
        let p = StillPatch {
            feather: [1.0 / 16.0, 1.0 / 8.0],
            ellipse: true,
            ..patch([0.5, -0.5, 1.5, 0.5])
        };
        apply_still(&mut frame, [16, 8], &still, &p);
        assert_eq!(at(&frame, 16, 15, 0), STILL, "the visible quarter");
        assert_eq!(at(&frame, 16, 12, 1), STILL);
        assert_eq!(at(&frame, 16, 0, 7), LIVE);
        assert_eq!(at(&frame, 16, 15, 7), LIVE);
    }

    /// `still` blended into `frame` with the specified coverage, evaluated at every pixel
    /// centre of the picture.
    fn brute_force(frame: &mut [u8], [width, height]: [u32; 2], still: &[u8], p: &StillPatch) {
        let (w, h) = (width as f32, height as f32);
        let lo = [p.rect[0] * w, p.rect[1] * h];
        let hi = [p.rect[2] * w, p.rect[3] * h];
        let radius = (p.radius[0] * w + p.radius[1] * h) / 2.0;
        let feather = (p.feather[0] * w + p.feather[1] * h) / 2.0;
        for y in 0..height {
            for x in 0..width {
                let centre = [x as f32 + 0.5, y as f32 + 0.5];
                let d = if p.ellipse {
                    ellipse_distance(centre, lo, hi)
                } else {
                    rounded_box(centre, lo, hi, radius)
                };
                let a = if feather > 0.0 {
                    (0.5 - d / feather.max(1.0)).clamp(0.0, 1.0)
                } else {
                    f32::from(u8::from(d <= 0.0))
                };
                let a = (a * 256.0).round() as u32;
                let i = ((y * width + x) * 4) as usize;
                for (live, still) in frame[i..i + 4].iter_mut().zip(&still[i..i + 4]) {
                    *live = ((*live as u32 * (256 - a) + *still as u32 * a + 128) >> 8) as u8;
                }
            }
        }
    }

    /// Pixels where `apply_still` and the brute force disagree: the count and the worst
    /// one (x, y, got, expected).
    fn differences(size: [u32; 2], p: &StillPatch) -> (usize, Option<(u32, u32, u8, u8)>) {
        let n = (size[0] * size[1] * 4) as usize;
        // Every channel differs, so a coverage step shows in at least one of them.
        let live: Vec<u8> = [0, 30, 90, 255].repeat(n / 4);
        let still: Vec<u8> = [255, 220, 10, 255].repeat(n / 4);
        let mut got = live.clone();
        apply_still(&mut got, size, &still, p);
        let mut expected = live;
        brute_force(&mut expected, size, &still, p);
        let mut count = 0;
        let mut worst: Option<(u32, u32, u8, u8)> = None;
        for (i, (g, e)) in got.iter().zip(&expected).enumerate() {
            if g != e {
                count += 1;
                let pixel = (i / 4) as u32;
                if worst.is_none_or(|w| g.abs_diff(*e) > w.2.abs_diff(w.3)) {
                    worst = Some((pixel % size[0], pixel / size[0], *g, *e));
                }
            }
        }
        (count, worst)
    }

    #[test]
    fn soft_edged_ellipses_follow_the_mask_distance_at_every_pixel() {
        let soft = |rect: [f32; 4], px: f32, size: [u32; 2]| StillPatch {
            ellipse: true,
            feather: [px / size[0] as f32, px / size[1] as f32],
            ..patch(rect)
        };
        let hd = [1920, 1080];
        let half = [960, 540];
        for (p, size) in [
            // Elongated, with soft edges up to and beyond the minor axis: the edge
            // reaches well past `feather / 2` near the ends, and the coverage dips in
            // the middle of rows near the centre.
            (soft([0.1, 0.1, 0.4, 0.2], 120.0, hd), hd),
            (soft([0.1, 0.1, 0.4, 0.2], 30.0, half), half),
            (soft([0.1, 0.1, 0.4, 0.2], 60.0, half), half),
            (soft([0.1, 0.1, 0.4, 0.2], 100.0, half), half),
            (soft([0.45, 0.05, 0.5, 0.95], 40.0, half), half),
            // Beyond the picture, and the default region.
            (soft([-0.1, 0.3, 0.6, 0.4], 80.0, half), half),
            (soft([0.7, 0.7, 0.98, 0.96], 100.0, half), half),
            // Round, and almost no soft edge.
            (soft([0.3, 0.3, 0.7, 0.7], 30.0, half), half),
            (soft([0.0, 0.0, 1.0, 1.0], 0.5, half), half),
        ] {
            let (count, worst) = differences(size, &p);
            assert_eq!(
                count, 0,
                "{p:?} at {size:?}: worst (x, y, got, expected) {worst:?}"
            );
        }
    }

    #[test]
    fn regions_match_the_brute_force_coverage() {
        // A small deterministic generator (no dependency for a test).
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 40) as f32 / (1u64 << 24) as f32
        };
        for case in 0..300 {
            let size = [16 + (next() * 150.0) as u32, 16 + (next() * 100.0) as u32];
            let (x0, y0) = (next() * 1.2 - 0.2, next() * 1.2 - 0.2);
            let rect = [x0, y0, x0 + next() * 0.9, y0 + next() * 0.9];
            let feather = match case % 3 {
                0 => 0.0,
                1 => next() * 8.0,
                _ => next() * 80.0,
            };
            let p = StillPatch {
                ellipse: case % 2 == 0,
                radius: [next() * 0.3; 2],
                feather: [feather / size[0] as f32, feather / size[1] as f32],
                ..patch(rect)
            };
            let (count, worst) = differences(size, &p);
            assert_eq!(
                count, 0,
                "{p:?} at {size:?}: worst (x, y, got, expected) {worst:?}"
            );
        }
    }

    #[test]
    fn pictures_of_another_size_are_left_alone() {
        let (mut frame, _) = pictures(16, 8);
        let (_, still) = pictures(8, 8);
        apply_still(&mut frame, [16, 8], &still, &patch([0.0, 0.0, 1.0, 1.0]));
        assert!(frame.iter().all(|&v| v == LIVE));
    }

    /// A 1920×1080 video stored with `rotation` (10 s) and a clip of it.
    fn video_project(rotation: i32) -> (Project, ClipId) {
        let mut p = Project::default();
        p.media.push(MediaItem {
            id: MediaId(1),
            path: "v.mp4".into(),
            name: "v.mp4".into(),
            info: MediaInfo {
                duration: Time::from_seconds(10.0),
                container: "mp4".into(),
                video: vec![VideoStreamInfo {
                    index: 0,
                    width: 1920,
                    height: 1080,
                    frame_rate: None,
                    codec: "h264".into(),
                    pixel_format: "yuv420p".into(),
                    rotation,
                    bit_rate: None,
                    title: None,
                }],
                audio: vec![],
                file_size: 0,
                is_still_image: false,
            },
            cursor: None,
            provenance: None,
        });
        let clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(5.0),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: Some(0),
                audio_stream: None,
            },
            Time::ZERO,
            Some(Time::from_seconds(10.0)),
        );
        let id = p.timeline.insert_clip(0, clip).unwrap();
        (p, id)
    }

    fn clip_mut(p: &mut Project, id: ClipId) -> &mut Clip {
        let r = p.timeline.find(id).unwrap();
        &mut p.timeline.tracks[r.track].clips[r.index]
    }

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        (0..4).all(|i| (a[i] - b[i]).abs() < 1e-4)
    }

    #[test]
    fn regions_follow_the_media_rotation() {
        let region = FreezeRegion {
            // The top left of the upright picture: x 0..0.5, y 0..0.25.
            rect: [0.0, 0.0, 0.5, 0.25],
            radius: 108.0,
            feather: 54.0,
            frame: Time::from_millis(1_500),
            ..FreezeRegion::default()
        };
        let patch = |rotation: i32| {
            let (mut p, id) = video_project(rotation);
            clip_mut(&mut p, id).effects.freeze = Some(region);
            StillPatch::of(&p, p.timeline.clip(id).unwrap()).unwrap()
        };
        // The same rectangles as masks (`layer_style::masks_follow_the_media_rotation`).
        assert!(close(patch(0).rect, [0.0, 0.0, 0.5, 0.25]));
        assert!(
            close(patch(90).rect, [0.0, 0.5, 0.25, 1.0]),
            "{:?}",
            patch(90)
        );
        assert!(close(patch(180).rect, [0.5, 0.75, 1.0, 1.0]));
        assert!(close(patch(270).rect, [0.75, 0.0, 1.0, 0.5]));
        for rotation in [0, 90, 180, 270] {
            let p = patch(rotation);
            assert_eq!(p.frame, Time::from_millis(1_500));
            assert!(!p.ellipse);
            // The same length along both stored axes (1920 × 1080 stored pixels).
            assert!((p.radius[0] * 1920.0 - p.radius[1] * 1080.0).abs() < 1e-3);
            assert!((p.feather[0] * 1920.0 - p.feather[1] * 1080.0).abs() < 1e-3);
        }
        // Upright: 108 of 1920 canvas pixels (the picture fills the canvas).
        assert!((patch(0).radius[0] - 108.0 / 1920.0).abs() < 1e-6);
        // Turned: the upright picture is 607.5 × 1080 on the canvas, stored across.
        assert!((patch(90).radius[0] - 108.0 / 1080.0).abs() < 1e-6);
        assert!((patch(90).radius[1] - 108.0 / 607.5).abs() < 1e-6);
    }

    #[test]
    fn only_video_files_have_patches() {
        let (mut p, id) = video_project(0);
        assert_eq!(StillPatch::of(&p, p.timeline.clip(id).unwrap()), None);
        clip_mut(&mut p, id).effects.freeze = Some(FreezeRegion {
            shape: MaskShape::Ellipse,
            ..FreezeRegion::default()
        });
        let patch = StillPatch::of(&p, p.timeline.clip(id).unwrap()).unwrap();
        assert!(patch.ellipse);
        assert!(close(patch.rect, [0.70, 0.70, 0.98, 0.96]));
        // Pictures do not play.
        p.media[0].info.is_still_image = true;
        assert_eq!(StillPatch::of(&p, p.timeline.clip(id).unwrap()), None);
        p.media[0].info.is_still_image = false;
        // Nor do clips without a picture or without media.
        if let ClipSource::Media { video_stream, .. } = &mut clip_mut(&mut p, id).source {
            *video_stream = None;
        }
        assert_eq!(StillPatch::of(&p, p.timeline.clip(id).unwrap()), None);
        for source in [
            ClipSource::Color([0, 0, 0, 255]),
            ClipSource::Annotation(Box::new(Annotation::text("Hi"))),
        ] {
            let mut clip = p.timeline.clip(id).unwrap().clone();
            clip.source = source;
            assert_eq!(StillPatch::of(&p, &clip), None);
        }
    }

    /// `cargo test -p ct-engine --release --lib -- --ignored a_full_4k_patch`
    #[test]
    #[ignore = "timing; run in release"]
    fn a_full_4k_patch_is_fast() {
        let size = [3840, 2160];
        let (mut frame, still) = pictures(size[0], size[1]);
        for p in [
            patch([0.0, 0.0, 1.0, 1.0]),
            StillPatch {
                ellipse: true,
                feather: [8.0 / 3840.0, 8.0 / 2160.0],
                ..patch([0.0, 0.0, 1.0, 1.0])
            },
        ] {
            let mut times = Vec::new();
            for _ in 0..9 {
                let started = std::time::Instant::now();
                apply_still(&mut frame, size, &still, &p);
                times.push(started.elapsed());
            }
            times.sort();
            let median = times[times.len() / 2];
            eprintln!("full 4K patch (ellipse {}): {median:?}", p.ellipse);
            assert!(median < std::time::Duration::from_millis(8), "{median:?}");
        }
    }
}
