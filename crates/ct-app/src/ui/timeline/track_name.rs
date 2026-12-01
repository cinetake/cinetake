use crate::fonts::FontState;
use egui::{Color32, FontSelection, Label, Response, RichText, Sense, Ui, WidgetText};
use std::sync::Arc;

pub(super) fn label(
    ui: &mut Ui,
    name: &str,
    color: Color32,
    fonts: &FontState,
    needs_cjk: &mut bool,
) -> Response {
    // Share the truncated layout with the widget. The original job text also
    // contains the hidden suffix, which only the full-name tooltip presents.
    let text = WidgetText::from(RichText::new(name).strong().color(color));
    let mut job = Arc::unwrap_or_clone(text.into_layout_job(
        ui.style(),
        FontSelection::Default,
        ui.text_valign(),
    ));
    job.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width());
    job.halign = ui.layout().horizontal_placement();
    job.justify = ui.layout().horizontal_justify();
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let mut response = ui.add(
        Label::new(galley.clone())
            .sense(Sense::click())
            .show_tooltip_when_elided(false),
    );
    response.set_intrinsic_size(galley.intrinsic_size());
    let text_rect = ui
        .layout()
        .align_size_within_rect(galley.size(), response.rect);
    if ui.is_rect_visible(text_rect) {
        *needs_cjk |= fonts.needs_cjk_for_chars(
            galley
                .rows
                .iter()
                .flat_map(|r| r.glyphs.iter().map(|g| g.chr)),
        );
    }
    response.on_hover_ui(|ui| {
        *needs_cjk |= crate::ui::widgets::content_tooltip(ui, fonts, name);
    })
}

#[cfg(test)]
mod layout_parity;
