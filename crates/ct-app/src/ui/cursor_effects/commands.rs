//! Presets reset their advertised values; style and enable commands preserve them.
use super::{ClickFeedback, Preset};
use crate::app::EditorApp;
use ct_i18n::tr;
use ct_model::cursor_effects::ClickStyle;
use ct_model::{ClipId, EditError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Highlight,
    Spotlight,
    Magnify,
    Clicks,
    Target,
    Sound,
    Smooth,
    Larger,
    Hide,
    Show,
    RemoveHighlight,
    RemoveSpotlight,
    RemoveMagnify,
    RemoveClicks,
    Feedback(ClickFeedback),
}

impl Command {
    pub const ALL: &'static [Self] = &[
        Self::Highlight,
        Self::Spotlight,
        Self::Magnify,
        Self::Clicks,
        Self::Target,
        Self::Sound,
        Self::Smooth,
        Self::Larger,
        Self::Hide,
        Self::Show,
        Self::RemoveHighlight,
        Self::RemoveSpotlight,
        Self::RemoveMagnify,
        Self::RemoveClicks,
    ];
    pub fn stable_id(self) -> &'static str {
        match self {
            Self::Highlight => "cursor.preset.highlight",
            Self::Spotlight => "cursor.preset.spotlight",
            Self::Magnify => "cursor.preset.magnify",
            Self::Clicks => "cursor.preset.clicks",
            Self::Target => "cursor.preset.target",
            Self::Sound => "cursor.preset.sound",
            Self::Smooth => "cursor.preset.smooth",
            Self::Larger => "cursor.preset.larger",
            Self::Hide => "cursor.hide",
            Self::Show => "cursor.show",
            Self::RemoveHighlight => "cursor.highlight.remove",
            Self::RemoveSpotlight => "cursor.spotlight.remove",
            Self::RemoveMagnify => "cursor.magnify.remove",
            Self::RemoveClicks => "cursor.clicks.remove",
            Self::Feedback(ClickFeedback::Rings) => "cursor.style.rings",
            Self::Feedback(ClickFeedback::Target) => "cursor.style.target",
            Self::Feedback(ClickFeedback::SoundOn) => "cursor.sound.enable",
            Self::Feedback(ClickFeedback::SoundOff) => "cursor.sound.disable",
        }
    }
    fn preset(self) -> Option<Preset> {
        Some(match self {
            Self::Highlight => Preset::Highlight,
            Self::Spotlight => Preset::Spotlight,
            Self::Magnify => Preset::Magnify,
            Self::Clicks => Preset::Clicks,
            Self::Target => Preset::Target,
            Self::Sound => Preset::Sound,
            Self::Smooth => Preset::Smooth,
            Self::Larger => Preset::Larger,
            Self::Hide => Preset::Hide,
            _ => return None,
        })
    }
    pub(super) fn from_preset(preset: Preset) -> Self {
        Self::ALL
            .iter()
            .copied()
            .find(|command| command.preset() == Some(preset))
            .expect("registered cursor preset")
    }
    pub fn label(self) -> String {
        if let Some(preset) = self.preset() {
            return ct_i18n::tr!("palette-cursor-apply-preset", name = tr(preset.label()));
        }
        let key = match self {
            Self::Show => "cursor-show",
            Self::RemoveHighlight => "palette-cursor-remove-highlight",
            Self::RemoveSpotlight => "palette-cursor-remove-spotlight",
            Self::RemoveMagnify => "palette-cursor-remove-magnify",
            Self::RemoveClicks => "palette-cursor-remove-clicks",
            Self::Feedback(ClickFeedback::Rings) => "cursor-click-style-rings",
            Self::Feedback(ClickFeedback::Target) => "cursor-click-target",
            Self::Feedback(ClickFeedback::SoundOn) => "cursor-click-sound",
            Self::Feedback(ClickFeedback::SoundOff) => "cursor-click-sound-off",
            _ => unreachable!("preset returned above"),
        };
        ct_i18n::tr!(
            "palette-named-command",
            category = tr("tool-cursor"),
            name = tr(key)
        )
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        !super::cursor_clips(app).is_empty()
    }
    pub fn execute(self, app: &mut EditorApp, _ctx: &egui::Context) {
        self.execute_on(app, &app.state.selection.clone());
    }
    pub fn execute_on(self, app: &mut EditorApp, ids: &[ClipId]) {
        let ids = super::cursor_clips_from(app, ids);
        if ids.is_empty() {
            return;
        }
        app.finish_live_edit();
        app.edit("Cursor effect", |p| {
            for id in ids {
                let r = p.timeline.find(id).ok_or(EditError::NotFound)?;
                let cursor = &mut p.timeline.tracks[r.track].clips[r.index].cursor;
                if let Some(preset) = self.preset() {
                    preset.apply(cursor);
                    continue;
                }
                match self {
                    Self::Show => cursor.hidden = false,
                    Self::RemoveHighlight => cursor.highlight = None,
                    Self::RemoveSpotlight => cursor.spotlight = None,
                    Self::RemoveMagnify => cursor.magnify = None,
                    Self::RemoveClicks => cursor.clicks = None,
                    Self::Feedback(ClickFeedback::Rings) => {
                        cursor.clicks.get_or_insert_default().style = ClickStyle::Rings
                    }
                    Self::Feedback(ClickFeedback::Target) => {
                        cursor.clicks.get_or_insert_default().style = ClickStyle::Target
                    }
                    Self::Feedback(ClickFeedback::SoundOn) => {
                        cursor.click_sound.get_or_insert_default();
                    }
                    Self::Feedback(ClickFeedback::SoundOff) => cursor.click_sound = None,
                    _ => unreachable!("preset handled above"),
                }
            }
            Ok(())
        });
    }
    pub(super) fn optional(label: &str, on: bool) -> Self {
        match (label, on) {
            ("cursor-highlight", true) => Self::Highlight,
            ("cursor-highlight", false) => Self::RemoveHighlight,
            ("cursor-spotlight", true) => Self::Spotlight,
            ("cursor-spotlight", false) => Self::RemoveSpotlight,
            ("cursor-magnify", true) => Self::Magnify,
            ("cursor-magnify", false) => Self::RemoveMagnify,
            ("cursor-clicks", true) => Self::Clicks,
            ("cursor-clicks", false) => Self::RemoveClicks,
            ("cursor-click-sound", true) => Self::Feedback(ClickFeedback::SoundOn),
            ("cursor-click-sound", false) => Self::Feedback(ClickFeedback::SoundOff),
            _ => unreachable!("known optional cursor effect"),
        }
    }
}
