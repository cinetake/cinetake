//! Premultiplied alpha for pictures with transparency: scaling straight alpha mixes
//! the color of transparent pixels (often black) into soft edges, which then show as
//! dark fringes.

/// Straight to premultiplied alpha, in place (tightly packed RGBA).
pub fn premultiply(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        for c in &mut px[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
}

/// Each output pixel's source span along one axis: `(first source pixel, weights)`,
/// the weights being the covered part of each source pixel (summing to 1).
fn taps(from: u32, to: u32) -> Vec<(usize, Vec<f32>)> {
    let step = from as f64 / to as f64;
    (0..to)
        .map(|i| {
            let (start, end) = (i as f64 * step, (i + 1) as f64 * step);
            let first = start.floor() as usize;
            let last = (end.ceil() as usize).min(from as usize);
            let weights = (first..last)
                .map(|j| ((end.min(j as f64 + 1.0) - start.max(j as f64)) / step) as f32)
                .collect();
            (first, weights)
        })
        .collect()
}

/// Area-weighted scaling of premultiplied RGBA from `sw × sh` to `dw × dh` pixels:
/// every output pixel is the average of the source pixels it covers (made for
/// shrinking).
pub fn scale_premultiplied(src: &[u8], [sw, sh]: [u32; 2], [dw, dh]: [u32; 2]) -> Vec<u8> {
    let (sw, dw_us) = (sw as usize, dw as usize);
    // Horizontally into floats, then vertically into bytes.
    let mut rows = vec![0.0f32; dw_us * sh as usize * 4];
    let columns = taps(sw as u32, dw);
    for y in 0..sh as usize {
        let src_row = &src[y * sw * 4..(y + 1) * sw * 4];
        let row = &mut rows[y * dw_us * 4..(y + 1) * dw_us * 4];
        for (x, (first, weights)) in columns.iter().enumerate() {
            let out = &mut row[x * 4..x * 4 + 4];
            for (k, w) in weights.iter().enumerate() {
                let px = &src_row[(first + k) * 4..(first + k) * 4 + 4];
                for c in 0..4 {
                    out[c] += px[c] as f32 * w;
                }
            }
        }
    }
    let mut out = vec![0u8; dw_us * dh as usize * 4];
    for (y, (first, weights)) in taps(sh, dh).iter().enumerate() {
        for x in 0..dw_us {
            let mut sum = [0.0f32; 4];
            for (k, w) in weights.iter().enumerate() {
                let i = ((first + k) * dw_us + x) * 4;
                for c in 0..4 {
                    sum[c] += rows[i + c] * w;
                }
            }
            let i = (y * dw_us + x) * 4;
            for c in 0..4 {
                out[i + c] = sum[c].round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Convert an already premultiplied picture to straight storage. For valid
/// components at most alpha, the existing premultiply operation recovers the
/// exact input byte. The original pre-quantization straight color is not restored.
/// Rendered frames are premultiplied; straight-alpha files (PNG, GIF) need this.
pub fn unpremultiply(rgba: &mut [u8]) {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for component in &mut pixel[..3] {
            *component = (u32::from(*component) * 255 + alpha / 2)
                .checked_div(alpha)
                .unwrap_or(0)
                .min(255) as u8;
        }
    }
}

#[cfg(test)]
mod unpremultiply_tests;
