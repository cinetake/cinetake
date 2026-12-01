use super::*;
use ct_model::{
    EditError,
    camera::{CameraView, CompositionCamera},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Open,
    Enable,
    Remove,
    Reset,
    AddKey,
    RemoveKey,
    PreviousKey,
    NextKey,
    TrackFollow,
    TrackFixed,
    CaptionsFollow,
    CaptionsFixed,
}

impl Command {
    pub const ALL: [Self; 12] = [
        Self::Open,
        Self::Enable,
        Self::Remove,
        Self::Reset,
        Self::AddKey,
        Self::RemoveKey,
        Self::PreviousKey,
        Self::NextKey,
        Self::TrackFollow,
        Self::TrackFixed,
        Self::CaptionsFollow,
        Self::CaptionsFixed,
    ];
    pub fn label(self) -> String {
        tr(match self {
            Self::Open => "camera-open",
            Self::Enable => "camera-enable",
            Self::Remove => "camera-remove",
            Self::Reset => "camera-reset",
            Self::AddKey => "camera-add-key",
            Self::RemoveKey => "camera-remove-key",
            Self::PreviousKey => "camera-previous-key",
            Self::NextKey => "camera-next-key",
            Self::TrackFollow => "camera-selected-track-follow",
            Self::TrackFixed => "camera-selected-track-fixed",
            Self::CaptionsFollow => "camera-captions-follow",
            Self::CaptionsFixed => "camera-captions-fixed",
        })
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        let camera = app.project().timeline.camera.as_ref();
        if self == Self::Open {
            return true;
        }
        if matches!(self, Self::PreviousKey | Self::NextKey) {
            return self.neighbor(app).is_some();
        }
        if app.is_focused_scope_locked() {
            return false;
        }
        match self {
            Self::Enable => camera.is_none(),
            Self::Remove | Self::Reset => camera.is_some(),
            Self::AddKey => camera.is_some_and(|c| !c.view.has_keyframe_at(app.state.playhead)),
            Self::RemoveKey => camera.is_some_and(|c| c.view.has_keyframe_at(app.state.playhead)),
            Self::TrackFollow | Self::TrackFixed => app
                .project()
                .timeline
                .tracks
                .get(app.state.focused_track)
                .is_some_and(|track| {
                    !track.locked && track.camera_exempt == (self == Self::TrackFollow)
                }),
            Self::CaptionsFollow => !app.project().timeline.captions.camera_follow,
            Self::CaptionsFixed => app.project().timeline.captions.camera_follow,
            _ => false,
        }
    }
    fn neighbor(self, app: &EditorApp) -> Option<Time> {
        let keys = &app.project().timeline.camera.as_ref()?.view.keyframes;
        if self == Self::PreviousKey {
            keys.iter()
                .map(|key| key.time)
                .filter(|time| *time < app.state.playhead)
                .max()
        } else {
            keys.iter()
                .map(|key| key.time)
                .filter(|time| *time > app.state.playhead)
                .min()
        }
    }
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        super::open(app);
        if matches!(self, Self::PreviousKey | Self::NextKey) {
            if let Some(time) = self.neighbor(app) {
                super::seek(app, time);
            }
            return;
        }
        match self {
            Self::TrackFollow | Self::TrackFixed => {
                set_track_follow(app, app.state.focused_track, self == Self::TrackFollow);
                return;
            }
            Self::CaptionsFollow | Self::CaptionsFixed => {
                set_captions_follow(app, self == Self::CaptionsFollow);
                return;
            }
            Self::Open => return,
            _ => {}
        }
        app.player.pause();
        app.state.preview_time = None;
        let time = app.state.playhead;
        app.edit(&self.label(), |project| {
            if self == Self::Enable {
                project.timeline.camera = Some(CompositionCamera::default());
                return Ok(());
            }
            if self == Self::Remove {
                project.timeline.camera = None;
                return Ok(());
            }
            let camera = project
                .timeline
                .camera
                .as_mut()
                .ok_or(EditError::NotFound)?;
            match self {
                Self::Reset => camera.view.set_at(time, CameraView::default(), false),
                Self::AddKey => camera.view.add_keyframe(time),
                Self::RemoveKey => {
                    camera.view.remove_keyframe(time);
                }
                _ => {}
            }
            camera.validate().map_err(EditError::Camera)?;
            Ok(())
        });
    }
}

pub(super) fn set_track_follow(app: &mut EditorApp, index: usize, follow: bool) {
    if app.is_focused_scope_locked() {
        return;
    }
    app.edit("Track camera following", |project| {
        let track = project
            .timeline
            .tracks
            .get_mut(index)
            .ok_or(EditError::NotFound)?;
        if track.locked {
            return Err(EditError::Locked);
        }
        track.camera_exempt = !follow;
        Ok(())
    });
}
pub(super) fn set_captions_follow(app: &mut EditorApp, follow: bool) {
    if app.is_focused_scope_locked() {
        return;
    }
    app.edit("Caption camera following", |project| {
        project.timeline.captions.camera_follow = follow;
        Ok(())
    });
}
