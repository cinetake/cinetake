//! Text layout (shaping, wrapping, alignment) and glyph drawing.

use std::collections::HashMap;

use cosmic_text::{
    Align, Attrs, Buffer, CacheKey, Family, Metrics, Shaping, Style, SwashContent, SwashImage,
    Weight, Wrap,
};
use ct_model::annotation::{DEFAULT_FONT, HAlign, TextBlock, VAlign};
use tiny_skia::Pixmap;

use crate::fonts::{Fonts, with_fonts};
use crate::mask::{Coverage, blend_coverage};

/// `block` shaped and wrapped for a box `width` canvas pixels wide, at `scale`
/// pixels per canvas pixel: the one layout that is drawn and measured.
fn laid_out(fonts: &mut Fonts, block: &TextBlock, width: f32, scale: f32) -> Buffer {
    let font_size = (block.size * scale).max(1.0);
    let metrics = Metrics::new(font_size, font_size * block.line_height.max(0.5));
    let mut buffer = Buffer::new(&mut fonts.system, metrics);
    let inner = ((width - 2.0 * block.padding) * scale).max(font_size);
    buffer.set_size(Some(inner), None);
    buffer.set_wrap(Wrap::WordOrGlyph);
    let family = if block.font.is_empty() || block.font == DEFAULT_FONT {
        Family::SansSerif
    } else {
        Family::Name(&block.font)
    };
    let attrs = Attrs::new()
        .family(family)
        .weight(if block.bold {
            Weight::BOLD
        } else {
            Weight::NORMAL
        })
        .style(if block.italic {
            Style::Italic
        } else {
            Style::Normal
        });
    let align = match block.align {
        HAlign::Left => Align::Left,
        HAlign::Center => Align::Center,
        HAlign::Right => Align::Right,
    };
    buffer.set_text(&block.text, &attrs, Shaping::Advanced, Some(align));
    buffer.shape_until_scroll(&mut fonts.system, false);
    buffer
}

/// How far the baseline of the last line of `block` lies above the lower edge of
/// its laid-out text, in canvas pixels, when it is drawn into a box `width` wide:
/// the fonts that shape the line decide it, with the size and the line height.
/// A text that is aligned to the bottom of its box has its last baseline this far,
/// plus the padding, above the lower edge of the box. `None` for a text without a
/// line.
pub fn last_baseline_above_text_bottom(block: &TextBlock, width: f32) -> Option<f32> {
    with_fonts(|fonts| {
        let buffer = laid_out(fonts, block, width, 1.0);
        buffer
            .layout_runs()
            .last()
            .map(|run| run.line_top + run.line_height - run.line_y)
    })
}

/// The size of the em square of the font that shapes the first glyph of `block`,
/// in canvas pixels, measured from that glyph's advance: its advance in the layout
/// divided by its advance in the font's own units, times the units of an em. This
/// is what `TextBlock::size` sets, and the check that it is.
pub fn em_size(block: &TextBlock, width: f32) -> Option<f32> {
    with_fonts(|fonts| {
        let buffer = laid_out(fonts, block, width, 1.0);
        let glyph = buffer.layout_runs().next()?.glyphs.first()?.clone();
        let font = fonts.system.get_font(glyph.font_id, glyph.font_weight)?;
        let units = f32::from(font.metrics().units_per_em);
        let advance = font
            .as_swash()
            .glyph_metrics(&[])
            .advance_width(glyph.glyph_id);
        (advance > 0.0).then(|| glyph.w / advance * units)
    })
}

/// Draws `block` inside the box (`size` in canvas pixels, `margin` around it).
pub fn draw_text(
    pixmap: &mut Pixmap,
    block: &TextBlock,
    size: [f32; 2],
    margin: f32,
    scale: f32,
    reveal_byte_end: Option<usize>,
) {
    if reveal_byte_end == Some(0) {
        return;
    }
    let (width, height) = (pixmap.width(), pixmap.height());
    let mut text = Coverage::new(width, height);
    let mut color_glyphs: Vec<(i32, i32, u32, u32, Vec<u8>)> = Vec::new();

    with_fonts(|fonts| {
        let buffer = laid_out(fonts, block, size[0], scale);
        let inner_height = ((size[1] - 2.0 * block.padding) * scale).max(0.0);
        let text_height = buffer
            .layout_runs()
            .map(|run| run.line_top + run.line_height)
            .fold(0.0_f32, f32::max);
        let free = inner_height - text_height;
        let dy = match block.valign {
            VAlign::Top => 0.0,
            VAlign::Middle => free / 2.0,
            VAlign::Bottom => free,
        };
        let origin = [
            (margin + block.padding) * scale,
            (margin + block.padding) * scale + dy,
        ];
        // Glyph images are reused within this draw only: the finished raster is cached by
        // the caller, and sizes vary continuously (font size, scale), so a cache across
        // draws would only grow.
        let mut glyphs: HashMap<CacheKey, Option<SwashImage>> = HashMap::new();
        let line_starts = reveal_byte_end.map(|_| {
            let mut offset = 0;
            buffer
                .lines
                .iter()
                .map(|line| {
                    let start = offset;
                    offset += line.text().len() + line.ending().as_str().len();
                    start
                })
                .collect::<Vec<_>>()
        });
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                if let (Some(end), Some(starts)) = (reveal_byte_end, &line_starts)
                    && starts[run.line_i] + glyph.end > end
                {
                    continue;
                }
                let physical = glyph.physical((origin[0], origin[1] + run.line_y), 1.0);
                let image = glyphs.entry(physical.cache_key).or_insert_with(|| {
                    fonts
                        .rasterizer
                        .get_image_uncached(&mut fonts.system, physical.cache_key)
                });
                let Some(image) = image else {
                    continue;
                };
                let x = physical.x + image.placement.left;
                let y = physical.y - image.placement.top;
                let (w, h) = (image.placement.width, image.placement.height);
                match image.content {
                    SwashContent::Mask => text.add_mask(x, y, w, h, &image.data),
                    SwashContent::Color => color_glyphs.push((x, y, w, h, image.data.clone())),
                    SwashContent::SubpixelMask => {}
                }
            }
        }
    });

    if let Some(outline) = block.outline.filter(|o| o.width > 0.0) {
        let grown = text.dilate(outline.width * scale);
        blend_coverage(pixmap, &grown, outline.color);
    }
    blend_coverage(pixmap, &text, block.color);
    for (x, y, w, h, rgba) in color_glyphs {
        crate::mask::blend_rgba(pixmap, x, y, w, h, &rgba);
    }
}
