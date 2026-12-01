//! Discrete base-property edits shared by the property rows and command palette.

use crate::app::EditorApp;
use ct_i18n::tr;
use ct_model::{Animatable, Clip, EditError, Lerp, Time, zoom::sync_zoom_rest};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Property {
    Position,
    Scale,
    Rotation,
    Opacity,
    Volume,
}

impl Property {
    pub fn label(self) -> String {
        tr(match self {
            Self::Position => "palette-property-position",
            Self::Scale => "prop-scale",
            Self::Rotation => "prop-rotation",
            Self::Opacity => "prop-opacity",
            Self::Volume => "prop-volume",
        })
    }
    fn id(self) -> &'static str {
        match self {
            Self::Position => "position",
            Self::Scale => "scale",
            Self::Rotation => "rotation",
            Self::Opacity => "opacity",
            Self::Volume => "volume",
        }
    }
    pub fn has_key(self, clip: &Clip, time: Time) -> bool {
        match self {
            Self::Position => clip.transform.position.has_keyframe_at(time),
            Self::Scale => clip.transform.scale.has_keyframe_at(time),
            Self::Rotation => clip.transform.rotation.has_keyframe_at(time),
            Self::Opacity => clip.transform.opacity.has_keyframe_at(time),
            Self::Volume => clip.audio.volume.has_keyframe_at(time),
        }
    }
    fn set_key(self, clip: &mut Clip, time: Time, add: bool) {
        fn set<T: Lerp + PartialEq>(channel: &mut Animatable<T>, time: Time, add: bool) {
            if add {
                channel.add_keyframe(time);
            } else {
                channel.remove_keyframe(time);
            }
        }
        sync_zoom_rest(&mut clip.transform);
        match self {
            Self::Position => set(&mut clip.transform.position, time, add),
            Self::Scale => set(&mut clip.transform.scale, time, add),
            Self::Rotation => set(&mut clip.transform.rotation, time, add),
            Self::Opacity => set(&mut clip.transform.opacity, time, add),
            Self::Volume => set(&mut clip.audio.volume, time, add),
        }
        sync_zoom_rest(&mut clip.transform);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Reset,
    AddKey(Property),
    RemoveKey(Property),
}

impl Command {
    pub const ALL: &'static [Self] = &[
        Self::Reset,
        Self::AddKey(Property::Position),
        Self::RemoveKey(Property::Position),
        Self::AddKey(Property::Scale),
        Self::RemoveKey(Property::Scale),
        Self::AddKey(Property::Rotation),
        Self::RemoveKey(Property::Rotation),
        Self::AddKey(Property::Opacity),
        Self::RemoveKey(Property::Opacity),
        Self::AddKey(Property::Volume),
        Self::RemoveKey(Property::Volume),
    ];
    pub fn stable_id(self) -> String {
        match self {
            Self::Reset => "properties.reset".into(),
            Self::AddKey(p) => format!("properties.{}.key.add", p.id()),
            Self::RemoveKey(p) => format!("properties.{}.key.remove", p.id()),
        }
    }
    pub fn label(self) -> String {
        match self {
            Self::Reset => tr("prop-reset"),
            Self::AddKey(property) => {
                ct_i18n::tr!("palette-property-key-add", property = property.label())
            }
            Self::RemoveKey(property) => {
                ct_i18n::tr!("palette-property-key-remove", property = property.label())
            }
        }
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        let Some(clip) = selected_clip(app) else {
            return false;
        };
        match self {
            Self::Reset => true,
            Self::AddKey(property) | Self::RemoveKey(property) => {
                let compatible = if property == Property::Volume {
                    clip.source.has_audio()
                } else {
                    clip.source.has_video()
                };
                compatible
                    && property.has_key(clip, app.local_time(clip))
                        == matches!(self, Self::RemoveKey(_))
            }
        }
    }
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        let clip = selected_clip(app).unwrap();
        let (id, local) = (clip.id, app.local_time(clip));
        app.finish_live_edit();
        app.edit(&self.label(), |project| {
            let at = project.timeline.find(id).ok_or(EditError::NotFound)?;
            let clip = &mut project.timeline.tracks[at.track].clips[at.index];
            match self {
                Self::Reset => {
                    clip.transform.position = Animatable::constant([0.0; 2]);
                    clip.transform.scale = Animatable::constant(1.0);
                    clip.transform.rotation = Animatable::constant(0.0);
                    clip.transform.opacity = Animatable::constant(1.0);
                    clip.transform.crop = Animatable::constant([0.0; 4]);
                    clip.transform.zoom_rest = None;
                    clip.audio.volume = Animatable::constant(1.0);
                }
                Self::AddKey(property) => property.set_key(clip, local, true),
                Self::RemoveKey(property) => property.set_key(clip, local, false),
            }
            Ok(())
        });
    }
}

/// Property controls address one selected clip and never bypass an ancestor lock.
pub(crate) fn selected_clip(app: &EditorApp) -> Option<&Clip> {
    if app.is_focused_scope_locked() {
        return None;
    }
    let [id] = app.state.selection.as_slice() else {
        return None;
    };
    let at = app.project().timeline.find(*id)?;
    let track = &app.project().timeline.tracks[at.track];
    (!track.locked).then_some(&track.clips[at.index])
}
