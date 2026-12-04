use super::{
    controller,
    manifest::{ProvenanceStatus, ReviewState},
};
use crate::EditorApp;
use crate::ui::direction::ShowMirrored as _;
use ct_i18n::tr;
use egui::{Button, Id, ScrollArea};

#[derive(Default)]
struct Actions {
    close: bool,
    cancel: bool,
    prepare: bool,
    publish: bool,
    preview: bool,
    sound: bool,
}

pub fn show_window(app: &mut EditorApp, ctx: &egui::Context) {
    if !app.scene_package.open {
        return;
    }
    let mut actions = Actions::default();
    let valid = app.scene_package.status != "scene-package-stale";
    let review = &mut app.scene_package;
    let busy = review.is_busy();
    let id = Id::new("scene_package_review");
    // Keep the control row stationary as worker status and outgoing preview grow.
    let area =
        egui::Modal::default_area(id).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 24.0));
    let response = egui::Modal::new(id).area(area).show_mirrored(ctx, |ui| {
        ui.set_width(660.0_f32.min((ctx.content_rect().width() - 44.0).max(260.0)));
        ui.heading(tr("scene-package-title"));
        ui.label(tr("scene-package-private"));
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !busy && valid && review.form.store.is_some(),
                    Button::new(tr("scene-package-prepare")),
                )
                .clicked()
            {
                actions.prepare = true;
            }
            if ui
                .add_enabled(busy, Button::new(tr("dialog-cancel")))
                .clicked()
            {
                actions.cancel = true;
            }
            if ui
                .add_enabled(
                    !busy && valid && review.ready.is_some(),
                    Button::new(tr("scene-package-preview")),
                )
                .clicked()
            {
                actions.preview = true;
            }
            if ui
                .add_enabled(
                    !busy
                        && valid
                        && review.ready.is_some()
                        && review.form.reviewed
                        && review.ready.as_ref().is_some_and(|ready| {
                            !super::publication::needs_confirmer(ready)
                                || !review.form.assertion_name.trim().is_empty()
                        })
                        && review.form.destination.is_some()
                        && review.published.is_none(),
                    Button::new(tr("scene-package-publish")),
                )
                .clicked()
            {
                actions.publish = true;
            }
            if ui.button(tr("batch-close")).clicked() {
                actions.close = true;
            }
        });
        if let Some(preview) = &mut review.preview {
            ui.add_enabled_ui(!busy && valid, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            !preview.busy() && !preview.is_playing(),
                            Button::new(tr("scene-package-play")),
                        )
                        .clicked()
                    {
                        preview.play();
                    }
                    if ui.button(tr("scene-package-pause")).clicked() {
                        preview.pause();
                    }
                    if ui
                        .add_enabled(
                            !preview.busy() && preview.has_audio(),
                            Button::new(tr(if preview.sound_enabled() {
                                "scene-package-silent"
                            } else {
                                "scene-package-sound"
                            })),
                        )
                        .clicked()
                    {
                        actions.sound = true;
                    }
                });
            });
        }
        ui.label(tr(review.status));
        if busy {
            ui.spinner();
        }
        if let Some(error) = &review.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if let Some(path) = &review.published {
            ui.label(path.display().to_string());
        }
        let height =
            (ctx.content_rect().bottom() - ui.next_widget_position().y - 45.0).clamp(120.0, 680.0);
        ScrollArea::vertical()
            .id_salt("scene_package_contents")
            // A floating Area remembers its earlier content height. Reserve
            // the viewport budget so Ready/preview controls have a real hit
            // region when an initially short preparing form grows.
            .auto_shrink([false, false])
            .min_scrolled_height(height)
            .max_height(height)
            .show(ui, |ui| {
                ui.add_enabled_ui(!busy && valid, |ui| {
                    ui.group(|ui| {
                        ui.strong(tr("scene-package-render"));
                        ui.label(tr("scene-package-store-note"));
                        if ui
                            .add_enabled(
                                review.ready.is_none(),
                                Button::new(tr("scene-package-store")),
                            )
                            .clicked()
                            && let Some(path) = rfd::FileDialog::new()
                                .set_title(tr("scene-package-store"))
                                .pick_folder()
                        {
                            review.form.store = Some(path);
                        }
                        if let Some(path) = &review.form.store {
                            ui.label(path.display().to_string());
                        }
                        ui.add_enabled_ui(review.ready.is_none(), |ui| {
                            ui.checkbox(
                                &mut review.form.initialize,
                                tr("scene-package-initialize"),
                            );
                            ui.checkbox(&mut review.form.marked_range, tr("scene-package-marked"));
                        });
                        ui.label(tr("scene-package-codec"));
                    });
                    if let Some(ready) = &review.ready {
                        ui.group(|ui| {
                            ui.strong(tr("scene-package-outgoing"));
                            ui.label(format!(
                                "{} × {} · {:.3} s · {} bytes",
                                ready.artifact.metadata().width,
                                ready.artifact.metadata().height,
                                ready.presentation.end.as_seconds(),
                                ready.artifact.bytes()
                            ));
                            ui.monospace(
                                ready
                                    .artifact
                                    .sha256()
                                    .iter()
                                    .map(|b| format!("{b:02x}"))
                                    .collect::<String>(),
                            );
                            ui.label(tr("scene-package-inventory"));
                            for chapter in ready.chapters() {
                                ui.label(format!(
                                    "{:.3} s — {}",
                                    chapter.start.as_seconds(),
                                    chapter.title
                                ));
                            }
                        });
                    }
                    if let Some(preview) = &mut review.preview {
                        ui.group(|ui| {
                            let size = egui::vec2(ui.available_width().min(580.0), 260.0);
                            preview.request_size(size.x as u32, size.y as u32);
                            if let Some(texture) = preview.texture() {
                                ui.add(
                                    egui::Image::from_texture(texture)
                                        .fit_to_exact_size(size)
                                        .maintain_aspect_ratio(true),
                                );
                            } else {
                                ui.allocate_space(size);
                            }
                            let mut seconds = preview.position().as_seconds();
                            if ui
                                .add(
                                    egui::Slider::new(
                                        &mut seconds,
                                        0.0..=preview.duration().as_seconds(),
                                    )
                                    .text(tr("scene-package-position")),
                                )
                                .changed()
                            {
                                preview.seek(ct_model::Time::from_seconds(seconds));
                            }
                            if let Some(error) = preview.error() {
                                let message = match error {
                                    super::preview::PreviewError::Output(message)
                                    | super::preview::PreviewError::Decode(message) => {
                                        message.clone()
                                    }
                                    _ => tr("scene-package-failed"),
                                };
                                ui.colored_label(ui.visuals().error_fg_color, message);
                            }
                        });
                    }
                    ui.separator();
                    ui.label(tr("scene-package-destination"));
                    if ui.button(tr("scene-package-choose-output")).clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .set_title(tr("scene-package-choose-output"))
                            .add_filter("Scene Package", &["scenepkg"])
                            .set_file_name("recording.scenepkg")
                            .save_file()
                    {
                        review.form.destination = Some(path);
                    }
                    if let Some(path) = &review.form.destination {
                        ui.label(path.display().to_string());
                    }
                    text(ui, "scene-package-name", &mut review.form.title);
                    text(ui, "scene-package-language", &mut review.form.language);
                    ui.collapsing(tr("scene-package-rights"), |ui| {
                        ui.label(tr("scene-package-rights-note"));
                        ui.checkbox(
                            &mut review.form.rights.redistributable,
                            tr("scene-package-redistributable"),
                        );
                        text(ui, "scene-package-license", &mut review.form.rights.license);
                        text(ui, "scene-package-source", &mut review.form.rights.source);
                        let mut attribution =
                            review.form.rights.attribution.clone().unwrap_or_default();
                        text(ui, "scene-package-attribution", &mut attribution);
                        review.form.rights.attribution =
                            (!attribution.is_empty()).then_some(attribution);
                        ui.checkbox(
                            &mut review.form.rights.license_attached,
                            tr("scene-package-license-attach"),
                        );
                        if review.form.rights.license_attached {
                            ui.label(tr("scene-package-license-text"));
                            ui.add(
                                egui::TextEdit::multiline(&mut review.form.license_text)
                                    .char_limit(super::archive::MAX_LICENSE_BYTES)
                                    .desired_rows(5)
                                    .desired_width(f32::INFINITY),
                            );
                        }
                    });
                    ui.collapsing(tr("scene-package-declarations"), |ui| {
                        ui.label(tr("scene-package-provenance-note"));
                        if let Some(ready) = &review.ready
                            && super::publication::needs_confirmer(ready)
                        {
                            if !ready.presentation.synthetic_reasons.is_empty() {
                                ui.label(ct_i18n::tr!(
                                    "export-marking-found",
                                    reasons = ready.presentation.synthetic_reasons.join(", ")
                                ));
                            }
                        } else {
                            let p = &mut review.form.provenance.status;
                            ui.radio_value(
                                p,
                                ProvenanceStatus::Unknown,
                                tr("scene-package-unknown"),
                            );
                            ui.radio_value(
                                p,
                                ProvenanceStatus::DeclaredNonSynthetic,
                                tr("scene-package-nonsynthetic"),
                            );
                            ui.radio_value(
                                p,
                                ProvenanceStatus::Synthetic,
                                tr("scene-package-synthetic"),
                            );
                            if *p != ProvenanceStatus::Unknown {
                                text(
                                    ui,
                                    "scene-package-declarer",
                                    &mut review.form.assertion_name,
                                );
                            }
                            if *p == ProvenanceStatus::Synthetic {
                                text(
                                    ui,
                                    "scene-package-reason",
                                    &mut review.form.synthetic_reason,
                                );
                            }
                        }
                        review_state(
                            ui,
                            "scene-package-deepfake",
                            &mut review.form.disclosure.deepfake,
                        );
                        review_state(
                            ui,
                            "scene-package-genai",
                            &mut review.form.disclosure.youtube_gen_ai,
                        );
                        if review.form.disclosure.deepfake != ReviewState::Unreviewed
                            || review.form.disclosure.youtube_gen_ai != ReviewState::Unreviewed
                        {
                            text(ui, "scene-package-reviewer", &mut review.form.reviewer_name);
                        }
                    });
                    // Outside the folded declarations: the confirmation gates Confirm.
                    if review
                        .ready
                        .as_ref()
                        .is_some_and(super::publication::needs_confirmer)
                    {
                        text(
                            ui,
                            "scene-package-confirmer",
                            &mut review.form.assertion_name,
                        );
                        if review.form.assertion_name.trim().is_empty() {
                            ui.label(tr("scene-package-confirmer-required"));
                        }
                    }
                    if review.ready.is_some() {
                        ui.checkbox(&mut review.form.reviewed, tr("scene-package-reviewed"));
                    }
                });
            });
    });
    // Outside clicks do not abandon a long preparation or a confirmed publication.
    // Explicit Close and Escape retain the same cancellation/retirement path.
    if response.should_close() && !response.backdrop_response.clicked() {
        actions.close = true;
    }
    if actions.close {
        controller::close(app);
        return;
    }
    if actions.cancel {
        app.scene_package.cancel();
    }
    if actions.prepare {
        controller::start(app, ctx);
    }
    if actions.publish {
        controller::publish(app, ctx);
    }
    if actions.preview
        && let Some(ready) = &app.scene_package.ready
    {
        app.player.pause();
        if let Some(p) = &mut app.preview {
            p.player_mut().pause();
        }
        match ready.artifact.preview_lease() {
            Ok(custody) => {
                app.scene_package.preview = Some(super::preview::Preview::open_retained(
                    ready.artifact.path().to_owned(),
                    ready.info.clone(),
                    ctx,
                    custody,
                ))
            }
            Err(error) => app.scene_package.error = Some(error.to_string()),
        }
    }
    if actions.sound {
        app.player.pause();
        if let Some(p) = &mut app.preview {
            p.player_mut().pause();
        }
        if let Some(preview) = &mut app.scene_package.preview {
            if preview.sound_enabled() {
                preview.disable_sound();
            } else {
                preview.enable_sound(ctx);
            }
        }
    }
}

fn text(ui: &mut egui::Ui, key: &str, value: &mut String) {
    ui.label(tr(key));
    let response = ui.add(
        egui::TextEdit::singleline(value)
            .char_limit(4096)
            .desired_width(f32::INFINITY),
    );
    crate::ui::widgets::accessible_name(&response, &tr(key));
}
fn review_state(ui: &mut egui::Ui, key: &str, state: &mut ReviewState) {
    ui.label(tr(key));
    ui.horizontal_wrapped(|ui| {
        ui.radio_value(
            state,
            ReviewState::Unreviewed,
            tr("scene-package-unreviewed"),
        );
        ui.radio_value(state, ReviewState::Yes, tr("scene-package-yes"));
        ui.radio_value(state, ReviewState::No, tr("scene-package-no"));
    });
}
