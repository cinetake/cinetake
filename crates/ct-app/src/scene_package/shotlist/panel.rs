use super::{
    controller,
    guide::{self, UpdateDecision},
    report::{Report, Severity},
};
use crate::EditorApp;
use crate::ui::direction::ShowMirrored as _;
use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use egui::{Button, Label, ScrollArea};

#[derive(Default)]
struct Actions {
    choose: bool,
    analyze: bool,
    cancel: bool,
    confirm: bool,
    clear: bool,
    close: bool,
    select: Option<String>,
    candidate_select: Option<String>,
    needs_cjk: bool,
}

pub fn show_window(app: &mut EditorApp, ctx: &egui::Context) {
    if !app.shotlist.open {
        return;
    }
    let text_needs_cjk = app.shotlist.active().is_some_and(|a| {
        a.guide
            .selected_text()
            .any(|text| app.fonts.needs_cjk_for_text(text))
    }) || app.shotlist.candidate.as_ref().is_some_and(|c| {
        c.preview
            .selected_text()
            .any(|text| app.fonts.needs_cjk_for_text(text))
    });
    if text_needs_cjk {
        app.fonts.ensure_cjk(ctx, app.settings.effective_language());
    }
    let mut actions = Actions::default();
    let review = &mut app.shotlist;
    let busy = review.is_busy();
    let reviewing = review.is_reviewing();
    let mut window_open = true;
    egui::Window::new(tr("shotlist-title"))
        .id(egui::Id::new("shotlist_guide_window"))
        .open(&mut window_open)
        .default_width(650.0)
        .default_height(620.0)
        .max_width((ctx.content_rect().width() - 40.0).max(260.0))
        .max_height((ctx.content_rect().height() - 60.0).max(220.0))
        .show_mirrored(ctx, |ui| {
            ui.label(tr("shotlist-session-note"));
            // Keep all lifecycle controls reachable above long reports/shot text.
            ui.horizontal_wrapped(|ui| {
                actions.choose = ui
                    .add_enabled(!busy, Button::new(tr("shotlist-choose")))
                    .clicked();
                actions.analyze = ui
                    .add_enabled(
                        !busy && review.path.is_some(),
                        Button::new(tr("shotlist-analyze")),
                    )
                    .clicked();
                actions.cancel = ui
                    .add_enabled(reviewing, Button::new(tr("dialog-cancel")))
                    .clicked();
                actions.confirm = ui
                    .add_enabled(
                        !busy && review.candidate.is_some(),
                        Button::new(tr("shotlist-confirm")),
                    )
                    .clicked();
                actions.close = ui.button(tr("batch-close")).clicked();
            });
            if let Some(path) = &review.path {
                ui.add(
                    Label::new(guide::display_text(&path.display().to_string(), false))
                        .wrap()
                        .selectable(true),
                );
            }
            let progress = *review.progress.lock().unwrap_or_else(|e| e.into_inner());
            let status = if review.status == "shotlist-analyzing"
                && progress.is_some_and(|p| p.phase == super::archive::Phase::Verify)
            {
                "shotlist-verifying"
            } else {
                review.status
            };
            ui.label(tr(status));
            if busy {
                ui.spinner();
                if let Some(progress) = progress {
                    ui.label(ct_i18n::tr!(
                        "shotlist-progress",
                        files = i64::from(progress.files_done),
                        total = i64::from(progress.files_total),
                        bytes = progress.bytes_done.to_string(),
                        all = progress.bytes_total.to_string()
                    ));
                }
            }
            if let Some(report) = &review.report {
                show_report(ui, report);
            }
            ui.separator();
            if let Some(candidate) = &review.candidate {
                ui.strong(tr("shotlist-candidate"));
                match controller::decision(review, &candidate.admitted.manifest) {
                    UpdateDecision::Separate => {
                        ui.label(tr("shotlist-separate"));
                    }
                    UpdateDecision::Update(delta) => {
                        ui.label(ct_i18n::tr!(
                            "shotlist-update-summary",
                            added = delta.added.len() as i64,
                            removed = delta.removed.len() as i64,
                            revised = delta.revised.len() as i64,
                            presentation = delta.presentation.len() as i64
                        ));
                        ui.collapsing(tr("shotlist-update-details"), |ui| {
                            ScrollArea::vertical()
                                .id_salt("shotlist_update_details")
                                .max_height(170.0)
                                .show(ui, |ui| {
                                    for id in &delta.added {
                                        literal(ui, &format!("+ {id}"));
                                    }
                                    for id in &delta.removed {
                                        literal(ui, &format!("− {id}"));
                                    }
                                    for change in &delta.revised {
                                        literal(ui, &format!("{change:?}"));
                                    }
                                    for change in &delta.presentation {
                                        literal(ui, &format!("{change:?}"));
                                    }
                                    if delta.canvas_changed {
                                        ui.label(tr("shotlist-canvas-change"));
                                    }
                                });
                        });
                    }
                    _ => {}
                }
                let response = guide::panel::show(ui, &candidate.preview);
                actions.candidate_select = response.select;
                actions.needs_cjk |= response.needs_cjk;
            } else if !review.guides.is_empty() {
                let selected = review.selected.unwrap_or(0);
                let label = guide::display_text(
                    &review.guides[selected].guide.manifest().project_ref,
                    false,
                );
                egui::ComboBox::from_id_salt("shotlist_session_guides")
                    .selected_text(label)
                    .show_choices(ui, |ui| {
                        for (index, active) in review.guides.iter().enumerate() {
                            ui.selectable_value(
                                &mut review.selected,
                                Some(index),
                                guide::display_text(&active.guide.manifest().project_ref, false),
                            );
                        }
                    });
                if ui
                    .add_enabled(!busy, Button::new(tr("shotlist-forget")))
                    .clicked()
                {
                    actions.clear = true;
                }
                if let Some(active) = review.active() {
                    let response = guide::panel::show(ui, &active.guide);
                    actions.select = response.select;
                    actions.needs_cjk |= response.needs_cjk;
                }
            }
        });
    if !window_open || actions.close {
        controller::close(app);
        return;
    }
    if actions.needs_cjk {
        app.fonts.ensure_cjk(ctx, app.settings.effective_language());
    }
    if actions.cancel {
        controller::cancel(app);
    }
    if actions.choose
        && let Some(path) = rfd::FileDialog::new()
            .add_filter("Scene package", &["scenepkg"])
            .pick_file()
    {
        controller::select_path(app, path);
    }
    if actions.analyze {
        controller::analyze(app, ctx);
    }
    if actions.confirm {
        controller::confirm(app, ctx);
    }
    if actions.clear {
        controller::clear(app);
    }
    if let Some(id) = actions.candidate_select
        && let Some(candidate) = &mut app.shotlist.candidate
    {
        candidate.preview.select(&id);
    }
    if let Some(id) = actions.select
        && let Some(index) = app.shotlist.selected
        && let Some(active) = app.shotlist.guides.get_mut(index)
    {
        active.guide.select(&id);
    }
}

fn literal(ui: &mut egui::Ui, value: &str) {
    ui.add(
        Label::new(guide::display_text(value, true))
            .wrap()
            .selectable(true),
    );
}
fn show_report(ui: &mut egui::Ui, report: &Report) {
    ui.collapsing(tr("shotlist-report"), |ui| {
        ScrollArea::vertical()
            .id_salt("shotlist_report")
            .max_height(180.0)
            .show(ui, |ui| {
                ui.label(if report.accepted {
                    tr("shotlist-accepted")
                } else {
                    tr("shotlist-refused")
                });
                for issue in &report.issues {
                    let color = match issue.severity {
                        Severity::Error | Severity::Refusal => ui.visuals().error_fg_color,
                        Severity::Warning => ui.visuals().warn_fg_color,
                        Severity::Info => ui.visuals().text_color(),
                    };
                    ui.colored_label(
                        color,
                        guide::display_text(
                            &format!("{} {}: {}", issue.code, issue.pointer, issue.message),
                            true,
                        ),
                    );
                }
                for group in &report.not_performed {
                    literal(ui, &format!("{} {group}", tr("shotlist-unperformed")));
                }
            });
    });
}
