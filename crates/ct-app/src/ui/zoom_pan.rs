//! Animations drawer: zoom & pan. A frame on a small copy of the canvas chooses what
//! the selected clip shows full screen; the change becomes a scale/position animation
//! from the playhead. Recordings can get zooms suggested from their clicks.

use ct_i18n::tr;
use ct_model::zoom::{
    View, ZoomSpan, ZoomSuggestion, rest_transform, set_zoom_keyframes, suggest_zooms,
    transform_for_view, view_for_transform, zoom_keyframes,
};
use ct_model::{Clip, ClipId, Time};
use egui::{
    Color32, CursorIcon, DragValue, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use egui_phosphor::regular as icon;

use crate::app::EditorApp;
use crate::theme::{Palette, brand};

/// The zoom being edited: its clip and its start and end (clip-relative).
#[derive(Debug, Clone, Copy, PartialEq)]
struct ActiveZoom {
    clip: ClipId,
    start: Time,
    end: Time,
}

pub struct ZoomState {
    /// Length of new zoom animations in seconds.
    pub duration: f32,
    /// Zoom level of suggested zooms.
    pub suggested_zoom: f32,
    active: Option<ActiveZoom>,
    /// Frame drag in progress: pointer offset from the frame centre, or resizing.
    drag: Option<FrameDrag>,
    /// Where the zoom frame was drawn last (screen points).
    pub last_frame: Option<Rect>,
}

#[derive(Debug, Clone, Copy)]
enum FrameDrag {
    Move { grab: egui::Vec2 },
    Resize,
}

impl Default for ZoomState {
    fn default() -> Self {
        Self {
            duration: 0.6,
            suggested_zoom: 2.0,
            active: None,
            drag: None,
            last_frame: None,
        }
    }
}

fn target_clip(app: &EditorApp) -> Option<Clip> {
    let id = *app.state.selection.first()?;
    app.project()
        .timeline
        .clip(id)
        .filter(|c| c.source.has_video())
        .cloned()
}

mod commands;
#[cfg(test)]
mod layout_tests;
pub use commands::ZoomCommand;

pub fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    ui.label(
        RichText::new(tr("zoom-hint"))
            .small()
            .color(palette.text_weak),
    );
    ui.add_space(6.0);
    let Some(clip) = target_clip(app) else {
        crate::ui::tools::empty_state(
            ui,
            icon::MAGNIFYING_GLASS_PLUS,
            &tr("zoom-select-clip"),
            palette,
        );
        return;
    };
    let canvas = app.canvas_size();
    let local = app.local_time(&clip);
    let rest = rest_transform(&clip.transform, local);
    let view = view_for_transform(
        canvas,
        rest,
        clip.transform.scale.at(local),
        clip.transform.position.at(local),
    );

    // Small copy of the canvas with the clip at rest and the zoom frame.
    // The resize handle extends beyond the picture. Reserve real interactive
    // space around it so a full-frame corner is inside the response and its
    // scroll viewport, rather than competing with the parent's boundary.
    let padding = 6.0;
    let width = (ui.available_width() - 2.0 * padding).max(1.0);
    let height = width * canvas[1] as f32 / canvas[0].max(1) as f32;
    let (allocation, response) = ui.allocate_exact_size(
        vec2(width + 2.0 * padding, height + 2.0 * padding),
        Sense::click_and_drag(),
    );
    let area = allocation.shrink(padding);
    let q = width / canvas[0].max(1) as f32;
    let to_box = |p: [f32; 2]| area.min + vec2(p[0] * q, p[1] * q);
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 3, Color32::BLACK);
    if let Some(base) = ct_engine::composition::base_size(app.project(), &clip) {
        let center = [
            canvas[0] as f32 / 2.0 + rest.position[0],
            canvas[1] as f32 / 2.0 + rest.position[1],
        ];
        let size = vec2(base[0] * rest.scale * q, base[1] * rest.scale * q);
        let rect = Rect::from_center_size(to_box(center), size);
        let thumbnail = clip
            .source
            .media_id()
            .and_then(|m| app.media.get(m))
            .and_then(|e| e.thumbnail.as_ref());
        match thumbnail {
            Some(texture) => {
                painter.image(
                    texture.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            None => {
                painter.rect_filled(rect, 0, Color32::from_gray(70));
            }
        }
    }
    let frame = Rect::from_center_size(
        to_box(view.center),
        vec2(view.width * q, view.height(canvas) * q),
    );
    // Dim what the zoom hides.
    for outside in [
        Rect::from_min_max(area.min, pos2(area.max.x, frame.min.y)),
        Rect::from_min_max(pos2(area.min.x, frame.max.y), area.max),
        Rect::from_min_max(
            pos2(area.min.x, frame.min.y),
            pos2(frame.min.x, frame.max.y),
        ),
        Rect::from_min_max(
            pos2(frame.max.x, frame.min.y),
            pos2(area.max.x, frame.max.y),
        ),
    ] {
        painter.rect_filled(outside, 0, Color32::from_black_alpha(150));
    }
    let controls = ui.painter_at(allocation);
    controls.rect_stroke(
        frame,
        2,
        Stroke::new(2.0, brand::ACCENT_HOVER),
        StrokeKind::Outside,
    );
    let handle = Rect::from_center_size(frame.max, vec2(10.0, 10.0));
    app.state.zoom.last_frame = Some(frame);
    controls.rect_filled(handle, 2, Color32::WHITE);

    // Dragging the frame or its corner handle.
    let state = &mut app.state.zoom;
    if response.drag_started()
        && let Some(p) = ui.input(|i| i.pointer.press_origin())
    {
        state.drag = if handle.expand(6.0).contains(p) {
            Some(FrameDrag::Resize)
        } else if frame.contains(p) {
            Some(FrameDrag::Move {
                grab: p - frame.center(),
            })
        } else {
            None
        };
    }
    if response.hovered()
        && let Some(p) = ui.input(|i| i.pointer.hover_pos())
    {
        if handle.expand(6.0).contains(p) {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeNwSe);
        } else if frame.contains(p) {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
    }
    let mut new_view = None;
    if response.dragged()
        && let (Some(drag), Some(p)) = (state.drag, response.interact_pointer_pos())
    {
        let to_canvas = |p: Pos2| [(p.x - area.min.x) / q, (p.y - area.min.y) / q];
        new_view = Some(match drag {
            FrameDrag::Move { grab } => View {
                center: to_canvas(p - grab),
                ..view
            },
            FrameDrag::Resize => {
                // Centre stays; the corner follows the pointer.
                let c = to_canvas(frame.center());
                let corner = to_canvas(p);
                let by_width = (corner[0] - c[0]).abs() * 2.0;
                let by_height =
                    (corner[1] - c[1]).abs() * 2.0 * canvas[0] as f32 / canvas[1].max(1) as f32;
                View {
                    center: c,
                    width: by_width.max(by_height),
                }
            }
        });
    }
    if response.drag_stopped() {
        state.drag = None;
    }
    if let Some(v) = new_view {
        apply_view(app, &clip, v.clamped(canvas));
    }

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("zoom-duration")).color(palette.text_weak));
        ui.add(
            DragValue::new(&mut app.state.zoom.duration)
                .range(0.0..=5.0)
                .speed(0.02)
                .suffix(" s")
                .max_decimals(2),
        );
        ui.label(RichText::new(format!("{:.0} %", view.zoom(canvas) * 100.0)).monospace());
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                ZoomCommand::Fit.enabled(app),
                egui::Button::new(format!("{}  {}", icon::ARROWS_OUT, tr("zoom-fit"))),
            )
            .clicked()
        {
            ZoomCommand::Fit.execute(app);
        }
        if ui
            .add_enabled(
                ZoomCommand::Remove.enabled(app),
                egui::Button::new(format!("{}  {}", icon::TRASH, tr("zoom-remove"))),
            )
            .clicked()
        {
            ZoomCommand::Remove.execute(app);
        }
    });
    if crate::ui::cursor_effects::has_cursor_data(app, &clip) {
        ui.add_space(10.0);
        ui.separator();
        ui.label(RichText::new(tr("zoom-auto")).strong());
        ui.label(
            RichText::new(tr("zoom-auto-hint"))
                .small()
                .color(palette.text_weak),
        );
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("zoom-level")).color(palette.text_weak));
            ui.add(
                DragValue::new(&mut app.state.zoom.suggested_zoom)
                    .range(1.2..=6.0)
                    .speed(0.02)
                    .suffix("×")
                    .max_decimals(1),
            );
        });
        if ui
            .add_enabled(
                ZoomCommand::Suggest.enabled(app),
                egui::Button::new(format!("{}  {}", icon::CURSOR_CLICK, tr("zoom-auto-apply"))),
            )
            .clicked()
        {
            ZoomCommand::Suggest.execute(app);
        }
    }
}

/// Animates `clip` to show `view`: from its state at the playhead to `view` after the
/// drawer's duration. Further changes while the playhead stays at the end of that
/// animation edit it instead of adding another one.
fn apply_view(app: &mut EditorApp, clip: &Clip, view: View) {
    // Playback would move the playhead on, so every change would add another zoom.
    if app.player.is_playing() {
        app.player.pause();
    }
    let canvas = app.canvas_size();
    let local = app.local_time(clip);
    let last = clip.duration - Time(1);
    let active = match app.state.zoom.active {
        Some(a) if a.clip == clip.id && a.end == local => a,
        _ => {
            let duration = Time::from_seconds(app.state.zoom.duration as f64);
            ActiveZoom {
                clip: clip.id,
                start: local,
                end: (local + duration).min(last),
            }
        }
    };
    let before = app
        .clip_before_live_edit(clip.id)
        .cloned()
        .unwrap_or_else(|| clip.clone());
    // A clip without a zoom yet rests as it is where this one starts.
    let rest = rest_transform(&before.transform, active.start);
    let (scale, position) = transform_for_view(view, canvas, rest);
    // The clip keeps its previous state until the animation starts. A zoom without
    // duration jumps at the playhead, so that state holds until just before it.
    let start_time = if active.end > active.start {
        Some(active.start)
    } else {
        (active.start > Time::ZERO).then(|| active.start - Time(1))
    };
    let start_key = start_time.map(|t| {
        (
            t,
            before.transform.scale.at(t),
            before.transform.position.at(t),
        )
    });
    app.edit_clip_live("Zoom and pan", clip.id, |c| {
        let tr = &mut c.transform;
        tr.zoom_rest = Some(rest);
        if let Some((t, start_scale, start_position)) = start_key {
            tr.scale.set_at(t, start_scale, true);
            tr.position.set_at(t, start_position, true);
        }
        tr.scale.set_at(active.end, scale, true);
        tr.position.set_at(active.end, position, true);
    });
    app.state.zoom.active = Some(active);
    app.state.playhead = clip.start + active.end;
}

/// Removes the clip's scale/position animation; the clip rests unzoomed.
fn remove_zoom(app: &mut EditorApp, clip: &Clip) {
    let canvas = app.canvas_size();
    let local = app.local_time(clip);
    app.finish_live_edit();
    app.edit("Remove zoom and pan", |p| {
        let r = p
            .timeline
            .find(clip.id)
            .ok_or(ct_model::EditError::NotFound)?;
        let c = &mut p.timeline.tracks[r.track].clips[r.index];
        let rest = rest_transform(&c.transform, local);
        set_zoom_keyframes(&mut c.transform, canvas, rest, &[]);
        Ok(())
    });
    app.state.zoom.active = None;
}

/// Where a zoom suggested from the recording's clicks (media times) lies in the clip:
/// clip-relative timeline times, through the clip's speed. `None` for stills.
fn suggestion_span(clip: &Clip, zoom: &ZoomSuggestion) -> Option<(Time, Time)> {
    let local = |s: Time| clip.timeline_time(s).map(|t| t - clip.start);
    Some((local(zoom.start)?, local(zoom.end)?))
}

/// Replaces the clip's scale/position animation with zooms on its click clusters.
fn auto_zoom(app: &mut EditorApp, clip: &Clip) {
    let Some(media) = clip
        .source
        .media_id()
        .and_then(|m| app.project().media(m))
        .cloned()
    else {
        return;
    };
    let Some(path) = app
        .project()
        .cursor_path(clip)
        .map(std::path::Path::to_path_buf)
    else {
        return;
    };
    let Some(track) = app.scene_cache.cursor_track(media.id, &path) else {
        app.notify(tr("zoom-auto-none"), false);
        return;
    };
    // The clicks in the media the clip plays (none in a still).
    let zooms = if clip.is_still() {
        Vec::new()
    } else {
        suggest_zooms(&track, clip.source_in, clip.source_out())
    };
    if zooms.is_empty() {
        app.notify(tr("zoom-auto-none"), false);
        return;
    }
    let canvas = app.canvas_size();
    let Some(base) = ct_engine::composition::base_size(app.project(), clip) else {
        return;
    };
    let rest = rest_transform(&clip.transform, app.local_time(clip));
    let size = [base[0] * rest.scale, base[1] * rest.scale];
    let center = [
        canvas[0] as f32 / 2.0 + rest.position[0],
        canvas[1] as f32 / 2.0 + rest.position[1],
    ];
    let [w, h] = track.size.map(|v| v.max(1) as f32);
    let level = app.state.zoom.suggested_zoom;
    let spans: Vec<ZoomSpan> = zooms
        .iter()
        .filter_map(|zoom| {
            let point = [
                center[0] + (zoom.center[0] / w - 0.5) * size[0],
                center[1] + (zoom.center[1] / h - 0.5) * size[1],
            ];
            let (start, end) = suggestion_span(clip, zoom)?;
            Some(ZoomSpan {
                start,
                end,
                view: View {
                    center: point,
                    width: canvas[0] as f32 / level,
                }
                .clamped(canvas),
            })
        })
        .collect();
    let ramp = Time::from_seconds(app.state.zoom.duration.max(0.1) as f64);
    let keys = zoom_keyframes(&spans, canvas, ramp, clip.duration);
    app.finish_live_edit();
    app.edit("Zoom on clicks", |p| {
        let r = p
            .timeline
            .find(clip.id)
            .ok_or(ct_model::EditError::NotFound)?;
        let c = &mut p.timeline.tracks[r.track].clips[r.index];
        set_zoom_keyframes(&mut c.transform, canvas, rest, &keys);
        Ok(())
    });
    app.notify(
        ct_i18n::tr!("zoom-auto-done", count = zooms.len() as i64),
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use ct_i18n::Language;
    use ct_model::ClipSource;
    use ct_model::zoom::ZoomRest;

    /// A headless app with a 10 s colour clip.
    fn app_with_clip() -> (EditorApp, ClipId) {
        let ctx = egui::Context::default();
        // The app sets the process-wide UI language: English, not the system's.
        let settings = Settings {
            language: Some(Language::English),
            ..Default::default()
        };
        let mut app = EditorApp::new(&ctx, settings, None, None);
        let id = app
            .edit("Add clip", |p| {
                p.timeline.insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        Time::from_seconds(10.0),
                        ClipSource::Color([200, 40, 40, 255]),
                        Time::ZERO,
                        None,
                    ),
                )
            })
            .expect("clip added");
        (app, id)
    }

    /// The clip as the drawer sees it on a new frame.
    fn clip(app: &EditorApp, id: ClipId) -> Clip {
        app.project().timeline.clip(id).cloned().expect("clip")
    }

    #[test]
    fn suggested_zooms_follow_the_clip_speed() {
        let s = Time::from_seconds;
        let mut recording = Clip::new(
            s(10.0),
            s(4.0),
            ClipSource::Media {
                media: ct_model::MediaId(1),
                video_stream: Some(0),
                audio_stream: None,
            },
            s(3.0),
            Some(s(60.0)),
        );
        let zoom = ZoomSuggestion {
            start: s(4.0),
            end: s(6.0),
            center: [0.0, 0.0],
        };
        assert_eq!(suggestion_span(&recording, &zoom), Some((s(1.0), s(3.0))));
        // Twice as fast: the clicks come twice as early.
        recording.speed = ct_model::Speed::from_factor(2.0);
        assert_eq!(suggestion_span(&recording, &zoom), Some((s(0.5), s(1.5))));
        recording.speed = ct_model::Speed::STILL;
        assert_eq!(suggestion_span(&recording, &zoom), None);
    }

    #[test]
    fn dragging_the_frame_during_playback_edits_one_zoom() {
        let (mut app, id) = app_with_clip();
        app.state.playhead = Time::from_seconds(2.0);
        app.player.seek(app.state.playhead);
        app.player.play();
        for width in [1600.0, 1200.0, 960.0] {
            // Like `EditorApp::show` on every frame: playback moves the playhead (by
            // a frame's worth, so it never stays put between two frames).
            if app.player.is_playing() {
                app.player
                    .seek(app.player.position() + Time::from_millis(16));
                app.state.playhead = app.player.position();
            }
            let view = View {
                center: [700.0, 400.0],
                width,
            }
            .clamped(app.canvas_size());
            let c = clip(&app, id);
            apply_view(&mut app, &c, view);
        }
        assert!(!app.player.is_playing(), "editing a zoom pauses playback");
        let scale = clip(&app, id).transform.scale;
        assert_eq!(scale.keyframes.len(), 2, "one zoom: {:?}", scale.keyframes);
        assert_eq!(scale.keyframes[1].value, 2.0);
        assert_eq!(app.state.playhead, scale.keyframes[1].time);
    }

    #[test]
    fn a_zoom_without_duration_jumps_at_the_playhead() {
        let (mut app, id) = app_with_clip();
        app.state.zoom.duration = 0.0;
        let at = Time::from_seconds(3.0);
        app.state.playhead = at;
        let canvas = app.canvas_size();
        for width in [960.0, 800.0] {
            let view = View {
                center: [700.0, 400.0],
                width,
            }
            .clamped(canvas);
            let c = clip(&app, id);
            apply_view(&mut app, &c, view);
        }
        app.finish_live_edit();
        let transform = clip(&app, id).transform;
        let fit = ZoomRest {
            scale: 1.0,
            position: [0.0, 0.0],
        };
        assert_eq!(transform.zoom_rest, Some(fit));
        assert_eq!(rest_transform(&transform, at), fit);
        let scale = &transform.scale;
        assert_eq!(scale.keyframes.len(), 2, "{:?}", scale.keyframes);
        assert_eq!(scale.at(Time::ZERO), 1.0, "unzoomed at the clip start");
        assert_eq!(scale.at(at - Time(1)), 1.0, "unzoomed before the playhead");
        assert_eq!(scale.at(at), 1920.0 / 800.0, "zoomed at the playhead");
    }

    #[test]
    fn a_clip_scaled_in_the_properties_panel_rests_at_that_scale() {
        let (mut app, id) = app_with_clip();
        // Like the properties panel: a scale keyframe at 0 s, set to 50 %.
        app.edit("Change property", |p| {
            let r = p.timeline.find(id).ok_or(ct_model::EditError::NotFound)?;
            let scale = &mut p.timeline.tracks[r.track].clips[r.index].transform.scale;
            scale.add_keyframe(Time::ZERO);
            scale.set_at(Time::ZERO, 0.5, false);
            Ok(())
        });
        app.state.playhead = Time::from_seconds(2.0);
        let canvas = app.canvas_size();
        let c = clip(&app, id);
        let local = app.local_time(&c);
        let shown = view_for_transform(
            canvas,
            rest_transform(&c.transform, local),
            c.transform.scale.at(local),
            c.transform.position.at(local),
        );
        assert_eq!(
            shown,
            View::full(canvas),
            "the frame shows the whole canvas"
        );

        // A 2× zoom, then a keyframe edited in the properties panel.
        let view = View {
            center: [960.0, 540.0],
            width: 960.0,
        };
        apply_view(&mut app, &c, view);
        app.finish_live_edit();
        let c = clip(&app, id);
        assert_eq!(c.transform.scale.at(app.local_time(&c)), 1.0, "2× of 50 %");
        app.edit("Change property", |p| {
            let r = p.timeline.find(id).ok_or(ct_model::EditError::NotFound)?;
            let scale = &mut p.timeline.tracks[r.track].clips[r.index].transform.scale;
            scale.set_at(Time::ZERO, 0.4, false);
            Ok(())
        });

        // Removing the zoom brings the clip back to 50 %.
        let c = clip(&app, id);
        remove_zoom(&mut app, &c);
        let transform = clip(&app, id).transform;
        assert_eq!(transform.scale, ct_model::Animatable::constant(0.5));
        assert_eq!(
            transform.position,
            ct_model::Animatable::constant([0.0, 0.0])
        );
        assert_eq!(transform.zoom_rest, None);
    }
}
