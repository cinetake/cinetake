use super::*;
use ct_i18n::tr;
use ct_model::ClipSource;
use egui::{Button, Ui};

pub fn show_window(app: &mut EditorApp, ctx: &Context) {
    if !app.alignment_review.open {
        return;
    }
    let mut open = true;
    egui::Window::new(tr("align-audio"))
        .id(egui::Id::new("audio-alignment-review"))
        .open(&mut open)
        .default_width(480.0)
        .vscroll(true)
        .show(ctx, |ui| {
            crate::ui::direction::content(ui, |ui| contents(ui, app))
        });
    if !open {
        cancel(app);
        app.alignment_review.open = false;
    }
}

fn contents(ui: &mut Ui, app: &mut EditorApp) {
    let ctx = ui.ctx().clone();
    let batch = app.state.selection.len() > 2;
    if batch {
        ui.label(ct_i18n::tr!(
            "align-audio-batch-help",
            max = identity::MAX_TARGETS as i64
        ));
    } else {
        ui.label(tr("align-audio-help"));
    }
    // Keep this review bounded even when a large timeline selection is passed
    // in. The controller update retires stale work; the window can still close.
    if app.state.selection.len() > identity::MAX_TARGETS + 1 {
        return;
    }
    let selected = app
        .state
        .selection
        .iter()
        .filter_map(|id| {
            let at = app.project().timeline.find(*id)?;
            let clip = &app.project().timeline.tracks[at.track].clips[at.index];
            let ClipSource::Media {
                media,
                audio_stream: Some(stream),
                ..
            } = clip.source
            else {
                return None;
            };
            let item = app.project().media(media)?;
            let audio = item.info.audio.iter().find(|audio| audio.index == stream)?;
            let technical = ct_i18n::tr!(
                "prop-audio-stream-option",
                index = audio.index.to_string(),
                channels = audio.channels.to_string(),
                rate = audio.sample_rate.to_string()
            );
            let binding = match audio
                .title
                .as_deref()
                .filter(|title| !title.trim().is_empty())
            {
                Some(title) => format!("{title} · {technical}"),
                None => technical,
            };
            let track = ct_i18n::tr!("timeline-track", index = (at.track + 1) as i64);
            let name = format!(
                "{} · {track} · {}",
                clip.name.as_deref().unwrap_or(&item.name),
                clip.start.clock()
            );
            Some((*id, name, binding))
        })
        .collect::<Vec<_>>();
    let mut reference = app.alignment_review.reference_choice;
    let mut targets = app.alignment_review.target_choices.clone();
    for (id, name, binding) in &selected {
        let label = format!("{name}\n{binding}");
        let response = ui.label(&label);
        if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(&label) {
            app.fonts
                .ensure_cjk(ui.ctx(), app.settings.effective_language());
        }
        ui.horizontal_wrapped(|ui| {
            let a = ui.selectable_label(reference == Some(*id), tr("align-audio-reference"));
            crate::ui::widgets::accessible_name(
                &a,
                &format!("{}: {name}", tr("align-audio-reference")),
            );
            if a.clicked() {
                reference = Some(*id);
                targets.retain(|target| target != id);
            }
            let chosen = targets.contains(id);
            // A selected target remains removable at the bound. The two-clip
            // route retains radio behavior and its existing accessible labels.
            let can_choose = !batch || chosen || targets.len() < identity::MAX_TARGETS;
            let b = ui.add_enabled(
                can_choose,
                egui::Button::selectable(chosen, tr("align-audio-target")),
            );
            crate::ui::widgets::accessible_name(
                &b,
                &format!("{}: {name}", tr("align-audio-target")),
            );
            if b.clicked() {
                if batch && chosen {
                    targets.retain(|target| target != id);
                } else {
                    if !batch {
                        targets.clear();
                    }
                    targets.push(*id);
                    if reference == Some(*id) {
                        reference = None;
                    }
                }
            }
        });
    }
    if reference != app.alignment_review.reference_choice
        || targets != app.alignment_review.target_choices
    {
        let review = &mut app.alignment_review;
        review.invalidate(Phase::Idle);
        review.reference_choice = reference;
        review.target_choices = targets;
        review.confirmed = false;
    }
    let mut confirmed = app.alignment_review.confirmed;
    ui.checkbox(&mut confirmed, tr("align-audio-confirm-streams"));
    if confirmed != app.alignment_review.confirmed {
        app.alignment_review.invalidate(Phase::Idle);
        app.alignment_review.confirmed = confirmed;
    }
    ui.horizontal_wrapped(|ui| {
        for cmd in [commands::Command::Analyze, commands::Command::Cancel] {
            if ui
                .add_enabled(cmd.enabled(app), Button::new(cmd.label()))
                .clicked()
            {
                cmd.execute(app, &ctx);
            }
        }
    });
    let key = match app.alignment_review.phase() {
        Phase::Idle => "align-audio-idle",
        Phase::Analyzing => "align-audio-analyzing",
        Phase::Cancelling => "align-audio-cancelling",
        Phase::Cancelled => "align-audio-cancelled",
        Phase::Stale => "align-audio-stale",
        Phase::Failed => "align-audio-failed",
        Phase::Ready => "align-audio-ready",
        Phase::Applied => "align-audio-applied",
    };
    ui.label(tr(key));
    let mut audition_target = None;
    if let Some(draft) = &app.alignment_review.draft {
        for (index, ((delta, report), window)) in draft
            .plan
            .deltas
            .iter()
            .zip(&draft.reports)
            .zip(&draft.windows)
            .enumerate()
        {
            if batch {
                let target = app.alignment_review.target_choices.get(index);
                let name = selected
                    .iter()
                    .find(|(id, _, _)| Some(id) == target)
                    .map(|(_, name, _)| name.clone())
                    .unwrap_or_else(|| tr("align-audio-target"));
                let label = ct_i18n::tr!(
                    "align-audio-audition-target",
                    index = (index + 1) as i64,
                    name = name
                );
                let response = ui.selectable_label(draft.audition_target == index, &label);
                if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(&label) {
                    app.fonts
                        .ensure_cjk(ui.ctx(), app.settings.effective_language());
                }
                if response.clicked() && draft.audition_target != index {
                    audition_target = Some(index);
                }
            }
            report_values(ui, *delta, report);
            if batch {
                ui.label(format!("{} – {}", window.start.clock(), window.end.clock()));
                ui.separator();
            }
        }
        ui.label(tr("align-audio-audition-help"));
        if batch {
            ui.label(tr("align-audio-batch-audition-help"));
        }
    }
    if let Some(index) = audition_target {
        // Release the immutable draft borrow before retiring its prior output.
        // This changes only the review window, never the project or selection.
        let review = &mut app.alignment_review;
        review.stop_audio();
        if let Some(draft) = &mut review.draft {
            draft.audition_target = index;
        }
    }
    ui.horizontal_wrapped(|ui| {
        for cmd in [
            commands::Command::Original,
            commands::Command::Aligned,
            commands::Command::Stop,
            commands::Command::Apply,
        ] {
            if ui
                .add_enabled(cmd.enabled(app), Button::new(cmd.label()))
                .clicked()
            {
                cmd.execute(app, &ctx);
            }
        }
    });
    if let Some(window) = app.alignment_review.audition_window() {
        ui.label(format!("{} – {}", window.start.clock(), window.end.clock()));
    }
    if let Some(error) = &app.alignment_review.error {
        ui.label(tr("align-audio-failed"));
        ui.collapsing(tr("align-audio-details"), |ui| {
            ui.label(error);
        });
    }
}

fn report_values(ui: &mut Ui, delta: Time, report: &worker::Report) {
    ui.label(format!(
        "{}: {:+.6} s",
        tr("align-audio-offset"),
        delta.ticks() as f64 / 705_600_000.0
    ));
    ui.label(format!(
        "{}: {:.3} · {}: {:.3}",
        tr("align-audio-similarity"),
        report.estimate.similarity,
        tr("align-audio-margin"),
        report.estimate.margin
    ));
    ui.label(format!(
        "{}: {:.3} s",
        tr("align-audio-overlap"),
        (report.estimate.reference_overlap_end - report.estimate.reference_overlap_start) as f64
            / 16_000.0
    ));
}
