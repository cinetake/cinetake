//! Window and region selection on a restorable viewport. No desktop pixels are read.
use crate::app::window_observation;
use ct_capture::region::{Monitor, Selection};
use ct_i18n::tr;
use egui::{
    Color32, Context, Frame, Id, Key, Margin, Modifiers, Rect, Sense, Stroke, StrokeKind, Ui,
    ViewportCommand, pos2, vec2,
};

mod messages;
mod pointer;
#[cfg(test)]
mod tests;
mod window;
#[cfg(windows)]
mod window_picker;

enum Target {
    Region(Monitor),
    #[cfg(windows)]
    Windows(window_picker::Picker),
}

#[derive(Debug, PartialEq)]
pub enum Pick {
    Region(Selection),
    #[cfg(windows)]
    Window(ct_capture::win::WindowInfo),
}

#[derive(Default)]
pub struct State {
    session: Option<Session>,
    owned_frame: bool,
}

struct Session {
    target: Target,
    selection: Option<Selection>,
    drag: Option<pointer::Drag>,
    restore: window::Snapshot,
    phase: Phase,
    result: Option<Pick>,
    error: Option<String>,
    #[cfg(windows)]
    native: Option<ct_capture::win::RegionOverlayWindow>,
}

#[derive(Clone, Copy)]
enum Phase {
    Entering(u8),
    Choosing,
    Restoring,
}

impl State {
    pub fn is_open(&self) -> bool {
        self.session.is_some()
    }
    pub fn owns_frame(&self) -> bool {
        self.owned_frame || self.is_open()
    }
    pub fn is_settling(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| !matches!(session.phase, Phase::Choosing))
    }
    pub fn selection(&self) -> Option<&Selection> {
        self.session
            .as_ref()
            .and_then(|session| session.selection.as_ref())
    }
    pub fn begin_frame(&mut self) {
        self.owned_frame = self.is_open();
    }

    /// Native adapters capture the root state before any viewport option changes.
    /// A missing handle is the portable offscreen path used by the UI harness.
    pub fn open(
        &mut self,
        ctx: &Context,
        monitor: Monitor,
        rect: [u32; 4],
        handle: Option<usize>,
    ) -> Result<(), String> {
        self.open_with_observation(ctx, monitor, rect, handle, None)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn open_observed(
        &mut self,
        ctx: &Context,
        monitor: Monitor,
        rect: [u32; 4],
        handle: Option<usize>,
        observation: &window_observation::State,
    ) -> Result<(), String> {
        self.open_with_observation(ctx, monitor, rect, handle, Some(observation))
    }

    fn open_with_observation(
        &mut self,
        ctx: &Context,
        monitor: Monitor,
        rect: [u32; 4],
        handle: Option<usize>,
        observation: Option<&window_observation::State>,
    ) -> Result<(), String> {
        if self.is_open() {
            return Ok(());
        }
        let selection = Selection::new(monitor.clone(), rect).ok();
        // Validate the display even when its previous region no longer fits.
        monitor.preset(monitor.size).map_err(messages::region)?;
        self.open_overlay(ctx, Target::Region(monitor), selection, handle, observation)
    }

    #[cfg(windows)]
    pub(crate) fn open_windows(
        &mut self,
        ctx: &Context,
        owner: Option<usize>,
        preview: Option<Vec<ct_capture::win::WindowFrame>>,
        observation: &window_observation::State,
    ) -> Result<(), String> {
        if self.is_open() {
            return Ok(());
        }
        let picker = window_picker::Picker::new(ctx, owner, preview)?;
        let handle = picker.owner;
        self.open_overlay(
            ctx,
            Target::Windows(picker),
            None,
            handle,
            Some(observation),
        )
    }

    fn open_overlay(
        &mut self,
        ctx: &Context,
        target: Target,
        selection: Option<Selection>,
        handle: Option<usize>,
        observation: Option<&window_observation::State>,
    ) -> Result<(), String> {
        #[cfg(windows)]
        let native = handle
            .map(ct_capture::win::RegionOverlayWindow::capture)
            .transpose()?;
        #[cfg(not(windows))]
        let _ = handle;
        let restore = window::Snapshot::capture(ctx, observation);
        self.session = Some(Session {
            target,
            selection,
            drag: None,
            restore,
            phase: Phase::Entering(0),
            result: None,
            error: None,
            #[cfg(windows)]
            native,
        });
        self.owned_frame = true;
        window::Snapshot::enter(ctx);
        ctx.request_repaint();
        Ok(())
    }

    /// Cancel also owns the exit frame, preventing the same event from editing clips.
    pub fn cancel(&mut self, ctx: &Context) {
        if let Some(session) = &mut self.session {
            session.finish(ctx, None);
        }
    }
}

impl Session {
    fn error_message(&self, error: String) -> String {
        match self.target {
            Target::Region(_) => ct_i18n::tr!("recorder-region-error", error = error),
            #[cfg(windows)]
            Target::Windows(_) => ct_i18n::tr!("recorder-window-error", error = error),
        }
    }

    fn confirm(&mut self, ctx: &Context) {
        #[cfg(windows)]
        if self.native.is_some()
            && let Some(selection) = &self.selection
        {
            let displays: Vec<_> = ct_capture::win::monitors()
                .iter()
                .map(ct_capture::win::MonitorInfo::geometry)
                .collect();
            if let Err(error) = selection.revalidate(&displays) {
                self.error = Some(messages::region(error));
                return;
            }
        }
        self.finish(ctx, self.selection.clone().map(Pick::Region));
    }

    fn finish(&mut self, ctx: &Context, result: Option<Pick>) {
        if matches!(self.phase, Phase::Restoring) {
            return;
        }
        self.result = result;
        self.drag = None;
        self.restore.restore(ctx);
        self.phase = Phase::Restoring;
        ctx.request_repaint();
    }
}

/// Consumes the complete frame while selecting or restoring. Returning a selection
/// only after restoration makes the recorder draft an atomic confirmation.
pub fn show(ui: &mut Ui, state: &mut State) -> Option<Result<Pick, String>> {
    let mut session = state.session.take()?;
    let ctx = ui.ctx().clone();
    state.owned_frame = true;
    let was_restoring = matches!(session.phase, Phase::Restoring);
    let close = ctx.input(|input| input.viewport().close_requested());
    if close {
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
    }
    let escape = ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
    if close || escape {
        session.finish(&ctx, None);
    }
    if !was_restoring && matches!(session.phase, Phase::Restoring) {
        state.session = Some(session);
        return None;
    }
    match session.phase {
        Phase::Restoring => {
            #[cfg(windows)]
            if let Some(native) = &mut session.native
                && let Err(error) = native.restore()
            {
                return Some(Err(session.error_message(error)));
            }
            if let Some(result) = session.result.take() {
                return Some(Ok(result));
            }
            return session
                .error
                .take()
                .map(|error| Err(session.error_message(error)));
        }
        Phase::Entering(frame) => {
            #[cfg(windows)]
            if let Some(native) = &mut session.native
                && let Err(error) = match &session.target {
                    Target::Region(monitor) => native.enter(monitor),
                    Target::Windows(picker) => native.enter_desktop(picker.origin, picker.size),
                }
            {
                session.error = Some(error);
                session.finish(&ctx, None);
            }
            if !matches!(session.phase, Phase::Restoring) {
                session.phase = if frame == 0 {
                    Phase::Entering(1)
                } else {
                    Phase::Choosing
                };
                ctx.request_repaint();
            }
        }
        Phase::Choosing => {}
    }
    draw(ui, &mut session);
    state.session = Some(session);
    None
}

fn draw(ui: &mut Ui, session: &mut Session) {
    let ctx = ui.ctx().clone();
    let monitor = match &mut session.target {
        Target::Region(monitor) => monitor,
        #[cfg(windows)]
        Target::Windows(picker) => {
            if !matches!(session.phase, Phase::Choosing) {
                return;
            }
            match picker.show(ui) {
                Ok(Some(window)) => session.finish(&ctx, Some(Pick::Window(window))),
                Ok(None) => {}
                Err(error) => {
                    session.error = Some(error);
                    session.finish(&ctx, None);
                }
            }
            return;
        }
    };
    let area = ctx.viewport_rect();
    let scale = ctx.pixels_per_point();
    let expected = vec2(monitor.size[0] as f32, monitor.size[1] as f32);
    let ready = matches!(session.phase, Phase::Choosing)
        && ((area.size() * scale) - expected).abs().max_elem() <= 2.0;
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 0, Color32::from_black_alpha(90));
    let response = ui.interact(area, Id::new("recording_region_surface"), Sense::drag());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            ready,
            tr("recorder-region-surface"),
        )
    });
    let local = |point: egui::Pos2| [point.x - area.min.x, point.y - area.min.y];
    if ready {
        let selection = if ctx.input(|input| input.modifiers.shift) {
            None
        } else {
            session.selection.as_ref()
        };
        let grab = |point| pointer::Drag::at(selection, local(point), scale);
        if response.drag_started_by(egui::PointerButton::Primary) {
            session.drag = ctx.input(|input| input.pointer.press_origin()).map(grab);
            session.error = None;
        }
        if let Some(drag) = session.drag.or_else(|| response.hover_pos().map(grab)) {
            ctx.set_cursor_icon(drag.cursor());
        }
        if (response.dragged() || response.drag_stopped())
            && let (Some(drag), Some(end)) = (session.drag, response.interact_pointer_pos())
        {
            session.selection = drag.update(monitor, local(end), scale).ok();
        }
    }
    if response.drag_stopped() {
        session.drag = None;
    }
    if let Some(selection) = &session.selection {
        let [x, y, w, h] = selection.rect();
        let rect = Rect::from_min_size(
            area.min + vec2(x as f32, y as f32) / scale,
            vec2(w as f32, h as f32) / scale,
        );
        painter.rect_stroke(
            rect,
            0,
            Stroke::new(2.0, crate::theme::brand::ACCENT_HOVER),
            StrokeKind::Inside,
        );
        for handle in [
            rect.left_top(),
            rect.center_top(),
            rect.right_top(),
            rect.right_center(),
            rect.right_bottom(),
            rect.center_bottom(),
            rect.left_bottom(),
            rect.left_center(),
        ] {
            painter.rect_filled(
                Rect::from_center_size(handle, vec2(7.0, 7.0)),
                1,
                Color32::WHITE,
            );
        }
    }
    // A separate foreground Area owns its buttons so their clicks never start a drag.
    let width = (area.width() - 32.0).clamp(200.0, 720.0);
    egui::Area::new(Id::new("recording_region_controls"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos2(area.center().x - width / 2.0, area.top() + 16.0))
        .show(&ctx, |ui| {
            // This overlay has a fixed dark panel, independent of the editor theme.
            // Scope its contrast to this Area so returning preserves the user's theme.
            *ui.visuals_mut() = egui::Visuals::dark();
            ui.visuals_mut().override_text_color = Some(crate::theme::Palette::DARK.text);
            Frame::new()
                .fill(Color32::from_rgb(27, 28, 34))
                .inner_margin(Margin::same(12))
                .corner_radius(8)
                .show(ui, |ui| {
                    ui.set_width(width - 24.0);
                    ui.heading(tr("recorder-region-title"));
                    ui.label(tr("recorder-region-hint"));
                    if let Some(selection) = &session.selection {
                        let [x, y, width, height] = selection.rect();
                        ui.label(ct_i18n::tr!(
                            "recorder-region-values",
                            x = x.to_string(),
                            y = y.to_string(),
                            width = width.to_string(),
                            height = height.to_string()
                        ));
                    } else if ready {
                        ui.label(tr("recorder-region-invalid"));
                    }
                    if !ready {
                        ui.label(tr(if matches!(session.phase, Phase::Choosing) {
                            "recorder-region-display-changed"
                        } else {
                            "recorder-region-positioning"
                        }));
                    }
                    if let Some(error) = &session.error {
                        ui.colored_label(
                            Color32::YELLOW,
                            ct_i18n::tr!("recorder-region-error", error = error.clone()),
                        );
                    }
                    ui.horizontal_wrapped(|ui| {
                        let accept = ui
                            .add_enabled(
                                ready && session.drag.is_none() && session.selection.is_some(),
                                egui::Button::new(tr("recorder-region-use")),
                            )
                            .clicked();
                        let cancel = ui.button(tr("dialog-cancel")).clicked();
                        if accept {
                            session.confirm(&ctx);
                        } else if cancel {
                            session.finish(&ctx, None);
                        }
                    });
                });
        });
}
