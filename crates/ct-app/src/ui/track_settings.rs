//! Track name and row height are a single cancellable edit in the current scope.

use super::widgets::accessible_name;
use crate::app::EditorApp;
use crate::ui::direction::ShowMirrored as _;
use ct_i18n::tr;
use ct_model::{ClipId, EditError, EditResult, Project, Track, TrackId};
use egui::{Context, Id, Modal};

pub struct Draft {
    track: TrackId,
    path: Vec<ClipId>,
    pub name: String,
    pub height: u16,
    pub camera_follow: bool,
    focus_name: bool,
}

impl Draft {
    pub fn from_track(track: &Track, path: Vec<ClipId>) -> Self {
        Self {
            track: track.id,
            path,
            name: track.name.clone().unwrap_or_default(),
            height: track.display_height() as u16,
            camera_follow: !track.camera_exempt,
            focus_name: true,
        }
    }

    pub fn apply(&self, project: &mut Project) -> EditResult<()> {
        let track = project
            .timeline
            .tracks
            .iter_mut()
            .find(|track| track.id == self.track)
            .ok_or(EditError::NotFound)?;
        if track.locked && self.camera_follow == track.camera_exempt {
            return Err(EditError::Locked);
        }
        let name = self.name.trim();
        track.name = (!name.is_empty()).then(|| name.to_owned());
        track.set_display_height(self.height);
        track.camera_exempt = !self.camera_follow;
        Ok(())
    }
}

pub fn open(app: &mut EditorApp, index: usize) {
    app.finish_live_edit();
    app.state.track_settings = app
        .project()
        .timeline
        .tracks
        .get(index)
        .map(|track| Draft::from_track(track, app.doc.editor.path().to_vec()));
}

pub fn show(ctx: &Context, app: &mut EditorApp) {
    let Some(mut draft) = app.state.track_settings.take() else {
        return;
    };
    if draft.path != app.doc.editor.path()
        || !app
            .project()
            .timeline
            .tracks
            .iter()
            .any(|t| t.id == draft.track)
    {
        return;
    }
    let mut apply = false;
    let mut cancel = false;
    let modal = Modal::new(Id::new("track_settings")).show_mirrored(ctx, |ui| {
        ui.set_width(360.0);
        ui.heading(tr("track-settings-title"));
        ui.label(tr("track-settings-hint"));
        ui.add_space(8.0);
        ui.label(tr("track-settings-name"));
        let response = ui.add(
            egui::TextEdit::singleline(&mut draft.name)
                .desired_width(f32::INFINITY)
                .hint_text(tr("track-settings-default-name")),
        );
        accessible_name(&response, &tr("track-settings-name"));
        if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(&draft.name) {
            app.fonts.ensure_cjk(ctx, app.settings.effective_language());
        }
        if draft.focus_name {
            response.request_focus();
            draft.focus_name = false;
        }
        if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            apply = true;
        }
        ui.label(tr("track-settings-height"));
        let response = ui.add(egui::Slider::new(
            &mut draft.height,
            Track::DEFAULT_HEIGHT..=Track::MAX_HEIGHT,
        ));
        accessible_name(&response, &tr("track-settings-height"));
        if ui.button(tr("track-settings-reset-height")).clicked() {
            draft.height = Track::DEFAULT_HEIGHT;
        }
        let unlocked = !app.is_focused_scope_locked()
            && app
                .project()
                .timeline
                .tracks
                .iter()
                .find(|track| track.id == draft.track)
                .is_some_and(|track| !track.locked);
        ui.add_enabled(
            unlocked,
            egui::Checkbox::new(&mut draft.camera_follow, tr("camera-follow")),
        );
        ui.separator();
        ui.horizontal(|ui| {
            apply |= ui.button(tr("track-settings-apply")).clicked();
            cancel = ui.button(tr("dialog-cancel")).clicked();
        });
    });
    if apply
        && app
            .edit(&tr("track-settings-apply"), |p| draft.apply(p))
            .is_some()
    {
        return;
    }
    if !cancel && !modal.should_close() {
        app.state.track_settings = Some(draft);
    }
}
