//! Exact in-memory oracle for the owned-window capture fixture.
//!
//! The painter uses opaque integer rectangles, never text, antialiasing, window
//! chrome or a desktop image. No buffer is eligible for persistence until every
//! pixel passes this oracle. Errors report dimensions/locations, never pixel data.

pub const SIZE: [u32; 2] = [320, 240];
pub const ID_BAR_HEIGHT: u32 = 16;
/// Top-left, top-right, bottom-left, bottom-right below the ID bar.
pub const QUADRANTS_RGB: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0]];

#[derive(Clone, Copy)]
enum Order {
    Bgra,
    Rgba,
}

/// Recognizes one of four complete known patterns, including older frames while
/// the native handshake waits for a newly painted ID. The caller decides whether
/// the returned ID is the currently awaited one; unknown content always fails.
pub fn validate_bgra(size: [u32; 2], bytes: &[u8]) -> Result<u8, String> {
    validate(size, bytes, Order::Bgra)
}

/// Applies the same whole-frame contract to preserved-RGBA software decode output.
pub fn validate_rgba(size: [u32; 2], bytes: &[u8]) -> Result<u8, String> {
    validate(size, bytes, Order::Rgba)
}

fn ordered(rgb: [u8; 3], order: Order) -> [u8; 4] {
    let [r, g, b] = rgb;
    match order {
        Order::Bgra => [b, g, r, 255],
        Order::Rgba => [r, g, b, 255],
    }
}

fn validate(size: [u32; 2], bytes: &[u8], order: Order) -> Result<u8, String> {
    if size != SIZE {
        return Err(format!(
            "unexpected frame dimensions {}x{}",
            size[0], size[1]
        ));
    }
    // Dimensions are checked before multiplication, so even malicious dimensions
    // cannot overflow or trigger an allocation. The input must be tightly packed.
    let expected_len = SIZE[0] as usize * SIZE[1] as usize * 4;
    if bytes.len() != expected_len {
        return Err(format!("unexpected frame byte count {}", bytes.len()));
    }
    let mut id = 0;
    for bit in 0..2 {
        let x = bit * SIZE[0] / 2;
        let sample = &bytes[x as usize * 4..x as usize * 4 + 4];
        if sample == [255; 4] {
            id |= 1 << bit;
        } else if sample != [0, 0, 0, 255] {
            return Err(format!("unknown ID bar sample at x {x}"));
        }
    }
    let split_y = ID_BAR_HEIGHT + (SIZE[1] - ID_BAR_HEIGHT) / 2;
    for (index, pixel) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let x = index as u32 % SIZE[0];
        let y = index as u32 / SIZE[0];
        let rgb = if y < ID_BAR_HEIGHT {
            let bit = u32::from(x >= SIZE[0] / 2);
            [if id & (1 << bit) == 0 { 0 } else { 255 }; 3]
        } else {
            let quadrant = usize::from(x >= SIZE[0] / 2) + 2 * usize::from(y >= split_y);
            QUADRANTS_RGB[quadrant]
        };
        if *pixel != ordered(rgb, order) {
            return Err(format!("unexpected frame pixel at ({x},{y})"));
        }
    }
    Ok(id)
}

/// Four encoded pictures at 4 fps have exactly representable Matroska timestamps.
/// This is an encoding clock assertion, not a claim about native capture cadence.
/// Pass unnormalized raw packet times too, so decoder origin normalization cannot
/// hide a file whose first packet was displaced.
pub fn validate_sequence(ids: &[u8], times_microseconds: &[i64]) -> Result<(), String> {
    if ids != [0, 1, 2, 3] {
        return Err("encoded picture count or ID order differs".into());
    }
    if times_microseconds != [0, 250_000, 500_000, 750_000] {
        return Err("encoded presentation times differ".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "oracle_tests.rs"]
mod tests;
