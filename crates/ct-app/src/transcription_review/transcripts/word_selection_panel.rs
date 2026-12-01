//! Stateless controls for a controller-owned contiguous original-word selection.

use ct_i18n::tr;
use egui::{Button, ScrollArea, Ui};

/// The caller owns selection validity and ensures glyph coverage for these texts.
#[derive(Clone, Debug, Default)]
pub(super) struct View {
    pub can_mark_first: bool,
    pub can_mark_last: bool,
    pub can_clear: bool,
    pub first_label: Option<String>,
    pub last_label: Option<String>,
    pub selected_text: Vec<String>,
    pub word_count: usize,
    pub complete: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    MarkFirst,
    MarkLast,
    Clear,
}

/// Painting never adopts endpoints or turns estimated points into cut bounds.
pub(super) fn controls(ui: &mut Ui, view: &View) -> Option<Action> {
    ui.separator();
    ui.strong(tr("transcript-word-selection-title"));
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        for (enabled, key, candidate) in [
            (
                view.can_mark_first,
                "transcript-word-selection-first",
                Action::MarkFirst,
            ),
            (
                view.can_mark_last,
                "transcript-word-selection-last",
                Action::MarkLast,
            ),
            (
                view.can_clear,
                "transcript-word-selection-clear",
                Action::Clear,
            ),
        ] {
            if ui.add_enabled(enabled, Button::new(tr(key))).clicked() && action.is_none() {
                action = Some(candidate);
            }
        }
    });
    ui.label(ct_i18n::tr!(
        "transcript-word-selection-first-label",
        word = view.first_label.as_deref().unwrap_or("—")
    ));
    ui.label(ct_i18n::tr!(
        "transcript-word-selection-last-label",
        word = view.last_label.as_deref().unwrap_or("—")
    ));
    ui.label(ct_i18n::tr!(
        "transcript-word-selection-count",
        count = view.word_count.to_string()
    ));
    if !view.complete {
        ui.label(tr("transcript-word-selection-incomplete"));
    }
    if !view.selected_text.is_empty() {
        ScrollArea::vertical()
            .id_salt("transcript-original-word-selection")
            .max_height(160.0)
            .show(ui, |ui| {
                // Keep each supplied original-text chunk intact. There is no
                // Markdown, link activation, trimming or text reconstruction.
                for text in &view.selected_text {
                    ui.label(text);
                }
            });
    }
    ui.label(tr("transcript-word-selection-help"));
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn painting_word_selection_never_emits_an_action() {
        let ctx = egui::Context::default();
        let view = View {
            can_mark_first: true,
            can_mark_last: true,
            can_clear: true,
            first_label: Some("原文".into()),
            last_label: Some("[literal](https://invalid.example)".into()),
            selected_text: vec!["原文\n[literal](https://invalid.example)".into()],
            word_count: 2,
            complete: true,
        };
        for current in [&View::default(), &view] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                assert_eq!(controls(ui, current), None);
            });
            output.textures_delta.clear();
        }
        assert_eq!(
            view.selected_text,
            ["原文\n[literal](https://invalid.example)"]
        );
    }
}
