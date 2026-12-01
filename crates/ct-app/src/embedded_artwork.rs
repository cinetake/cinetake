//! Shared explicit vector import and live paint editing; no per-frame file access.
use std::{fs::File, io::Read, path::Path, sync::Arc};

use ct_i18n::tr;
use ct_model::lottie::LottieArtwork;
use ct_model::svg::{MAX_SVG_BYTES, MAX_SVG_NAME, SvgArtwork, SvgPaint, SvgShape};
use ct_model::{Clip, ClipId, ClipSource, EditError, Time};
use egui::Ui;

use crate::{actions::Action, app::EditorApp, scoped_editor::EditorOwner};

fn writable(app: &EditorApp) -> bool {
    app.is_enabled(Action::AddTrack)
        && !app.is_focused_scope_locked()
        && !app.is_recorder_open()
        && !app.is_placing_recording()
        && !app.is_placing_narration()
        && !app.automation.is_busy()
        && app.state.pending.is_none()
        && app.state.canvas.cursor_edit.is_none()
        && !app.training_review.is_open()
        && !app.timed_layout_review.is_open()
}

pub(crate) fn enabled(app: &EditorApp) -> bool {
    writable(app) && !app.is_dragging_edit()
}

/// Both supported formats have the same source-byte and embedded-name bounds.
pub(crate) fn read(
    path: &Path,
    name_key: &str,
    read_key: &str,
    size_key: &str,
) -> Result<(String, Vec<u8>), String> {
    let io_error = |error: std::io::Error| ct_i18n::tr!(read_key, details = error.to_string());
    let mut file = File::open(path).map_err(io_error)?;
    let metadata = file.metadata().map_err(io_error)?;
    if !metadata.is_file() || metadata.len() > MAX_SVG_BYTES as u64 {
        return Err(tr(size_key));
    }
    // Never grow this allocation, including if the source grows after metadata.
    let mut bytes = vec![0; MAX_SVG_BYTES];
    let mut used = 0;
    while used < bytes.len() {
        match file.read(&mut bytes[used..]) {
            Ok(0) => break,
            Ok(count) => used += count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(io_error(error)),
        }
    }
    let mut extra = [0; 1];
    loop {
        match file.read(&mut extra) {
            Ok(0) => break,
            Ok(_) => return Err(tr(size_key)),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(io_error(error)),
        }
    }
    bytes.truncate(used);
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut name = String::new();
    for ch in stem.chars().filter(|ch| !ch.is_control()) {
        if name.len() + ch.len_utf8() > MAX_SVG_NAME {
            break;
        }
        name.push(ch);
    }
    if name.trim().is_empty() {
        name = tr(name_key);
    }
    Ok((name, bytes))
}

/// The parser must finish before this single annotation-style insertion transaction.
pub(crate) fn insert(
    app: &mut EditorApp,
    source: ClipSource,
    duration: Time,
    source_len: Option<Time>,
    label: &str,
    time_error: &str,
) -> Option<ClipId> {
    let start = app.state.playhead.clamp_min(Time::ZERO);
    let Some(end) = start
        .ticks()
        .checked_add(duration.ticks())
        .filter(|_| duration > Time::ZERO)
        .map(Time)
    else {
        app.notify(tr(time_error), true);
        return None;
    };
    let was_empty = app.timeline_end() == Time::ZERO;
    let clip = Clip::new(start, duration, source, Time::ZERO, source_len);
    let id = app.edit(label, |project| {
        let timeline = &mut project.timeline;
        let target = timeline
            .tracks
            .iter()
            .rposition(|track| !track.is_free(start, end, &[]))
            .map_or(0, |index| index + 1);
        if target >= timeline.tracks.len() {
            timeline.add_track(timeline.tracks.len());
        }
        let target = target.min(timeline.tracks.len() - 1);
        match timeline.insert_clip(target, clip.clone()) {
            Err(EditError::Overlap | EditError::Locked) => {
                timeline.add_track(target + 1);
                timeline.insert_clip(target + 1, clip)
            }
            result => result,
        }
    })?;
    app.set_selection(vec![id]);
    app.settings.show_properties = true;
    if was_empty {
        app.state.timeline.request_fit();
    }
    Some(id)
}

#[derive(Clone, Copy)]
pub(crate) enum Source<'a> {
    Svg(&'a Arc<SvgArtwork>),
    Lottie(&'a Arc<LottieArtwork>),
}

impl Source<'_> {
    fn matches(self, source: &ClipSource) -> bool {
        match (self, source) {
            (Self::Svg(expected), ClipSource::Svg(current)) => Arc::ptr_eq(expected, current),
            (Self::Lottie(expected), ClipSource::Lottie(current)) => Arc::ptr_eq(expected, current),
            _ => false,
        }
    }
    fn label(self, live: bool) -> &'static str {
        match (self, live) {
            (Self::Svg(_), true) => "SVG color",
            (Self::Svg(_), false) => "Reset SVG color",
            (Self::Lottie(_), true) => "Lottie color",
            (Self::Lottie(_), false) => "Reset Lottie color",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PaintTarget<'a> {
    pub source: Source<'a>,
    pub layer: usize,
    pub shape: usize,
    pub stroke: bool,
}

impl PaintTarget<'_> {
    fn paint(self) -> Option<SvgPaint> {
        let shape = match self.source {
            Source::Svg(artwork) => artwork.shapes.get(self.shape),
            Source::Lottie(artwork) => artwork.layers.get(self.layer)?.shapes.get(self.shape),
        }?;
        if self.stroke {
            shape.stroke.map(|value| value.paint)
        } else {
            shape.fill.map(|value| value.paint)
        }
    }
    fn write(self, clip: &mut Clip, color: Option<[u8; 4]>) {
        if !self.source.matches(&clip.source) {
            return;
        }
        let shape: Option<&mut SvgShape> = match &mut clip.source {
            ClipSource::Svg(artwork) => Arc::make_mut(artwork).shapes.get_mut(self.shape),
            ClipSource::Lottie(artwork) => Arc::make_mut(artwork)
                .layers
                .get_mut(self.layer)
                .and_then(|layer| layer.shapes.get_mut(self.shape)),
            _ => None,
        };
        let Some(shape) = shape else {
            return;
        };
        let paint = if self.stroke {
            shape.stroke.as_mut().map(|value| &mut value.paint)
        } else {
            shape.fill.as_mut().map(|value| &mut value.paint)
        };
        if let Some(paint) = paint {
            paint.override_color = color;
        }
    }
}

fn can_change(app: &EditorApp, id: ClipId, source: Source<'_>) -> bool {
    if !writable(app) || app.state.selection.as_slice() != [id] {
        return false;
    }
    app.project().timeline.find(id).is_some_and(|at| {
        !app.project().timeline.tracks[at.track].locked
            && source.matches(&app.project().timeline.tracks[at.track].clips[at.index].source)
    })
}

fn change(
    app: &mut EditorApp,
    id: ClipId,
    target: PaintTarget<'_>,
    color: Option<[u8; 4]>,
    live: bool,
) {
    if !can_change(app, id, target.source) {
        return;
    }
    let Some(before) = target.paint() else {
        return;
    };
    let color = color.filter(|color| *color != before.original);
    if before.override_color == color {
        return;
    }
    if !live {
        app.finish_live_edit();
        if !can_change(app, id, target.source) {
            return;
        }
    }
    if live {
        app.edit_clip_live(target.source.label(true), id, |clip| {
            target.write(clip, color)
        });
    } else {
        app.edit(target.source.label(false), |project| {
            let at = project.timeline.find(id).ok_or(EditError::NotFound)?;
            if project.timeline.tracks[at.track].locked {
                return Err(EditError::Locked);
            }
            target.write(
                &mut project.timeline.tracks[at.track].clips[at.index],
                color,
            );
            Ok(())
        });
    }
    crate::transcription_review::source_changed(app);
    crate::alignment_review::source_changed(app);
    crate::timed_layout_review::selection_changed(app);
    crate::training_review::selection_changed(app);
}

fn hex(color: [u8; 4]) -> String {
    format!(
        "#{:02X}{:02X}{:02X}{:02X}",
        color[0], color[1], color[2], color[3]
    )
}

/// Same color controls and live-gesture policy for static and animated artwork.
pub(crate) fn paint_row(
    ui: &mut Ui,
    app: &mut EditorApp,
    id: ClipId,
    target: PaintTarget<'_>,
    label: &str,
) {
    let Some(paint) = target.paint() else {
        return;
    };
    ui.label(label);
    ui.add_enabled_ui(can_change(app, id, target.source), |ui| {
        ui.horizontal(|ui| {
            let mut color = paint.color();
            let response = crate::ui::widgets::color_button(ui, &mut color, label).on_hover_text(
                ct_i18n::tr!("svg-original-color", color = hex(paint.original)),
            );
            if response.changed() && color != paint.color() {
                change(app, id, target, Some(color), true);
            }
            ui.monospace(hex(color));
            let reset = ui.add_enabled(
                paint.override_color.is_some(),
                egui::Button::new(tr("svg-reset-color")),
            );
            crate::ui::widgets::accessible_name(
                &reset,
                &format!("{}: {}", tr("svg-reset-color"), label),
            );
            if reset.clicked() {
                change(app, id, target, None, false);
            }
        });
    });
}

// Exactly one popup and one press authority per UI context. No source/project
// snapshots are restored: only the addressed opaque stop override is written.
#[derive(Clone)]
struct GradientSession {
    document: u64,
    editor: EditorOwner,
    epoch: u64,
    revision: u64,
    path: Vec<ClipId>,
    selection: Arc<()>,
    clip: ClipId,
    shape: usize,
    stroke: bool,
    gradient: usize,
    stop: usize,
    source: Arc<SvgArtwork>,
    origin: Arc<SvgArtwork>,
    control: egui::Id,
    popup: egui::Id,
    seen: bool,
}

fn gradient_key() -> egui::Id {
    egui::Id::new("svg_gradient_popup_authority")
}
fn gradient_press_key() -> egui::Id {
    egui::Id::new("svg_gradient_pointer_authority")
}
#[derive(Clone)]
struct GradientPress {
    widget: egui::Id,
    request: Option<GradientSession>,
}

impl GradientSession {
    fn capture(
        app: &EditorApp,
        clip: ClipId,
        target: PaintTarget<'_>,
        stop: usize,
        control: egui::Id,
        popup: egui::Id,
    ) -> Option<Self> {
        let Source::Svg(source) = target.source else {
            return None;
        };
        let gradient = target.paint()?.gradient?;
        source.gradients.get(gradient)?.stops().get(stop)?;
        if !can_change(app, clip, target.source)
            || (app.has_open_live_edit() && !app.is_control_live_edit(control))
        {
            return None;
        }
        Some(Self {
            document: app.doc.instance_id(),
            editor: app.doc.editor.owner(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            path: app.doc.editor.path().to_vec(),
            selection: crate::ui::audio_stream::selection_owner(app),
            clip,
            shape: target.shape,
            stroke: target.stroke,
            gradient,
            stop,
            source: Arc::clone(source),
            origin: Arc::clone(source),
            control,
            popup,
            seen: true,
        })
    }

    fn current(&self, app: &EditorApp) -> bool {
        self.document == app.doc.instance_id()
            && self.editor == app.doc.editor.owner()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.path == app.doc.editor.path()
            && Arc::ptr_eq(
                &self.selection,
                &crate::ui::audio_stream::selection_owner(app),
            )
            && can_change(app, self.clip, Source::Svg(&self.source))
            && (!app.has_open_live_edit() || app.is_control_live_edit(self.control))
            && self
                .target(&self.source)
                .paint()
                .is_some_and(|p| p.gradient == Some(self.gradient))
            && self
                .source
                .gradients
                .get(self.gradient)
                .is_some_and(|g| g.stops().get(self.stop).is_some())
    }

    fn target<'a>(&self, source: &'a Arc<SvgArtwork>) -> PaintTarget<'a> {
        PaintTarget {
            source: Source::Svg(source),
            layer: 0,
            shape: self.shape,
            stroke: self.stroke,
        }
    }

    fn write(
        &self,
        clip: &mut Clip,
        expected: &Arc<SvgArtwork>,
        color: Option<[u8; 4]>,
    ) -> Result<(), EditError> {
        let ClipSource::Svg(source) = &mut clip.source else {
            return Err(EditError::Nothing);
        };
        if !Arc::ptr_eq(source, expected)
            || self
                .target(source)
                .paint()
                .is_none_or(|p| p.gradient != Some(self.gradient))
        {
            return Err(EditError::Nothing);
        }
        let stop = Arc::make_mut(source)
            .gradients
            .get_mut(self.gradient)
            .and_then(|g| g.stops_mut().get_mut(self.stop))
            .ok_or(EditError::NotFound)?;
        stop.override_color = color;
        Ok(())
    }

    fn change(&mut self, app: &mut EditorApp, color: Option<[u8; 4]>, live: bool) {
        if !self.current(app) || color.is_some_and(|value| value[3] != 255) {
            return;
        }
        let stop = &self.source.gradients[self.gradient].stops()[self.stop];
        let color = color.filter(|value| *value != stop.original);
        if stop.override_color == color {
            return;
        }
        if !live {
            if app.is_control_live_edit(self.control) {
                app.finish_live_edit();
            }
            if !self.current(app) {
                return;
            }
        } else if !app.is_control_live_edit(self.control) {
            // Global pointer/text completion may have finished our previous gesture.
            // A new gesture starts at the current source, never an older popup copy.
            self.origin = Arc::clone(&self.source);
        }
        let before = Arc::clone(&self.source);
        let edit = |project: &mut ct_model::Project, expected: &Arc<SvgArtwork>| {
            let at = project
                .timeline
                .find(self.clip)
                .ok_or(EditError::NotFound)?;
            let track = &mut project.timeline.tracks[at.track];
            if track.locked {
                return Err(EditError::Locked);
            }
            self.write(&mut track.clips[at.index], expected, color)
        };
        if live {
            app.edit_project_live_from_start(self.control, "SVG gradient stop color", |project| {
                edit(project, &self.origin)
            });
        } else {
            app.edit("Reset SVG gradient stop color", |project| {
                edit(project, &self.source)
            });
        }
        let Some(ClipSource::Svg(current)) = app
            .project()
            .timeline
            .clip(self.clip)
            .map(|clip| &clip.source)
        else {
            return;
        };
        if !Arc::ptr_eq(&before, current) {
            self.source = Arc::clone(current);
            self.revision = app.doc.editor.revision();
            crate::transcription_review::source_changed(app);
            crate::alignment_review::source_changed(app);
            crate::timed_layout_review::selection_changed(app);
            crate::training_review::selection_changed(app);
        }
    }

    fn close(self, app: &mut EditorApp, ctx: &egui::Context) {
        egui::Popup::close_id(ctx, self.popup);
        // An obsolete owner must never end a newer or foreign control's edit.
        if self.current(app) && app.is_control_live_edit(self.control) {
            app.finish_live_edit();
        }
    }
}

pub(crate) fn begin_frame(app: &mut EditorApp, ctx: &egui::Context) {
    let active = ctx.data_mut(|data| {
        let active = data.get_temp::<GradientSession>(gradient_key());
        data.remove::<GradientSession>(gradient_key());
        active
    });
    if let Some(mut active) = active {
        if !active.current(app) || !egui::Popup::is_id_open(ctx, active.popup) {
            active.close(app, ctx);
        } else {
            active.seen = false;
            ctx.data_mut(|data| data.insert_temp(gradient_key(), active));
        }
    }
}

pub(crate) fn end_frame(app: &mut EditorApp, ctx: &egui::Context) {
    let active = ctx.data_mut(|data| {
        let active = data.get_temp::<GradientSession>(gradient_key());
        data.remove::<GradientSession>(gradient_key());
        active
    });
    if let Some(active) = active {
        if !active.seen || !active.current(app) || !egui::Popup::is_id_open(ctx, active.popup) {
            active.close(app, ctx);
        } else {
            ctx.data_mut(|data| data.insert_temp(gradient_key(), active));
        }
    }
    let press_current = ctx
        .data(|data| data.get_temp::<GradientPress>(gradient_press_key()))
        .is_some_and(|press| {
            press
                .request
                .as_ref()
                .is_some_and(|request| request.current(app))
        });
    if !ctx.input(|i| i.pointer.primary_down()) || !app.settings.show_properties || !press_current {
        ctx.data_mut(|data| data.remove::<GradientPress>(gradient_press_key()));
    }
}

fn pressed_request(
    ui: &Ui,
    response: &egui::Response,
    capture: impl Fn() -> Option<GradientSession>,
) -> Option<GradientSession> {
    let pointer_click = response.clicked_by(egui::PointerButton::Primary);
    if ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary))
        && (response.is_pointer_button_down_on() || pointer_click)
    {
        ui.data_mut(|data| {
            data.insert_temp(
                gradient_press_key(),
                GradientPress {
                    widget: response.id,
                    request: capture(),
                },
            )
        });
    }
    if !response.clicked() {
        return None;
    }
    if pointer_click {
        ui.data_mut(|data| {
            let press = data.get_temp::<GradientPress>(gradient_press_key());
            data.remove::<GradientPress>(gradient_press_key());
            press
        })
        .filter(|press| press.widget == response.id)
        .and_then(|press| press.request)
    } else {
        capture()
    }
}

/// Opaque RGB only, with independently retained authority for this exact stop.
pub(crate) fn gradient_stop_row(
    ui: &mut Ui,
    app: &mut EditorApp,
    id: ClipId,
    target: PaintTarget<'_>,
    stop_index: usize,
    label: &str,
) {
    let Source::Svg(artwork) = target.source else {
        return;
    };
    let Some(gradient) = target
        .paint()
        .and_then(|paint| paint.gradient)
        .and_then(|index| artwork.gradients.get(index))
    else {
        return;
    };
    let Some(stop) = gradient.stops().get(stop_index) else {
        return;
    };
    let original = stop.original;
    let current = stop.color();
    let overridden = stop.override_color.is_some();
    ui.label(label);
    ui.horizontal(|ui| {
        let own_live = ui
            .data(|data| data.get_temp::<GradientSession>(gradient_key()))
            .is_some_and(|active| {
                active.clip == id
                    && active.shape == target.shape
                    && active.stroke == target.stroke
                    && active.stop == stop_index
                    && active.current(app)
                    && app.is_control_live_edit(active.control)
            });
        let enabled = can_change(app, id, target.source) && (!app.has_open_live_edit() || own_live);
        let response = ui
            .add_enabled_ui(enabled, |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(ui.spacing().interact_size, egui::Sense::click());
                response.widget_info(|| egui::WidgetInfo::new(egui::WidgetType::ColorButton));
                crate::ui::widgets::accessible_name(&response, label);
                if ui.is_rect_visible(rect) {
                    ui.painter().rect_filled(
                        rect.shrink(1.0),
                        2.0,
                        egui::Color32::from_rgb(current[0], current[1], current[2]),
                    );
                    ui.painter().rect_stroke(
                        rect,
                        2.0,
                        ui.visuals().widgets.inactive.bg_stroke,
                        egui::StrokeKind::Inside,
                    );
                }
                response
            })
            .inner;
        let popup = egui::Popup::default_response_id(&response);
        let clicked = pressed_request(ui, &response, || {
            enabled
                .then(|| GradientSession::capture(app, id, target, stop_index, response.id, popup))
                .flatten()
        })
        .filter(|request| request.current(app));
        let mut active = ui.data_mut(|data| {
            let active = data.get_temp::<GradientSession>(gradient_key());
            data.remove::<GradientSession>(gradient_key());
            active
        });
        let accepted_click = clicked.is_some();
        if let Some(request) = clicked
            && active
                .as_ref()
                .is_none_or(|active| active.control != request.control)
        {
            if let Some(old) = active.take() {
                old.close(app, ui.ctx());
            }
            if request.current(app) {
                active = Some(request);
            }
        }
        let belongs = active
            .as_ref()
            .is_some_and(|active| active.control == response.id && active.current(app));
        let command = if !belongs {
            Some(egui::SetOpenCommand::Bool(false))
        } else if accepted_click {
            Some(egui::SetOpenCommand::Toggle)
        } else {
            None
        };
        egui::Popup::menu(&response)
            .open_memory(command)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                let Some(active) = active
                    .as_mut()
                    .filter(|active| active.control == response.id && active.current(app))
                else {
                    ui.close();
                    return;
                };
                active.seen = true;
                let rgba = active.source.gradients[active.gradient].stops()[active.stop].color();
                let mut color = egui::Color32::from_rgb(rgba[0], rgba[1], rgba[2]);
                if egui::color_picker::color_picker_color32(
                    ui,
                    &mut color,
                    egui::color_picker::Alpha::Opaque,
                ) && color.to_array() != rgba
                {
                    active.change(app, Some(color.to_array()), true);
                }
            });
        if let Some(active) = active {
            ui.data_mut(|data| data.insert_temp(gradient_key(), active));
        }
        response
            .clone()
            .on_hover_text(ct_i18n::tr!("svg-original-color", color = hex(original)));
        ui.monospace(hex(current));
        let reset = ui.add_enabled(
            enabled && overridden,
            egui::Button::new(tr("svg-reset-color")),
        );
        crate::ui::widgets::accessible_name(
            &reset,
            &format!("{}: {}", tr("svg-reset-color"), label),
        );
        if let Some(mut request) = pressed_request(ui, &reset, || {
            enabled
                .then(|| GradientSession::capture(app, id, target, stop_index, response.id, popup))
                .flatten()
        })
        .filter(|request| request.current(app))
        {
            if let Some(old) = ui.data_mut(|data| {
                let active = data.get_temp::<GradientSession>(gradient_key());
                data.remove::<GradientSession>(gradient_key());
                active
            }) {
                old.close(app, ui.ctx());
            }
            if request.current(app) {
                request.change(app, None, false);
            }
        }
    });
}
