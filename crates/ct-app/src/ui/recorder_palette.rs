//! Portable command view hosted inside the capture-excluded recording bar.
//! It returns intents only: platform adapters own recording and window lifetimes.
use crate::{actions::Action, fuzzy, shortcuts::ShortcutSettings};
use ct_i18n::tr;
use ct_model::recording_drawing::DrawingTool;

mod drawing;
pub use drawing::DrawingCommand;
use egui::{Key, Modifiers, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Countdown,
    Recording,
    Paused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarCommand {
    Pause,
    Resume,
    Stop,
    Marker,
    DrawingTools,
    Drawing(DrawingCommand),
    Discard,
    Cancel,
}

impl BarCommand {
    pub const ALL: [Self; 15] = [
        Self::Pause,
        Self::Resume,
        Self::Stop,
        Self::Marker,
        Self::DrawingTools,
        Self::Discard,
        Self::Cancel,
        Self::Drawing(DrawingCommand::Mode(None)),
        Self::Drawing(DrawingCommand::Mode(Some(DrawingTool::Pen))),
        Self::Drawing(DrawingCommand::Mode(Some(DrawingTool::Arrow))),
        Self::Drawing(DrawingCommand::Mode(Some(DrawingTool::Rectangle))),
        Self::Drawing(DrawingCommand::Mode(Some(DrawingTool::Highlight))),
        Self::Drawing(DrawingCommand::Mode(Some(DrawingTool::Pixelate))),
        Self::Drawing(DrawingCommand::UndoLast),
        Self::Drawing(DrawingCommand::HideAll),
    ];

    pub fn label(self) -> String {
        tr(match self {
            Self::Pause => "recorder-pause",
            Self::Resume => "recorder-resume",
            Self::Stop => "recorder-stop",
            Self::Marker => "recorder-marker-add",
            Self::DrawingTools => "recorder-drawing-tools",
            Self::Drawing(command) => command.label_id(),
            Self::Discard => "recorder-discard",
            Self::Cancel => "dialog-cancel",
        })
    }

    pub fn enabled(self, phase: Phase) -> bool {
        match self {
            Self::Cancel => phase == Phase::Countdown,
            Self::Pause | Self::Marker => phase == Phase::Recording,
            Self::Resume => phase == Phase::Paused,
            Self::Stop | Self::Discard => phase != Phase::Countdown,
            Self::DrawingTools => phase != Phase::Countdown,
            Self::Drawing(_) => phase == Phase::Recording,
        }
    }

    fn visible(self, phase: Phase) -> bool {
        self.enabled(phase)
            || (matches!(self, Self::Marker | Self::Drawing(_)) && phase == Phase::Paused)
    }
}

#[derive(Debug, Default)]
pub struct State {
    open: bool,
    pub query: String,
    selected: usize,
    focused: bool,
}

impl State {
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.focused = false;
    }
    pub fn close(&mut self) {
        self.open = false;
    }
    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open();
        }
    }

    /// This is deliberately local to the focused bar. Registering the editor's
    /// chord globally would steal it from the application being recorded.
    pub fn consume_shortcut(&mut self, ctx: &egui::Context, shortcuts: &ShortcutSettings) -> bool {
        let pressed = shortcuts
            .primary(Action::CommandPalette)
            .is_some_and(|shortcut| ctx.input_mut(|input| input.consume_shortcut(&shortcut)));
        if pressed {
            self.toggle();
        }
        pressed
    }
}

pub fn show(
    ui: &mut Ui,
    state: &mut State,
    phase: Phase,
    discard_armed: bool,
) -> Option<BarCommand> {
    show_with_drawings(ui, state, phase, discard_armed, |command| {
        matches!(command, DrawingCommand::Mode(_))
    })
}

pub(crate) fn show_with_drawings(
    ui: &mut Ui,
    state: &mut State,
    phase: Phase,
    discard_armed: bool,
    drawing_enabled: impl Fn(DrawingCommand) -> bool,
) -> Option<BarCommand> {
    if !state.open {
        return None;
    }
    let enabled = |command: BarCommand| {
        command.enabled(phase)
            && match command {
                BarCommand::Drawing(drawing) => drawing_enabled(drawing),
                _ => true,
            }
    };
    let (escape, up, down, enter) = ui.input_mut(|input| {
        remove_repeated_activation(input);
        (
            input.consume_key(Modifiers::NONE, Key::Escape),
            input.consume_key(Modifiers::NONE, Key::ArrowUp),
            input.consume_key(Modifiers::NONE, Key::ArrowDown),
            input.consume_key(Modifiers::NONE, Key::Enter),
        )
    });
    if escape {
        state.close();
        return None;
    }
    // The bar is always dark, independently of the editor's theme.
    *ui.visuals_mut() = egui::Visuals::dark();
    ui.visuals_mut().override_text_color = Some(crate::theme::Palette::DARK.text);
    ui.label(egui::RichText::new(tr("recorder-palette-title")).strong());
    let response = ui.add(
        egui::TextEdit::singleline(&mut state.query)
            .id_salt("recording_command_query")
            .hint_text(tr("palette-placeholder"))
            .desired_width(f32::INFINITY),
    );
    super::widgets::accessible_name(&response, &tr("palette-placeholder"));
    if !state.focused {
        response.request_focus();
        state.focused = true;
    }
    if response.changed() {
        state.selected = 0;
    }
    let mut matches: Vec<_> = BarCommand::ALL
        .into_iter()
        .enumerate()
        .filter(|(_, command)| command.visible(phase))
        .filter_map(|(index, command)| {
            fuzzy::score(&state.query, &command.label()).map(|score| (score, index, command))
        })
        .collect();
    matches.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let count = matches.len();
    state.selected = state.selected.min(count.saturating_sub(1));
    if count > 0 {
        if down {
            state.selected = (state.selected + 1) % count;
        }
        if up {
            state.selected = (state.selected + count - 1) % count;
        }
    }
    let mut chosen = enter
        .then(|| matches.get(state.selected).map(|entry| entry.2))
        .flatten()
        .filter(|command| enabled(*command));
    egui::ScrollArea::vertical()
        .id_salt("recording_commands")
        .max_height(156.0)
        .show(ui, |ui| {
            if matches.is_empty() {
                ui.label(tr("palette-no-results"));
            }
            for (index, (_, _, command)) in matches.iter().enumerate() {
                let response = ui.add_enabled(
                    enabled(*command),
                    egui::Button::new(command.label())
                        .selected(index == state.selected)
                        .min_size(egui::vec2(ui.available_width(), 28.0)),
                );
                if index == state.selected && (up || down) {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    chosen = Some(*command);
                }
            }
        });
    if discard_armed {
        ui.colored_label(
            crate::theme::brand::PLAYHEAD,
            tr("recorder-discard-confirm"),
        );
    }
    ui.add(egui::Label::new(egui::RichText::new(tr("recorder-palette-local-hint")).small()).wrap());
    if chosen.is_some_and(|command| command != BarCommand::Discard) {
        state.close();
    }
    chosen
}

fn remove_repeated_activation(input: &mut egui::InputState) {
    // egui also synthesizes button clicks from focused Enter/Space key events.
    // Filter before constructing widgets, not only at the explicit Enter handler.
    // Releases, deliberate new presses and accessibility Click requests survive.
    input.events.retain(|event| {
        !matches!(
            event,
            egui::Event::Key {
                key: Key::Enter | Key::Space,
                pressed: true,
                repeat: true,
                ..
            }
        )
    });
}

#[cfg(test)]
mod tests;
