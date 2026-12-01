//! Reveal only complete extended graphemes of the already interpreted display text.
use unicode_segmentation::UnicodeSegmentation;

/// None uses the exact legacy full raster path. A partial prefix is a byte
/// boundary in the complete string, never text to reflow or shape independently.
pub(super) fn reveal_end(text: &str, progress: f32) -> Option<usize> {
    if progress >= 1.0 {
        return None;
    }
    if !progress.is_finite() || progress <= 0.0 {
        return Some(0);
    }
    let count = text.graphemes(true).count();
    let visible = (count as f64 * f64::from(progress)).floor() as usize;
    Some(
        text.grapheme_indices(true)
            .nth(visible)
            .map_or(text.len(), |(byte, _)| byte),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_display_is_segmented_without_partial_accents_emoji_or_crlf() {
        let display = super::super::markup::display_text("<b>A&#x301;👩‍👩‍👧‍👦🇩🇪</b>\r\nZ");
        let text = display.text.as_str();
        let units = ["A\u{301}", "👩‍👩‍👧‍👦", "🇩🇪", "\r\n", "Z"];
        assert_eq!(text.graphemes(true).collect::<Vec<_>>(), units);
        let mut bytes = 0;
        for (visible, unit) in units.iter().enumerate() {
            assert_eq!(reveal_end(text, visible as f32 / 5.0), Some(bytes));
            bytes += unit.len();
        }
        assert_eq!(reveal_end(text, 1.0), None);
        assert_eq!(reveal_end(text, f32::NAN), Some(0));
    }
}
