//! Supported subtitle markup is interpreted only for display; the project retains
//! the original cue text for lossless SRT/WebVTT interchange.

#[derive(Debug, PartialEq)]
pub struct DisplayText {
    pub text: String,
    /// Whole-cue styles. Mixed styled runs remain plain until rich text is supported.
    pub bold: bool,
    pub italic: bool,
}

pub fn display_text(input: &str) -> DisplayText {
    let mut rest = input;
    let mut result = DisplayText {
        text: String::new(),
        bold: true,
        italic: true,
    };
    let (mut bold, mut italic) = (0_u32, 0_u32);
    let mut visible = false;
    while !rest.is_empty() {
        if rest.starts_with('<')
            && let Some(end) = rest.find('>')
        {
            let tag = &rest[1..end];
            let (closing, tag) = tag
                .strip_prefix('/')
                .map_or((false, tag), |tag| (true, tag));
            let name = tag
                .split([' ', '\t', '.'])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(
                name.as_str(),
                "b" | "i" | "u" | "c" | "v" | "lang" | "font" | "ruby" | "rt"
            ) || timestamp(tag)
            {
                let depth = match name.as_str() {
                    "b" => Some(&mut bold),
                    "i" => Some(&mut italic),
                    _ => None,
                };
                if let Some(depth) = depth {
                    *depth = if closing {
                        depth.saturating_sub(1)
                    } else {
                        depth.saturating_add(1)
                    };
                }
                rest = &rest[end + 1..];
                continue;
            }
        }
        let (ch, bytes) = if rest.starts_with('&')
            && let Some(end) = rest.find(';').filter(|end| *end < 16)
            && let Some(ch) = entity(&rest[1..end])
        {
            (ch, end + 1)
        } else {
            let ch = rest.chars().next().expect("nonempty above");
            (ch, ch.len_utf8())
        };
        if !ch.is_whitespace() {
            visible = true;
            result.bold &= bold > 0;
            result.italic &= italic > 0;
        }
        result.text.push(ch);
        rest = &rest[bytes..];
    }
    result.bold &= visible;
    result.italic &= visible;
    result
}

/// SubRip text for soft subtitles. SubRip readers understand only simple HTML-like
/// styling, so b/i/u/font tags stay (b/i/u without WebVTT class annotations),
/// WebVTT-only voice, class, language, ruby and timestamp tags are removed and
/// entities are decoded. Unknown angle text stays literal, as in display text.
pub fn srt_text(input: &str) -> String {
    let mut rest = input;
    let mut text = String::new();
    while !rest.is_empty() {
        if rest.starts_with('<')
            && let Some(end) = rest.find('>')
        {
            let tag = &rest[1..end];
            let (closing, body) = tag
                .strip_prefix('/')
                .map_or((false, tag), |body| (true, body));
            let name = body
                .split([' ', '\t', '.'])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            let known = match name.as_str() {
                "b" | "i" | "u" => {
                    text.push_str(if closing { "</" } else { "<" });
                    text.push_str(&name);
                    text.push('>');
                    true
                }
                "font" => {
                    text.push_str(&rest[..=end]);
                    true
                }
                "c" | "v" | "lang" | "ruby" | "rt" => true,
                _ => timestamp(tag),
            };
            if known {
                rest = &rest[end + 1..];
                continue;
            }
        }
        if rest.starts_with('&')
            && let Some(end) = rest.find(';').filter(|end| *end < 16)
            && let Some(ch) = entity(&rest[1..end])
        {
            text.push(ch);
            rest = &rest[end + 1..];
        } else {
            let ch = rest.chars().next().expect("nonempty above");
            text.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    text
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "lrm" => '\u{200e}',
        "rlm" => '\u{200f}',
        numeric => {
            let (digits, radix) = if let Some(hex) = numeric
                .strip_prefix("#x")
                .or_else(|| numeric.strip_prefix("#X"))
            {
                (hex, 16)
            } else {
                (numeric.strip_prefix('#')?, 10)
            };
            char::from_u32(u32::from_str_radix(digits, radix).ok()?)?
        }
    })
}

fn timestamp(tag: &str) -> bool {
    let parts: Vec<_> = tag.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return false;
    }
    let Some((seconds, millis)) = parts.last().and_then(|part| part.split_once('.')) else {
        return false;
    };
    parts[..parts.len() - 1]
        .iter()
        .chain([&seconds])
        .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()))
        && millis.len() == 3
        && millis.bytes().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interprets_known_tags_and_entities_without_changing_unknown_angle_text() {
        let text = display_text(
            "<v Speaker><c.yellow>Hello &amp; &#x41; &#1041;</c> <00:01.200>there</v> <unknown> &bogus;",
        );
        assert_eq!(text.text, "Hello & A Б there <unknown> &bogus;");
        assert!(!text.bold && !text.italic);
        assert_eq!(display_text("&lt;b&gt;x&lt;/b&gt;").text, "<b>x</b>");
        assert_eq!(display_text("a < 3 &amp; b > 4").text, "a < 3 & b > 4");
    }

    #[test]
    fn whole_cue_bold_and_italic_are_applied_but_mixed_runs_are_plain() {
        assert_eq!(
            display_text(" <b><i>Привет</i></b> "),
            DisplayText {
                text: " Привет ".into(),
                bold: true,
                italic: true
            }
        );
        let mixed = display_text("<i>one</i> two");
        assert_eq!(mixed.text, "one two");
        assert!(!mixed.italic && !mixed.bold);
    }

    #[test]
    fn srt_text_keeps_subrip_styling_and_drops_webvtt_only_markup() {
        assert_eq!(
            srt_text("<v Ann><c.loud>Hi</c> <00:00:01.000>there &amp; <i>you</i></v>"),
            "Hi there & <i>you</i>"
        );
        assert_eq!(
            srt_text("<b.loud>bold</b> <U>under</U> <font color=\"#ff0000\">red</font>"),
            "<b>bold</b> <u>under</u> <font color=\"#ff0000\">red</font>"
        );
        assert_eq!(
            srt_text("<lang de>Grüße</lang> <ruby>漢<rt>kan</rt></ruby>&nbsp;Б"),
            "Grüße 漢kan\u{a0}Б"
        );
        assert_eq!(
            srt_text("{\\an8}a < 3 <unknown> &bogus; <s>x</s>\nline"),
            "{\\an8}a < 3 <unknown> &bogus; <s>x</s>\nline"
        );
    }
}
