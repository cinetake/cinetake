use super::*;
use crate::ui::direction::ShowMirrored as _;
use std::path::{Path, PathBuf};

struct Row<'a> {
    id: MediaId,
    name: &'a str,
    path: &'a Path,
    selected: bool,
    stale: bool,
}

/// The shortest distinguishing suffix among namesakes, without resolving paths.
fn path_suffix(row: &Row<'_>, rows: &[Row<'_>]) -> String {
    let components: Vec<_> = row.path.components().collect();
    for count in 1..=components.len() {
        let unique = rows
            .iter()
            .filter(|other| other.name == row.name && other.path != row.path)
            .all(|other| {
                !other.path.components().rev().take(count).eq(components
                    .iter()
                    .rev()
                    .take(count)
                    .copied())
            });
        if unique {
            return components[components.len() - count..]
                .iter()
                .map(|component| component.as_os_str())
                .collect::<PathBuf>()
                .display()
                .to_string();
        }
    }
    row.path.display().to_string()
}

fn rows<'a>(app: &'a EditorApp, draft: &'a Draft) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    for item in app
        .root_project()
        .media
        .iter()
        .filter(|item| eligible(app, item))
    {
        let chosen = draft
            .selected
            .iter()
            .find(|selected| selected.request.media == item.id);
        let (name, path) = chosen
            .filter(|selected| selected.stale)
            .map_or((item.name.as_str(), item.path.as_path()), |selected| {
                (selected.name.as_str(), selected.request.path.as_path())
            });
        rows.push(Row {
            id: item.id,
            name,
            path,
            selected: chosen.is_some(),
            stale: chosen.is_some_and(|selected| selected.stale),
        });
    }
    // A removed or now-ineligible selected source stays explicitly removable.
    for selected in &draft.selected {
        if !rows.iter().any(|row| row.id == selected.request.media) {
            rows.push(Row {
                id: selected.request.media,
                name: &selected.name,
                path: &selected.request.path,
                selected: true,
                stale: true,
            });
        }
    }
    rows
}

fn list(ui: &mut Ui, app: &mut EditorApp, draft: &mut Draft) {
    let rows = rows(app, draft);
    if rows.is_empty() {
        ui.label(tr("proxy-batch-empty"));
    }
    let row_height = ui.text_style_height(&egui::TextStyle::Body)
        + ui.text_style_height(&egui::TextStyle::Small)
        + 12.0;
    let mut toggle = None;
    let mut needs_cjk = false;
    egui::ScrollArea::vertical()
        .id_salt(("proxy_batch_rows", draft.document))
        .max_height((ui.ctx().content_rect().height() - 310.0).clamp(72.0, 330.0))
        .show_rows(ui, row_height, rows.len(), |ui, visible| {
            for index in visible {
                let row = &rows[index];
                let duplicate_name = rows.iter().filter(|other| other.name == row.name).count() > 1;
                let duplicate_path = duplicate_name
                    && rows
                        .iter()
                        .filter(|other| other.name == row.name && other.path == row.path)
                        .count()
                        > 1;
                let path = row.path.display().to_string();
                let label = if duplicate_path {
                    ct_i18n::tr!(
                        "proxy-batch-include-id",
                        name = row.name,
                        path = path.as_str(),
                        id = row.id.0.to_string()
                    )
                } else if duplicate_name {
                    ct_i18n::tr!(
                        "proxy-batch-include-path",
                        name = row.name,
                        path = path.as_str()
                    )
                } else {
                    ct_i18n::tr!("proxy-batch-include", name = row.name)
                };
                let detail = if duplicate_name {
                    path_suffix(row, &rows)
                } else {
                    path
                };
                let identity = egui::Id::new(("proxy_batch_row", draft.document, row.id));
                ui.scope_builder(egui::UiBuilder::new().id(identity), |ui| {
                    let response = ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), row_height),
                        crate::ui::direction::leading(ui),
                        |ui| {
                            let mut on = row.selected;
                            let checkbox = super::super::widgets::row_checkbox(ui, &mut on, &label);
                            if checkbox.changed() {
                                toggle = Some((row.id, on));
                            }
                            ui.allocate_ui_with_layout(
                                egui::vec2(ui.available_width(), row_height),
                                crate::ui::direction::trailing(ui),
                                |ui| {
                                    // Keep an untruncated identity outside the shrinking text column.
                                    if duplicate_name {
                                        ui.label(format!("#{}", row.id.0));
                                    }
                                    crate::ui::direction::vertical(ui, |ui| {
                                        let text = row.name.lines().next().unwrap_or_default();
                                        let name = if row.stale {
                                            format!("{text} · {}", tr("proxy-batch-source-changed"))
                                        } else {
                                            text.to_owned()
                                        };
                                        ui.add(egui::Label::new(name).truncate());
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&detail).small().weak(),
                                            )
                                            .truncate(),
                                        );
                                    });
                                },
                            );
                        },
                    );
                    if ui.is_rect_visible(response.response.rect) {
                        needs_cjk |= app
                            .fonts
                            .needs_cjk_for_text(row.name.lines().next().unwrap_or_default())
                            || app.fonts.needs_cjk_for_text(&detail);
                    }
                });
            }
        });
    // End all borrowed-row lifetimes before changing the selected Request set.
    drop(rows);
    if needs_cjk {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
    if let Some((id, on)) = toggle {
        if !on {
            draft
                .selected
                .retain(|selected| selected.request.media != id);
            draft.error = None;
        } else if draft.selected.len() >= MAX_BATCH_ENTRIES {
            draft.error = Some(ct_i18n::tr!(
                "proxy-batch-limit",
                count = MAX_BATCH_ENTRIES as i64
            ));
        } else if draft.owns(app)
            && app
                .root_project()
                .media(id)
                .is_some_and(|item| eligible(app, item))
            && let Some(request) = app.media.proxy_request(draft.document, id)
        {
            let name = app.root_project().media(id).unwrap().name.clone();
            draft.selected.push(Selected {
                request,
                name,
                stale: false,
            });
            draft.error = None;
        }
    }
}

pub(super) fn show(ctx: &Context, app: &mut EditorApp) {
    let Some(mut draft) = app.state.proxy_batch.draft.take() else {
        return;
    };
    let mut accept = false;
    let mut cancel = false;
    let modal = egui::Modal::new(egui::Id::new(("proxy_batch_picker", draft.document)))
        .show_mirrored(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 48.0).clamp(240.0, 620.0));
            ui.heading(tr("proxy-batch-title"));
            ui.label(tr("proxy-batch-alias-hint"));
            list(ui, app, &mut draft);
            ui.separator();
            ui.horizontal(|ui| {
                for (profile, label) in [
                    (Profile::P360, "360p"),
                    (Profile::P720, "720p"),
                    (Profile::P1080, "1080p"),
                ] {
                    ui.radio_value(&mut draft.profile, profile, label);
                }
            });
            ui.label(ct_i18n::tr!(
                "proxy-batch-count",
                items = draft.selected.len() as i64,
                sources = draft.source_count() as i64
            ));
            if draft.epoch.is_none() {
                ui.label(tr("proxy-cache-required"));
            }
            if draft.selected.iter().any(|selected| selected.stale) {
                ui.colored_label(ui.visuals().error_fg_color, tr("proxy-batch-stale-hint"));
            }
            if let Some(error) = &draft.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            ui.horizontal(|ui| {
                accept = ui
                    .add_enabled(
                        can_start(app, &draft),
                        egui::Button::new(tr("proxy-batch-start")),
                    )
                    .clicked();
                cancel = ui.button(tr("dialog-cancel")).clicked();
            });
        });
    if cancel || modal.should_close() {
        return;
    }
    if accept {
        start(app, ctx, draft);
    } else {
        app.state.proxy_batch.draft = Some(draft);
    }
}
