use super::*;
use ct_i18n::tr;
use egui::{Button, Context, ProgressBar, Ui};

pub(crate) fn show_window(app: &mut EditorApp, ctx: &Context) {
    if !app.state.background_model.open {
        return;
    }
    let mut open = true;
    egui::Window::new(tr("bgr-model-title"))
        .id(egui::Id::new("background-removal-model"))
        .open(&mut open)
        .default_width(520.0)
        .vscroll(true)
        .show(ctx, |ui| contents(ui, app));
    if !open {
        let state = &mut app.state.background_model;
        state.cancel();
        state.open = false;
    }
}

/// A failure key of the shared download (`cap-model-download-*`) in this setup's
/// words, or the text of any other failure.
fn failure_message(error: &str) -> String {
    match error.strip_prefix("cap-model-download-") {
        Some(suffix) => tr(&format!("bgr-model-{suffix}")),
        None if error.starts_with("bgr-model-") => tr(error),
        None => error.to_owned(),
    }
}

fn contents(ui: &mut Ui, app: &mut EditorApp) {
    let repaint = repaint_for(ui.ctx());
    ui.label(tr("bgr-model-review"));
    ui.horizontal_wrapped(|ui| {
        ui.hyperlink_to("PeterL1n / RobustVideoMatting", PUBLISHER_URL);
        ui.hyperlink_to(tr("bgr-model-license"), LICENSE_URL);
    });
    let pin = app.state.background_model.pin.clone();
    ui.label(ct_i18n::tr!(
        "bgr-model-file",
        name = pin.name,
        bytes = pin.bytes.to_string()
    ));
    ui.separator();

    // The model the settings name, and what its last check found.
    match app.settings.background_removal_model.clone() {
        None => {
            ui.label(tr("bgr-model-none"));
        }
        Some(path) => {
            let state = &app.state.background_model;
            let shown = path.display().to_string();
            match &state.saved {
                Saved::Ready => ui.label(ct_i18n::tr!("bgr-model-ready", path = shown.as_str())),
                Saved::Unchecked | Saved::Checking => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(ct_i18n::tr!("bgr-model-checking", path = shown.as_str()))
                    })
                    .inner
                }
                Saved::Invalid(mismatch) => ui.colored_label(
                    ui.visuals().error_fg_color,
                    ct_i18n::tr!(
                        "bgr-model-invalid",
                        path = shown.as_str(),
                        reason = mismatch.message()
                    ),
                ),
            };
            let idle = !state.busy() && !state.checking();
            if ui
                .add_enabled(idle, Button::new(tr("bgr-model-forget")))
                .clicked()
            {
                select(app, None);
            }
        }
    }
    ui.separator();

    // Select an existing copy.
    let idle = {
        let state = &app.state.background_model;
        !state.busy() && !state.checking()
    };
    if ui
        .add_enabled(idle, Button::new(tr("bgr-model-select-existing")))
        .clicked()
    {
        #[cfg(test)]
        let chosen = match &mut app.state.background_model.file_picker {
            Some(picker) => picker(),
            None => pick_file(),
        };
        #[cfg(not(test))]
        let chosen = pick_file();
        if let Some(path) = chosen {
            app.state
                .background_model
                .check(path, true, Arc::clone(&repaint));
        }
    }
    ui.separator();

    // Download the pinned file into a new folder.
    let state = &mut app.state.background_model;
    ui.label(tr("bgr-model-destination-note"));
    if ui
        .add_enabled(!state.busy(), Button::new(tr("bgr-model-choose-folder")))
        .clicked()
    {
        #[cfg(test)]
        let chosen = match &mut state.folder_picker {
            Some(picker) => picker(),
            None => pick_folder(),
        };
        #[cfg(not(test))]
        let chosen = pick_folder();
        if let Some(parent) = chosen {
            state.parent = Some(parent);
        }
    }
    if let Some(parent) = &state.parent {
        ui.label(ct_i18n::tr!(
            "bgr-model-destination",
            path = parent.join(DIRECTORY).display().to_string()
        ));
    }
    #[cfg(not(windows))]
    ui.label(tr("bgr-model-windows"));
    ui.horizontal_wrapped(|ui| {
        let ready = cfg!(windows) && !state.busy() && !state.checking() && state.parent.is_some();
        if ui
            .add_enabled(ready, Button::new(tr("bgr-model-start")))
            .clicked()
        {
            state.start(Arc::clone(&repaint));
        }
        if ui
            .add_enabled(state.busy(), Button::new(tr("bgr-model-cancel")))
            .clicked()
        {
            state.cancel();
        }
    });
    if state.busy() {
        let done = state.progress.load(Ordering::Relaxed);
        ui.add(ProgressBar::new(done as f32 / state.pin.bytes.max(1) as f32).show_percentage());
        ui.label(ct_i18n::tr!(
            "bgr-model-progress",
            done = done.to_string(),
            total = state.pin.bytes.to_string()
        ));
    }
    match &state.status {
        Status::Idle | Status::Downloading => {}
        Status::Cancelling => {
            ui.label(tr("bgr-model-cancelling"));
        }
        Status::Cancelled => {
            ui.label(tr("bgr-model-cancelled"));
        }
        Status::Saved(path) => {
            ui.label(ct_i18n::tr!(
                "bgr-model-saved",
                path = path.display().to_string()
            ));
        }
        Status::Selected(path) => {
            ui.label(ct_i18n::tr!(
                "bgr-model-selected",
                path = path.display().to_string()
            ));
        }
        Status::Failed(error) => {
            ui.colored_label(ui.visuals().error_fg_color, failure_message(error));
        }
    }
    // Keep the actions above the long address and hash.
    ui.add(egui::Label::new(&state.pin.url).wrap());
    ui.label(ct_i18n::tr!(
        "bgr-model-hash",
        hash = state.pin.sha.as_str()
    ));
}

fn pick_folder() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(tr("bgr-model-choose-folder"))
        .pick_folder()
}

fn pick_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(tr("bgr-model-select-existing"))
        .add_filter("ONNX", &["onnx"])
        .pick_file()
}
