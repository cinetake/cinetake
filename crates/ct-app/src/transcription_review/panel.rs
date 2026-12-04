use super::*;
use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use egui::{Button, ComboBox, ScrollArea, TextEdit, TextStyle, Ui};

pub fn show(ui: &mut Ui, app: &mut EditorApp) {
    if ui.button(tr("cap-generate")).clicked() {
        open(app);
    }
}

pub(super) fn open(app: &mut EditorApp) {
    app.transcription_review.open = true;
}

pub fn show_window(app: &mut EditorApp, ctx: &Context) {
    transcripts::show_window(app, ctx);
    if !app.transcription_review.open {
        return;
    }
    let mut open = true;
    egui::Window::new(tr("cap-generate-title"))
        .id(egui::Id::new("automatic-caption-generation"))
        .open(&mut open)
        .default_width(500.0)
        .vscroll(true)
        .show(ctx, |ui| {
            crate::ui::direction::content(ui, |ui| contents(ui, app))
        });
    if !open {
        app.transcription_review.download.cancel();
        cancel(app);
        app.transcription_review.open = false;
    }
}

fn contents(ui: &mut Ui, app: &mut EditorApp) {
    let ctx = ui.ctx().clone();
    update(app, &ctx);
    ui.heading(tr("cap-generate-title"));
    if ui.button(tr("transcript-open")).clicked() {
        transcripts::open(app);
    }
    let mut profile = app.transcription_review.profile();
    ComboBox::from_label(tr("cap-generate-profile"))
        .selected_text(profile_label(profile))
        .show_choices(ui, |ui| {
            for candidate in [
                backend::ModelProfile::SmallQ8,
                backend::ModelProfile::LargeV3TurboQ8,
                backend::ModelProfile::TurboWordPoints,
            ] {
                ui.selectable_value(&mut profile, candidate, profile_label(candidate));
            }
        });
    set_profile(app, profile);
    ui.label(ct_i18n::tr!(
        "cap-model-download-file",
        name = profile.model_name(),
        bytes = profile.model_bytes().to_string()
    ));
    ui.label(ct_i18n::tr!(
        "cap-generate-profile-limit",
        seconds = (profile.max_source_span_millis() / 1000).to_string()
    ));
    ui.label(tr("cap-generate-profile-session"));
    if profile == backend::ModelProfile::TurboWordPoints {
        ui.label(tr("cap-generate-word-points-help"));
    }
    ui.label(tr("cap-generate-original-source"));
    if let Some((name, path, stream)) = identity::eligible(app)
        .map(|(_, item, stream, _)| (item.name.clone(), item.path.clone(), stream))
    {
        let response = ui.label(format!(
            "{}: {} · {} {}",
            tr("prop-source"),
            name,
            tr("cap-generate-audio-stream"),
            stream
        ));
        if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(&name) {
            app.fonts
                .ensure_cjk(ui.ctx(), app.settings.effective_language());
        }
        response.on_hover_text(path.display().to_string());
    }
    crate::ui::audio_stream::show(ui, app, "caption-generation");
    ui.label(tr("cap-generate-profile-setup"));
    let (mut model, mut vad) = (
        app.transcription_review.model.clone(),
        app.transcription_review.vad.clone(),
    );
    let mut changed = false;
    for (key, button, selected) in [
        (
            "cap-generate-model",
            "cap-generate-choose-model",
            &mut model,
        ),
        ("cap-generate-vad", "cap-generate-choose-vad", &mut vad),
    ] {
        ui.label(format!(
            "{}: {}",
            tr(key),
            selected
                .as_ref()
                .and_then(|path| path.file_name())
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| tr("cap-generate-not-configured"))
        ));
        if ui.button(tr(button)).clicked()
            && let Some(path) = rfd::FileDialog::new()
                .set_title(tr(button))
                .add_filter("GGML", &["bin"])
                .pick_file()
        {
            *selected = Some(path);
            changed = true;
        }
    }
    if changed {
        app.transcription_review.model_owner = Arc::new(());
        app.transcription_review.invalidate(Phase::Stale);
        app.transcription_review.model = model.clone();
        app.transcription_review.vad = vad.clone();
        app.transcription_review.runtime = None;
        if let (Some(model), Some(vad)) = (model, vad) {
            configure(app, model, vad);
        }
    }
    model_download::show(ui, app);
    let mut language = app.transcription_review.language;
    ComboBox::from_label(tr("cap-generate-language"))
        .selected_text(tr(match language {
            backend::Language::English => "cap-generate-en",
            backend::Language::German => "cap-generate-de",
        }))
        .show_choices(ui, |ui| {
            ui.selectable_value(
                &mut language,
                backend::Language::English,
                tr("cap-generate-en"),
            );
            ui.selectable_value(
                &mut language,
                backend::Language::German,
                tr("cap-generate-de"),
            );
        });
    set_language(app, language);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(can_start(app), Button::new(tr("cap-generate-start")))
            .clicked()
        {
            start(app, &ctx);
        }
        let cancellable =
            app.transcription_review.active.is_some() || app.transcription_review.is_busy();
        if ui
            .add_enabled(cancellable, Button::new(tr("cap-generate-cancel")))
            .clicked()
        {
            cancel(app);
        }
    });
    let phase_key = match app.transcription_review.phase {
        Phase::Idle => None,
        Phase::Preparing => Some("cap-generate-preparing"),
        Phase::Starting => Some("cap-generate-starting"),
        Phase::Recognizing => Some("cap-generate-recognizing"),
        Phase::Ready => Some("cap-generate-review"),
        Phase::Cancelling => Some("cap-generate-cancelling"),
        Phase::Cancelled => Some("cap-generate-cancelled"),
        Phase::Stale => Some("cap-generate-stale"),
        Phase::Failed => Some("cap-generate-failed"),
        Phase::Applied => Some("cap-generate-applied"),
        Phase::SavedTranscript => Some("transcript-saved"),
    };
    if let Some((part, total)) = app.transcription_review.part() {
        ui.label(ct_i18n::tr!(
            "cap-generate-recognizing-part",
            part = (part + 1).to_string(),
            total = total.to_string()
        ));
    } else if let Some(key) = phase_key {
        ui.label(tr(key));
    }
    if let Some(error) = &app.transcription_review.error {
        ui.label(
            if error == "cap-generate-source-limit"
                && app.transcription_review.profile()
                    == super::backend::ModelProfile::LargeV3TurboQ8
            {
                tr("cap-generate-profile-limit-long")
            } else if error == "cap-generate-source-limit" {
                ct_i18n::tr!(
                    "cap-generate-profile-limit",
                    seconds = (app.transcription_review.profile().max_source_span_millis() / 1000)
                        .to_string()
                )
            } else if error == "cap-generate-model-mismatch" {
                tr("cap-generate-profile-mismatch")
            } else if error.starts_with("cap-generate-") || error.starts_with("transcript-") {
                tr(error)
            } else {
                error.clone()
            },
        );
    }

    let mut needs_cjk = false;
    let row_height = ui
        .spacing()
        .interact_size
        .y
        .max(ui.text_style_height(&TextStyle::Button) + 2.0 * ui.spacing().button_padding.y);
    let owner = (app.doc.instance_id(), app.transcription_review.serial);
    if let Some(draft) = &mut app.transcription_review.draft {
        if draft.rows.is_empty() {
            ui.label(tr("cap-generate-empty"));
        }
        // A checked request serial avoids pointer-address reuse in retained egui IDs.
        ScrollArea::vertical()
            .id_salt(("generated_caption_review", owner))
            .max_height(150.0)
            .show_rows(ui, row_height, draft.rows.len(), |ui, indices| {
                for index in indices {
                    let row = &mut draft.rows[index];
                    let line = row.cue.text.lines().next().unwrap_or_default();
                    let label = format!(
                        "{} – {} · {}",
                        row.cue.start.clock(),
                        row.cue.end.clock(),
                        line
                    );
                    ui.scope_builder(
                        egui::UiBuilder::new().id(egui::Id::new((
                            "generated_caption_row",
                            owner,
                            index,
                        ))),
                        |ui| {
                            ui.horizontal(|ui| {
                                let include = ui.checkbox(&mut row.included, "");
                                crate::ui::widgets::accessible_name(
                                    &include,
                                    &format!("{} {}", tr("cap-generate-include"), index + 1),
                                );
                                let response = ui.add_sized(
                                    [ui.available_width(), row_height],
                                    Button::selectable(draft.selected == Some(index), label)
                                        .truncate(),
                                );
                                if ui.is_rect_visible(response.rect) {
                                    needs_cjk |= app.fonts.needs_cjk_for_text(line);
                                }
                                if response.clicked() {
                                    draft.selected = Some(index);
                                }
                            });
                        },
                    );
                }
            });
        if let Some(index) = draft.selected
            && let Some(row) = draft.rows.get_mut(index)
        {
            let response = ui.add(
                TextEdit::multiline(&mut row.cue.text)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            crate::ui::widgets::accessible_name(&response, &tr("cap-generate-edit-text"));
            if ui.is_rect_visible(response.rect) {
                needs_cjk |= app.fonts.needs_cjk_for_text(&row.cue.text);
            }
        }
    }
    if needs_cjk {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
    if ui
        .add_enabled(can_apply(app), Button::new(tr("cap-generate-apply")))
        .clicked()
    {
        apply(app, &ctx);
    }
    if let Some(analysis) = app
        .transcription_review
        .draft
        .as_ref()
        .and_then(|d| d.accepted.analysis.as_ref())
        && let Ok(range) = analysis.timing.coverage()
    {
        ui.label(ct_i18n::tr!(
            "transcript-incoming-coverage",
            start = range.start.clock(),
            end = range.end.clock()
        ));
    }
    ui.label(tr("transcript-save-all"));
    if ui
        .add_enabled(
            transcripts::can_save(app),
            Button::new(tr("transcript-save")),
        )
        .clicked()
    {
        transcripts::save_reviewed(app, &ctx);
    }
    if let Some(confirm) = &app.transcription_review.replace_transcript {
        ui.heading(tr("transcript-replace-title"));
        ui.label(tr("transcript-replace-note"));
        if let Ok(range) = confirm.existing.analysis.timing.coverage() {
            ui.label(ct_i18n::tr!(
                "transcript-coverage",
                start = range.start.clock(),
                end = range.end.clock()
            ));
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("transcript-replace-confirm")).clicked() {
                transcripts::confirm_save(app, &ctx);
            }
            if ui.button(tr("cap-generate-cancel")).clicked() {
                app.transcription_review.replace_transcript = None;
            }
        });
    }
    ui.separator();
}

fn profile_label(profile: backend::ModelProfile) -> String {
    tr(match profile {
        backend::ModelProfile::SmallQ8 => "cap-generate-profile-small",
        backend::ModelProfile::LargeV3TurboQ8 => "cap-generate-profile-turbo",
        backend::ModelProfile::TurboWordPoints => "cap-generate-profile-words",
    })
}
