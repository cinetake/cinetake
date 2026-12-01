use super::*;
use ct_i18n::tr;
use egui::{Button, ProgressBar, Ui};

pub(crate) fn show(ui: &mut Ui, app: &mut EditorApp) {
    let review = &mut app.transcription_review;
    let profile = review.profile();
    let small = profile == backend::ModelProfile::SmallQ8;
    let owner = Arc::clone(&review.model_owner);
    let repaint = Arc::clone(&review.repaint);
    let setup = &mut review.download;
    ui.label(tr("cap-generate-profile-small-download"));
    if ui
        .add_enabled(small, Button::new(tr("cap-model-download-open")))
        .clicked()
    {
        setup.shown = true;
    }
    if !setup.shown {
        return;
    }
    ui.group(|ui| {
        ui.strong(tr("cap-model-download-title"));
        ui.label(tr("cap-model-download-review"));
        ui.hyperlink_to("ggerganov / whisper.cpp", "https://huggingface.co/ggerganov/whisper.cpp/blob/5359861c739e955e79d9a303bcbc70fb988958b1/README.md");
        ui.hyperlink_to("ggml-org / whisper-vad", "https://huggingface.co/ggml-org/whisper-vad/blob/9ffd54a1e1ee413ddf265af9913beaf518d1639b/README.md");
        for pin in &setup.plan.pins {
            ui.label(ct_i18n::tr!("cap-model-download-file", name = pin.name, bytes = pin.bytes.to_string()));
        }
        ui.label(tr("cap-model-download-destination-note"));
        if ui.add_enabled(small && !setup.busy(), Button::new(tr("cap-model-download-choose"))).clicked() {
            #[cfg(test)]
            let chosen = if let Some(picker) = &mut setup.picker { picker() } else { pick() };
            #[cfg(not(test))]
            let chosen = pick();
            if let Some(parent) = chosen { setup.parent = Some(parent); }
        }
        if let Some(parent) = &setup.parent {
            ui.label(ct_i18n::tr!("cap-model-download-destination", path = parent.join(DIRECTORY).display().to_string()));
        }
        #[cfg(not(windows))]
        ui.label(tr("cap-model-download-windows"));
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(cfg!(windows) && small && !setup.busy() && setup.parent.is_some(), Button::new(tr("cap-model-download-start"))).clicked() {
                setup.start(profile, Arc::clone(&owner), Arc::clone(&repaint));
            }
            if ui.add_enabled(setup.busy(), Button::new(tr("cap-model-download-cancel"))).clicked() { setup.cancel(); }
            if ui.button(tr("cap-model-download-close")).clicked() {
                setup.cancel();
                setup.shown = false;
            }
        });
        if setup.busy() {
            let total: u64 = setup.plan.pins.iter().map(|pin| pin.bytes).sum();
            let done = setup.progress.load(Ordering::Relaxed);
            ui.add(ProgressBar::new(done as f32 / total.max(1) as f32).show_percentage());
            ui.label(ct_i18n::tr!("cap-model-download-progress", done = done.to_string(), total = total.to_string()));
        }
        if let Some(key) = match setup.status {
            Status::Idle | Status::Downloading => None,
            Status::Cancelling => Some("cap-model-download-cancelling"),
            Status::Cancelled => Some("cap-model-download-cancelled"),
            Status::Saved => Some("cap-model-download-saved"),
            Status::Selected => Some("cap-model-download-selected"),
            Status::Failed => Some("cap-model-download-failed"),
        } { ui.label(tr(key)); }
        if let Some(path) = &setup.saved {
            ui.label(ct_i18n::tr!("cap-model-download-destination", path = path.display().to_string()));
        }
        if let Some(error) = &setup.error {
            let message = if error.starts_with("cap-model-download-") { tr(error) } else { error.clone() };
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
        // Keep the actions above long URLs/hashes so progress/status changes do
        // not push Cancel or Close out of the review's visible control area.
        for pin in &setup.plan.pins {
            ui.add(egui::Label::new(&pin.url).wrap());
            ui.label(ct_i18n::tr!("cap-model-download-hash", hash = pin.sha.as_str()));
        }
    });
}

fn pick() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(tr("cap-model-download-choose"))
        .pick_folder()
}
