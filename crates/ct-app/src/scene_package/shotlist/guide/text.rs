//! B3-R7 affects display only. Never normalize, truncate or rewrite admitted data.
pub(in crate::scene_package) fn display_text(raw: &str, multiline: bool) -> String {
    let mut displayed = String::with_capacity(raw.len().saturating_add(6));
    displayed.push('\u{2068}');
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if multiline && ch == '\r' && chars.peek() == Some(&'\n') {
            chars.next();
            displayed.push('\n');
        } else if multiline && ch == '\n' {
            displayed.push('\n');
        } else if matches!(ch, '\u{0000}'..='\u{001f}' | '\u{007f}'..='\u{009f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        {
            displayed.push('\u{fffd}');
        } else {
            displayed.push(ch);
        }
    }
    displayed.push('\u{2069}');
    displayed
}
