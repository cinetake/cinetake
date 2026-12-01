//! Audio effect removal, pitch and channel operations shared by properties and the
//! palette.
use crate::{app::EditorApp, ui::properties::commands::selected_clip};
use ct_i18n::tr;
use ct_model::audio::ChannelMode;
use ct_model::{Clip, EditError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    NoiseRemoval,
    Equalizer,
    Leveling,
    Normalize,
    Compressor,
    Limiter,
}
impl Effect {
    pub fn label(self) -> &'static str {
        match self {
            Self::NoiseRemoval => "audio-noise-removal",
            Self::Equalizer => "audio-equalizer",
            Self::Leveling => "audio-leveling",
            Self::Normalize => "audio-normalize",
            Self::Compressor => "audio-compressor",
            Self::Limiter => "audio-limiter",
        }
    }
    fn active(self, clip: &Clip) -> bool {
        let fx = &clip.audio.effects;
        match self {
            Self::NoiseRemoval => fx.noise_removal.is_some(),
            Self::Equalizer => fx.equalizer.is_some(),
            Self::Leveling => fx.leveling.is_some(),
            Self::Normalize => fx.normalize.is_some(),
            Self::Compressor => fx.compressor.is_some(),
            Self::Limiter => fx.limiter.is_some(),
        }
    }
}

/// Message ID of a channel mode's name.
pub fn channel_label(mode: ChannelMode) -> &'static str {
    match mode {
        ChannelMode::Stereo => "audio-channels-stereo",
        ChannelMode::LeftToBoth => "audio-channels-left",
        ChannelMode::RightToBoth => "audio-channels-right",
        ChannelMode::MonoSum => "audio-channels-mono",
    }
}

fn channel_id(mode: ChannelMode) -> &'static str {
    match mode {
        ChannelMode::Stereo => "stereo",
        ChannelMode::LeftToBoth => "left",
        ChannelMode::RightToBoth => "right",
        ChannelMode::MonoSum => "mono",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Remove(Effect),
    ResetPitch,
    KeepPitch,
    AllowPitch,
    /// Plays the clip's source channels as `ChannelMode` says.
    Channels(ChannelMode),
}
impl Command {
    pub const ALL: &'static [Self] = &[
        Self::Remove(Effect::NoiseRemoval),
        Self::Remove(Effect::Equalizer),
        Self::Remove(Effect::Leveling),
        Self::Remove(Effect::Normalize),
        Self::Remove(Effect::Compressor),
        Self::Remove(Effect::Limiter),
        Self::ResetPitch,
        Self::KeepPitch,
        Self::AllowPitch,
        Self::Channels(ChannelMode::Stereo),
        Self::Channels(ChannelMode::LeftToBoth),
        Self::Channels(ChannelMode::RightToBoth),
        Self::Channels(ChannelMode::MonoSum),
    ];
    pub fn stable_id(self) -> String {
        match self {
            Self::Remove(effect) => format!("audio.remove.{}", effect.label()),
            Self::ResetPitch => "audio.pitch.reset".into(),
            Self::KeepPitch => "audio.pitch.keep".into(),
            Self::AllowPitch => "audio.pitch.allow".into(),
            Self::Channels(mode) => format!("audio.channels.{}", channel_id(mode)),
        }
    }
    pub fn label(self) -> String {
        match self {
            Self::Remove(effect) => {
                ct_i18n::tr!("palette-audio-remove", effect = tr(effect.label()))
            }
            Self::ResetPitch => tr("palette-audio-reset-pitch"),
            Self::KeepPitch => tr("audio-keep-pitch"),
            Self::AllowPitch => tr("palette-audio-allow-pitch"),
            Self::Channels(mode) => {
                ct_i18n::tr!("palette-audio-channels", mode = tr(channel_label(mode)))
            }
        }
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        let Some(clip) = selected_clip(app).filter(|clip| clip.source.has_audio()) else {
            return false;
        };
        match self {
            Self::Remove(effect) => effect.active(clip),
            Self::ResetPitch => clip.audio.pitch != 0.0,
            Self::KeepPitch => !clip.speed.is_normal() && !clip.audio.keep_pitch,
            Self::AllowPitch => !clip.speed.is_normal() && clip.audio.keep_pitch,
            Self::Channels(mode) => clip.audio.channels != mode,
        }
    }
    fn apply(self, clip: &mut Clip) {
        let fx = &mut clip.audio.effects;
        match self {
            Self::Remove(Effect::NoiseRemoval) => fx.noise_removal = None,
            Self::Remove(Effect::Equalizer) => fx.equalizer = None,
            Self::Remove(Effect::Leveling) => fx.leveling = None,
            Self::Remove(Effect::Normalize) => fx.normalize = None,
            Self::Remove(Effect::Compressor) => fx.compressor = None,
            Self::Remove(Effect::Limiter) => fx.limiter = None,
            Self::ResetPitch => clip.audio.pitch = 0.0,
            Self::KeepPitch => clip.audio.keep_pitch = true,
            Self::AllowPitch => clip.audio.keep_pitch = false,
            Self::Channels(mode) => clip.audio.channels = mode,
        }
    }
    /// Applies the command to the selected clip as one undo step (nothing on a locked
    /// track or when it would change nothing).
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        let id = selected_clip(app).unwrap().id;
        app.finish_live_edit();
        app.edit(&self.label(), |project| {
            let at = project.timeline.find(id).ok_or(EditError::NotFound)?;
            self.apply(&mut project.timeline.tracks[at.track].clips[at.index]);
            Ok(())
        });
    }
}

/// A pitch double-click includes its first press in the existing live gesture.
pub(super) fn reset_pitch_gesture(app: &mut EditorApp, since: Option<u64>) {
    let Some(id) = selected_clip(app)
        .filter(|clip| clip.source.has_audio())
        .map(|clip| clip.id)
    else {
        return;
    };
    app.reopen_live_edit(since, "Change pitch");
    app.edit_clip_live("Change pitch", id, |clip| Command::ResetPitch.apply(clip));
    app.finish_live_edit();
}
