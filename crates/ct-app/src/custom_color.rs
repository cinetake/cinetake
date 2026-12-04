//! A temporary custom color package review for one ordinary picture clip.
use crate::ui::direction::ShowMirrored as _;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ct_i18n::tr;
use ct_model::custom_color::{CustomColorEffect, CustomColorPackage};
use ct_model::{Clip, ClipId, ClipSource, EditError, Project};
use ct_render::{Layer, LayerContent};
use egui::{Context, Ui};

use crate::{EditorApp, canvas_render::CanvasRenderer, scoped_editor::EditorOwner};

mod automation_review;
mod preview;
pub(crate) use automation_review::{ReviewError, ReviewHandle, open_review, revoke_if_owned};

const MAX_PACKAGE_BYTES: usize = 16 * 1024;

#[derive(Default)]
pub struct Review {
    draft: Option<Draft>,
}

impl Review {
    pub fn is_open(&self) -> bool {
        self.draft.is_some()
    }
}

struct Draft {
    stamp: Stamp,
    /// Only API-opened reviews carry revocation ownership; ordinary UI is None.
    origin: Option<ReviewHandle>,
    effect: Option<CustomColorEffect>,
    preview: Option<CanvasRenderer>,
    request: Option<preview::Request>,
    audio_status: Option<crate::composition_levels::Status>,
    cursor: Option<ct_render::custom_color::RecordedCursor>,
    error: Option<String>,
}

struct Stamp {
    document: u64,
    path: Option<PathBuf>,
    owner: EditorOwner,
    epoch: u64,
    revision: u64,
    scope: Vec<ClipId>,
    clip: ClipId,
}

fn available(app: &EditorApp, id: ClipId) -> bool {
    cfg!(windows)
        && app.state.selection.as_slice() == [id]
        && !app.is_focused_scope_locked()
        && !app.is_dragging_edit()
        && !app.has_open_live_edit()
        && !app.is_recorder_open()
        && !app.is_placing_recording()
        && !app.is_placing_narration()
        && !app.recording_recovery_open()
        && !app.automation.is_busy()
        && app.state.pending.is_none()
        && !app.screenshot_tutorial.is_open()
        && !app.timed_layout_review.is_open()
        && !app.training_review.is_open()
        && app.project().timeline.find(id).is_some_and(|at| {
            let track = &app.project().timeline.tracks[at.track];
            let clip = &track.clips[at.index];
            !track.locked && (supports(clip) || clip.effects.custom_color.is_some())
        })
}

fn supports(clip: &Clip) -> bool {
    !clip.is_still()
        && matches!(
            clip.source,
            ClipSource::Media {
                video_stream: Some(_),
                ..
            }
        )
}

fn slot(project: &mut Project, id: ClipId) -> Option<&mut Option<CustomColorEffect>> {
    let at = project.timeline.find(id)?;
    Some(
        &mut project.timeline.tracks[at.track].clips[at.index]
            .effects
            .custom_color,
    )
}

impl Stamp {
    fn capture(app: &EditorApp, clip: ClipId) -> Self {
        Self {
            document: app.doc.instance_id(),
            path: app.doc.path.clone(),
            owner: app.doc.editor.owner(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            scope: app.doc.editor.path().to_vec(),
            clip,
        }
    }

    fn current(&self, app: &EditorApp) -> bool {
        available(app, self.clip)
            && self.document == app.doc.instance_id()
            && self.path == app.doc.path
            && self.owner == app.doc.editor.owner()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.scope == app.doc.editor.path()
    }
}

pub(crate) fn selection_changed(app: &mut EditorApp) {
    app.custom_color.draft = None;
}

pub(crate) fn properties(ui: &mut Ui, app: &mut EditorApp, clip: &Clip) {
    if !(supports(clip) || clip.effects.custom_color.is_some()) {
        return;
    }
    if ui
        .add_enabled(
            available(app, clip.id),
            egui::Button::new(tr("custom-color-title")),
        )
        .clicked()
    {
        app.custom_color.draft = Some(Draft {
            stamp: Stamp::capture(app, clip.id),
            origin: None,
            effect: clip.effects.custom_color.clone(),
            preview: None,
            request: None,
            audio_status: None,
            cursor: None,
            error: None,
        });
    }
}

fn read_package(path: &Path) -> Result<CustomColorEffect, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.take((MAX_PACKAGE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    CustomColorPackage::parse(&bytes)
        .map(|package| package.defaults())
        .map_err(|error| error.to_string())
}

pub fn submit_package(app: &mut EditorApp, path: &Path) {
    let Some(mut draft) = app.custom_color.draft.take() else {
        return;
    };
    if draft.stamp.current(app) {
        draft.load(path);
        app.custom_color.draft = Some(draft);
    }
}

fn contains_preview_color(layers: &[Layer], expression: &Arc<str>) -> bool {
    layers.iter().any(|layer| {
        layer
            .style
            .as_ref()
            .and_then(|style| style.custom_color.as_ref())
            .is_some_and(|color| Arc::ptr_eq(&color.expression, expression))
            || match &layer.content {
                LayerContent::Composition(scene) => {
                    contains_preview_color(&scene.layers, expression)
                }
                LayerContent::Exposure(exposure) => exposure
                    .sources()
                    .any(|source| contains_preview_color(&source.layers, expression)),
                _ => false,
            }
    })
}

fn preview_cursor(
    layers: &[Layer],
    expression: &Arc<str>,
) -> Option<ct_render::custom_color::RecordedCursor> {
    layers.iter().find_map(|layer| {
        if let Some(color) = layer.style.as_ref().and_then(|s| s.custom_color.as_ref())
            && Arc::ptr_eq(&color.expression, expression)
        {
            return color.cursor;
        }
        match &layer.content {
            LayerContent::Composition(scene) => preview_cursor(&scene.layers, expression),
            LayerContent::Exposure(exposure) => preview_cursor(&exposure.source.layers, expression),
            _ => None,
        }
    })
}

impl Draft {
    fn load(&mut self, path: &Path) {
        match read_package(path) {
            Ok(effect) => {
                self.effect = Some(effect);
                self.invalidate_preview();
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn invalidate_preview(&mut self) {
        self.preview = None;
        self.request = None;
        self.audio_status = None;
        self.cursor = None;
        self.error = None;
    }

    fn can_apply(&self, app: &EditorApp) -> bool {
        self.stamp.current(app)
            && self.effect.as_ref().is_none_or(|effect| {
                !effect.enabled || (self.preview.is_some() && self.error.is_none())
            })
    }
}

pub(crate) fn show_window(app: &mut EditorApp, ctx: &Context) {
    let Some(mut draft) = app.custom_color.draft.take() else {
        return;
    };
    if !draft.stamp.current(app) {
        return;
    }
    let mut open = true;
    let mut apply = false;
    egui::Window::new(tr("custom-color-title"))
        .open(&mut open)
        .collapsible(false)
        .vscroll(true)
        .default_width(520.0)
        .show_mirrored(ctx, |ui| {
            let can_import = app
                .project()
                .timeline
                .clip(draft.stamp.clip)
                .is_some_and(supports);
            if ui
                .add_enabled(can_import, egui::Button::new(tr("custom-color-import")))
                .clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Cinetake effect", &["ctfx"])
                    .pick_file()
            {
                draft.load(&path);
            }
            let mut changed = false;
            let mut remove = false;
            if let Some(effect) = &mut draft.effect {
                ui.strong(&effect.package.name);
                ui.label(&effect.package.author);
                ui.label(&effect.package.license);
                changed |= ui
                    .checkbox(&mut effect.enabled, tr("custom-color-enabled"))
                    .changed();
                for (parameter, value) in effect.package.parameters.iter().zip(&mut effect.values) {
                    ui.horizontal(|ui| {
                        ui.label(&parameter.label);
                        changed |= ui
                            .add(egui::Slider::new(value, parameter.min..=parameter.max))
                            .changed();
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr("custom-color-defaults")).clicked() {
                        effect.values = effect.package.defaults().values;
                        changed = true;
                    }
                    remove = ui.button(tr("custom-color-remove")).clicked();
                });
            }
            if remove {
                draft.effect = None;
                changed = true;
            }
            if changed {
                draft.invalidate_preview();
            }
            if ui
                .add_enabled(
                    draft.effect.as_ref().is_some_and(|effect| effect.enabled) && can_import,
                    egui::Button::new(tr("custom-color-preview")),
                )
                .clicked()
            {
                draft.request_preview(app);
            }
            draft.update_preview(app, ui.ctx());
            if let Some(preview) = &draft.preview
                && let Some((texture, size)) = preview.texture()
            {
                let response = ui.image((texture, egui::vec2(size[0] as f32, size[1] as f32)));
                crate::ui::widgets::accessible_name(&response, &tr("custom-color-preview"));
            }
            if let Some(status) = &draft.audio_status {
                crate::composition_levels::show_status(ui, app, status);
            }
            if let Some(cursor) = draft.cursor {
                // ABI identifiers are displayed literally, including the distinct
                // availability flag; no live OS pointer is sampled by this UI.
                ui.monospace(format!(
                    "cursor = ({:.3}, {:.3}); cursor_available = {}",
                    cursor.position[0],
                    cursor.position[1],
                    u8::from(cursor.available)
                ));
            }
            if let Some(error) = &draft.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            apply = ui
                .add_enabled(draft.can_apply(app), egui::Button::new(tr("prefs-apply")))
                .clicked();
        });
    if apply {
        app.finish_live_edit();
        if !draft.can_apply(app) {
            return;
        }
        let id = draft.stamp.clip;
        let effect = draft.effect;
        if app
            .edit("Set custom color effect", |project| {
                let current = slot(project, id).ok_or(EditError::NotFound)?;
                if *current == effect {
                    return Err(EditError::Nothing);
                }
                *current = effect;
                Ok(())
            })
            .is_some()
            && let Some(renderer) = &mut app.canvas_renderer
        {
            renderer.clear_custom_color_cache();
        }
    } else if open {
        app.custom_color.draft = Some(draft);
    }
}
