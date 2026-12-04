//! Left side: vertical tool tabs and the drawer with the active tool's content.

use ct_i18n::tr;
use egui::text::LayoutJob;
use egui::{
    Align, Align2, FontId, Frame, Margin, Response, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, vec2,
};
use egui_phosphor::regular as icon;

use crate::app::EditorApp;
use crate::theme::Palette;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    Media,
    Library,
    Annotations,
    Transitions,
    Behaviors,
    Animations,
    Cursor,
    Narration,
    AudioFx,
    VisualFx,
    Captions,
}

impl Tool {
    pub const ALL: [Tool; 11] = [
        Tool::Media,
        Tool::Library,
        Tool::Annotations,
        Tool::Transitions,
        Tool::Behaviors,
        Tool::Animations,
        Tool::Cursor,
        Tool::Narration,
        Tool::AudioFx,
        Tool::VisualFx,
        Tool::Captions,
    ];

    pub fn label_id(self) -> &'static str {
        match self {
            Tool::Media => "tool-media",
            Tool::Library => "tool-library",
            Tool::Annotations => "tool-annotations",
            Tool::Transitions => "tool-transitions",
            Tool::Behaviors => "tool-behaviors",
            Tool::Animations => "tool-animations",
            Tool::Cursor => "tool-cursor",
            Tool::Narration => "tool-narration",
            Tool::AudioFx => "tool-audio-fx",
            Tool::VisualFx => "tool-visual-fx",
            Tool::Captions => "tool-captions",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Tool::Media => icon::FILM_STRIP,
            Tool::Library => icon::BOOKS,
            Tool::Annotations => icon::CHAT_TEXT,
            Tool::Transitions => icon::SWAP,
            Tool::Behaviors => icon::PERSON_SIMPLE_RUN,
            Tool::Animations => icon::MAGNIFYING_GLASS_PLUS,
            Tool::Cursor => icon::CURSOR_CLICK,
            Tool::Narration => icon::MICROPHONE,
            Tool::AudioFx => icon::WAVEFORM,
            Tool::VisualFx => icon::MAGIC_WAND,
            Tool::Captions => icon::CLOSED_CAPTIONING,
        }
    }
}

const TAB_STRIP_WIDTH: f32 = 80.0;
const TAB_HEIGHT: f32 = 58.0;

pub fn show(ui: &mut Ui, app: &mut EditorApp) {
    let palette = Palette::of(ui);
    crate::ui::direction::start_panel(ui.ctx(), "tool_tabs")
        .exact_size(TAB_STRIP_WIDTH)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(4, 6)),
        )
        .show(ui, |ui| {
            ScrollArea::vertical()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                    for tool in Tool::ALL {
                        let selected = app.settings.show_tools && app.state.active_tool == tool;
                        if tool_tab(ui, tool, selected, &palette).clicked() {
                            if selected {
                                app.settings.show_tools = false;
                            } else {
                                app.state.active_tool = tool;
                                app.settings.show_tools = true;
                            }
                            app.save_settings();
                        }
                    }
                });
        });

    if app.settings.show_tools {
        crate::ui::direction::start_panel(ui.ctx(), "tool_drawer")
            .resizable(true)
            .default_size(280.0)
            .min_size(220.0)
            .max_size(560.0)
            .frame(
                Frame::new()
                    .fill(palette.panel)
                    .inner_margin(Margin::symmetric(12, 10))
                    .stroke(Stroke::new(1.0, palette.border)),
            )
            .show(ui, |ui| {
                crate::ui::direction::content(ui, |ui| drawer(ui, app, &palette));
            });
    }
}

fn tool_tab(ui: &mut Ui, tool: Tool, selected: bool, palette: &Palette) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), TAB_HEIGHT), Sense::click());
    let label = tr(tool.label_id());
    // The label is painted, so screen readers and UI Automation need it spelled out.
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, &label)
    });
    let response = response.on_hover_text(&label);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let bg_rect = rect.shrink2(vec2(2.0, 2.0));
        if selected {
            painter.rect_filled(bg_rect, 8, palette.tab_selected);
            // The bar marks the outer edge, which is the right edge when the tabs
            // sit on the right in right-to-left languages.
            let bar_x = if crate::ui::direction::is_rtl(ui.ctx()) {
                bg_rect.max.x - 3.0
            } else {
                bg_rect.min.x
            };
            let bar = egui::Rect::from_min_size(
                egui::pos2(bar_x, bg_rect.min.y + 10.0),
                vec2(3.0, bg_rect.height() - 20.0),
            );
            painter.rect_filled(bar, 2, palette.accent);
        } else if response.hovered() {
            painter.rect_filled(bg_rect, 8, palette.tab_hover);
        }
        if response.has_focus() {
            painter.rect_stroke(
                bg_rect,
                8,
                Stroke::new(1.0, palette.accent),
                StrokeKind::Inside,
            );
        }
        let color = if selected {
            palette.accent
        } else {
            palette.text_weak
        };
        painter.text(
            rect.center_top() + vec2(0.0, 19.0),
            Align2::CENTER_CENTER,
            tool.icon(),
            FontId::proportional(19.0),
            color,
        );
        let mut job = LayoutJob::simple(
            label,
            FontId::proportional(10.5),
            if selected {
                palette.text
            } else {
                palette.text_weak
            },
            rect.width() - 6.0,
        );
        job.halign = Align::Center;
        job.wrap.max_rows = 2;
        let galley = painter.layout_job(job);
        painter.galley(
            egui::pos2(rect.center().x, rect.top() + 34.0),
            galley,
            palette.text,
        );
    }
    response
}

fn drawer(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    let tool = app.state.active_tool;
    ui.horizontal(|ui| {
        ui.label(RichText::new(tool.icon()).size(18.0).color(palette.accent));
        ui.label(RichText::new(tr(tool.label_id())).size(15.0).strong());
    });
    ui.add_space(6.0);
    match tool {
        Tool::Media => crate::ui::media_bin::show(ui, app, palette),
        Tool::Library => crate::ui::library::show(ui, app, palette),
        Tool::Annotations => crate::ui::annotations::show(ui, app, palette),
        Tool::Captions => crate::ui::captions::show(ui, app, palette),
        Tool::Transitions => crate::ui::transitions::show(ui, app, palette),
        Tool::Behaviors => crate::ui::behaviors::show(ui, app, palette),
        Tool::Cursor => crate::ui::cursor_effects::show(ui, app, palette),
        Tool::Animations => crate::ui::camera::drawer(ui, app, palette),
        Tool::VisualFx => crate::ui::visual_fx::show(ui, app, palette),
        Tool::AudioFx => crate::ui::audio_fx::show(ui, app, palette),
        Tool::Narration => crate::ui::narration::show(ui, app, palette),
    }
}

/// Dashed box with an icon and a hint text.
pub fn empty_state(ui: &mut Ui, glyph: &str, text: &str, palette: &Palette) {
    let width = ui.available_width();
    let height = 150.0_f32.min(ui.available_height().max(90.0));
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter();
    painter.rect_stroke(
        rect,
        8,
        Stroke::new(1.0, palette.border),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center() - vec2(0.0, 22.0),
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(28.0),
        palette.text_weak,
    );
    let mut job = LayoutJob::simple(
        text.to_owned(),
        FontId::proportional(12.0),
        palette.text_weak,
        width - 24.0,
    );
    job.halign = Align::Center;
    let galley = painter.layout_job(job);
    painter.galley(
        egui::pos2(rect.center().x, rect.center().y + 4.0),
        galley,
        palette.text_weak,
    );
}
