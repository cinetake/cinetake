//! Locale-independent identities for coverage auditing and command consumers.
use super::Command;
impl Command {
    pub fn stable_id(self) -> String {
        match self {
            Self::Action(command) => format!("action.{}", command.label_id()),
            Self::AudioLevels(command) => command.stable_id().into(),
            Self::SilenceReview(command) => command.stable_id().into(),
            Self::Transcription(command) => command.stable_id().into(),
            Self::Alignment(command) => command.stable_id().into(),
            Self::TimedLayout(command) => command.stable_id().into(),
            Self::Automation(command) => command.stable_id().into(),
            Self::Tool(tool) => format!("tool.{}", tool.label_id()),
            Self::Visual(crate::ui::visual_fx::FxPayload::Effect(kind)) => {
                format!("visual.add.{}", kind.label())
            }
            Self::Visual(crate::ui::visual_fx::FxPayload::Look(index)) => {
                format!("visual.look.{index}")
            }
            Self::Audio(preset) => format!("audio.preset.{}", preset.label()),
            Self::Transition(kind) => format!("transition.both.{kind:?}"),
            Self::TransitionEdge(command) => command.stable_id(),
            Self::Behavior(kind, phase) => {
                format!("behavior.add.{}.{}", kind.label(), phase.label())
            }
            Self::Annotation(category, index) => {
                format!("annotation.preset.{}.{index}", category.label())
            }
            Self::Background(kind) => format!("background.{kind:?}"),
            Self::Crop(command) => format!("crop.{command:?}"),
            Self::ClickFeedback(command) => format!("cursor.feedback.{command:?}"),
            Self::Context(command) => format!("context.{command:?}"),
            Self::Camera(command) => format!("camera.{command:?}"),
            Self::Canvas(command) => command.stable_id(),
            Self::Media(command) => command.stable_id(),
            Self::Timeline(command) => command.stable_id().into(),
            Self::Speed(command) => command.stable_id().into(),
            Self::Cursor(command) => command.stable_id().into(),
            Self::Property(command) => command.stable_id(),
            Self::VisualControl(command) => command.stable_id(),
            Self::AudioControl(command) => command.stable_id(),
            Self::Watermark(command) => command.stable_id(),
            Self::BehaviorControl(command) => command.stable_id(),
            Self::Motion(command) => command.stable_id().into(),
            Self::MotionPoint(command) => command.stable_id(),
            Self::Caption(command) => command.stable_id().into(),
            Self::Marker(command) => command.stable_id().into(),
            Self::AnnotationControl(command) => command.stable_id(),
            Self::Menu(command) => command.stable_id(),
            Self::Group(command) => command.stable_id().into(),
            Self::Narration(command) => command.stable_id().into(),
        }
    }
}
