use super::*;
use crate::proxies::{BatchPhase, Status};
use crate::ui::direction::ShowMirrored as _;

fn phase(app: &EditorApp, phase: &BatchPhase) -> String {
    match phase {
        BatchPhase::Waiting => tr("proxy-batch-waiting"),
        BatchPhase::Working { media } => match app.proxies.status(*media) {
            Status::Cancelling => tr("proxy-cancelling"),
            Status::Running { stream, frames, .. } => ct_i18n::tr!(
                "proxy-batch-working",
                stream = stream as i64,
                frames = frames as i64
            ),
            _ => tr("proxy-working"),
        },
        BatchPhase::Ready {
            streams,
            unsupported,
        } => {
            if *unsupported == 0 {
                ct_i18n::tr!("proxy-batch-ready", count = *streams as i64)
            } else {
                ct_i18n::tr!(
                    "proxy-batch-partial",
                    ready = *streams as i64,
                    original = *unsupported as i64
                )
            }
        }
        BatchPhase::Failed(error) => super::super::media_bin::proxy_failure_message(error),
        BatchPhase::Skipped => tr("proxy-batch-skipped"),
        BatchPhase::NotStarted => tr("proxy-batch-not-started"),
    }
}

pub(super) fn show(ctx: &Context, app: &mut EditorApp) {
    if !app.state.proxy_batch.progress_open {
        return;
    }
    let Some(report) = app.proxies.batch_report() else {
        app.state.proxy_batch.progress_open = false;
        return;
    };
    let mut open = true;
    let mut hide = false;
    let mut cancel = false;
    let mut dismiss = false;
    let mut needs_cjk = false;
    let viewport = ctx.content_rect();
    let width = 560.0_f32.min((viewport.width() - 32.0).max(96.0));
    // Keep the media drawer's launcher clear on first show. These defaults do
    // not override the position or size after the user moves/resizes the window.
    let position = egui::pos2(
        (viewport.right() - width - 16.0).max(viewport.left()),
        (viewport.top() + 72.0).min((viewport.bottom() - 96.0).max(viewport.top())),
    );
    egui::Window::new(tr("proxy-batch-progress"))
        .id(egui::Id::new(("proxy_batch_progress", report.document)))
        .open(&mut open)
        .default_pos(position)
        .default_width(width)
        .resizable(true)
        .show_mirrored(ctx, |ui| {
            ui.label(ct_i18n::tr!(
                "proxy-batch-count",
                items = report.selected_entries as i64,
                sources = report.rows.len() as i64
            ));
            ui.label(ct_i18n::tr!(
                "proxy-profile-current",
                height = report.profile.max_size()[1] as i64
            ));
            ui.label(tr(if app.proxies.batch_active() {
                "proxy-batch-running"
            } else {
                "proxy-batch-finished"
            }));
            if let Some(reason) = &report.stop_reason {
                ui.label(super::super::media_bin::proxy_failure_message(reason));
            }
            egui::ScrollArea::vertical()
                .id_salt("proxy_batch_report_rows")
                .max_height(260.0)
                .show(ui, |ui| {
                    for (index, row) in report.rows.iter().enumerate() {
                        ui.push_id(index, |ui| {
                            ui.group(|ui| {
                                for id in &row.members {
                                    let name = app
                                        .state
                                        .proxy_batch
                                        .names
                                        .iter()
                                        .find(|(member, _)| member == id)
                                        .map(|(_, name)| name.as_str())
                                        .unwrap_or("");
                                    let label = if name.is_empty() {
                                        format!("#{}", id.0)
                                    } else {
                                        format!("{name} · #{}", id.0)
                                    };
                                    let response = ui.label(&label);
                                    if ui.is_rect_visible(response.rect) {
                                        needs_cjk |= app.fonts.needs_cjk_for_text(&label);
                                    }
                                }
                                let path = row.path.display().to_string();
                                let response = ui.add(
                                    egui::Label::new(egui::RichText::new(&path).small()).wrap(),
                                );
                                if ui.is_rect_visible(response.rect) {
                                    needs_cjk |= app.fonts.needs_cjk_for_text(&path);
                                }
                                ui.label(phase(app, &row.phase));
                            });
                        });
                    }
                });
            ui.label(tr("proxy-hint"));
            ui.horizontal(|ui| {
                if app.proxies.batch_active() {
                    cancel = ui.button(tr("proxy-batch-cancel")).clicked();
                } else {
                    dismiss = ui.button(tr("proxy-batch-dismiss")).clicked();
                }
                hide = ui.button(tr("proxy-batch-hide")).clicked();
            });
        });
    if needs_cjk {
        app.fonts.ensure_cjk(ctx, app.settings.effective_language());
    }
    app.state.proxy_batch.progress_open = open && !hide;
    if cancel {
        app.proxies.cancel();
        ctx.request_repaint();
    }
    if dismiss {
        app.proxies.dismiss_batch_report();
        app.state.proxy_batch.progress_open = false;
        app.state.proxy_batch.names.clear();
    }
}
