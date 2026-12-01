//! The composition on the canvas: GPU-rendered preview plus direct manipulation of the
//! selected clip (move, scale with corner handles, rotate with the top handle) or of
//! its freeze region while that is edited (see [`crate::ui::picture_region`]).

use ct_engine::composition::{frame_rect, hit_test, placement};
use ct_i18n::tr;
use ct_model::{ClipId, Time};
use egui::{Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, vec2};

use crate::app::EditorApp;
use crate::theme::{Palette, brand};
use crate::ui::canvas::CanvasMode;
use crate::ui::picture_region::{self, Grab, RegionEditor};

pub mod crop;
mod crop_ui;
mod lottie_failure;
pub mod mapping;
pub mod snapping;
pub mod view;
mod workspace;
use view::View;

const HANDLE: f32 = 9.0;
const ROTATE_DISTANCE: f32 = 26.0;

/// Interaction in progress on the canvas.
#[derive(Debug, Clone, Copy)]
pub enum StageDrag {
    Move {
        clip: ClipId,
        start: Pos2,
        base: DragBase,
        bounds: Rect,
        camera_scale: f32,
    },
    Scale {
        clip: ClipId,
        center: Pos2,
        start_distance: f32,
        base: DragBase,
    },
    Rotate {
        clip: ClipId,
        center: Pos2,
        start_angle: f32,
        base: DragBase,
    },
    /// Moving or resizing the clip's freeze region.
    Region {
        clip: ClipId,
        grab: Grab,
        /// Picture point (fractions) where the drag began.
        start: [f32; 2],
        /// The region's rectangle when the drag began.
        base: [f32; 4],
    },
}

/// The dragged clip's transform at the playhead when the drag began. Every move sets
/// it plus the pointer's total movement, so the drag carries on where it is even when
/// its undo step is split in between (a new live edit starts from the moved clip).
#[derive(Debug, Clone, Copy)]
pub struct DragBase {
    /// Clip-relative time the drag edits.
    local: Time,
    position: [f32; 2],
    scale: f32,
    rotation: f32,
}

impl DragBase {
    fn of(app: &EditorApp, clip: ClipId) -> Option<Self> {
        if !editable_clip(app, clip) {
            return None;
        }
        let clip = app.project().timeline.clip(clip)?;
        let local = app.local_time(clip);
        let transform = &clip.transform;
        Some(Self {
            local,
            position: transform.position.at(local),
            scale: transform.scale.at(local),
            rotation: transform.rotation.at(local),
        })
    }
}

fn editable_clip(app: &EditorApp, id: ClipId) -> bool {
    !app.is_focused_scope_locked()
        && app.project().timeline.find(id).is_some_and(|at| {
            let track = &app.project().timeline.tracks[at.track];
            !track.locked && !track.hidden && track.clips[at.index].source.has_video()
        })
}

pub fn can_reset_crop(app: &EditorApp) -> bool {
    crop_ui::selected(app).is_some_and(|id| {
        let crop = &app.project().timeline.clip(id).unwrap().transform.crop;
        crop.is_animated() || crop.value != [0.0; 4]
    })
}

pub fn reset_crop(app: &mut EditorApp) {
    if let Some(id) = crop_ui::selected(app) {
        app.edit("Reset crop", |project| {
            let at = project
                .timeline
                .find(id)
                .ok_or(ct_model::EditError::NotFound)?;
            project.timeline.tracks[at.track].clips[at.index]
                .transform
                .crop = ct_model::Animatable::constant([0.0; 4]);
            Ok(())
        });
    }
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    let area = ui.available_rect_before_wrap();
    let (area, response) = ui.allocate_exact_size(area.size(), Sense::click_and_drag());
    let canvas = app.canvas_size();
    let ppp = ui.ctx().pixels_per_point();
    let view = View::new(
        area.shrink(20.0),
        canvas,
        app.state.canvas.zoom,
        ppp,
        app.state.canvas.pan,
    );
    let panning = workspace::pan(ui, app, &response, view);
    let view = View::new(
        area.shrink(20.0),
        canvas,
        app.state.canvas.zoom,
        ppp,
        app.state.canvas.pan,
    );
    let rect = view.rect;
    app.state.canvas.last_view = rect;
    let painter = ui.painter_at(area);
    painter.rect_filled(
        rect.translate(vec2(0.0, 3.0)),
        2,
        Color32::from_black_alpha(90),
    );

    // Composite (at the playhead, or the frame under a dragged clip edge).
    let t = app.shown_time();
    super::composition_view::draw(ui, app, rect, area);
    if app.scene_cache.sample_error().is_some() {
        lottie_failure::settle_owned_gesture(ui, app, &response, t);
        return;
    }
    painter.rect_stroke(
        rect,
        2,
        Stroke::new(1.0, palette.border),
        StrokeKind::Outside,
    );
    if app.project().timeline.end() == Time::ZERO {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            tr("canvas-empty-hint"),
            FontId::proportional(13.0),
            Color32::from_gray(140),
        );
    }

    workspace::guides(ui, app, view);
    if !app.is_focused_scope_locked()
        && egui::DragAndDrop::has_payload_of_type::<crate::ui::library::LibraryPayload>(ui.ctx())
        && let Some(payload) = response.dnd_release_payload::<crate::ui::library::LibraryPayload>()
    {
        let hit = response
            .interact_pointer_pos()
            .or_else(|| ui.input(|i| i.pointer.interact_pos()))
            .and_then(|p| hit_test(app.project(), t, view.to_canvas(p)));
        crate::ui::library::apply_entry(app, &payload.0, None, hit);
    }
    if !app.is_focused_scope_locked()
        && egui::DragAndDrop::has_payload_of_type::<crate::ui::behaviors::BehaviorPreset>(ui.ctx())
        && let Some(preset) = response.dnd_release_payload::<crate::ui::behaviors::BehaviorPreset>()
        && let Some(pointer) = response
            .interact_pointer_pos()
            .or_else(|| ui.input(|i| i.pointer.interact_pos()))
        && let Some(id) = hit_test(app.project(), t, view.to_canvas(pointer))
    {
        crate::ui::behaviors::apply(app, &[id], *preset);
    }
    if panning {
        return;
    }
    if app.state.canvas.mode == CanvasMode::Crop {
        crop_ui::show(ui, app, &response, view, t);
        return;
    }
    if crate::ui::cursor_edit::overlay(ui, app, view.rect, view.scale) {
        return;
    }
    if crate::ui::motion_canvas::overlay(ui, app, &response, view.rect, view.scale) {
        return;
    }

    // Selected clip outline and handles: around its device when it is shown in one. It
    // turns and scales about its own centre. While its freeze region is edited, the
    // region's handles take their place.
    let selected = selected_visible_clip(app, t);
    let region = selected.and_then(|id| RegionEditor::of(app, id, t, view.rect.min, view.scale));
    let handles = selected.filter(|_| region.is_none()).and_then(|id| {
        let clip = app.project().timeline.clip(id)?;
        let track = app.project().timeline.find(id)?.track;
        let pl = placement(app.project(), clip, track, t)?;
        let mapping = mapping::StageMap::for_track(app.project(), track, t, view);
        let outline = frame_rect(app.project(), &pl).unwrap_or(pl.full_transform);
        let warp = clip.transform.corner_pin.as_ref().and_then(|pin| {
            ct_engine::composition::corner_warp(pl.full_transform, pin.at(t - clip.start))
        });
        Some(Handles {
            clip: id,
            corners: outline
                .corners()
                .map(|c| mapping.to_screen(warp.and_then(|warp| warp.apply(c)).unwrap_or(c))),
            pivot: mapping.to_screen(pl.full_transform.apply(0.5, 0.5)),
        })
    });
    if let Some(handles) = handles {
        draw_handles(&painter, handles.corners);
    }
    if let Some(region) = &region {
        region.draw(&painter);
    }
    app.state.canvas.region_shown = region.is_some();

    handle_interaction(ui, app, &response, view, handles, region, t);
}

/// The selected clip's handles on screen.
#[derive(Clone, Copy)]
struct Handles {
    clip: ClipId,
    corners: [Pos2; 4],
    /// The clip's centre, which stays in place while it is scaled or turned.
    pivot: Pos2,
}

/// The single selected clip if it is visible at `t`.
fn selected_visible_clip(app: &EditorApp, t: Time) -> Option<ClipId> {
    let [id] = app.state.selection.as_slice() else {
        return None;
    };
    let clip = app.project().timeline.clip(*id)?;
    (clip.contains(t) && editable_clip(app, *id)).then_some(*id)
}

fn rotate_handle(corners: [Pos2; 4]) -> (Pos2, Pos2) {
    let top_mid = corners[0] + (corners[1] - corners[0]) / 2.0;
    let center = corners[0] + (corners[2] - corners[0]) / 2.0;
    let up = (top_mid - center).normalized();
    (top_mid, top_mid + up * ROTATE_DISTANCE)
}

fn draw_handles(painter: &egui::Painter, corners: [Pos2; 4]) {
    let stroke = Stroke::new(1.5, brand::ACCENT_HOVER);
    for i in 0..4 {
        painter.line_segment([corners[i], corners[(i + 1) % 4]], stroke);
    }
    for c in corners {
        let r = Rect::from_center_size(c, vec2(HANDLE, HANDLE));
        painter.rect_filled(r, 2, Color32::WHITE);
        painter.rect_stroke(r, 2, stroke, StrokeKind::Inside);
    }
    let (top_mid, knob) = rotate_handle(corners);
    painter.line_segment([top_mid, knob], stroke);
    painter.circle_filled(knob, HANDLE / 2.0 + 1.0, Color32::WHITE);
    painter.circle_stroke(knob, HANDLE / 2.0 + 1.0, stroke);
}

fn angle(center: Pos2, p: Pos2) -> f32 {
    let d = p - center;
    d.y.atan2(d.x).to_degrees()
}

fn handle_interaction(
    ui: &Ui,
    app: &mut EditorApp,
    response: &egui::Response,
    view: View,
    handles: Option<Handles>,
    region: Option<RegionEditor>,
    t: Time,
) {
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let shift = ui.input(|i| i.modifiers.shift);

    // Cursor feedback over handles.
    if let (Some(p), Some(Handles { corners, .. })) = (response.hover_pos(), handles) {
        if corners.iter().any(|c| c.distance(p) <= HANDLE) {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeNwSe);
        } else if rotate_handle(corners).1.distance(p) <= HANDLE {
            ui.ctx().set_cursor_icon(CursorIcon::Alias);
        }
    }
    if let (Some(p), Some(region)) = (response.hover_pos(), region)
        && let Some(grab) = region.hit(p)
    {
        ui.ctx().set_cursor_icon(region.cursor(grab));
    }

    if response.drag_started()
        && let Some(origin) = ui.input(|i| i.pointer.press_origin())
    {
        app.finish_live_edit();
        app.player.pause();
        // The edited region is grabbed first; its clip does not move meanwhile.
        let grabbed = region.and_then(|r| {
            Some(StageDrag::Region {
                clip: r.clip,
                grab: r.hit(origin)?,
                start: r.picture_point(origin)?,
                base: r.region.rect,
            })
        });
        let editing = region.map(|r| r.clip);
        app.state.canvas.drag = grabbed.or_else(|| match handles {
            Some(Handles {
                clip,
                corners,
                pivot,
            }) if corners.iter().any(|c| c.distance(origin) <= HANDLE) => DragBase::of(app, clip)
                .map(|base| StageDrag::Scale {
                    clip,
                    center: pivot,
                    start_distance: pivot.distance(origin).max(1.0),
                    base,
                }),
            Some(Handles {
                clip,
                corners,
                pivot,
            }) if rotate_handle(corners).1.distance(origin) <= HANDLE => DragBase::of(app, clip)
                .map(|base| StageDrag::Rotate {
                    clip,
                    center: pivot,
                    start_angle: angle(pivot, origin),
                    base,
                }),
            _ => match hit_test(app.project(), t, view.to_canvas(origin)) {
                Some(clip) if editing == Some(clip) => None,
                Some(clip) => {
                    if !app.state.selection.contains(&clip) {
                        app.set_selection(vec![clip]);
                    }
                    DragBase::of(app, clip).and_then(|base| {
                        Some(StageDrag::Move {
                            clip,
                            start: origin,
                            base,
                            bounds: snapping::bounds(app, clip, t)?,
                            camera_scale: ct_engine::camera::for_track(
                                app.project(),
                                app.project().timeline.find(clip)?.track,
                                t,
                            )
                            .scale,
                        })
                    })
                }
                None => None,
            },
        });
    }

    if app.state.canvas.drag.is_some_and(|drag| {
        let id = match drag {
            StageDrag::Move { clip, .. }
            | StageDrag::Scale { clip, .. }
            | StageDrag::Rotate { clip, .. }
            | StageDrag::Region { clip, .. } => clip,
        };
        !editable_clip(app, id)
    }) {
        app.state.canvas.drag = None;
        app.finish_live_edit();
    }
    app.state.canvas.guides = [None; 2];
    if let (Some(drag), Some(p)) = (app.state.canvas.drag, pointer)
        && response.dragged()
    {
        match drag {
            StageDrag::Move {
                clip,
                start,
                base,
                bounds,
                camera_scale,
            } => {
                let mut delta = (p - start) / view.scale;
                if app.state.canvas.snap_guides && !ui.input(|i| i.modifiers.alt) {
                    let snap = snapping::snap_move(
                        bounds,
                        delta,
                        &snapping::targets(app, clip, t),
                        6.0 / view.scale,
                    );
                    delta = snap.delta;
                    app.state.canvas.guides = snap.guides;
                }
                let position = [
                    base.position[0] + delta.x / camera_scale,
                    base.position[1] + delta.y / camera_scale,
                ];
                app.edit_clip_live("Move", clip, |c| {
                    c.transform.position.set_at(base.local, position, false);
                });
            }
            StageDrag::Scale {
                clip,
                center,
                start_distance,
                base,
            } => {
                let factor = center.distance(p) / start_distance;
                let scale = (base.scale * factor).clamp(0.01, 20.0);
                app.edit_clip_live("Scale", clip, |c| {
                    c.transform.scale.set_at(base.local, scale, false);
                });
            }
            StageDrag::Rotate {
                clip,
                center,
                start_angle,
                base,
            } => {
                let mut rotation = base.rotation + angle(center, p) - start_angle;
                if shift {
                    rotation = (rotation / 15.0).round() * 15.0;
                }
                app.edit_clip_live("Rotate", clip, |c| {
                    c.transform.rotation.set_at(base.local, rotation, false);
                });
            }
            StageDrag::Region {
                clip,
                grab,
                start,
                base,
            } => {
                // Shift keeps the region's aspect ratio.
                if let Some(at) = region
                    .filter(|r| r.clip == clip)
                    .and_then(|r| r.picture_point(p))
                {
                    let delta = [at[0] - start[0], at[1] - start[1]];
                    let rect = picture_region::drag(base, grab, delta, shift);
                    app.edit_clip_live("Freeze region", clip, |c| {
                        if let Some(r) = &mut c.effects.freeze {
                            r.rect = rect;
                        }
                    });
                }
            }
        }
    }
    if response.drag_stopped() {
        app.state.canvas.drag = None;
        app.state.canvas.guides = [None; 2];
        app.finish_live_edit();
    }
    // A click on the edited region keeps its clip selected (the region stays in
    // editing even where another clip lies on top).
    if response.clicked()
        && let Some(p) = pointer
        && !region.is_some_and(|r| r.hit(p).is_some())
    {
        app.set_selection(
            hit_test(app.project(), t, view.to_canvas(p))
                .into_iter()
                .collect(),
        );
    }
}
