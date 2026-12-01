//! Commit recorder restoration once, using the zoom of the final root UI pass.

use std::collections::BTreeMap;

use egui::{Context, FullOutput, Plugin, Pos2, RawInput, Vec2, ViewportCommand, ViewportId};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Bounds {
    /// Keep native-DPI scaling policy, correcting only changes of the UI zoom.
    Physical {
        position: Pos2,
        size: Vec2,
        native_scale: f32,
    },
    /// Preserve the existing behavior when coherent physical bounds are unknown.
    Logical { position: Pos2, size: Vec2 },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Request {
    pub(crate) bounds: Option<Bounds>,
    pub(crate) maximized: bool,
}

impl Request {
    fn commands(self, zoom: f32) -> Vec<ViewportCommand> {
        let geometry = match self.bounds {
            Some(Bounds::Physical {
                position,
                size,
                native_scale,
            }) => {
                let scale = native_scale * zoom;
                (scale.is_finite()
                    && scale > 0.0
                    && position.is_finite()
                    && size.is_finite()
                    && size.x > 0.0
                    && size.y > 0.0)
                    .then(|| (position / scale, size / scale))
            }
            Some(Bounds::Logical { position, size }) => Some((position, size)),
            None => None,
        }
        .filter(|(position, size)| {
            position.is_finite() && size.is_finite() && size.x > 0.0 && size.y > 0.0
        });
        let mut commands = vec![
            ViewportCommand::WindowLevel(egui::WindowLevel::Normal),
            ViewportCommand::Decorations(true),
        ];
        match geometry {
            Some((position, size)) => {
                commands.push(ViewportCommand::InnerSize(size));
                commands.push(ViewportCommand::OuterPosition(position));
            }
            None => commands.push(ViewportCommand::InnerSize(super::FALLBACK_SIZE.into())),
        }
        if self.maximized {
            commands.push(ViewportCommand::Maximized(true));
        }
        commands.push(ViewportCommand::Focus);
        commands
    }
}

#[derive(Clone, Copy)]
struct Pass {
    viewport: ViewportId,
    max_passes: usize,
}

#[derive(Default)]
struct RestoreCommands {
    pending: Option<Request>,
    passes: Vec<Pass>,
    /// run_ui snapshots its pass limit before the first pass, not every repeat.
    limits: BTreeMap<ViewportId, usize>,
}

impl Plugin for RestoreCommands {
    fn debug_name(&self) -> &'static str {
        "RecorderRestoreCommands"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let max_passes = *self
            .limits
            .entry(input.viewport_id)
            .or_insert_with(|| ctx.options(|o| o.max_passes.get()));
        self.passes.push(Pass {
            viewport: input.viewport_id,
            max_passes,
        });
    }

    fn output_hook(&mut self, ctx: &Context, output: &mut FullOutput) {
        // end_pass already popped Context's viewport stack. Its current viewport
        // ID cannot identify the output of a deferred or nested child here.
        let Some(pass) = self.passes.pop() else {
            return;
        };
        let repeat = output.platform_output.requested_discard()
            && output.platform_output.num_completed_passes < pass.max_passes;
        if !repeat {
            self.limits.remove(&pass.viewport);
        }
        if pass.viewport != ViewportId::ROOT || repeat {
            return;
        }
        let Some(root) = output.viewport_output.get_mut(&ViewportId::ROOT) else {
            return;
        };
        if let Some(request) = self.pending.take() {
            root.commands.extend(request.commands(ctx.zoom_factor()));
        }
    }
}

/// Install before the first native input, after the built-in output plugins.
pub(crate) fn install(ctx: &Context) {
    ctx.add_plugin(RestoreCommands::default());
}

/// Hotkey cleanup belongs to the caller and happens before queuing this UI bundle.
pub(crate) fn submit(ctx: &Context, request: Request) {
    ctx.plugin::<RestoreCommands>().lock().pending = Some(request);
}

/// Starting a new recording supersedes any restoration retained across UI passes.
pub(crate) fn cancel(ctx: &Context) {
    ctx.plugin::<RestoreCommands>().lock().pending = None;
}

#[cfg(test)]
mod tests;
