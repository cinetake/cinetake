//! Copy fixed-size encoder input without retaining uncovered pixels after a resize.

use ffmpeg_next::util::frame;

/// Both packed RGBA and BGRA place alpha in byte three. Only visible pixels are
/// copied or cleared; FFmpeg's row alignment padding remains untouched.
pub(super) fn copy_frame(input: &mut frame::Video, pixels: &[u8], width: u32, height: u32) {
    let row_bytes = input.width() as usize * 4;
    let rows = input.height() as usize;
    let stride = input.stride(0);
    let source_row = width as usize * 4;
    let copy_bytes = row_bytes.min(source_row);
    let copy_rows = rows.min(height as usize);
    let data = input.data_mut(0);
    for y in 0..copy_rows {
        data[y * stride..y * stride + copy_bytes]
            .copy_from_slice(&pixels[y * source_row..y * source_row + copy_bytes]);
    }
    // The usual full-size/cropped input takes the same copy path with no clear.
    if copy_bytes < row_bytes {
        for y in 0..copy_rows {
            black(&mut data[y * stride + copy_bytes..y * stride + row_bytes]);
        }
    }
    for y in copy_rows..rows {
        black(&mut data[y * stride..y * stride + row_bytes]);
    }
}

fn black(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&[0, 0, 0, 255]);
    }
}
