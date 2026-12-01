//! Marker selection and source-time metadata editing, shared by properties and flags.

use crate::app::EditorApp;
use ct_i18n::tr;
use ct_model::{ClipId, EditError, MarkerAddress, MarkerId, Project, Time};
use egui::{Id, Ui};

pub mod chapters;
pub mod commands;
pub mod editor;
mod list;

#[derive(Debug)]
pub struct Drag {
    pub address: MarkerAddress,
    pub label: String,
}

#[derive(Debug, Default)]
pub struct State {
    pub open: bool,
    pub selected: Option<MarkerAddress>,
    pub drag: Option<Drag>,
    reveal: Option<list::Reveal>,
}

impl State {
    pub fn cancel_reveal(&mut self) {
        self.reveal = None;
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }
}

pub fn can_add_clip(app: &EditorApp) -> bool {
    if app.is_focused_scope_locked() {
        return false;
    }
    let timeline = &app.project().timeline;
    !app.state.selection.is_empty()
        && app.state.selection.iter().all(|id| {
            timeline.find(*id).is_some_and(|r| {
                !timeline.tracks[r.track].locked
                    && timeline.tracks[r.track].clips[r.index].contains(app.state.playhead)
            })
        })
}

pub fn add_clip(app: &mut EditorApp) {
    if !can_add_clip(app) {
        return;
    }
    let ids = app.state.selection.clone();
    let time = app.state.playhead;
    if let Some((clip, id)) = app.edit(&tr("marker-add-clip"), |p| {
        let mut first = None;
        for clip in ids {
            let id = p.timeline.add_clip_marker(clip, time, "")?;
            first.get_or_insert((clip, id));
        }
        first.ok_or(EditError::Nothing)
    }) {
        open_clip(app, clip, id);
    }
}

pub fn open(app: &mut EditorApp) {
    app.finish_live_edit();
    app.state.markers.open = true;
    app.state.markers.cancel_reveal();
    if let Some(address) = app.state.markers.selected.clone() {
        list::request(app, &address);
    }
}

pub(crate) fn open_address(app: &mut EditorApp, address: MarkerAddress) {
    app.finish_live_edit();
    app.state.markers.selected = Some(address.clone());
    app.state.markers.open = true;
    list::request(app, &address);
}

pub fn open_clip(app: &mut EditorApp, clip: ClipId, id: MarkerId) {
    open_address(
        app,
        MarkerAddress {
            path: Vec::new(),
            clip: Some(clip),
            id,
        },
    );
}

pub fn open_timeline(app: &mut EditorApp, id: MarkerId) {
    open_address(
        app,
        MarkerAddress {
            path: Vec::new(),
            clip: None,
            id,
        },
    );
}

/// Stored source metadata may have no occurrence in the current composition trim.
enum StoredMarker<'a> {
    Timeline(&'a ct_model::Marker),
    Clip(&'a ct_model::Clip, &'a ct_model::ClipMarker),
}

fn stored<'a>(app: &'a EditorApp, address: &MarkerAddress) -> Option<StoredMarker<'a>> {
    let timeline = app.project().timeline.at_path(&address.path)?;
    match address.clip {
        Some(id) => {
            let clip = timeline.clip(id)?;
            let marker = clip.markers.iter().find(|m| m.id == address.id)?;
            Some(StoredMarker::Clip(clip, marker))
        }
        None => timeline
            .markers
            .iter()
            .find(|m| m.id == address.id)
            .map(StoredMarker::Timeline),
    }
}

pub fn editable(app: &EditorApp, address: &MarkerAddress) -> bool {
    if app.is_focused_scope_locked() {
        return false;
    }
    let mut timeline = &app.project().timeline;
    for id in &address.path {
        let Some(r) = timeline.find(*id) else {
            return false;
        };
        if timeline.tracks[r.track].locked {
            return false;
        }
        let ct_model::ClipSource::Group(group) = &timeline.tracks[r.track].clips[r.index].source
        else {
            return false;
        };
        timeline = &group.timeline;
    }
    address.clip.is_none_or(|id| {
        timeline
            .find(id)
            .is_some_and(|r| !timeline.tracks[r.track].locked)
    })
}

pub fn remove(app: &mut EditorApp, address: MarkerAddress) {
    if !editable(app, &address) {
        return;
    }
    app.edit(&tr("marker-remove"), |p| {
        let timeline = p
            .timeline
            .at_path_mut(&address.path)
            .ok_or(EditError::NotFound)?;
        match address.clip {
            Some(clip) => timeline.remove_clip_marker(clip, address.id),
            None => timeline.remove_marker(address.id),
        }
    });
    app.state.markers.selected = None;
    app.state.markers.cancel_reveal();
}

pub fn properties(ui: &mut Ui, app: &mut EditorApp, clip: ClipId) {
    let Some(has_markers) = app
        .project()
        .timeline
        .clip(clip)
        .map(|clip| !clip.markers.is_empty())
    else {
        return;
    };
    egui::CollapsingHeader::new(tr("marker-clip-list"))
        .default_open(has_markers)
        .show(ui, |ui| {
            if ui
                .add_enabled(can_add_clip(app), egui::Button::new(tr("marker-add-clip")))
                .clicked()
            {
                add_clip(app);
            }
            let mut clicked = None;
            let mut needs_cjk = false;
            if let Some(current) = app.project().timeline.clip(clip) {
                let height = list::row_height(ui);
                egui::ScrollArea::vertical()
                    .id_salt((
                        "clip_marker_rows",
                        app.doc.instance_id(),
                        app.doc.editor.path(),
                        clip,
                    ))
                    .max_height(150.0)
                    .show_rows(ui, height, current.markers.len(), |ui, rows| {
                        // This local source-time list deliberately includes points
                        // outside the visible trim, unlike the resolved window list.
                        for index in rows {
                            let marker = &current.markers[index];
                            let label = if marker.label.is_empty() {
                                std::borrow::Cow::Owned(tr("marker-untitled"))
                            } else {
                                std::borrow::Cow::Borrowed(marker.label.as_str())
                            };
                            let time = marker.source_time.timecode(app.frame_rate());
                            let text =
                                format!("{time}  {}", label.lines().next().unwrap_or_default());
                            let full = format!("{time}  {label}");
                            let id = Id::new((
                                "clip_marker_row",
                                app.doc.instance_id(),
                                app.doc.editor.path(),
                                clip,
                                marker.id,
                            ));
                            ui.scope_builder(egui::UiBuilder::new().id(id), |ui| {
                                let response = ui.add_sized(
                                    [ui.available_width(), height],
                                    egui::Button::new(text).truncate(),
                                );
                                crate::ui::widgets::accessible_name(&response, &full);
                                if ui.is_rect_visible(response.rect) {
                                    needs_cjk |= app.fonts.needs_cjk_for_text(
                                        label.lines().next().unwrap_or_default(),
                                    );
                                }
                                if response.clicked() {
                                    clicked = Some(marker.id);
                                }
                                response.on_hover_ui(|ui| {
                                    needs_cjk |=
                                        super::widgets::content_tooltip(ui, &app.fonts, &full);
                                });
                            });
                        }
                    });
            }
            if needs_cjk {
                app.fonts
                    .ensure_cjk(ui.ctx(), app.settings.effective_language());
            }
            if let Some(id) = clicked {
                open_clip(app, clip, id);
            }
            if ui.button(tr("marker-manage")).clicked() {
                open(app);
            }
        });
}

pub fn change(
    app: &mut EditorApp,
    address: &MarkerAddress,
    time: Time,
    label: String,
    control: Id,
) {
    if !editable(app, address) {
        return;
    }
    app.edit_project_live_from_start(control, &tr("marker-edit-title"), |p| {
        let timeline = p
            .timeline
            .at_path_mut(&address.path)
            .ok_or(EditError::NotFound)?;
        match address.clip {
            Some(clip) => timeline.set_clip_marker(clip, address.id, time, label),
            None => {
                timeline.move_marker(address.id, time)?;
                timeline.rename_marker(address.id, label)
            }
        }
    });
}

/// Converts a dragged point through every containing group, restricting it to the
/// visible windows. Frozen clocks have no invertible position and cannot be dragged.
pub fn source_at(project: &Project, address: &MarkerAddress, mut time: Time) -> Option<Time> {
    let mut timeline = &project.timeline;
    for id in &address.path {
        let clip = timeline.clip(*id)?;
        if clip.is_still() {
            return None;
        }
        time = clip.source_time(time.clamp(clip.start, clip.end() - Time(1)));
        let ct_model::ClipSource::Group(group) = &clip.source else {
            return None;
        };
        timeline = &group.timeline;
    }
    if let Some(id) = address.clip {
        let clip = timeline.clip(id)?;
        if clip.is_still() {
            return None;
        }
        time = clip.source_time(time.clamp(clip.start, clip.end() - Time(1)));
        return Some(time);
    }
    Some(time.max(Time::ZERO))
}
