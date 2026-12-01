//! CPU preview for the native transparent surface. Recorded/exported pixels use
//! the existing canonical annotation compositor after import.
use ct_model::recording_drawing::{Drawing, DrawingTool};
use std::collections::HashMap;

#[cfg(test)]
#[test]
fn growing_freehand_preview_uses_one_transient_raster_without_changing_source() {
    use ct_model::{Time, recording_drawing::RecordedPoint};
    let frame = vec![70; 64 * 64 * 4];
    let original = frame.clone();
    let mut renderer = Renderer::default();
    let mut pen = Drawing {
        tool: DrawingTool::Pen,
        from: [8.0, 8.0],
        to: [8.0, 8.0],
        color: [255, 0, 0, 255],
        width: 5.0,
        amount: 0.0,
        points: vec![RecordedPoint {
            position: [8.0, 8.0],
            elapsed: Time::ZERO,
        }],
    };
    for i in 1..40 {
        pen.to = [8.0 + i as f32, 8.0 + (i % 10) as f32];
        pen.points.push(RecordedPoint {
            position: pen.to,
            elapsed: Time::from_millis(i * 20),
        });
        let pixels = renderer
            .render([64, 64], [64, 64], &frame, &[], Some(&pen))
            .unwrap();
        assert!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[0] > 200 && p[3] > 200)
        );
        assert!(
            renderer.cache.is_empty(),
            "growing drafts must not accumulate permanent rasters"
        );
        assert!(renderer.draft.is_some());
    }
    renderer
        .render([64, 64], [64, 64], &frame, &[pen], None)
        .unwrap();
    assert_eq!(renderer.cache.len(), 1);
    assert!(renderer.draft.is_none());
    assert_eq!(frame, original);
}

#[derive(Default)]
pub(super) struct Renderer {
    cache: HashMap<u64, ct_draw::Raster>,
    draft: Option<(u64, ct_draw::Raster)>,
}

impl Renderer {
    pub fn render<'a>(
        &mut self,
        size: [u32; 2],
        frame_size: [u32; 2],
        bgra: &[u8],
        drawings: impl IntoIterator<Item = &'a Drawing>,
        draft: Option<&Drawing>,
    ) -> Option<Vec<u8>> {
        let len = u64::from(size[0]) * u64::from(size[1]) * 4;
        if size.contains(&0)
            || frame_size.contains(&0)
            || len > 256 * 1024 * 1024
            || bgra.len() as u64 != u64::from(frame_size[0]) * u64::from(frame_size[1]) * 4
        {
            return None;
        }
        let mut pixels = vec![0; len as usize];
        if self.cache.len() > 128 {
            self.cache.clear();
        }
        for (drawing, transient) in drawings
            .into_iter()
            .map(|d| (d, false))
            .chain(draft.map(|d| (d, true)))
        {
            match drawing.tool {
                DrawingTool::Pen | DrawingTool::Arrow | DrawingTool::Rectangle => {
                    self.shape(size, &mut pixels, drawing, transient)
                }
                DrawingTool::Highlight | DrawingTool::Pixelate => {
                    effect(size, &mut pixels, frame_size, bgra, drawing)
                }
            }
        }
        if draft.is_none() {
            self.draft = None;
        }
        Some(pixels)
    }

    fn shape(&mut self, size: [u32; 2], output: &mut [u8], drawing: &Drawing, transient: bool) {
        let (mut annotation, center, angle) = drawing.annotation();
        // Live preview always shows the path collected so far. Playback owns timing.
        annotation.sketch = None;
        let fingerprint = annotation.fingerprint();
        let raster = if transient {
            if self
                .draft
                .as_ref()
                .is_none_or(|(key, _)| *key != fingerprint)
            {
                let Some(raster) = ct_draw::rasterize(&annotation, 1.0) else {
                    return;
                };
                self.draft = Some((fingerprint, raster));
            }
            &self.draft.as_ref().unwrap().1
        } else {
            if !self.cache.contains_key(&fingerprint) {
                let Some(raster) = ct_draw::rasterize(&annotation, 1.0) else {
                    return;
                };
                let bytes: usize = self.cache.values().map(|r| r.rgba.len()).sum();
                if bytes + raster.rgba.len() > 64 * 1024 * 1024 {
                    self.cache.clear();
                }
                self.cache.insert(fingerprint, raster);
            }
            &self.cache[&fingerprint]
        };
        let scale = ct_draw::raster_scale(&annotation, 1.0);
        let half = [
            annotation.size[0] * 0.5 + raster.margin,
            annotation.size[1] * 0.5 + raster.margin,
        ];
        let (sin, cos) = angle.to_radians().sin_cos();
        let radius = [
            cos.abs() * half[0] + sin.abs() * half[1],
            sin.abs() * half[0] + cos.abs() * half[1],
        ];
        let rect = bounds(
            size,
            [center[0] - radius[0], center[1] - radius[1]],
            [center[0] + radius[0], center[1] + radius[1]],
        );
        for y in rect[1]..rect[3] {
            for x in rect[0]..rect[2] {
                let dx = x as f32 + 0.5 - center[0];
                let dy = y as f32 + 0.5 - center[1];
                let local = [
                    (cos * dx + sin * dy + half[0]) * scale - 0.5,
                    (-sin * dx + cos * dy + half[1]) * scale - 0.5,
                ];
                let color = sample_rgba(&raster.rgba, [raster.width, raster.height], local, true);
                over(&mut output[(y * size[0] + x) as usize * 4..][..4], color);
            }
        }
    }
}

fn bounds(size: [u32; 2], from: [f32; 2], to: [f32; 2]) -> [u32; 4] {
    [
        from[0].min(to[0]).floor().clamp(0.0, size[0] as f32) as u32,
        from[1].min(to[1]).floor().clamp(0.0, size[1] as f32) as u32,
        from[0].max(to[0]).ceil().clamp(0.0, size[0] as f32) as u32,
        from[1].max(to[1]).ceil().clamp(0.0, size[1] as f32) as u32,
    ]
}
fn over(destination: &mut [u8], source: [f32; 4]) {
    let remaining = 1.0 - source[3] / 255.0;
    for (dst, src) in destination.iter_mut().zip(source) {
        *dst = (src + f32::from(*dst) * remaining)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
}
fn sample_rgba(data: &[u8], size: [u32; 2], point: [f32; 2], transparent: bool) -> [f32; 4] {
    let x = point[0].floor() as i32;
    let y = point[1].floor() as i32;
    let fx = point[0] - x as f32;
    let fy = point[1] - y as f32;
    let mut color = [0.0; 4];
    for (dx, dy, weight) in [
        (0, 0, (1.0 - fx) * (1.0 - fy)),
        (1, 0, fx * (1.0 - fy)),
        (0, 1, (1.0 - fx) * fy),
        (1, 1, fx * fy),
    ] {
        let (px, py) = (x + dx, y + dy);
        if transparent && (px < 0 || py < 0 || px >= size[0] as i32 || py >= size[1] as i32) {
            continue;
        }
        if size.contains(&0) {
            continue;
        }
        let index = (py.clamp(0, size[1] as i32 - 1) as usize * size[0] as usize
            + px.clamp(0, size[0] as i32 - 1) as usize)
            * 4;
        for channel in 0..4 {
            color[channel] += f32::from(data[index + channel]) * weight;
        }
    }
    color
}
fn source_at(
    output: &[u8],
    size: [u32; 2],
    bgra: &[u8],
    frame_size: [u32; 2],
    point: [f32; 2],
) -> [f32; 4] {
    let overlay = sample_rgba(output, size, point, false);
    let mut base = sample_rgba(bgra, frame_size, point, false);
    base.swap(0, 2);
    for channel in 0..3 {
        base[channel] = overlay[channel] + base[channel] * (1.0 - overlay[3] / 255.0);
    }
    base[3] = 255.0;
    base
}
fn effect(size: [u32; 2], output: &mut [u8], frame_size: [u32; 2], bgra: &[u8], drawing: &Drawing) {
    let rect = bounds(size, drawing.from, drawing.to);
    let width = rect[2] - rect[0];
    let height = rect[3] - rect[1];
    let mut region = vec![0u8; width as usize * height as usize * 4];
    if drawing.tool == DrawingTool::Pixelate {
        // Compute four samples once per block, then copy the cell. The UI never
        // resamples the whole captured frame just to update a small mask.
        let block = drawing.amount.max(2.0);
        let mut y = rect[1];
        while y < rect[3] {
            let gy = ((y as f32 + 0.5) / block).floor();
            let next_y = (((gy + 1.0) * block - 0.5).ceil() as u32)
                .max(y + 1)
                .min(rect[3]);
            let mut x = rect[0];
            while x < rect[2] {
                let gx = ((x as f32 + 0.5) / block).floor();
                let next_x = (((gx + 1.0) * block - 0.5).ceil() as u32)
                    .max(x + 1)
                    .min(rect[2]);
                let mut average = [0.0; 4];
                for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let point = [(gx + dx) * block - 0.5, (gy + dy) * block - 0.5];
                    let sample = source_at(output, size, bgra, frame_size, point);
                    for i in 0..4 {
                        average[i] += sample[i] * 0.25;
                    }
                }
                let mut color = average.map(|v| v.round().clamp(0.0, 255.0) as u8);
                color[3] = 255;
                for row in y..next_y {
                    let first = ((row - rect[1]) * width + x - rect[0]) as usize * 4;
                    let last = first + (next_x - x) as usize * 4;
                    for pixel in region[first..last].as_chunks_mut::<4>().0 {
                        pixel.copy_from_slice(&color);
                    }
                }
                x = next_x;
            }
            y = next_y;
        }
    } else {
        for y in rect[1]..rect[3] {
            for x in rect[0]..rect[2] {
                let index = ((y - rect[1]) * width + x - rect[0]) as usize * 4;
                let overlay_index = (y * size[0] + x) as usize * 4;
                let frame_index = (y.min(frame_size[1] - 1) * frame_size[0]
                    + x.min(frame_size[0] - 1)) as usize
                    * 4;
                let remaining = 1.0 - f32::from(output[overlay_index + 3]) / 255.0;
                for (i, source_channel) in [2, 1, 0].into_iter().enumerate() {
                    let base = f32::from(output[overlay_index + i])
                        + f32::from(bgra[frame_index + source_channel]) * remaining;
                    region[index + i] = (base
                        * (1.0 - drawing.amount * (1.0 - f32::from(drawing.color[i]) / 255.0)))
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
                region[index + 3] = 255;
            }
        }
    }
    for y in 0..height {
        let source = (y * width) as usize * 4;
        let target = ((y + rect[1]) * size[0] + rect[0]) as usize * 4;
        output[target..target + width as usize * 4]
            .copy_from_slice(&region[source..source + width as usize * 4]);
    }
}
