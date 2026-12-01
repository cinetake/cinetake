//! Discrete motion operations shared by the properties controls and the palette.
use crate::app::EditorApp;
use ct_i18n::tr;
use ct_model::{Clip, ClipId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    RemovePath,
    AddCornerKeys,
    RemoveCornerKeys,
    RemoveCorners,
}

impl Command {
    pub const ALL: [Self; 4] = [
        Self::RemovePath,
        Self::AddCornerKeys,
        Self::RemoveCornerKeys,
        Self::RemoveCorners,
    ];
    pub fn stable_id(self) -> &'static str {
        match self {
            Self::RemovePath => "motion.remove_path",
            Self::AddCornerKeys => "motion.add_corner_keys",
            Self::RemoveCornerKeys => "motion.remove_corner_keys",
            Self::RemoveCorners => "motion.remove_corners",
        }
    }
    pub fn label(self) -> String {
        tr(match self {
            Self::RemovePath => "path-remove",
            Self::AddCornerKeys => "corner-keyframe",
            Self::RemoveCornerKeys => "corner-remove-keyframe",
            Self::RemoveCorners => "corner-remove",
        })
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        let Some(clip) = selected(app) else {
            return false;
        };
        let local = app.local_time(clip);
        match self {
            Self::RemovePath => clip.transform.motion_path.is_some(),
            Self::RemoveCorners => clip.transform.corner_pin.is_some(),
            Self::AddCornerKeys => clip.transform.corner_pin.as_ref().is_some_and(|pin| {
                pin.points
                    .iter()
                    .any(|point| !point.keyframes.iter().any(|key| key.time == local))
            }),
            Self::RemoveCornerKeys => clip.transform.corner_pin.as_ref().is_some_and(|pin| {
                pin.points
                    .iter()
                    .any(|point| point.keyframes.iter().any(|key| key.time == local))
            }),
        }
    }
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        let clip = selected(app).unwrap();
        let id = clip.id;
        let local = app.local_time(clip);
        app.finish_live_edit();
        app.edit(&self.label(), |project| {
            let at = project
                .timeline
                .find(id)
                .ok_or(ct_model::EditError::NotFound)?;
            let transform = &mut project.timeline.tracks[at.track].clips[at.index].transform;
            match self {
                Self::RemovePath => transform.motion_path = None,
                Self::RemoveCorners => transform.corner_pin = None,
                Self::AddCornerKeys | Self::RemoveCornerKeys => {
                    if let Some(pin) = &mut transform.corner_pin {
                        for point in &mut pin.points {
                            if self == Self::AddCornerKeys {
                                point.add_keyframe(local);
                            } else {
                                point.remove_keyframe(local);
                            }
                        }
                    }
                }
            }
            Ok(())
        });
        if matches!(self, Self::RemovePath | Self::RemoveCorners) {
            let active = match app.state.canvas.motion_edit {
                Some(super::MotionEdit::Draw(active) | super::MotionEdit::Path(active))
                    if self == Self::RemovePath =>
                {
                    Some(active)
                }
                Some(super::MotionEdit::Corners(active)) if self == Self::RemoveCorners => {
                    Some(active)
                }
                _ => None,
            };
            if active == Some(id) {
                app.state.canvas.motion_edit = None;
            }
        }
    }
}

pub(super) fn selected(app: &EditorApp) -> Option<&Clip> {
    if app.is_focused_scope_locked() {
        return None;
    }
    let [id] = app.state.selection.as_slice() else {
        return None;
    };
    let at = app.project().timeline.find(*id)?;
    let track = &app.project().timeline.tracks[at.track];
    (!track.locked && track.clips[at.index].source.has_video()).then_some(&track.clips[at.index])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovePoint {
    document: u64,
    revision: u64,
    clip: ClipId,
    index: usize,
}
impl RemovePoint {
    pub fn stable_id(self) -> String {
        format!(
            "motion.remove_point.{}.{}.{}.{}",
            self.document, self.revision, self.clip.0, self.index
        )
    }
    pub fn for_selection(app: &EditorApp) -> Vec<Self> {
        let Some(clip) = selected(app) else {
            return Vec::new();
        };
        clip.transform
            .motion_path
            .as_ref()
            .map_or_else(Vec::new, |path| {
                (0..path.points.len())
                    .map(|index| Self {
                        document: app.doc.instance_id(),
                        revision: app.doc.editor.revision(),
                        clip: clip.id,
                        index,
                    })
                    .collect()
            })
    }
    pub fn label(self) -> String {
        ct_i18n::tr!(
            "palette-motion-point-remove",
            index = (self.index + 1) as i64
        )
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        self.document == app.doc.instance_id()
            && self.revision == app.doc.editor.revision()
            && selected(app).is_some_and(|clip| {
                clip.id == self.clip
                    && clip
                        .transform
                        .motion_path
                        .as_ref()
                        .is_some_and(|path| self.index < path.points.len())
            })
    }
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        app.finish_live_edit();
        app.edit(&self.label(), |project| {
            let at = project
                .timeline
                .find(self.clip)
                .ok_or(ct_model::EditError::NotFound)?;
            if let Some(path) = &mut project.timeline.tracks[at.track].clips[at.index]
                .transform
                .motion_path
            {
                path.points.remove(self.index);
            }
            Ok(())
        });
    }
}
