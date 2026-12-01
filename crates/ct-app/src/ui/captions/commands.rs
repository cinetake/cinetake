//! Caption lifecycle commands use the selected cue on the focused timeline.
use crate::app::EditorApp;
use crate::ui::tools::Tool;
use ct_i18n::tr;
use ct_model::captions::{CaptionFade, CaptionId, CaptionMotionStyle};

pub(super) mod typewriter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Delete,
    EnableFade,
    ClearFade,
    EditFadeDurations,
    EnableTypewriter,
    ClearTypewriter,
    EditTypewriterDuration,
    EnableSlideIn,
    ClearSlideIn,
    /// Entrance motion of the selected cue.
    SetMotion(CaptionMotionStyle),
    ClearMotion,
}
impl Command {
    pub const ALL: [Self; 14] = [
        Self::Delete,
        Self::EnableFade,
        Self::ClearFade,
        Self::EditFadeDurations,
        Self::EnableTypewriter,
        Self::ClearTypewriter,
        Self::EditTypewriterDuration,
        Self::EnableSlideIn,
        Self::ClearSlideIn,
        Self::SetMotion(CaptionMotionStyle::Pop),
        Self::SetMotion(CaptionMotionStyle::Grow),
        Self::SetMotion(CaptionMotionStyle::Bounce),
        Self::SetMotion(CaptionMotionStyle::Rise),
        Self::ClearMotion,
    ];
    pub fn label(self) -> String {
        match self {
            Self::Delete => tr("cap-delete"),
            Self::EditFadeDurations => tr("cap-fade-durations-edit"),
            Self::EnableTypewriter | Self::ClearTypewriter => ct_i18n::tr!(
                "palette-named-command",
                category = tr("tool-captions"),
                name = tr(if self == Self::EnableTypewriter {
                    "cap-typewriter-enable"
                } else {
                    "cap-typewriter-clear"
                })
            ),
            Self::EnableSlideIn | Self::ClearSlideIn => ct_i18n::tr!(
                "palette-named-command",
                category = tr("tool-captions"),
                name = tr(if self == Self::EnableSlideIn {
                    "cap-slide-in-enable"
                } else {
                    "cap-slide-in-clear"
                })
            ),
            Self::EditTypewriterDuration => ct_i18n::tr!(
                "palette-named-command",
                category = tr("tool-captions"),
                name = tr("cap-typewriter-duration-edit")
            ),
            Self::SetMotion(_) | Self::ClearMotion => {
                let style = match self {
                    Self::SetMotion(style) => style.label(),
                    _ => "cap-animation-none",
                };
                ct_i18n::tr!(
                    "palette-named-command",
                    category = tr("tool-captions"),
                    name = format!("{} · {}", tr("cap-motion"), tr(style))
                )
            }
            Self::EnableFade | Self::ClearFade => {
                let preset = if self == Self::EnableFade {
                    "cap-animation-fade"
                } else {
                    "cap-animation-none"
                };
                ct_i18n::tr!(
                    "palette-named-command",
                    category = tr("tool-captions"),
                    name = format!("{} · {}", tr("cap-animation"), tr(preset))
                )
            }
        }
    }
    pub fn stable_id(self) -> &'static str {
        match self {
            Self::Delete => "caption.delete",
            Self::EnableFade => "caption.fade.enable",
            Self::ClearFade => "caption.fade.clear",
            Self::EditFadeDurations => "caption.fade.durations",
            Self::EnableTypewriter => "caption.typewriter.enable",
            Self::ClearTypewriter => "caption.typewriter.clear",
            Self::EditTypewriterDuration => "caption.typewriter.duration",
            Self::EnableSlideIn => "caption.slide_in.enable",
            Self::ClearSlideIn => "caption.slide_in.clear",
            Self::SetMotion(CaptionMotionStyle::Pop) => "caption.motion.pop",
            Self::SetMotion(CaptionMotionStyle::Grow) => "caption.motion.grow",
            Self::SetMotion(CaptionMotionStyle::Bounce) => "caption.motion.bounce",
            Self::SetMotion(CaptionMotionStyle::Rise) => "caption.motion.rise",
            Self::ClearMotion => "caption.motion.clear",
        }
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        app.state
            .timeline
            .captions
            .selected
            .is_some_and(|id| self.enabled_for(app, id))
    }
    pub fn enabled_for(self, app: &EditorApp, id: CaptionId) -> bool {
        if self == Self::EditTypewriterDuration {
            return super::typewriter_duration::can_reveal(app, id);
        }
        if matches!(self, Self::EnableTypewriter | Self::ClearTypewriter) {
            return typewriter::enabled_for(
                app,
                id,
                self == Self::EnableTypewriter,
                typewriter::Style::Typewriter,
            );
        }
        if let Some(style) = self.motion() {
            return super::motion::enabled_for(app, id, style);
        }
        if matches!(self, Self::EnableSlideIn | Self::ClearSlideIn) {
            return typewriter::enabled_for(
                app,
                id,
                self == Self::EnableSlideIn,
                typewriter::Style::SlideIn,
            );
        }
        if app.is_focused_scope_locked() {
            return false;
        }
        if self != Self::Delete
            && (app.is_dragging_edit() || app.state.timeline.captions.selected != Some(id))
        {
            return false;
        }
        let Some(cue) = app.project().timeline.captions.cue(id) else {
            return false;
        };
        match self {
            Self::Delete => true,
            Self::EnableFade => cue.fade.is_none(),
            Self::ClearFade | Self::EditFadeDurations => cue.fade.is_some(),
            Self::EnableTypewriter
            | Self::ClearTypewriter
            | Self::EditTypewriterDuration
            | Self::EnableSlideIn
            | Self::ClearSlideIn
            | Self::SetMotion(_)
            | Self::ClearMotion => unreachable!("handled above"),
        }
    }
    /// The entrance a motion command chooses (`Some(None)`: no motion).
    fn motion(self) -> Option<Option<CaptionMotionStyle>> {
        match self {
            Self::SetMotion(style) => Some(Some(style)),
            Self::ClearMotion => Some(None),
            _ => None,
        }
    }
    pub fn execute(self, app: &mut EditorApp) {
        if let Some(id) = app.state.timeline.captions.selected {
            self.execute_for(app, id);
        }
    }
    pub fn execute_for(self, app: &mut EditorApp, id: CaptionId) {
        if self == Self::EditTypewriterDuration {
            super::typewriter_duration::reveal(app, id);
            return;
        }
        if matches!(self, Self::EnableTypewriter | Self::ClearTypewriter) {
            typewriter::execute(app, id, self == Self::EnableTypewriter, &self.label());
            return;
        }
        if let Some(style) = self.motion() {
            super::motion::set_style(app, id, style, &self.label());
            return;
        }
        if matches!(self, Self::EnableSlideIn | Self::ClearSlideIn) {
            typewriter::execute_for(
                app,
                id,
                self == Self::EnableSlideIn,
                &self.label(),
                typewriter::Style::SlideIn,
            );
            return;
        }
        if !self.enabled_for(app, id) {
            return;
        }
        app.finish_live_edit();
        match self {
            Self::Delete => {
                if app
                    .edit(&self.label(), |project| {
                        project.timeline.captions.cues.retain(|cue| cue.id != id);
                        Ok(())
                    })
                    .is_some()
                    && app.state.timeline.captions.selected == Some(id)
                {
                    super::select(app, None);
                }
            }
            Self::EnableFade | Self::ClearFade => {
                super::change(app, id, false, |cue| {
                    cue.fade = (self == Self::EnableFade)
                        .then(|| CaptionFade::preset(cue.end - cue.start));
                });
                super::fade_durations::sync(app);
            }
            Self::EditFadeDurations => {
                if super::fade_durations::values(app).is_some()
                    || super::fade_durations::open(app, id)
                {
                    if let Some(draft) = &mut app.state.caption_fade {
                        draft.reveal_entry = true;
                    }
                    app.state.active_tool = Tool::Captions;
                    app.settings.show_tools = true;
                }
            }
            Self::EnableTypewriter
            | Self::ClearTypewriter
            | Self::EditTypewriterDuration
            | Self::EnableSlideIn
            | Self::ClearSlideIn
            | Self::SetMotion(_)
            | Self::ClearMotion => unreachable!("handled above"),
        }
    }
}

#[cfg(test)]
#[path = "commands/id_tests.rs"]
mod id_tests;
