//! Discrete timeline commands resolve scoped identities immediately before editing.
use crate::app::EditorApp;
use crate::ui::direction::ShowMirrored as _;
use ct_i18n::tr;
use ct_model::{ClipId, EditError, TrackId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackTarget {
    document: u64,
    identity_epoch: u64,
    path: Vec<ClipId>,
    id: TrackId,
}

impl TrackTarget {
    pub fn at(app: &EditorApp, index: usize) -> Option<Self> {
        Some(Self {
            document: app.doc.instance_id(),
            identity_epoch: app.doc.editor.identity_epoch(),
            path: app.doc.editor.path().to_vec(),
            id: app.project().timeline.tracks.get(index)?.id,
        })
    }

    pub fn resolve(&self, app: &EditorApp) -> Option<usize> {
        if self.document != app.doc.instance_id()
            || self.identity_epoch != app.doc.editor.identity_epoch()
            || self.path != app.doc.editor.path()
        {
            return None;
        }
        app.project()
            .timeline
            .tracks
            .iter()
            .position(|track| track.id == self.id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Snapping,
    Lock,
    Hidden,
    Muted,
    Magnetic,
    InsertAbove,
    InsertBelow,
    Remove,
    Ducking,
    DuckingSettings,
    RemoveAudioPoint,
    /// Closes the gap at the playhead on the focused track.
    CloseGap,
}

impl Command {
    /// Snapping is listed once, as `Action::ToggleSnapping`, which has a shortcut.
    pub const ALL: &'static [Self] = &[
        Self::Lock,
        Self::Hidden,
        Self::Muted,
        Self::Magnetic,
        Self::InsertAbove,
        Self::InsertBelow,
        Self::Remove,
        Self::Ducking,
        Self::DuckingSettings,
        Self::RemoveAudioPoint,
        Self::CloseGap,
    ];
    pub fn stable_id(self) -> &'static str {
        match self {
            Self::Snapping => "timeline.snapping",
            Self::Lock => "track.lock",
            Self::Hidden => "track.hidden",
            Self::Muted => "track.muted",
            Self::Magnetic => "track.magnetic",
            Self::InsertAbove => "track.insert_above",
            Self::InsertBelow => "track.insert_below",
            Self::Remove => "track.remove",
            Self::Ducking => "track.ducking",
            Self::DuckingSettings => "track.ducking_settings",
            Self::RemoveAudioPoint => "timeline.audio_point.remove",
            Self::CloseGap => "timeline.close_gap",
        }
    }
    pub fn label(self) -> String {
        tr(match self {
            Self::Snapping => "timeline-snapping",
            Self::Lock => "timeline-lock-track",
            Self::Hidden => "timeline-hide-track",
            Self::Muted => "timeline-mute-track",
            Self::Magnetic => "timeline-magnetic",
            Self::InsertAbove => "timeline-insert-track-above",
            Self::InsertBelow => "timeline-insert-track-below",
            Self::Remove => "timeline-remove-track",
            Self::Ducking => "timeline-ducking",
            Self::DuckingSettings => "palette-track-ducking-settings",
            Self::RemoveAudioPoint => "audio-remove-point",
            Self::CloseGap => "timeline-close-gap",
        })
    }
    pub fn enabled(self, app: &EditorApp) -> bool {
        match self {
            Self::Snapping => true,
            Self::RemoveAudioPoint => super::audio::can_remove_selected_point(app),
            Self::CloseGap => can_close_gap(app, app.state.focused_track, app.state.playhead),
            _ => TrackTarget::at(app, app.state.focused_track)
                .is_some_and(|target| self.enabled_at(app, &target)),
        }
    }
    pub fn enabled_at(self, app: &EditorApp, target: &TrackTarget) -> bool {
        let Some(index) = target.resolve(app) else {
            return false;
        };
        if app.is_focused_scope_locked() {
            return self == Self::DuckingSettings;
        }
        let track = &app.project().timeline.tracks[index];
        match self {
            Self::Magnetic => !track.locked,
            Self::Remove => !track.locked && track.clips.is_empty(),
            _ => true,
        }
    }
    pub fn execute(self, app: &mut EditorApp, _ctx: &egui::Context) {
        if !self.enabled(app) {
            return;
        }
        match self {
            Self::Snapping => app.set_snapping(!app.state.timeline.snapping),
            Self::RemoveAudioPoint => {
                super::audio::remove_selected_point(app);
            }
            Self::CloseGap => close_gap(app, app.state.focused_track, app.state.playhead),
            _ => {
                if let Some(target) = TrackTarget::at(app, app.state.focused_track) {
                    self.execute_at(app, &target);
                }
            }
        }
    }
    pub fn execute_at(self, app: &mut EditorApp, target: &TrackTarget) {
        if !self.enabled_at(app, target) {
            return;
        }
        let Some(index) = target.resolve(app) else {
            return;
        };
        app.state.focused_track = index;
        if self == Self::DuckingSettings {
            app.finish_live_edit();
            app.state.timeline.ducking_editor = Some(target.clone());
            return;
        }
        let id = target.id;
        let changed = app
            .edit(&self.label(), |project| {
                let timeline = &mut project.timeline;
                let index = timeline
                    .tracks
                    .iter()
                    .position(|track| track.id == id)
                    .ok_or(EditError::NotFound)?;
                match self {
                    Self::Lock => timeline.tracks[index].locked = !timeline.tracks[index].locked,
                    Self::Hidden => timeline.tracks[index].hidden = !timeline.tracks[index].hidden,
                    Self::Muted => timeline.tracks[index].muted = !timeline.tracks[index].muted,
                    Self::Magnetic => {
                        timeline.set_magnetic(index, !timeline.tracks[index].magnetic)?
                    }
                    Self::InsertAbove => {
                        timeline.add_track(index + 1);
                    }
                    Self::InsertBelow => {
                        timeline.add_track(index);
                    }
                    Self::Remove => {
                        if !timeline.tracks[index].clips.is_empty() {
                            return Err(EditError::Nothing);
                        }
                        timeline.remove_track(index)?;
                    }
                    Self::Ducking => {
                        timeline.tracks[index].ducking = if timeline.tracks[index].ducking.is_some()
                        {
                            None
                        } else {
                            Some(Default::default())
                        }
                    }
                    _ => return Err(EditError::Nothing),
                }
                Ok(())
            })
            .is_some();
        if changed {
            app.state.focused_track = app
                .project()
                .timeline
                .tracks
                .iter()
                .position(|track| track.id == id)
                .unwrap_or(index.min(app.project().timeline.tracks.len().saturating_sub(1)));
        }
    }
}

/// Finishes any settings gesture before a global action closes the editor.
pub fn close_ducking_editor(app: &mut EditorApp) {
    if app.state.timeline.ducking_editor.take().is_some() {
        app.finish_live_edit();
    }
}

pub(super) fn ducking_editor(ctx: &egui::Context, app: &mut EditorApp) {
    let Some(target) = app.state.timeline.ducking_editor.clone() else {
        return;
    };
    let Some(index) = target.resolve(app) else {
        close_ducking_editor(app);
        return;
    };
    let track = app.project().timeline.tracks[index].clone();
    let mut open = true;
    let mut actions = Vec::new();
    egui::Window::new(tr("palette-track-ducking-settings"))
        .id(egui::Id::new("track_ducking_editor"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show_mirrored(ctx, |ui| {
            ui.add_enabled_ui(!app.is_focused_scope_locked(), |ui| {
                super::audio::ducking_settings(ui, &track, &target, &mut actions)
            });
        });
    for action in actions {
        super::apply_header_action(app, action);
    }
    if !open || ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        close_ducking_editor(app);
    }
}

/// Whether the empty space at `at` on `track` of the open timeline can be closed.
pub(crate) fn can_close_gap(app: &EditorApp, track: usize, at: ct_model::Time) -> bool {
    let timeline = &app.project().timeline;
    !app.is_focused_scope_locked()
        && !app.is_dragging_edit()
        && timeline
            .tracks
            .get(track)
            .is_some_and(|lane| !lane.locked && !lane.magnetic)
        && timeline.gap_at(track, at).is_some()
}

/// Closes the gap at `at` on `track`: the later clips of the track move left
/// with everything edited with them, as one Undo step.
pub(crate) fn close_gap(app: &mut EditorApp, track: usize, at: ct_model::Time) {
    if can_close_gap(app, track, at) {
        app.edit(&tr("timeline-close-gap"), |project| {
            project.timeline.close_gap(track, at)
        });
    }
}
