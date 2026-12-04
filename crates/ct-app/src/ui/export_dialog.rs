//! Export dialog and the background export run with progress.

use crate::ui::direction::GridExt as _;
use crate::ui::direction::ShowMirrored as _;
use crate::ui::widgets::ComboBoxExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::export_delivery::{self, Delivery, Progress};
use crossbeam_channel::Receiver;
use ct_i18n::tr;
use ct_model::FrameRate;
use egui::{Context, Grid, Id, Modal, ProgressBar, RichText};

use crate::app::EditorApp;
use crate::export_presets::{ExportOptions, Format, Quality, output_size, validate_destination};
use crate::theme::{Palette, brand};

mod delivery;
pub(crate) use delivery::{progress as delivery_progress, row as delivery_row};
mod frame;
pub(crate) use frame::{start_frame, write_frame_png};
mod options;
pub(crate) use options::html_rows;
pub use options::preset_rows;

const SHORT_SIDES: [Option<u32>; 6] = [
    None,
    Some(2160),
    Some(1440),
    Some(1080),
    Some(720),
    Some(480),
];
pub struct ExportDialog {
    pub options: ExportOptions,
    pub delivery: Delivery,
    pub path: PathBuf,
    use_selection: bool,
    /// Effect files (color tables, the watermark) that cannot be found: the export
    /// leaves their effects out.
    missing_effects: usize,
    /// The marking of the export as it was last asked for, and what it was asked
    /// for: finding it walks the range frame by frame, so not on every repaint.
    marking: Option<(MarkingKey, crate::export_marking::Outlook)>,
}

/// What the marking of an export depends on: the project as it is, the range, the
/// frame rate, whether there are pictures and sound, the container and the switch.
type MarkingKey = (
    u64,
    (ct_model::Time, ct_model::Time),
    ct_model::FrameRate,
    (bool, bool),
    ct_media::Container,
    bool,
);

impl ExportDialog {
    pub fn new(app: &EditorApp) -> Self {
        let options = ExportOptions::default();
        let dir = directories::UserDirs::new()
            .and_then(|d| d.video_dir().map(Path::to_path_buf))
            .unwrap_or_else(std::env::temp_dir);
        let path = dir.join(format!("{}.{}", app.doc.name(), options.extension()));
        Self {
            delivery: Delivery::File,
            options,
            path,
            use_selection: app.doc.editor.path().is_empty() && app.state.timeline.range.is_some(),
            missing_effects: app.root_project().missing_effect_files().len(),
            marking: None,
        }
    }
}

pub struct ExportRun {
    pub path: PathBuf,
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<Option<Progress>>>,
    done: Receiver<Result<(), String>>,
    result: Option<Result<(), String>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl ExportRun {
    /// True once the export ended (successfully or not).
    pub fn is_finished(&self) -> bool {
        self.result.is_some() && self.worker.is_none()
    }

    pub(crate) fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub(crate) fn result(&self) -> Option<&Result<(), String>> {
        self.result.as_ref()
    }
    pub(crate) fn frame_progress(&self) -> Option<(u64, u64)> {
        match self.progress.lock().ok().and_then(|p| *p) {
            Some(Progress::Rendering(p)) => Some((p.done, p.total)),
            _ => None,
        }
    }
    /// Automation shutdown retains worker ownership through its final join.
    pub(crate) fn join_owned(&mut self) {
        self.cancel();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }

    /// A result is terminal only after the owned worker has actually returned.
    pub(crate) fn poll(&mut self) {
        if self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            let joined = self.worker.take().expect("finished worker").join();
            self.result = Some(if joined.is_err() {
                Err(tr("export-worker-failed"))
            } else {
                self.done
                    .try_recv()
                    .unwrap_or_else(|_| Err(tr("export-worker-failed")))
            });
        }
    }

    pub(crate) fn launch(
        ctx: &Context,
        path: PathBuf,
        work: impl FnOnce(Arc<AtomicBool>, Arc<Mutex<Option<Progress>>>) -> Result<(), String>
        + Send
        + 'static,
    ) -> std::io::Result<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Mutex::new(None));
        let (tx, done) = crossbeam_channel::bounded(1);
        let (cancel_t, progress_t, ctx_t) = (cancel.clone(), progress.clone(), ctx.clone());
        let worker = std::thread::Builder::new()
            .name("export".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    work(cancel_t, progress_t)
                }))
                .unwrap_or_else(|_| Err(tr("export-worker-failed")));
                let _ = tx.send(result);
                ctx_t.request_repaint();
            })?;
        Ok(Self {
            path,
            cancel,
            progress,
            done,
            result: None,
            worker: Some(worker),
        })
    }

    pub(crate) fn launch_project(
        ctx: &Context,
        path: PathBuf,
        project: ct_model::Project,
        prepared: export_delivery::PreparedExport,
        masks: Vec<ct_engine::background_masks::MaskBinding>,
    ) -> std::io::Result<Self> {
        let ctx_t = ctx.clone();
        Self::launch(ctx, path, move |cancel, progress| {
            // Decoders are built on the worker that reads them.
            let background_masks =
                ct_engine::background_masks::BackgroundMasks::new(masks).unwrap_or_default();
            export_delivery::run(&project, &prepared, &background_masks, &cancel, |p| {
                if let Ok(mut slot) = progress.lock() {
                    *slot = Some(p);
                }
                ctx_t.request_repaint();
            })
        })
    }
}

impl Drop for ExportRun {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        // Preserve the UI frame-export owner's existing nonblocking Drop.
        // Automation retains this run and explicitly joins it via join_owned.
    }
}

pub fn show(ctx: &Context, app: &mut EditorApp) {
    if app.state.export_run.is_some() {
        progress_modal(ctx, app);
    } else if app.state.export_dialog.is_some() {
        settings_modal(ctx, app);
    }
}

fn settings_modal(ctx: &Context, app: &mut EditorApp) {
    let Some(mut dialog) = app.state.export_dialog.take() else {
        return;
    };
    let mut start = false;
    let mut close = false;
    let canvas = app.root_project().settings.canvas;
    let project_rate = app.root_project().settings.frame_rate;
    let has_range = app.doc.editor.path().is_empty() && app.state.timeline.range.is_some();
    let has_markers = dialog.delivery == Delivery::File
        && !app.root_project().timeline.resolved_markers().is_empty();

    let modal = Modal::new(Id::new("export_dialog")).show_mirrored(ctx, |ui| {
        ui.set_width(520.0);
        ui.heading(tr("export-title"));
        if !app.doc.editor.path().is_empty() {
            ui.label(tr("group-export-root"));
        }
        ui.add_space(8.0);
        let o = &mut dialog.options;
        let height = (ctx.content_rect().height() - 230.0).max(200.0);
        egui::ScrollArea::vertical()
            // Keep the viewport independent of the centered modal's previous size.
            .min_scrolled_height(height)
            .max_height(height)
            .show(ui, |ui| {
                Grid::new("export_grid")
                    .num_columns(2)
                    .spacing([16.0, 10.0])
                    .show_in_direction(ui, |ui| {
                        delivery::row(ui, &mut dialog.delivery, &mut dialog.path, o);
                        crate::ui::direction::cells(
                            ui,
                            |ui| {
                                ui.label(tr("export-format"));
                            },
                            |ui| {
                                let before = o.format;
                                let before_encoding = o.encoding();
                                egui::ComboBox::from_id_salt("export_format")
                                    .width(300.0)
                                    .selected_text(tr(o.format.label_id()))
                                    .show_choices(ui, |ui| {
                                        for f in Format::ALL {
                                            ui.selectable_value(&mut o.format, f, tr(f.label_id()));
                                        }
                                    });
                                if o.format != before {
                                    o.preset = crate::export_presets::ExportPreset::Custom;
                                    if o.format == Format::Custom {
                                        o.custom = before_encoding;
                                    }
                                    dialog.path.set_extension(dialog.delivery.extension(o));
                                }
                            },
                        );

                        crate::ui::direction::cells(
                            ui,
                            |ui| {
                                ui.label(tr("export-file"));
                            },
                            |ui| {
                                ui.horizontal(|ui| {
                                    let shown = dialog.path.display().to_string();
                                    ui.add(
                                        egui::Label::new(RichText::new(shown).monospace().small())
                                            .truncate(),
                                    )
                                    .on_hover_text(dialog.path.display().to_string());
                                    if ui.button(tr("export-browse")).clicked() {
                                        let picked = rfd::FileDialog::new()
                                            .set_file_name(
                                                dialog
                                                    .path
                                                    .file_name()
                                                    .map(|n| n.to_string_lossy().into_owned())
                                                    .unwrap_or_default(),
                                            )
                                            .add_filter(
                                                tr(if dialog.delivery.is_web_package() {
                                                    dialog.delivery.label()
                                                } else {
                                                    o.format.label_id()
                                                }),
                                                &[dialog.delivery.extension(o)],
                                            )
                                            .save_file();
                                        if let Some(mut p) = picked {
                                            p.set_extension(dialog.delivery.extension(o));
                                            dialog.path = p;
                                        }
                                    }
                                });
                            },
                        );

                        let extension = dialog.delivery.extension(o);
                        if dialog.delivery.is_web_package() {
                            options::html_rows(ui, o, Some(canvas), Some(project_rate));
                        } else {
                            preset_rows(ui, o, Some(canvas), Some(project_rate), has_markers);
                        }
                        if dialog.delivery.extension(o) != extension {
                            dialog.path.set_extension(dialog.delivery.extension(o));
                        }

                        crate::ui::direction::cells(
                            ui,
                            |ui| {
                                ui.label(tr("export-range"));
                            },
                            |ui| {
                                ui.horizontal(|ui| {
                                    ui.radio_value(
                                        &mut dialog.use_selection,
                                        false,
                                        tr("export-range-all"),
                                    );
                                    ui.add_enabled_ui(has_range, |ui| {
                                        ui.radio_value(
                                            &mut dialog.use_selection,
                                            true,
                                            tr("export-range-selection"),
                                        );
                                    });
                                });
                            },
                        );
                    });
                if dialog.delivery.is_web_package() {
                    ui.label(RichText::new(tr("export-html-profile")).small());
                    ui.label(
                        RichText::new(tr(if dialog.delivery == Delivery::Scorm12 {
                            "export-scorm-profile"
                        } else {
                            "html-player-usage"
                        }))
                        .small(),
                    );
                    if dialog.delivery == Delivery::Scorm12 {
                        ui.label(RichText::new(tr("html-scorm-help")).small());
                    }
                }
            });
        if dialog.missing_effects > 0 && dialog.options.has_video() {
            ui.add_space(10.0);
            ui.label(
                RichText::new(ct_i18n::tr!(
                    "effect-files-missing",
                    count = dialog.missing_effects as i64
                ))
                .color(brand::PLAYHEAD),
            );
        }
        ui.add_space(14.0);
        dialog.options.range = if dialog.use_selection {
            app.state.timeline.range
        } else {
            None
        };
        let validation =
            validate_destination(app.root_project(), app.doc.path.as_deref(), &dialog.path)
                .map_err(|error| error.localized())
                .and_then(|()| {
                    export_delivery::validate_render_job(
                        app.root_project(),
                        &dialog.options,
                        dialog.delivery,
                        dialog.path.clone(),
                    )
                });
        if let Ok(job) = &validation
            && crate::caption_notices::for_export(app.root_project(), job)
        {
            ui.label(RichText::new(tr(crate::caption_notices::KEY)).small());
        }
        // What the file will say about synthetic media in it, before the export.
        if let Ok(job) = &validation {
            use ct_engine::export::ExportKind;
            let kinds = match &job.kind {
                ExportKind::Video { audio, .. } => (true, audio.is_some()),
                ExportKind::Gif => (true, false),
                ExportKind::Audio(_) => (false, true),
            };
            let key: MarkingKey = (
                app.doc.editor.revision(),
                job.range,
                job.frame_rate,
                kinds,
                job.mux.container,
                job.mark_synthetic,
            );
            if dialog
                .marking
                .as_ref()
                .is_none_or(|(known, _)| *known != key)
            {
                let outlook = crate::export_marking::Outlook::of(app.root_project(), job);
                dialog.marking = Some((key, outlook));
            }
            if let Some((_, outlook)) = &dialog.marking {
                for said in outlook.said() {
                    let color = if said.is_warning() {
                        brand::RECORD
                    } else {
                        ui.visuals().text_color()
                    };
                    let text = RichText::new(outlook.words(said)).small().color(color);
                    ui.add(egui::Label::new(text).wrap());
                }
            }
        }
        if let Err(error) = &validation {
            ui.colored_label(brand::RECORD, error);
        }
        ui.with_layout(crate::ui::direction::trailing(ui), |ui| {
            let palette = Palette::of(ui);
            let export = egui::Button::new(
                RichText::new(tr("export-start"))
                    .color(palette.primary_text)
                    .strong(),
            )
            .fill(palette.primary);
            if ui.add_enabled(validation.is_ok(), export).clicked() {
                start = true;
            }
            if ui.button(tr("dialog-cancel")).clicked() {
                close = true;
            }
        });
    });
    if modal.should_close() {
        close = true;
    }
    // Enter confirms only when no numeric/text editor owns the keyboard.
    if !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
        start = true;
    }
    if start {
        dialog.options.range = if dialog.use_selection {
            app.state.timeline.range
        } else {
            None
        };
        if !start_export(ctx, app, &dialog) {
            app.state.export_dialog = Some(dialog);
        }
    } else if !close {
        app.state.export_dialog = Some(dialog);
    }
}

fn start_export(ctx: &Context, app: &mut EditorApp, dialog: &ExportDialog) -> bool {
    let project = app.root_project().clone();
    let prepared = match validate_destination(&project, app.doc.path.as_deref(), &dialog.path)
        .map_err(|error| error.localized())
        .and_then(|()| {
            export_delivery::build(
                &project,
                &dialog.options,
                dialog.delivery,
                dialog.path.clone(),
                &app.doc.name(),
                ct_i18n::language(),
            )
        }) {
        Ok(job) => job,
        Err(error) => {
            app.notify(error, true);
            return false;
        }
    };
    // The export reads the finished masks with decoders of its own.
    let masks = app.mask_analysis.masks().bindings();
    match ExportRun::launch_project(ctx, dialog.path.clone(), project, prepared, masks) {
        Ok(run) => app.state.export_run = Some(run),
        Err(error) => {
            app.notify(error.to_string(), true);
            return false;
        }
    }
    true
}

fn progress_modal(ctx: &Context, app: &mut EditorApp) {
    let Some(run) = app.state.export_run.as_mut() else {
        return;
    };
    run.poll();
    if !run.is_finished() {
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
    }
    let progress = run.progress.lock().ok().and_then(|p| *p);
    let mut close = false;
    Modal::new(Id::new("export_progress")).show_mirrored(ctx, |ui| {
        ui.set_width(460.0);
        match &run.result {
            None => {
                ui.heading(tr("export-running"));
                ui.add_space(8.0);
                delivery::progress(ui, progress);
                ui.add_space(10.0);
                ui.with_layout(crate::ui::direction::trailing(ui), |ui| {
                    if ui.button(tr("dialog-cancel")).clicked() {
                        run.cancel.store(true, Ordering::Relaxed);
                    }
                });
            }
            Some(Ok(())) => {
                ui.heading(tr("export-done"));
                ui.label(RichText::new(run.path.display().to_string()).small());
                ui.add_space(10.0);
                ui.with_layout(crate::ui::direction::trailing(ui), |ui| {
                    if ui.button(tr("dialog-ok")).clicked() {
                        close = true;
                    }
                    if ui.button(tr("export-open-folder")).clicked() {
                        reveal_in_file_manager(&run.path);
                    }
                });
            }
            Some(Err(err)) => {
                ui.heading(tr("export-failed"));
                ui.label(RichText::new(err).color(brand::RECORD));
                ui.add_space(10.0);
                ui.with_layout(crate::ui::direction::trailing(ui), |ui| {
                    if ui.button(tr("dialog-ok")).clicked() {
                        close = true;
                    }
                });
            }
        }
    });
    if close {
        app.state.export_run = None;
    }
}

fn format_duration(d: std::time::Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}", s / 60, s % 60)
}

/// Shows a file in the system file manager.
pub fn reveal_in_file_manager(path: &Path) {
    #[cfg(windows)]
    let result = std::process::Command::new("explorer")
        .arg("/select,")
        .arg(path)
        .spawn();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open")
        .arg(path.parent().unwrap_or(Path::new(".")))
        .spawn();
    if let Err(err) = result {
        log::warn!("could not open the file manager: {err}");
    }
}
