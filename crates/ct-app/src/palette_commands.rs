//! Searchable editor commands, sharing the same operations as the visible drawers.

use ct_i18n::tr;
use ct_model::behavior::{BehaviorKind, BehaviorPhase};
use ct_model::transition::TransitionKind;
use ct_model::{BackgroundKind, Clip, ClipId};
use egui::Context;
use egui_phosphor::regular as icon;

use crate::actions::Action;
use crate::app::EditorApp;
use crate::ui::annotations::Category;
use crate::ui::audio_fx::AudioPreset;
use crate::ui::tools::Tool;
use crate::ui::visual_fx::{FxKind, FxPayload};
use crate::{fuzzy, ui};

mod context;
mod identity;
pub use context::ContextCommand;
mod entries;
pub use entries::{Entry, all_for, matches_for};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Action(Action),
    AudioLevels(crate::composition_levels::commands::Command),
    SilenceReview(crate::silence_review::commands::Command),
    Transcription(crate::transcription_review::commands::Command),
    Alignment(crate::alignment_review::commands::Command),
    TimedLayout(crate::timed_layout_review::commands::Command),
    Automation(crate::automation::commands::Command),
    Tool(Tool),
    Visual(FxPayload),
    Audio(AudioPreset),
    Transition(TransitionKind),
    Behavior(BehaviorKind, BehaviorPhase),
    Annotation(Category, usize),
    Background(BackgroundKind),
    Crop(ui::properties::crop::Command),
    ClickFeedback(ui::cursor_effects::ClickFeedback),
    Context(ContextCommand),
    Camera(ui::camera::Command),
    Canvas(ui::canvas::commands::Command),
    Media(ui::media_bin::commands::Command),
    Timeline(ui::timeline::commands::Command),
    Speed(ui::speed::commands::Command),
    Cursor(ui::cursor_effects::Command),
    Property(ui::properties::commands::Command),
    VisualControl(ui::visual_fx::commands::Command),
    AudioControl(ui::audio_fx::commands::Command),
    Watermark(ui::project_props::commands::Command),
    BehaviorControl(ui::behaviors::commands::Command),
    Motion(ui::motion_canvas::commands::Command),
    MotionPoint(ui::motion_canvas::commands::RemovePoint),
    Caption(ui::captions::commands::Command),
    Marker(ui::markers::commands::Command),
    AnnotationControl(ui::annotations::commands::Command),
    Menu(ui::menu_bar::commands::Command),
    Group(ui::groups::commands::Command),
    TransitionEdge(ui::transitions::commands::Command),
    Narration(ui::narration::commands::Command),
}

fn named(category: &str, name: String) -> String {
    ct_i18n::tr!(
        "palette-named-command",
        category = tr(category),
        name = name
    )
}

impl Command {
    pub fn label(self) -> String {
        match self {
            Self::Action(action) => action.label(),
            Self::AudioLevels(command) => command.label(),
            Self::SilenceReview(command) => command.label(),
            Self::Transcription(command) => command.label(),
            Self::Alignment(crate::alignment_review::commands::Command::Open) => tr("align-audio"),
            Self::Alignment(command) => named("align-audio", command.label()),
            Self::TimedLayout(command) => command.label(),
            Self::Automation(command) => command.label(),
            Self::Tool(tool) => named("palette-open-tool", tr(tool.label_id())),
            Self::Visual(FxPayload::Effect(kind)) => named("tool-visual-fx", tr(kind.label())),
            Self::Visual(FxPayload::Look(index)) => {
                named("tool-visual-fx", tr(&ui::visual_fx::look_label(index)))
            }
            Self::Audio(preset) => named("tool-audio-fx", tr(preset.label())),
            Self::Transition(kind) => {
                named("tool-transitions", tr(ui::transitions::kind_label(kind)))
            }
            Self::Behavior(kind, phase) => named(
                "tool-behaviors",
                format!("{} · {}", tr(kind.label()), tr(phase.label())),
            ),
            Self::Annotation(category, index) => {
                let annotation = &ui::annotations::presets(category)[index];
                named(
                    category.label(),
                    ct_i18n::tr!(
                        "palette-numbered-preset",
                        name = ui::annotation_props::annotation_label(annotation),
                        index = (index + 1) as i64
                    ),
                )
            }
            Self::Background(kind) => {
                named("backgrounds-title", tr(ui::backgrounds::kind_label(kind)))
            }
            Self::Crop(command) => named("prop-crop", command.label()),
            Self::ClickFeedback(command) => named(
                "tool-cursor",
                tr(match command {
                    ui::cursor_effects::ClickFeedback::Rings => "cursor-click-style-rings",
                    ui::cursor_effects::ClickFeedback::Target => "cursor-click-target",
                    ui::cursor_effects::ClickFeedback::SoundOn => "cursor-click-sound",
                    ui::cursor_effects::ClickFeedback::SoundOff => "cursor-click-sound-off",
                }),
            ),
            Self::Context(command) => command.label(),
            Self::Camera(command) => command.label(),
            Self::Canvas(command) => command.label(),
            Self::Media(command) => command.label(),
            Self::Timeline(command) => command.label(),
            Self::Speed(command) => command.label(),
            Self::Cursor(command) => command.label(),
            Self::Property(command) => command.label(),
            Self::VisualControl(command) => command.label(),
            Self::AudioControl(command) => command.label(),
            Self::Watermark(command) => command.label(),
            Self::BehaviorControl(command) => command.label(),
            Self::Motion(command) => command.label(),
            Self::MotionPoint(command) => command.label(),
            Self::Caption(command) => command.label(),
            Self::Marker(command) => command.label(),
            Self::AnnotationControl(command) => command.label(),
            Self::Menu(command) => command.label(),
            Self::Group(command) => command.label(),
            Self::TransitionEdge(command) => command.label(),
            Self::Narration(command) => command.label(),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Action(action) => action.icon(),
            Self::AudioLevels(_) => icon::WAVEFORM,
            Self::SilenceReview(_) => icon::WAVEFORM,
            Self::Transcription(_) => icon::TEXT_T,
            Self::Alignment(_) => icon::WAVEFORM,
            Self::TimedLayout(_) => icon::FRAME_CORNERS,
            Self::Automation(_) => icon::GEAR,
            Self::Tool(tool) => tool.icon(),
            Self::Visual(FxPayload::Effect(kind)) => kind.icon(),
            Self::Visual(_) => icon::SWATCHES,
            Self::Audio(_) => icon::WAVEFORM,
            Self::Transition(_) => icon::SWAP,
            Self::TransitionEdge(_) => icon::SWAP,
            Self::Behavior(..) => icon::PERSON_SIMPLE_RUN,
            Self::Annotation(..) => icon::TEXT_T,
            Self::Background(_) => icon::IMAGE,
            Self::Crop(_) => icon::CROP,
            Self::ClickFeedback(_) => icon::CURSOR_CLICK,
            Self::Context(_) => icon::SLIDERS,
            Self::Camera(_) => icon::FRAME_CORNERS,
            Self::Canvas(_) => icon::SELECTION,
            Self::Media(_) => icon::IMAGE,
            Self::Timeline(_)
            | Self::Speed(_)
            | Self::Property(_)
            | Self::VisualControl(_)
            | Self::AudioControl(_)
            | Self::Watermark(_)
            | Self::Menu(_)
            | Self::Group(_) => icon::SLIDERS,
            Self::Cursor(_) => icon::CURSOR_CLICK,
            Self::BehaviorControl(_) | Self::Motion(_) | Self::MotionPoint(_) => {
                icon::PERSON_SIMPLE_RUN
            }
            Self::Caption(_) | Self::AnnotationControl(_) => icon::TEXT_T,
            Self::Marker(_) => icon::FLAG,
            Self::Narration(_) => icon::MICROPHONE,
        }
    }

    pub fn shortcut(self, app: &EditorApp) -> Option<egui::KeyboardShortcut> {
        match self {
            Self::Action(action) => app.settings.shortcuts.primary(action),
            _ => None,
        }
    }

    pub fn enabled(self, app: &EditorApp) -> bool {
        match self {
            Self::Action(action) => app.is_enabled(action),
            Self::AudioLevels(command) => command.enabled(app),
            Self::SilenceReview(command) => command.enabled(app),
            Self::Transcription(command) => command.enabled(app),
            Self::Alignment(command) => command.enabled(app),
            Self::TimedLayout(command) => command.enabled(app),
            Self::Automation(command) => command.enabled(app),
            Self::Tool(_) => true,
            Self::Annotation(..) | Self::Background(_) => !app.is_focused_scope_locked(),
            Self::Visual(payload) => selected(app).any(|(_, clip)| payload.fits(clip)),
            Self::Audio(preset) => selected(app).any(|(_, clip)| preset.fits(clip)),
            Self::Transition(_) | Self::Behavior(..) => {
                !app.is_focused_scope_locked()
                    && selected(app).any(|(_, clip)| clip.source.has_video())
            }
            Self::Context(command) => command.enabled(app),
            Self::Camera(command) => command.enabled(app),
            Self::Canvas(command) => command.enabled(app),
            Self::Media(command) => command.enabled(app),
            Self::Timeline(command) => command.enabled(app),
            Self::Speed(command) => command.enabled(app),
            Self::Cursor(command) => command.enabled(app),
            Self::Property(command) => command.enabled(app),
            Self::VisualControl(command) => command.enabled(app),
            Self::AudioControl(command) => command.enabled(app),
            Self::Watermark(command) => command.enabled(app),
            Self::BehaviorControl(command) => command.enabled(app),
            Self::Motion(command) => command.enabled(app),
            Self::MotionPoint(command) => command.enabled(app),
            Self::Caption(command) => command.enabled(app),
            Self::Marker(command) => command.enabled(app),
            Self::AnnotationControl(command) => command.enabled(app),
            Self::Menu(command) => command.enabled(app),
            Self::Group(command) => command.enabled(app),
            Self::TransitionEdge(command) => command.enabled(app),
            Self::Narration(command) => command.enabled(app),
            Self::Crop(command) => command.enabled(app),
            Self::ClickFeedback(_) => ui::cursor_effects::can_click_feedback(app),
        }
    }

    pub fn execute(self, app: &mut EditorApp, ctx: &Context) {
        if let Self::Action(Action::Training) = self {
            crate::training_review::open(app);
            return;
        }
        if let Self::Automation(command) = self {
            command.execute(app, ctx);
            return;
        }
        if let Self::TimedLayout(command) = self {
            command.execute(app, ctx);
            return;
        }
        if let Self::Alignment(command) = self {
            command.execute(app, ctx);
            return;
        }
        // The reviewed caption transaction owns its own edit boundary.
        if let Self::Transcription(command) = self {
            command.execute(app, ctx);
            return;
        }
        if !self.enabled(app) {
            return;
        }
        app.finish_live_edit();
        match self {
            Self::Action(action) => app.execute(ctx, action),
            Self::AudioLevels(command) => command.execute(app),
            Self::SilenceReview(command) => command.execute(app, ctx),
            Self::Transcription(_) => unreachable!("handled before the generic edit boundary"),
            Self::Alignment(_) => unreachable!("handled before the generic edit boundary"),
            Self::TimedLayout(_) => unreachable!("handled before the generic edit boundary"),
            Self::Automation(_) => unreachable!("handled before the generic edit boundary"),
            Self::Tool(tool) => {
                app.state.active_tool = tool;
                app.settings.show_tools = true;
            }
            Self::Visual(payload) => {
                ui::visual_fx::apply(app, &app.state.selection.clone(), payload)
            }
            Self::Audio(preset) => ui::audio_fx::apply_to_selection(app, preset),
            Self::Transition(kind) => app.add_transition_to_selection(kind),
            Self::Behavior(kind, phase) => ui::behaviors::apply(
                app,
                &app.state.selection.clone(),
                ui::behaviors::BehaviorPreset { kind, phase },
            ),
            Self::Annotation(category, index) => {
                app.add_annotation(
                    ui::annotations::presets(category)[index].clone(),
                    None,
                    app.state.playhead,
                );
            }
            Self::Background(kind) => {
                ui::backgrounds::add_background(
                    app,
                    ui::backgrounds::preset(kind),
                    app.state.playhead,
                );
            }
            Self::Context(command) => command.execute(app, ctx),
            Self::Camera(command) => command.execute(app),
            Self::Canvas(command) => command.execute(app, ctx),
            Self::Media(command) => command.execute(app, ctx),
            Self::Timeline(command) => command.execute(app, ctx),
            Self::Speed(command) => command.execute(app, ctx),
            Self::Cursor(command) => command.execute(app, ctx),
            Self::Property(command) => command.execute(app),
            Self::VisualControl(command) => command.execute(app),
            Self::AudioControl(command) => command.execute(app),
            Self::Watermark(command) => command.execute(app),
            Self::BehaviorControl(command) => command.execute(app),
            Self::Motion(command) => command.execute(app),
            Self::MotionPoint(command) => command.execute(app),
            Self::Caption(command) => command.execute(app),
            Self::Marker(command) => command.execute(app),
            Self::AnnotationControl(command) => command.execute(app),
            Self::Menu(command) => command.execute(app, ctx),
            Self::Group(command) => command.execute(app),
            Self::TransitionEdge(command) => command.execute(app),
            Self::Narration(command) => command.execute(app),
            Self::Crop(command) => command.execute(app),
            Self::ClickFeedback(command) => ui::cursor_effects::apply_click_feedback(app, command),
        }
    }
}

pub(super) fn selected(app: &EditorApp) -> impl Iterator<Item = (ClipId, &Clip)> {
    app.state.selection.iter().filter_map(|id| {
        let at = app.project().timeline.find(*id)?;
        let track = &app.project().timeline.tracks[at.track];
        (!app.is_focused_scope_locked() && !track.locked).then_some((*id, &track.clips[at.index]))
    })
}

pub fn all() -> Vec<Command> {
    let mut result: Vec<_> = Action::offered()
        .filter(|a| *a != Action::CommandPalette)
        .map(Command::Action)
        .collect();
    result.extend(Tool::ALL.into_iter().map(Command::Tool));
    result.extend(crate::composition_levels::commands::Command::ALL.map(Command::AudioLevels));
    result.extend(crate::silence_review::commands::Command::ALL.map(Command::SilenceReview));
    result.extend(crate::transcription_review::commands::Command::ALL.map(Command::Transcription));
    result.extend(crate::alignment_review::commands::Command::ALL.map(Command::Alignment));
    result.extend(crate::timed_layout_review::commands::Command::ALL.map(Command::TimedLayout));
    result.extend(crate::automation::commands::Command::ALL.map(Command::Automation));
    result.extend(
        FxKind::ALL
            .into_iter()
            .map(|kind| Command::Visual(FxPayload::Effect(kind))),
    );
    result.extend(
        (0..ct_model::effects::COLOR_PRESETS.len())
            .map(|index| Command::Visual(FxPayload::Look(index))),
    );
    result.extend(AudioPreset::ALL.into_iter().map(Command::Audio));
    result.extend(TransitionKind::ALL.into_iter().map(Command::Transition));
    result.extend(
        ui::transitions::commands::Command::all()
            .into_iter()
            .map(Command::TransitionEdge),
    );
    for phase in BehaviorPhase::ALL {
        result.extend(
            BehaviorKind::ALL
                .into_iter()
                .map(|kind| Command::Behavior(kind, phase)),
        );
    }
    for category in [
        Category::Callouts,
        Category::Shapes,
        Category::Arrows,
        Category::Effects,
        Category::Sketches,
        Category::Visualizers,
    ] {
        result.extend(
            (0..ui::annotations::presets(category).len())
                .map(|index| Command::Annotation(category, index)),
        );
    }
    result.extend(BackgroundKind::ALL.into_iter().map(Command::Background));
    result.extend(ContextCommand::ALL.iter().copied().map(Command::Context));
    result.extend(ui::camera::Command::ALL.into_iter().map(Command::Camera));
    result.extend(
        ui::canvas::commands::Command::ALL
            .into_iter()
            .map(Command::Canvas),
    );
    result.extend(
        ui::media_bin::commands::Command::ALL
            .into_iter()
            .map(Command::Media),
    );
    result.extend(
        ui::timeline::commands::Command::ALL
            .iter()
            .copied()
            .map(Command::Timeline),
    );
    result.extend(
        ui::speed::commands::Command::ALL
            .iter()
            .copied()
            .map(Command::Speed),
    );
    result.extend(
        ui::cursor_effects::Command::ALL
            .iter()
            .copied()
            .map(Command::Cursor),
    );
    result.extend(
        ui::properties::commands::Command::ALL
            .iter()
            .copied()
            .map(Command::Property),
    );
    result.extend(
        ui::visual_fx::commands::Command::ALL
            .iter()
            .copied()
            .map(Command::VisualControl),
    );
    result.extend(
        ui::audio_fx::commands::Command::ALL
            .iter()
            .copied()
            .map(Command::AudioControl),
    );
    result.extend(
        ui::project_props::commands::Command::ALL
            .iter()
            .copied()
            .map(Command::Watermark),
    );
    result.extend(
        ui::motion_canvas::commands::Command::ALL
            .into_iter()
            .map(Command::Motion),
    );
    result.extend(
        ui::captions::commands::Command::ALL
            .into_iter()
            .map(Command::Caption),
    );
    result.extend(
        ui::markers::commands::Command::ALL
            .into_iter()
            .map(Command::Marker),
    );
    result.extend(
        ui::annotations::commands::Command::all()
            .into_iter()
            .map(Command::AnnotationControl),
    );
    result.extend(
        ui::menu_bar::commands::Command::all()
            .into_iter()
            .map(Command::Menu),
    );
    result.extend(
        ui::groups::commands::Command::ALL
            .into_iter()
            .map(Command::Group),
    );
    result.extend(
        ui::narration::commands::Command::ALL
            .iter()
            .copied()
            .map(Command::Narration),
    );
    result.extend(
        [
            ui::properties::crop::Command::Previous,
            ui::properties::crop::Command::Toggle,
            ui::properties::crop::Command::Next,
        ]
        .map(Command::Crop),
    );
    result.extend(
        [
            ui::cursor_effects::ClickFeedback::Rings,
            ui::cursor_effects::ClickFeedback::Target,
            ui::cursor_effects::ClickFeedback::SoundOn,
            ui::cursor_effects::ClickFeedback::SoundOff,
        ]
        .map(Command::ClickFeedback),
    );
    result
}

/// Disabled commands remain discoverable; execution always rechecks the context.
pub fn matches(query: &str) -> Vec<Command> {
    let mut scored: Vec<_> = all()
        .into_iter()
        .enumerate()
        .filter_map(|(index, command)| {
            fuzzy::score(query, &command.label()).map(|score| (score, index, command))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, command)| command).collect()
}
