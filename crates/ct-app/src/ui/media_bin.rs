//! Media bin: imported files as tiles with thumbnails, durations and status.

use ct_i18n::tr;
use ct_media::Waveform;
use ct_model::provenance::{Asserter, Provenance, ProvenanceStatus};
use ct_model::{MediaId, MediaKind};
use egui::text::LayoutJob;
use egui::{
    Align2, Color32, FontId, Pos2, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use egui_phosphor::regular as icon;

use crate::actions::Action;
use crate::app::EditorApp;
use crate::media_library::{EntryStatus, MediaEntry};
use crate::theme::{Palette, brand};

const TILE_WIDTH: f32 = 128.0;
const THUMB_HEIGHT: f32 = 72.0;
const LABEL_HEIGHT: f32 = 20.0;

mod browser;
pub mod commands;
mod proxy;

enum TileAction {
    Select(MediaId),
    Command(commands::Command, MediaId),
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    // Every section must scroll when the timeline leaves little drawer height.
    // A tile-only scroll area cannot contain missing-file rows or the gallery.
    ScrollArea::vertical()
        .id_salt("media_bin_contents")
        .auto_shrink([false, false])
        .show(ui, |ui| contents(ui, app, palette));
}

fn contents(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    ui.horizontal(|ui| {
        let import = egui::Button::new(format!(
            "{}  {}",
            icon::DOWNLOAD_SIMPLE,
            Action::ImportMedia.label()
        ));
        if ui
            .add_enabled(app.is_enabled(Action::ImportMedia), import)
            .clicked()
        {
            app.state.run(Action::ImportMedia);
        }
        let count = app.project().media.len() as i64;
        ui.label(
            egui::RichText::new(ct_i18n::tr!("media-items-count", count = count))
                .color(palette.text_weak),
        );
    });
    ui.add_space(8.0);
    super::proxy_batch::drawer(ui, app);
    if ui
        .add_enabled(
            app.is_enabled(Action::ImportImageSequence),
            egui::Button::new(Action::ImportImageSequence.label()),
        )
        .clicked()
    {
        app.state.run(Action::ImportImageSequence);
    }
    let missing: Vec<_> = app
        .root_project()
        .media
        .iter()
        .filter(|m| !m.path.is_file())
        .map(|m| (m.id, m.name.clone()))
        .collect();
    for (id, name) in missing {
        ui.horizontal(|ui| {
            ui.label(ct_i18n::tr!("replace-missing", name = name));
            if ui
                .add_enabled(
                    commands::can_edit_media(app),
                    egui::Button::new(tr("replace-relink")),
                )
                .clicked()
            {
                commands::Command::Relink.execute_for(app, ui.ctx(), id);
            }
        });
    }
    let revision = app.doc.editor.revision();
    let mut usage = crate::media_browser::MediaUsage::new(app.root_project());
    if !app.media.entries().is_empty() {
        browser::controls(ui, app, &usage);
        ui.add_space(6.0);
    }
    proxy::show(ui, app);
    crate::ui::backgrounds::gallery(ui, app, palette);

    if app.media.entries().is_empty() {
        crate::ui::tools::empty_state(ui, icon::FILM_STRIP, &tr("panel-media-empty"), palette);
        return;
    }

    let mut action = None;
    if revision != app.doc.editor.revision() {
        usage = crate::media_browser::MediaUsage::new(app.root_project());
    }
    let entries = browser::entries(app, &usage);
    if entries.is_empty() {
        ui.label(tr("media-no-results"));
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for entry in &entries {
            let in_project = usage.owned.contains(&entry.id);
            let selected = app.state.selected_media == Some(entry.id);
            let previewing = app.preview.as_ref().is_some_and(|p| p.media == entry.id);
            let response = tile(ui, entry, selected || previewing, palette);
            if in_project && entry.status == EntryStatus::Ready {
                response.dnd_set_drag_payload(entry.id);
            }
            if response.double_clicked() {
                action = Some(TileAction::Command(commands::Command::Preview, entry.id));
            } else if response.clicked() {
                action = Some(TileAction::Select(entry.id));
            }
            response.context_menu(|ui| {
                let preview = egui::Button::new(format!("{}  {}", icon::PLAY, tr("media-preview")));
                if ui
                    .add_enabled(
                        commands::Command::Preview.enabled_for(app, entry.id),
                        preview,
                    )
                    .clicked()
                {
                    action = Some(TileAction::Command(commands::Command::Preview, entry.id));
                    ui.close();
                }
                let add =
                    egui::Button::new(format!("{}  {}", icon::PLUS, tr("media-add-to-timeline")));
                if ui
                    .add_enabled(
                        commands::Command::AddToTimeline.enabled_for(app, entry.id),
                        add,
                    )
                    .clicked()
                {
                    action = Some(TileAction::Command(
                        commands::Command::AddToTimeline,
                        entry.id,
                    ));
                    ui.close();
                }
                ui.separator();
                proxy::menu(ui, app, entry.id, &mut action);
                ui.separator();
                if ui
                    .add_enabled(
                        commands::Command::Replace.enabled_for(app, entry.id),
                        egui::Button::new(tr("replace-title")),
                    )
                    .clicked()
                {
                    action = Some(TileAction::Command(commands::Command::Replace, entry.id));
                    ui.close();
                }
                let remove = egui::Button::new(format!("{}  {}", icon::TRASH, tr("media-remove")));
                if ui
                    .add_enabled(commands::Command::Remove.enabled_for(app, entry.id), remove)
                    .on_disabled_hover_text(tr("media-in-use"))
                    .clicked()
                {
                    action = Some(TileAction::Command(commands::Command::Remove, entry.id));
                    ui.close();
                }
            });
        }
    });

    match action {
        Some(TileAction::Select(id)) => app.state.selected_media = Some(id),
        Some(TileAction::Command(command, id)) => command.execute_for(app, ui.ctx(), id),
        None => {}
    }
}

pub(crate) fn proxy_failure_message(error: &crate::proxies::Failure) -> String {
    proxy::failure_message(error)
}

fn tile(ui: &mut Ui, entry: &MediaEntry, selected: bool, palette: &Palette) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(TILE_WIDTH, THUMB_HEIGHT + LABEL_HEIGHT),
        Sense::click_and_drag(),
    );
    let response = response.on_hover_ui(|ui| tooltip(ui, entry));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &entry.name));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter_at(rect.expand(2.0));
    let thumb = Rect::from_min_size(rect.min, vec2(TILE_WIDTH, THUMB_HEIGHT));
    painter.rect_filled(thumb, 6, Color32::from_gray(12));

    match (&entry.status, entry.kind()) {
        (EntryStatus::Analyzing, _) => {
            egui::Spinner::new()
                .paint_at(ui, Rect::from_center_size(thumb.center(), vec2(20.0, 20.0)));
        }
        (EntryStatus::Failed(_), _) => {
            painter.text(
                thumb.center(),
                Align2::CENTER_CENTER,
                icon::WARNING,
                FontId::proportional(24.0),
                brand::RECORD,
            );
        }
        (EntryStatus::Ready, Some(MediaKind::Audio)) => match &entry.waveform {
            Some(w) => draw_waveform(
                &painter,
                thumb.shrink2(vec2(6.0, 12.0)),
                w,
                brand::ACCENT_HOVER,
            ),
            None => {
                painter.text(
                    thumb.center(),
                    Align2::CENTER_CENTER,
                    icon::MUSIC_NOTES,
                    FontId::proportional(24.0),
                    palette.text_weak,
                );
            }
        },
        (EntryStatus::Ready, _) => match &entry.thumbnail {
            Some(texture) => {
                let size = texture.size_vec2();
                let scale = (thumb.width() / size.x).min(thumb.height() / size.y);
                let image_rect = Rect::from_center_size(thumb.center(), size * scale);
                painter.image(
                    texture.id(),
                    image_rect,
                    Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            None if entry.thumbnail_pending => {
                egui::Spinner::new()
                    .paint_at(ui, Rect::from_center_size(thumb.center(), vec2(16.0, 16.0)));
            }
            None => {
                let glyph = if entry.kind() == Some(MediaKind::Image) {
                    icon::IMAGE
                } else {
                    icon::FILM_STRIP
                };
                painter.text(
                    thumb.center(),
                    Align2::CENTER_CENTER,
                    glyph,
                    FontId::proportional(24.0),
                    palette.text_weak,
                );
            }
        },
    }

    // Kind icon (top left) and duration badge (bottom right).
    if let Some(kind) = entry.kind() {
        let glyph = match kind {
            MediaKind::Video => icon::FILM_STRIP,
            MediaKind::Audio => icon::SPEAKER_HIGH,
            MediaKind::Image => icon::IMAGE,
        };
        badge(
            &painter,
            thumb.left_top() + vec2(4.0, 4.0),
            Align2::LEFT_TOP,
            glyph,
        );
        if kind != MediaKind::Image
            && let Some(info) = &entry.info
        {
            badge(
                &painter,
                thumb.right_bottom() - vec2(4.0, 4.0),
                Align2::RIGHT_BOTTOM,
                &info.duration.clock(),
            );
        }
    }

    // Synthetic media say so on their tile; the tooltip has the rest.
    if entry
        .provenance
        .as_ref()
        .is_some_and(|stated| stated.status == ProvenanceStatus::Synthetic)
    {
        badge(
            &painter,
            thumb.right_top() + vec2(-4.0, 4.0),
            Align2::RIGHT_TOP,
            &tr("media-provenance-badge"),
        );
    }

    let stroke = if selected {
        Stroke::new(2.0, brand::ACCENT)
    } else if response.hovered() {
        Stroke::new(1.0, palette.text_weak)
    } else {
        Stroke::new(1.0, palette.border)
    };
    painter.rect_stroke(thumb, 6, stroke, StrokeKind::Inside);

    let mut job =
        LayoutJob::simple_singleline(entry.name.clone(), FontId::proportional(11.5), palette.text);
    job.wrap.max_width = TILE_WIDTH;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = painter.layout_job(job);
    painter.galley(
        pos2(rect.left(), thumb.bottom() + 4.0),
        galley,
        palette.text,
    );
    response
}

fn badge(painter: &egui::Painter, pos: Pos2, align: Align2, text: &str) {
    let galley =
        painter.layout_no_wrap(text.to_owned(), FontId::proportional(10.5), Color32::WHITE);
    let rect = align.anchor_size(pos, galley.size() + vec2(8.0, 2.0));
    painter.rect_filled(rect, 4, Color32::from_black_alpha(170));
    painter.galley(rect.min + vec2(4.0, 1.0), galley, Color32::WHITE);
}

/// Mirrored peak plot of a waveform, stretched over `rect`.
pub fn draw_waveform(painter: &egui::Painter, rect: Rect, waveform: &Waveform, color: Color32) {
    if waveform.peaks.is_empty() {
        return;
    }
    let columns = rect.width().max(1.0) as usize;
    let per_column = waveform.peaks.len() as f32 / columns as f32;
    let mid = rect.center().y;
    for c in 0..columns {
        let start = (c as f32 * per_column) as usize;
        let end = (((c + 1) as f32 * per_column) as usize)
            .max(start + 1)
            .min(waveform.peaks.len());
        let peak = waveform.peaks[start.min(waveform.peaks.len() - 1)..end]
            .iter()
            .copied()
            .max()
            .unwrap_or(0) as f32
            / 255.0;
        let h = (peak * rect.height() / 2.0).max(0.5);
        let x = rect.left() + c as f32 + 0.5;
        painter.vline(x, (mid - h)..=(mid + h), Stroke::new(1.0, color));
    }
}

/// One thing a media item's statement about its origin says, before it is put
/// into words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stated {
    Synthetic(Vec<String>),
    DeclaredNonSynthetic,
    Unknown,
    ByGenerator(String),
    ByUser(String),
    /// The statement is about this many parts of the file.
    Segments(usize),
}

/// What the media bin shows of a statement: its status with the reasons as the
/// source wrote them, who says so, and whether it is about parts of the file.
pub(crate) fn stated(statement: &Provenance) -> Vec<Stated> {
    let mut lines = vec![match statement.status {
        ProvenanceStatus::Synthetic => Stated::Synthetic(statement.reasons.clone()),
        ProvenanceStatus::DeclaredNonSynthetic => Stated::DeclaredNonSynthetic,
        ProvenanceStatus::Unknown => Stated::Unknown,
    }];
    if let Some(by) = &statement.asserted_by {
        lines.push(match by.kind {
            Asserter::Generator => Stated::ByGenerator(by.name.clone()),
            Asserter::User => Stated::ByUser(by.name.clone()),
        });
    }
    if let Some(segments) = &statement.segments {
        lines.push(Stated::Segments(segments.len()));
    }
    lines
}

impl Stated {
    pub(crate) fn message(&self) -> &'static str {
        match self {
            Self::Synthetic(_) => "media-provenance-synthetic",
            Self::DeclaredNonSynthetic => "media-provenance-declared",
            Self::Unknown => "media-provenance-unknown",
            Self::ByGenerator(_) => "media-provenance-by-generator",
            Self::ByUser(_) => "media-provenance-by-user",
            Self::Segments(_) => "media-provenance-segments",
        }
    }

    fn words(&self) -> String {
        match self {
            Self::Synthetic(reasons) => {
                ct_i18n::tr!(self.message(), reasons = reasons.join(", "))
            }
            Self::DeclaredNonSynthetic | Self::Unknown => tr(self.message()),
            Self::ByGenerator(name) | Self::ByUser(name) => {
                ct_i18n::tr!(self.message(), name = name.clone())
            }
            Self::Segments(count) => ct_i18n::tr!(self.message(), count = *count as i64),
        }
    }
}

fn tooltip(ui: &mut Ui, entry: &MediaEntry) {
    ui.label(egui::RichText::new(&entry.name).strong());
    // What the item says about where its content comes from. An item that says
    // nothing shows nothing: the editor knows nothing about it.
    for line in entry.provenance.iter().flat_map(stated) {
        ui.label(line.words());
    }
    if let Some(error) = &entry.recording_marker_error {
        ui.colored_label(
            brand::RECORD,
            ct_i18n::tr!("recorder-metadata-recovery-failed", error = error),
        );
    }
    match &entry.status {
        EntryStatus::Analyzing => {
            ui.label(tr("media-analyzing"));
        }
        // A refused editing copy is a file of the project, not a failed import: what
        // is said about it is the whole message.
        EntryStatus::Failed(err) if entry.is_refused_copy() => {
            ui.colored_label(brand::RECORD, err);
        }
        EntryStatus::Failed(err) => {
            ui.label(tr("media-failed"));
            ui.label(egui::RichText::new(err).small());
        }
        EntryStatus::Ready => {
            if let Some(info) = &entry.info {
                for v in &info.video {
                    let fps = v
                        .frame_rate
                        .map(|r| format!(" · {} fps", r.label()))
                        .unwrap_or_default();
                    ui.label(format!("{} × {}{fps} · {}", v.width, v.height, v.codec));
                }
                for a in &info.audio {
                    ui.label(format!(
                        "{} Hz · {} ch · {}",
                        a.sample_rate, a.channels, a.codec
                    ));
                }
                if info.duration > ct_model::Time::ZERO {
                    ui.label(info.duration.clock());
                }
            }
        }
    }
    ui.label(
        egui::RichText::new(entry.path.display().to_string())
            .small()
            .weak(),
    );
}
