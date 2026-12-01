//! Alpha coverage buffers: glyph masks, outline growth and drop shadows.

use ct_model::annotation::Shadow;
use tiny_skia::Pixmap;

/// Per-pixel coverage in `0..=1`.
pub struct Coverage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<f32>,
}

impl Coverage {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            data: vec![0.0; width as usize * height as usize],
        }
    }

    /// Adds an 8-bit mask at `(x, y)` (clipped, saturating).
    pub fn add_mask(&mut self, x: i32, y: i32, w: u32, h: u32, mask: &[u8]) {
        for row in 0..h as i32 {
            let ty = y + row;
            if ty < 0 || ty >= self.height as i32 {
                continue;
            }
            for col in 0..w as i32 {
                let tx = x + col;
                if tx < 0 || tx >= self.width as i32 {
                    continue;
                }
                let a = mask[(row * w as i32 + col) as usize] as f32 / 255.0;
                let cell = &mut self.data[ty as usize * self.width as usize + tx as usize];
                *cell = (*cell + a).min(1.0);
            }
        }
    }

    /// Coverage grown outwards by `radius` pixels with a soft (anti-aliased) edge.
    pub fn dilate(&self, radius: f32) -> Coverage {
        let (w, h) = (self.width as usize, self.height as usize);
        // The distances are computed in the output buffer itself, so growing needs no
        // further full-size buffers.
        let mut data: Vec<f32> = self
            .data
            .iter()
            .map(|&c| if c >= 0.5 { 0.0 } else { 1.0 })
            .collect();
        distance_transform(&mut data, w, h);
        for (d2, &c) in data.iter_mut().zip(&self.data) {
            *d2 = (radius + 0.5 - d2.sqrt()).clamp(0.0, 1.0).max(c);
        }
        Coverage {
            width: self.width,
            height: self.height,
            data,
        }
    }
}

/// Replaces every entry of `grid` (0 marks an inside pixel, anything else an outside
/// one) by its squared Euclidean distance to the nearest inside pixel
/// (Felzenszwalb–Huttenlocher, separable and exact).
fn distance_transform(grid: &mut [f32], w: usize, h: usize) {
    // Larger than any real distance, small enough to keep f32 precision.
    let far = ((w + h) * (w + h)) as f32;
    for cell in grid.iter_mut() {
        if *cell != 0.0 {
            *cell = far;
        }
    }
    let mut f = vec![0.0; w.max(h)];
    let mut d = vec![0.0; w.max(h)];
    let mut v = vec![0usize; w.max(h)];
    let mut z = vec![0.0; w.max(h) + 1];
    for x in 0..w {
        for y in 0..h {
            f[y] = grid[y * w + x];
        }
        edt_1d(&f[..h], &mut d[..h], &mut v, &mut z);
        for y in 0..h {
            grid[y * w + x] = d[y];
        }
    }
    for y in 0..h {
        f[..w].copy_from_slice(&grid[y * w..(y + 1) * w]);
        edt_1d(&f[..w], &mut d[..w], &mut v, &mut z);
        grid[y * w..(y + 1) * w].copy_from_slice(&d[..w]);
    }
}

fn edt_1d(f: &[f32], d: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in 1..n {
        loop {
            let p = v[k];
            let s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2.0 * (q - p) as f32);
            // z[0] is -inf, so k never drops below zero.
            if s <= z[k] {
                k -= 1;
                continue;
            }
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = f32::INFINITY;
            break;
        }
    }
    k = 0;
    for (q, out) in d.iter_mut().enumerate().take(n) {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let p = v[k];
        let dq = q as f32 - p as f32;
        *out = dq * dq + f[p];
    }
}

/// Paints `color` (straight alpha) over the pixmap where `coverage` is set.
pub fn blend_coverage(pixmap: &mut Pixmap, coverage: &Coverage, color: [u8; 4]) {
    let base = [
        color[0] as f32 / 255.0,
        color[1] as f32 / 255.0,
        color[2] as f32 / 255.0,
        color[3] as f32 / 255.0,
    ];
    let data = pixmap.data_mut();
    for (i, &c) in coverage.data.iter().enumerate() {
        if c <= 0.0 {
            continue;
        }
        let a = base[3] * c;
        let px = &mut data[i * 4..i * 4 + 4];
        for ch in 0..3 {
            let dst = px[ch] as f32 / 255.0;
            px[ch] = ((base[ch] * a + dst * (1.0 - a)) * 255.0).round() as u8;
        }
        let dst_a = px[3] as f32 / 255.0;
        px[3] = ((a + dst_a * (1.0 - a)) * 255.0).round() as u8;
    }
}

/// Paints a straight-alpha RGBA image (color glyphs) over the pixmap at `(x, y)`.
pub fn blend_rgba(pixmap: &mut Pixmap, x: i32, y: i32, w: u32, h: u32, rgba: &[u8]) {
    let (pw, ph) = (pixmap.width() as i32, pixmap.height() as i32);
    let data = pixmap.data_mut();
    for row in 0..h as i32 {
        for col in 0..w as i32 {
            let (tx, ty) = (x + col, y + row);
            if tx < 0 || ty < 0 || tx >= pw || ty >= ph {
                continue;
            }
            let s = ((row * w as i32 + col) * 4) as usize;
            let a = rgba[s + 3] as f32 / 255.0;
            if a <= 0.0 {
                continue;
            }
            let d = ((ty * pw + tx) * 4) as usize;
            for ch in 0..3 {
                let src = rgba[s + ch] as f32 / 255.0 * a;
                let dst = data[d + ch] as f32 / 255.0;
                data[d + ch] = ((src + dst * (1.0 - a)) * 255.0).round() as u8;
            }
            let dst_a = data[d + 3] as f32 / 255.0;
            data[d + 3] = ((a + dst_a * (1.0 - a)) * 255.0).round() as u8;
        }
    }
}

/// Puts a blurred, offset copy of the drawing's alpha behind it.
pub fn drop_shadow(pixmap: &mut Pixmap, shadow: &Shadow, scale: f32) {
    let (w, h) = (pixmap.width() as usize, pixmap.height() as usize);
    let mut alpha: Vec<f32> = pixmap
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| p[3] as f32 / 255.0)
        .collect();
    // Three box blurs approximate a Gaussian.
    let radius = (shadow.blur * scale / 2.0).round() as usize;
    if radius > 0 {
        let mut scratch = vec![0.0; w.max(h)];
        for _ in 0..3 {
            box_blur_rows(&mut alpha, w, h, radius, &mut scratch);
            box_blur_columns(&mut alpha, w, h, radius, &mut scratch);
        }
    }
    let (dx, dy) = (
        (shadow.offset[0] * scale).round() as isize,
        (shadow.offset[1] * scale).round() as isize,
    );
    let color = shadow.color.map(|c| c as f32 / 255.0);
    let data = pixmap.data_mut();
    for y in 0..h {
        let sy = y as isize - dy;
        for x in 0..w {
            let sx = x as isize - dx;
            let a = if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
                alpha[sy as usize * w + sx as usize] * color[3]
            } else {
                0.0
            };
            if a <= 0.0 {
                continue;
            }
            // Destination-over: the existing drawing stays on top of the shadow.
            let px = &mut data[(y * w + x) * 4..(y * w + x) * 4 + 4];
            let top_a = px[3] as f32 / 255.0;
            for ch in 0..3 {
                let top = px[ch] as f32 / 255.0;
                px[ch] = ((top + color[ch] * a * (1.0 - top_a)) * 255.0).round() as u8;
            }
            px[3] = ((top_a + a * (1.0 - top_a)) * 255.0).round() as u8;
        }
    }
}

fn box_blur_line(line: &mut [f32], radius: usize, scratch: &mut [f32]) {
    let n = line.len();
    let window = (2 * radius + 1) as f32;
    let mut sum = 0.0;
    // Pixels outside are transparent.
    for &v in line.iter().take(radius.min(n)) {
        sum += v;
    }
    for i in 0..n {
        if i + radius < n {
            sum += line[i + radius];
        }
        if i > radius {
            sum -= line[i - radius - 1];
        }
        scratch[i] = sum / window;
    }
    line.copy_from_slice(&scratch[..n]);
}

fn box_blur_rows(data: &mut [f32], w: usize, h: usize, radius: usize, scratch: &mut [f32]) {
    for y in 0..h {
        box_blur_line(&mut data[y * w..(y + 1) * w], radius, scratch);
    }
}

fn box_blur_columns(data: &mut [f32], w: usize, h: usize, radius: usize, scratch: &mut [f32]) {
    let mut column = vec![0.0; h];
    for x in 0..w {
        for y in 0..h {
            column[y] = data[y * w + x];
        }
        box_blur_line(&mut column, radius, scratch);
        for y in 0..h {
            data[y * w + x] = column[y];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_transform_is_exact() {
        let (w, h) = (9, 7);
        let mut d = vec![1.0; w * h];
        d[3 * w + 4] = 0.0;
        distance_transform(&mut d, w, h);
        assert_eq!(d[3 * w + 4], 0.0);
        assert_eq!(d[3 * w + 7], 9.0);
        assert_eq!(d[6 * w + 8], 9.0 + 16.0);
        assert_eq!(d[0], 9.0 + 16.0);
    }

    #[test]
    fn dilation_grows_by_radius() {
        let mut c = Coverage::new(21, 21);
        c.data[10 * 21 + 10] = 1.0;
        let grown = c.dilate(3.0);
        assert_eq!(grown.data[10 * 21 + 12], 1.0, "2 px away: inside");
        assert_eq!(
            grown.data[10 * 21 + 13],
            0.5,
            "3 px away: on the anti-aliased edge"
        );
        assert_eq!(grown.data[10 * 21 + 14], 0.0, "4 px away: outside");
    }
}
