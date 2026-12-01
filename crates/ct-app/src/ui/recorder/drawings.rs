//! Live controls and native preview. Only successfully persisted objects enter
//! the visible state; temporary drag previews never become permanent video pixels.
use crate::ui::recorder_palette::DrawingCommand;
use ct_capture::Recorder;
use ct_capture::win::drawing_overlay::{DrawingOverlay, PointerEvent, PointerKind};
use ct_model::Time;
use ct_model::recording_drawing::{Drawing, DrawingEvent, DrawingTool};
use egui::Context;
use std::time::{Duration, Instant};

mod draft;
mod render;
mod toolbar;
use draft::Draft;

#[derive(Default)]
/// Recorder drawing controls. Rendering the controls alone never opens a capture
/// source or a native overlay; the recorder drives those on its existing UI tick.
pub struct DrawingControls {
    pub(super) open: bool,
    pub(super) tool: Option<DrawingTool>,
    pub(super) color: usize,
    pub(super) width: f32,
    pub(super) block: f32,
    pub(super) error: Option<String>,
    objects: Vec<(u64, Drawing)>,
    history: Vec<u64>,
    next_id: u64,
    draft: Option<Draft>,
    surface: Option<DrawingOverlay>,
    surface_failed: bool,
    renderer: render::Renderer,
    pending: Vec<DrawingEvent>,
}

impl DrawingControls {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.tool = self.open.then_some(DrawingTool::Arrow);
        self.draft = None;
        self.error = None;
        self.surface_failed = false;
        if self.width == 0.0 {
            self.width = 5.0;
        }
        if self.block == 0.0 {
            self.block = 24.0;
        }
    }
    pub(super) fn close_tools(&mut self) {
        self.open = false;
        self.tool = None;
        self.draft = None;
    }
    pub(super) fn close(&mut self) {
        self.close_tools();
        self.surface = None;
        self.pending.clear();
    }
    pub fn show(&mut self, ui: &mut egui::Ui, paused: bool) {
        toolbar::show(ui, self, paused);
    }

    pub(super) fn cancel_draft(&mut self) {
        self.draft = None;
    }
    pub(super) fn can_apply(&self, command: DrawingCommand) -> bool {
        match command {
            DrawingCommand::Mode(_) => true,
            DrawingCommand::UndoLast => !self.history.is_empty(),
            DrawingCommand::HideAll => !self.objects.is_empty(),
        }
    }

    fn apply(&mut self, command: DrawingCommand, paused: bool) -> bool {
        if paused || !self.can_apply(command) {
            return false;
        }
        match command {
            DrawingCommand::Mode(tool) => {
                if !self.open {
                    self.toggle();
                }
                if self.tool != tool {
                    self.tool = tool;
                    self.draft = None;
                    self.surface_failed = false;
                    self.error = None;
                }
            }
            DrawingCommand::UndoLast => {
                if let Some(&id) = self.history.last() {
                    self.pending.push(DrawingEvent::Remove { id });
                    self.draft = None;
                }
            }
            DrawingCommand::HideAll => {
                self.pending.push(DrawingEvent::Clear);
                self.draft = None;
            }
        }
        true
    }

    pub(super) fn apply_from_palette(
        &mut self,
        command: DrawingCommand,
        paused: bool,
        mut write: impl FnMut(Instant, DrawingEvent) -> std::io::Result<Option<Time>>,
    ) {
        if self.apply(command, paused) {
            let mut failed = false;
            self.flush_with(|at, event| {
                let result = write(at, event);
                failed |= result.is_err();
                result
            });
            if failed {
                // Search closes after choosing a command. Keep the existing error
                // text visible without intercepting the user's pointer.
                self.open = true;
                self.tool = None;
            }
        }
    }

    fn flush_with(
        &mut self,
        mut write: impl FnMut(Instant, DrawingEvent) -> std::io::Result<Option<Time>>,
    ) {
        for event in std::mem::take(&mut self.pending) {
            self.persist(event, Instant::now(), &mut write);
        }
    }

    pub(super) fn flush_commands(&mut self, recorder: &Recorder) {
        self.flush_with(|at, event| recorder.record_drawing_at(at, event));
    }
    pub(super) fn tick(&mut self, ctx: &Context, recorder: &Recorder, owner: Option<usize>) {
        self.flush_commands(recorder);
        if recorder.is_paused() {
            self.draft = None;
        }
        if self.tool.is_none() && self.objects.is_empty() {
            if let Some(surface) = &self.surface {
                surface.hide();
            }
            return;
        }
        let Some(preview) = recorder.drawing_frame() else {
            self.draft = None;
            if let Some(surface) = &self.surface {
                surface.hide();
            }
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        };
        if self.surface.is_none() {
            if self.surface_failed {
                return;
            }
            match owner
                .ok_or_else(|| "recording toolbar window is unavailable".to_owned())
                .and_then(DrawingOverlay::new)
            {
                Ok(surface) => self.surface = Some(surface),
                Err(error) => {
                    self.error = Some(error);
                    self.surface_failed = true;
                    self.tool = None;
                    self.draft = None;
                    return;
                }
            }
        }
        let events = self.surface.as_ref().unwrap().events();
        for event in events {
            self.pointer(
                event,
                preview.recorded_size,
                recorder.is_paused(),
                |at, event| recorder.record_drawing_at(at, event),
            );
        }
        let draft = self
            .draft
            .as_ref()
            .map(|d| &d.drawing)
            .filter(|d| d.valid(preview.recorded_size));
        let Some(pixels) = self.renderer.render(
            preview.size,
            [preview.frame.width, preview.frame.height],
            &preview.frame.bgra,
            self.objects.iter().map(|(_, d)| d),
            draft,
        ) else {
            self.error = Some("drawing surface is too large".into());
            self.surface_failed = true;
            self.tool = None;
            self.surface.as_ref().unwrap().hide();
            return;
        };
        let toolbar = owner.and_then(ct_capture::win::window_rect);
        let interactive = self.tool.is_some() && !recorder.is_paused();
        if let Err(error) = self.surface.as_mut().unwrap().present(
            preview.origin,
            preview.size,
            &pixels,
            interactive,
            toolbar,
        ) {
            self.error = Some(error);
            self.surface_failed = true;
            self.tool = None;
            self.draft = None;
            self.surface = None;
        }
        ctx.request_repaint_after(Duration::from_millis(33));
    }

    fn persist(
        &mut self,
        event: DrawingEvent,
        at: Instant,
        write: impl FnOnce(Instant, DrawingEvent) -> std::io::Result<Option<Time>>,
    ) {
        match write(at, event.clone()) {
            Ok(Some(_)) => match event {
                DrawingEvent::Add { id, drawing } => {
                    self.objects.push((id, drawing));
                    self.history.push(id);
                }
                DrawingEvent::Hide { id } => self.objects.retain(|(other, _)| *other != id),
                DrawingEvent::Clear => self.objects.clear(),
                DrawingEvent::Remove { id } => {
                    self.objects.retain(|(other, _)| *other != id);
                    self.history.retain(|other| *other != id);
                }
            },
            Ok(None) => {}
            Err(error) => {
                self.error = Some(error.to_string());
            }
        }
    }

    fn pointer(
        &mut self,
        event: PointerEvent,
        size: [u32; 2],
        paused: bool,
        write: impl FnOnce(Instant, DrawingEvent) -> std::io::Result<Option<Time>>,
    ) {
        if matches!(event.kind, PointerKind::Escape) {
            self.tool = None;
            self.draft = None;
            return;
        }
        if paused || self.tool.is_none() || matches!(event.kind, PointerKind::Cancel) {
            self.draft = None;
            return;
        }
        let position = [
            event.position[0].clamp(0.0, size[0] as f32),
            event.position[1].clamp(0.0, size[1] as f32),
        ];
        match event.kind {
            PointerKind::Down => {
                self.draft = Some(Draft::new(
                    Drawing {
                        tool: self.tool.unwrap(),
                        from: position,
                        to: position,
                        color: toolbar::COLORS[self.color.min(toolbar::COLORS.len() - 1)].0,
                        width: self.width.max(1.0),
                        amount: if self.tool == Some(DrawingTool::Pixelate) {
                            self.block.max(2.0)
                        } else {
                            0.55
                        },
                        points: Vec::new(),
                    },
                    event.at,
                ))
            }
            PointerKind::Move => {
                if let Some(draft) = &mut self.draft
                    && draft.update(position, event.at, false).is_err()
                {
                    self.draft = None;
                    self.error = Some(ct_i18n::tr("recorder-draw-too-long"));
                }
            }
            PointerKind::Up => {
                if let Some(mut draft) = self.draft.take() {
                    if draft.update(position, event.at, true).is_err() {
                        self.error = Some(ct_i18n::tr("recorder-draw-too-long"));
                        return;
                    }
                    let drawing = draft.drawing;
                    if drawing.valid(size) {
                        self.next_id += 1;
                        self.persist(
                            DrawingEvent::Add {
                                id: self.next_id,
                                drawing,
                            },
                            event.at,
                            write,
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) fn button(ui: &mut egui::Ui) -> bool {
    let label = ct_i18n::tr("recorder-drawing-tools");
    let response = ui.add(egui::Button::new(
        egui::RichText::new(egui_phosphor::regular::PENCIL).size(16.0),
    ));
    crate::ui::widgets::accessible_name(&response, &label);
    response.on_hover_text(label).clicked()
}

#[cfg(test)]
mod tests;
