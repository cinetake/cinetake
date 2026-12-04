//! Bidirectional text (local patch, see `PATCHES.md` in the crate root).
//!
//! Text is analyzed with the Unicode Bidirectional Algorithm (UAX #9), shaped in runs of
//! one embedding level, laid out and wrapped in logical order, and finally reordered per
//! row (rules L1 and L2). Glyphs stay in logical order inside a [`super::Row`], so every
//! glyph still corresponds to one character; only their x positions become visual.
//!
//! Text without right-to-left characters skips all of this.

use core::ops::Range;

use unicode_bidi::{BidiClass, BidiDataSource, BidiInfo, HardcodedBidiData, Level};

use super::Glyph;

/// Per-glyph bidi data, filled during shaping.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct GlyphBidi {
    /// Resolved embedding level of the glyph's character. Odd levels are right-to-left.
    pub level: u8,

    /// The glyph belongs to the same shaping cluster as the previous glyph.
    /// Clusters move as a unit when a row is reordered.
    pub continues_cluster: bool,

    /// Offset of the glyph from the pen position where its cluster starts, in points.
    pub pen_offset: f32,
}

impl GlyphBidi {
    #[inline]
    pub fn is_rtl(&self) -> bool {
        self.level % 2 == 1
    }
}

/// Bidi classes of the Unicode data, except that private-use characters are neutral.
///
/// Icon fonts put their symbols into the private-use area, which Unicode classifies as
/// left-to-right. As neutrals, icons take the direction of the text around them, so an
/// icon in front of a right-to-left label stays in front of it, on its right side.
struct UiBidiData;

impl BidiDataSource for UiBidiData {
    fn bidi_class(&self, c: char) -> BidiClass {
        if is_private_use(c) {
            BidiClass::ON
        } else {
            HardcodedBidiData.bidi_class(c)
        }
    }
}

fn is_private_use(c: char) -> bool {
    matches!(c as u32, 0xE000..=0xF8FF | 0xF_0000..=0xF_FFFD | 0x10_0000..=0x10_FFFD)
}

/// Whether the text contains anything that makes it bidirectional.
pub(crate) fn needs_bidi(text: &str) -> bool {
    text.chars().any(|c| {
        c >= '\u{0590}'
            && matches!(
                HardcodedBidiData.bidi_class(c),
                BidiClass::R
                    | BidiClass::AL
                    | BidiClass::AN
                    | BidiClass::RLE
                    | BidiClass::RLO
                    | BidiClass::RLI
            )
    })
}

/// Resolved levels of a whole layout job's text.
pub(crate) struct BidiText {
    /// One level per byte of the text.
    levels: Vec<u8>,

    /// Byte range and base level of each bidi paragraph.
    paragraphs: Vec<(Range<usize>, u8)>,
}

impl BidiText {
    /// Analyzes the text, or returns `None` if it is purely left-to-right.
    pub fn analyze(text: &str) -> Option<Self> {
        if !needs_bidi(text) {
            return None;
        }
        let info = BidiInfo::new_with_data_source(&UiBidiData, text, None);
        Some(Self {
            levels: info.levels.iter().map(Level::number).collect(),
            paragraphs: info
                .paragraphs
                .iter()
                .map(|p| (p.range.clone(), p.level.number()))
                .collect(),
        })
    }

    /// Resolved level of the character starting at this byte.
    pub fn level_at(&self, byte: usize) -> u8 {
        self.levels.get(byte).copied().unwrap_or(0)
    }

    /// Base level of the paragraph containing this byte.
    pub fn paragraph_level_at(&self, byte: usize) -> u8 {
        self.paragraphs
            .iter()
            .find(|(range, _)| range.contains(&byte))
            .or(self.paragraphs.last())
            .map_or(0, |(_, level)| *level)
    }
}

/// A shaping cluster inside a row: the glyphs `start..end`, moved as one unit.
struct Unit {
    start: usize,
    end: usize,
    level: u8,
    /// Logical pen position where the cluster starts.
    pen: f32,
    /// Horizontal space the cluster occupies, including spacing before the next cluster.
    span: f32,
}

/// Characters that rule L1 resets to the paragraph level at the end of a row.
fn is_trailing_whitespace(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            HardcodedBidiData.bidi_class(c),
            BidiClass::WS
                | BidiClass::LRI
                | BidiClass::RLI
                | BidiClass::FSI
                | BidiClass::PDI
                | BidiClass::BN
        )
}

/// Moves the glyphs of one row from logical to visual x positions.
///
/// `glyphs` are in logical order with logical x positions (as laid out and wrapped).
/// Afterwards they are still in logical order, but each cluster sits at its visual place.
/// The row keeps its start position and width.
pub(crate) fn reorder_row(glyphs: &mut [Glyph], paragraph_level: u8, pixels_per_point: f32) {
    if glyphs.is_empty()
        || (paragraph_level == 0 && glyphs.iter().all(|glyph| glyph.bidi.level == 0))
    {
        return;
    }

    let mut units: Vec<Unit> = Vec::new();
    for (i, glyph) in glyphs.iter().enumerate() {
        if glyph.bidi.continues_cluster
            && let Some(unit) = units.last_mut()
        {
            unit.end = i + 1;
            continue;
        }
        units.push(Unit {
            start: i,
            end: i + 1,
            level: glyph.bidi.level,
            pen: glyph.pos.x - glyph.bidi.pen_offset,
            span: 0.0,
        });
    }

    let num_units = units.len();
    for k in 0..num_units {
        units[k].span = if k + 1 < num_units {
            units[k + 1].pen - units[k].pen
        } else {
            let unit = &units[k];
            glyphs[unit.start..unit.end]
                .iter()
                .map(|glyph| glyph.advance_width)
                .sum()
        };
    }

    // Rule L1: whitespace at the end of the row takes the paragraph level.
    for unit in units.iter_mut().rev() {
        if glyphs[unit.start..unit.end]
            .iter()
            .all(|glyph| is_trailing_whitespace(glyph.chr))
        {
            unit.level = paragraph_level;
        } else {
            break;
        }
    }
    // Rule L1 also applies to whitespace before a tab (a segment separator).
    for k in 0..num_units {
        if glyphs[units[k].start].chr == '\t' {
            units[k].level = paragraph_level;
            for j in (0..k).rev() {
                if glyphs[units[j].start..units[j].end]
                    .iter()
                    .all(|glyph| is_trailing_whitespace(glyph.chr))
                {
                    units[j].level = paragraph_level;
                } else {
                    break;
                }
            }
        }
    }

    if units.iter().all(|unit| unit.level == 0) {
        return;
    }

    // Rule L2: reverse every sequence at each odd level and above.
    let levels: Vec<Level> = units.iter().map(|unit| Level::from(unit.level)).collect();
    let visual_order = BidiInfo::reorder_visual(&levels);

    let mut x = units[0].pen;
    for logical_index in visual_order {
        let unit = &units[logical_index];
        let delta = ((x - unit.pen) * pixels_per_point).round() / pixels_per_point;
        for glyph in &mut glyphs[unit.start..unit.end] {
            glyph.pos.x += delta;
        }
        x += unit.span;
    }
}

/// Whether any glyph of the row runs right-to-left.
pub(crate) fn row_has_rtl(glyphs: &[Glyph]) -> bool {
    glyphs.iter().any(|glyph| glyph.bidi.is_rtl())
}

/// Glyph indices of a row sorted by their x position, if they are not already.
pub(crate) fn visual_glyph_order(glyphs: &[Glyph]) -> Option<Vec<usize>> {
    if !row_has_rtl(glyphs) {
        return None;
    }
    let mut order: Vec<usize> = (0..glyphs.len()).collect();
    order.sort_by(|&a, &b| glyphs[a].pos.x.total_cmp(&glyphs[b].pos.x));
    Some(order)
}
