use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomCommand {
    Open,
    Fit,
    Remove,
    Suggest,
}

impl ZoomCommand {
    pub const ALL: [Self; 4] = [Self::Open, Self::Fit, Self::Remove, Self::Suggest];

    pub fn stable_id(self) -> String {
        match self {
            Self::Open => "clip-zoom.open",
            Self::Fit => "clip-zoom.fit",
            Self::Remove => "clip-zoom.remove",
            Self::Suggest => "clip-zoom.suggest",
        }
        .into()
    }

    pub fn label(self) -> String {
        tr(match self {
            Self::Open => "camera-clip-zoom",
            Self::Fit => "palette-clip-zoom-fit",
            Self::Remove => "zoom-remove",
            Self::Suggest => "zoom-auto-apply",
        })
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        if self == Self::Open {
            return true;
        }
        if app.is_focused_scope_locked() {
            return false;
        }
        let Some(clip) = target_clip(app) else {
            return false;
        };
        if app
            .project()
            .timeline
            .find(clip.id)
            .is_none_or(|at| app.project().timeline.tracks[at.track].locked)
        {
            return false;
        }
        !matches!(self, Self::Suggest)
            || (!clip.is_still() && crate::ui::cursor_effects::has_cursor_data(app, &clip))
    }
    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        app.finish_live_edit();
        crate::ui::camera::open_clip_zoom(app);
        if self == Self::Open {
            return;
        }
        let Some(clip) = target_clip(app) else {
            return;
        };
        match self {
            Self::Open => {}
            Self::Fit => {
                apply_view(app, &clip, View::full(app.canvas_size()));
                app.finish_live_edit();
            }
            Self::Remove => remove_zoom(app, &clip),
            Self::Suggest => auto_zoom(app, &clip),
        }
    }
}
