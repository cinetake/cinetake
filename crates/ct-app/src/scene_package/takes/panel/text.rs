//! Display-only B3 literal policy, also applied to session names and paths.
use super::{Actions, Format};
use egui::{Label, Ui};

pub(super) fn display(raw: &str, multiline: bool) -> String {
    let mut out = String::with_capacity(raw.len().saturating_add(6));
    out.push('\u{2068}');
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if multiline && ch == '\r' && chars.peek() == Some(&'\n') {
            chars.next();
            out.push('\n');
        } else if multiline && ch == '\n' {
            out.push(ch);
        } else if matches!(ch,'\u{0000}'..='\u{001f}'|'\u{007f}'..='\u{009f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        {
            out.push('\u{fffd}');
        } else {
            out.push(ch);
        }
    }
    out.push('\u{2069}');
    out
}
pub(super) fn seen(actions: &mut Actions, text: &str) {
    actions.needs_cjk |= crate::fonts::FontState::default().needs_cjk_for_text(text);
}
pub(super) fn literal(ui: &mut Ui, actions: &mut Actions, raw: &str, multiline: bool) {
    seen(actions, raw);
    ui.add(Label::new(display(raw, multiline)).wrap().selectable(true));
}
pub(super) fn field(ui: &mut Ui, actions: &mut Actions, key: &str, value: &str) {
    ui.strong(ct_i18n::tr(key));
    literal(ui, actions, value, false);
}
pub(super) fn format(ui: &mut Ui, value: &Format) {
    ui.label(ct_i18n::tr!(
        "take-session-format",
        width = i64::from(value.width),
        height = i64::from(value.height),
        num = i64::from(value.fps_num),
        den = i64::from(value.fps_den),
        rate = i64::from(value.sample_rate)
    ));
}
