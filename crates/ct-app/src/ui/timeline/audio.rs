//! Audio editing on the timeline: the volume envelope (audio points) and the fade
//! handles drawn over clips with audio, and the volume and ducking controls of the
//! track headers.

use crate::ui::direction::GridExt as _;
use ct_audio::dsp::fade::{clip_gain, fade_in_curve, fade_out_curve, fitted_fades};
use ct_i18n::tr;
use ct_model::audio::{Ducking, db_to_gain, gain_to_db};
use ct_model::{Clip, ClipId, Easing, Edge, EditError, Time, Track};
use egui::{
    Color32, CursorIcon, Grid, Id, Mesh, Painter, Rect, RichText, Sense, Shape, Slider, Stroke, Ui,
    UiBuilder, pos2, vec2,
};
use egui_phosphor::regular as icon;

use super::HeaderAction;
use crate::app::EditorApp;
use crate::theme::brand;

/// Highest gain the envelope sets (the properties allow up to 400 %).
pub const MAX_GAIN: f32 = 4.0;
/// Range of the envelope's height scale.
const ENVELOPE_MIN_DB: f32 = -36.0;
const ENVELOPE_MAX_DB: f32 = 12.0;
/// Track volume range of the header control in dB; the lowest value mutes.
const MIN_TRACK_DB: f32 = -60.0;
const MAX_TRACK_DB: f32 = 12.0;
const ENVELOPE: Color32 = Color32::from_rgb(0xFF, 0xD8, 0x6B);
const FADE_SHADE: Color32 = Color32::from_black_alpha(90);
const POINT_RADIUS: f32 = 4.0;
/// Half height of the band around the line that can be grabbed.
const LINE_GRAB: f32 = 4.0;
/// Width of the pieces of the grab band, which follows the curve.
const SLICE: f32 = 8.0;
const HANDLE_SIZE: f32 = 9.0;
/// Height of the volume row at the bottom of a track header.
const HEADER_CONTROLS_HEIGHT: f32 = 26.0;

/// The selected audio point (Delete removes it).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct EnvelopeState {
    pub selected: Option<(ClipId, usize)>,
    /// Where the point `selected` names was when it was last seen. Undo, Redo and
    /// other edits may give the point another index or another time, or remove it: it
    /// is found again by that time, else by its index while its envelope holds as many
    /// points as then (see [`forget_stale_point`]).
    anchor: Option<Anchor>,
}

/// The selected point as last seen.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Anchor {
    point: (ClipId, usize),
    /// Its clip time.
    time: Time,
    /// The number of points of its envelope.
    points: usize,
}

impl EnvelopeState {
    /// Selects point `index` of the clip's envelope, as `seen` (its time and the
    /// number of points; see [`seen`]).
    fn select(&mut self, id: ClipId, index: usize, seen: Option<(Time, usize)>) {
        self.selected = Some((id, index));
        self.anchor = seen.map(|(time, points)| Anchor {
            point: (id, index),
            time,
            points,
        });
    }

    pub(super) fn clear(&mut self) {
        self.selected = None;
        self.anchor = None;
    }

    /// The selected point as last seen; `None` when it was selected without being
    /// seen (its index then counts).
    fn anchor(&self) -> Option<Anchor> {
        self.anchor
            .filter(|anchor| Some(anchor.point) == self.selected)
    }
}

/// Height fraction of a gain on the envelope: decibels from -36 dB at the bottom
/// (silence below) to +12 dB at the top. Unity sits at three quarters, just below the
/// clip's name, which leaves the middle of the clip free for grabbing it.
pub fn gain_to_unit(gain: f32) -> f32 {
    if gain <= 0.0 {
        return 0.0;
    }
    ((gain_to_db(gain) - ENVELOPE_MIN_DB) / (ENVELOPE_MAX_DB - ENVELOPE_MIN_DB)).clamp(0.0, 1.0)
}

pub fn unit_to_gain(unit: f32) -> f32 {
    if unit <= 0.0 {
        return 0.0;
    }
    let db = ENVELOPE_MIN_DB + unit.min(1.0) * (ENVELOPE_MAX_DB - ENVELOPE_MIN_DB);
    db_to_gain(db).min(MAX_GAIN)
}

/// Gain of the clip's audio `local` seconds after its start: what its waveform shows.
pub fn waveform_gain(clip: &Clip, local: f64) -> f32 {
    clip_gain(&clip.audio, clip.duration, Time::from_seconds(local))
}

/// Screen mapping of a clip's envelope.
struct Lane {
    rect: Rect,
    duration: Time,
}

impl Lane {
    fn x(&self, t: Time) -> f32 {
        let fraction = t.ticks() as f64 / self.duration.ticks().max(1) as f64;
        self.rect.left() + self.rect.width() * fraction as f32
    }

    fn time(&self, x: f32) -> Time {
        let fraction = ((x - self.rect.left()) / self.rect.width().max(1.0)).clamp(0.0, 1.0);
        Time((fraction as f64 * self.duration.ticks() as f64).round() as i64)
    }

    fn y(&self, gain: f32) -> f32 {
        self.rect.bottom() - gain_to_unit(gain) * self.rect.height()
    }

    fn gain(&self, y: f32) -> f32 {
        unit_to_gain((self.rect.bottom() - y) / self.rect.height().max(1.0))
    }
}

/// How a clip with audio appears on the timeline.
#[derive(Debug, Clone, Copy)]
pub(super) struct ClipView {
    pub rect: Rect,
    /// The track is not locked.
    pub editable: bool,
    /// Selected or hovered: the fade handles show even without fades.
    pub highlighted: bool,
    /// The clip's selected audio point.
    pub selected_point: Option<usize>,
}

/// Envelope and fade edits collected while drawing, applied afterwards.
pub(super) enum EnvelopeAction {
    Select(ClipId),
    /// The line was dragged by `delta` (height fraction): the constant volume moves,
    /// or the points on both sides of the dragged piece.
    DragLine {
        id: ClipId,
        points: [Option<usize>; 2],
        delta: f32,
    },
    MovePoint {
        id: ClipId,
        index: usize,
        time: Time,
        gain: f32,
    },
    AddPoint {
        id: ClipId,
        time: Time,
    },
    RemovePoint {
        id: ClipId,
        index: usize,
    },
    SelectPoint {
        id: ClipId,
        index: usize,
    },
    Fade {
        id: ClipId,
        edge: Edge,
        length: Time,
    },
}

/// Draws the fades and the volume envelope of a clip with audio and lets them be
/// edited.
pub(super) fn clip_overlay(
    ui: &Ui,
    painter: &Painter,
    clip: &Clip,
    view: &ClipView,
    actions: &mut Vec<EnvelopeAction>,
) {
    let ClipView {
        rect,
        editable,
        selected_point,
        ..
    } = *view;
    let visible = rect.intersect(painter.clip_rect());
    if visible.width() <= 0.0 || clip.duration <= Time::ZERO {
        return;
    }
    let lane = Lane {
        rect: rect.shrink2(vec2(0.0, 3.0)),
        duration: clip.duration,
    };
    fades(ui, painter, &lane, visible, clip, view, actions);

    let volume = &clip.audio.volume;
    let mut line_hovered = false;
    if editable {
        let press = ui.input(|i| i.pointer.press_origin());
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let first = ((visible.left() - rect.left()) / SLICE).floor() as i64;
        let last = ((visible.right() - rect.left()) / SLICE).ceil() as i64;
        for slice in first..last {
            let x = rect.left() + (slice as f32 + 0.5) * SLICE;
            let y = lane.y(volume.at(lane.time(x)));
            let band =
                Rect::from_center_size(pos2(x, y), vec2(SLICE, 2.0 * LINE_GRAB)).intersect(visible);
            if band.width() <= 0.0 || band.height() <= 0.0 {
                continue;
            }
            let response = ui.interact(
                band,
                Id::new(("audio_line", clip.id, slice)),
                Sense::click_and_drag(),
            );
            if response.hovered() || response.dragged() {
                line_hovered = true;
                ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
            }
            if response.clicked() {
                actions.push(EnvelopeAction::Select(clip.id));
            }
            if response.double_clicked()
                && let Some(p) = pointer
            {
                actions.push(EnvelopeAction::AddPoint {
                    id: clip.id,
                    time: lane.time(p.x),
                });
            }
            if response.dragged()
                && let (Some(from), Some(to)) = (press, pointer)
            {
                actions.push(EnvelopeAction::DragLine {
                    id: clip.id,
                    points: neighbours(clip, lane.time(from.x)),
                    delta: (from.y - to.y) / lane.rect.height().max(1.0),
                });
            }
            response.on_hover_text(tr("audio-envelope-hint"));
        }
    }

    // The line.
    let mut line = Vec::new();
    let mut x = visible.left();
    loop {
        line.push(pos2(x, lane.y(volume.at(lane.time(x)))));
        if x >= visible.right() {
            break;
        }
        x = (x + 2.0).min(visible.right());
    }
    let width = if line_hovered { 3.0 } else { 2.0 };
    // Keep the gain curve legible across clip fills, peaks and video thumbnails.
    painter.add(Shape::line(
        line.clone(),
        Stroke::new(width + 2.5, Color32::from_rgb(35, 29, 18)),
    ));
    painter.add(Shape::line(line, Stroke::new(width, ENVELOPE)));

    // The points.
    let keys = &volume.keyframes;
    for (index, key) in keys.iter().enumerate() {
        if key.time < Time::ZERO || key.time > clip.duration {
            continue;
        }
        let center = pos2(lane.x(key.time), lane.y(key.value));
        if !visible.expand(POINT_RADIUS).contains(center) {
            continue;
        }
        let selected = selected_point == Some(index);
        let (fill, radius) = if selected {
            (brand::ACCENT_HOVER, POINT_RADIUS + 1.0)
        } else {
            (ENVELOPE, POINT_RADIUS)
        };
        painter.circle(center, radius, fill, Stroke::new(1.0, Color32::BLACK));
        if !editable {
            continue;
        }
        let response = ui.interact(
            Rect::from_center_size(center, vec2(12.0, 12.0)),
            Id::new(("audio_point", clip.id, index)),
            Sense::click_and_drag(),
        );
        if response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        if response.clicked() || response.drag_started() {
            actions.push(EnvelopeAction::SelectPoint { id: clip.id, index });
        }
        if response.dragged()
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        {
            // A point stays between its neighbours and inside the clip.
            let lower = index
                .checked_sub(1)
                .map_or(Time::ZERO, |i| keys[i].time + Time(1))
                .max(Time::ZERO);
            let upper = keys
                .get(index + 1)
                .map_or(clip.duration, |k| k.time - Time(1))
                .min(clip.duration);
            let time = if lower <= upper {
                lane.time(p.x).clamp(lower, upper)
            } else {
                key.time
            };
            actions.push(EnvelopeAction::MovePoint {
                id: clip.id,
                index,
                time,
                gain: lane.gain(p.y),
            });
        }
        response.context_menu(|ui| {
            if ui
                .button(format!("{}  {}", icon::TRASH, tr("audio-remove-point")))
                .clicked()
            {
                actions.push(EnvelopeAction::RemovePoint { id: clip.id, index });
                ui.close();
            }
        });
    }
}

/// The points moved when the line is dragged at clip-local time `t`.
fn neighbours(clip: &Clip, t: Time) -> [Option<usize>; 2] {
    let keys = &clip.audio.volume.keyframes;
    if keys.is_empty() {
        return [None, None];
    }
    match keys.iter().rposition(|k| k.time <= t) {
        // Before the first or after the last point the line is flat at that point.
        None => [Some(0), None],
        Some(i) if i + 1 == keys.len() => [Some(i), None],
        Some(i) => [Some(i), Some(i + 1)],
    }
}

/// Shades the faded part of the clip and offers handles at its top corners. Only the
/// `visible` part is drawn: zoomed in, a long fade is far wider than the screen.
fn fades(
    ui: &Ui,
    painter: &Painter,
    lane: &Lane,
    visible: Rect,
    clip: &Clip,
    view: &ClipView,
    actions: &mut Vec<EnvelopeAction>,
) {
    let ClipView {
        editable,
        highlighted,
        ..
    } = *view;
    let (fade_in, fade_out) = fitted_fades(clip.audio.fade_in, clip.audio.fade_out, clip.duration);
    let shade = |from: Time, to: Time, curve: fn(f64) -> f32| {
        let (x0, x1) = (lane.x(from), lane.x(to));
        let (left, right) = (x0.max(visible.left()), x1.min(visible.right()));
        if x1 - x0 < 1.0 || right <= left {
            return;
        }
        // One mesh between the lane's top and the curve, sampled every 2 points.
        let mut area = Mesh::default();
        let mut line = Vec::new();
        let mut x = left;
        loop {
            let fraction = ((x - x0) / (x1 - x0)) as f64;
            let y = lane.rect.bottom() - curve(fraction) * lane.rect.height();
            let index = area.vertices.len() as u32;
            area.colored_vertex(pos2(x, lane.rect.top()), FADE_SHADE);
            area.colored_vertex(pos2(x, y), FADE_SHADE);
            if index > 0 {
                area.add_triangle(index - 2, index - 1, index);
                area.add_triangle(index - 1, index, index + 1);
            }
            line.push(pos2(x, y));
            if x >= right {
                break;
            }
            x = (x + 2.0).min(right);
        }
        painter.add(Shape::mesh(area));
        painter.add(Shape::line(
            line,
            Stroke::new(1.0, Color32::from_white_alpha(170)),
        ));
    };
    shade(Time::ZERO, fade_in, fade_in_curve);
    shade(clip.duration - fade_out, clip.duration, fade_out_curve);
    if !editable {
        return;
    }
    for (edge, length) in [(Edge::Start, fade_in), (Edge::End, fade_out)] {
        let x = match edge {
            Edge::Start => lane.x(length) + HANDLE_SIZE / 2.0,
            Edge::End => lane.x(clip.duration - length) - HANDLE_SIZE / 2.0,
        };
        let handle = Rect::from_center_size(
            pos2(x, lane.rect.top() + HANDLE_SIZE / 2.0),
            vec2(HANDLE_SIZE, HANDLE_SIZE),
        );
        let response = ui.interact(
            handle,
            Id::new(("audio_fade", clip.id, edge == Edge::Start)),
            Sense::drag(),
        );
        let active = response.hovered() || response.dragged();
        if active {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if highlighted || active || length > Time::ZERO {
            let fill = if active {
                brand::ACCENT_HOVER
            } else {
                Color32::from_white_alpha(220)
            };
            painter.rect_filled(handle.shrink(1.0), 2, fill);
            painter.rect_stroke(
                handle.shrink(1.0),
                2,
                Stroke::new(1.0, Color32::BLACK),
                egui::StrokeKind::Inside,
            );
        }
        if response.dragged()
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        {
            // Fades never overlap.
            let length = match edge {
                Edge::Start => lane
                    .time(p.x - HANDLE_SIZE / 2.0)
                    .min(clip.duration - fade_out),
                Edge::End => (clip.duration - lane.time(p.x + HANDLE_SIZE / 2.0))
                    .min(clip.duration - fade_in),
            };
            actions.push(EnvelopeAction::Fade {
                id: clip.id,
                edge,
                length: length.clamp_min(Time::ZERO),
            });
        }
        response.on_hover_text(tr(match edge {
            Edge::Start => "audio-fade-in",
            Edge::End => "audio-fade-out",
        }));
    }
}

fn clip_index(p: &ct_model::Project, id: ClipId) -> Result<(usize, usize), EditError> {
    let r = p.timeline.find(id).ok_or(EditError::NotFound)?;
    if p.timeline.tracks[r.track].locked {
        return Err(EditError::Locked);
    }
    Ok((r.track, r.index))
}

pub(super) fn apply(app: &mut EditorApp, action: EnvelopeAction) {
    match action {
        EnvelopeAction::Select(id) => {
            app.set_selection(vec![id]);
            app.state.timeline.envelope.clear();
        }
        EnvelopeAction::DragLine { id, points, delta } => {
            // Absolute values from the state before the drag, so moves do not add up.
            let Some(before) = app
                .clip_before_live_edit(id)
                .map(|c| c.audio.volume.clone())
            else {
                return;
            };
            let shift = |gain: f32| unit_to_gain(gain_to_unit(gain) + delta);
            let mut volume = before.clone();
            if points == [None, None] {
                volume.value = shift(before.value);
            }
            for i in points.into_iter().flatten() {
                if let (Some(key), Some(old)) =
                    (volume.keyframes.get_mut(i), before.keyframes.get(i))
                {
                    key.value = shift(old.value);
                }
            }
            app.edit_clip_live("Change volume", id, |c| c.audio.volume = volume);
            if !app.state.selection.contains(&id) {
                app.set_selection(vec![id]);
            }
        }
        EnvelopeAction::MovePoint {
            id,
            index,
            time,
            gain,
        } => {
            app.edit_clip_live("Move volume point", id, |c| {
                if let Some(key) = c.audio.volume.keyframes.get_mut(index) {
                    key.time = time;
                    key.value = gain;
                }
            });
            // The selected point moves along: it is found at its new time.
            let envelope = app.state.timeline.envelope;
            if envelope.selected == Some((id, index)) && envelope.anchor().is_some() {
                let seen = seen(app, id, index);
                app.state.timeline.envelope.select(id, index, seen);
            }
        }
        EnvelopeAction::AddPoint { id, time } => {
            let index = app.edit("Add volume point", |p| {
                let (track, index) = clip_index(p, id)?;
                let volume = &mut p.timeline.tracks[track].clips[index].audio.volume;
                if volume.has_keyframe_at(time) {
                    return Err(EditError::Nothing);
                }
                volume.set_at(time, volume.at(time), true);
                let index = volume
                    .keyframes
                    .iter()
                    .position(|k| k.time == time)
                    .ok_or(EditError::NotFound)?;
                volume.keyframes[index].easing = Easing::Linear;
                Ok(index)
            });
            if let Some(index) = index {
                app.set_selection(vec![id]);
                let seen = seen(app, id, index);
                app.state.timeline.envelope.select(id, index, seen);
            }
        }
        EnvelopeAction::RemovePoint { id, index } => {
            if !point_editable(app, id, index) {
                return;
            }
            app.edit("Remove volume point", |p| {
                let (track, clip) = clip_index(p, id)?;
                let volume = &mut p.timeline.tracks[track].clips[clip].audio.volume;
                let time = volume.keyframes.get(index).ok_or(EditError::NotFound)?.time;
                volume.remove_keyframe(time);
                Ok(())
            });
            app.state.timeline.envelope.clear();
        }
        EnvelopeAction::SelectPoint { id, index } => {
            let seen = seen(app, id, index);
            app.state.timeline.envelope.select(id, index, seen);
            if !app.state.selection.contains(&id) {
                app.set_selection(vec![id]);
            }
        }
        EnvelopeAction::Fade { id, edge, length } => {
            app.edit_clip_live("Fade", id, |c| match edge {
                Edge::Start => c.audio.fade_in = length,
                Edge::End => c.audio.fade_out = length,
            });
        }
    }
}

/// Clip time of point `index` of the clip's volume envelope, and the number of points
/// of that envelope.
fn seen(app: &EditorApp, id: ClipId, index: usize) -> Option<(Time, usize)> {
    let keys = &app.project().timeline.clip(id)?.audio.volume.keyframes;
    keys.get(index).map(|key| (key.time, keys.len()))
}

/// Where the selected point is now: at the time it was last seen at (an Undo or Redo
/// may have added or removed a point before it), else at its index while the envelope
/// holds as many points as then (the Undo of a drag, a trim of the clip's start moved
/// it). `None` once its clip is no longer selected or the point is gone.
fn current_point(app: &EditorApp) -> Option<(ClipId, usize)> {
    let envelope = &app.state.timeline.envelope;
    let (id, index) = envelope.selected?;
    if !app.state.selection.contains(&id) {
        return None;
    }
    let keys = &app.project().timeline.clip(id)?.audio.volume.keyframes;
    let index = match envelope.anchor() {
        Some(anchor) => match keys.iter().position(|key| key.time == anchor.time) {
            Some(found) => found,
            None if keys.len() == anchor.points && index < keys.len() => index,
            // A point was added or removed as well: which one is meant is unclear.
            None => return None,
        },
        None => (index < keys.len()).then_some(index)?,
    };
    Some((id, index))
}

/// Forgets the selected point once its clip is no longer selected or it is gone, and
/// follows it to where edits moved it.
pub(super) fn forget_stale_point(app: &mut EditorApp) {
    match current_point(app) {
        Some((id, index)) => {
            let seen = seen(app, id, index);
            app.state.timeline.envelope.select(id, index, seen);
        }
        None => app.state.timeline.envelope.clear(),
    }
}

/// Whether the current point selection can be removed without crossing a lock.
pub fn can_remove_selected_point(app: &EditorApp) -> bool {
    current_point(app).is_some_and(|(id, index)| point_editable(app, id, index))
}

fn point_editable(app: &EditorApp, id: ClipId, index: usize) -> bool {
    !app.is_focused_scope_locked()
        && app.project().timeline.find(id).is_some_and(|r| {
            let track = &app.project().timeline.tracks[r.track];
            !track.locked && index < track.clips[r.index].audio.volume.keyframes.len()
        })
}

/// A locked selected point still consumes Delete, so it cannot delete its clip.
pub fn remove_selected_point(app: &mut EditorApp) -> bool {
    forget_stale_point(app);
    match app.state.timeline.envelope.selected {
        Some((id, index)) => {
            apply(app, EnvelopeAction::RemovePoint { id, index });
            true
        }
        None => false,
    }
}

// ------------------------------------------------------------- track headers

/// Track volume and ducking changes from the track headers.
pub(super) enum TrackAction {
    /// Part of a drag.
    Volume(super::commands::TrackTarget, f32),
    /// Part of a drag.
    DuckingSettings(super::commands::TrackTarget, Ducking),
}

/// Splits a header row into the name row and the volume row below it.
pub(super) fn split_header(row: Rect) -> (Rect, Rect) {
    let split = row.bottom() - HEADER_CONTROLS_HEIGHT;
    (
        Rect::from_min_max(row.min, pos2(row.right(), split + 4.0)),
        Rect::from_min_max(pos2(row.left(), split), row.max),
    )
}

/// Track volume (in dB) and the ducking toggle; right-click on the toggle shows the
/// ducking settings.
pub(super) fn track_controls(
    ui: &mut Ui,
    rect: Rect,
    clip: Rect,
    track: &Track,
    target: &super::commands::TrackTarget,
    enabled: bool,
    actions: &mut Vec<HeaderAction>,
) {
    let mut controls = ui.new_child(UiBuilder::new().max_rect(rect.shrink2(vec2(8.0, 1.0))));
    let ui = &mut controls;
    ui.set_clip_rect(clip);
    if !enabled {
        ui.disable();
    }
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let mut db = if track.volume > 0.0 {
            gain_to_db(track.volume).clamp(MIN_TRACK_DB, MAX_TRACK_DB)
        } else {
            MIN_TRACK_DB
        };
        let response = ui
            .add_sized(
                vec2(72.0, 18.0),
                egui::DragValue::new(&mut db)
                    .range(MIN_TRACK_DB..=MAX_TRACK_DB)
                    .speed(0.2)
                    .custom_formatter(|v, _| {
                        if v <= MIN_TRACK_DB as f64 {
                            "-∞ dB".to_owned()
                        } else {
                            format!("{v:+.1} dB")
                        }
                    })
                    .custom_parser(|s| {
                        s.trim()
                            .trim_end_matches("dB")
                            .trim()
                            .replace(',', ".")
                            .parse()
                            .ok()
                    }),
            )
            .on_hover_text(tr("timeline-track-volume"));
        // It shows only a number: named for screen readers and UI Automation.
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_label(tr("timeline-track-volume"));
        });
        if response.drag_started() || response.gained_focus() {
            actions.push(HeaderAction::Focus(target.clone()));
        }
        if response.changed() {
            let gain = if db <= MIN_TRACK_DB {
                0.0
            } else {
                db_to_gain(db)
            };
            actions.push(HeaderAction::Audio(TrackAction::Volume(
                target.clone(),
                gain,
            )));
        }

        let on = track.ducking.is_some();
        let mut text = RichText::new(icon::MUSIC_NOTES_MINUS).size(15.0);
        if on {
            text = text.color(brand::ACCENT_HOVER);
        }
        let button = egui::Button::new(text)
            .frame(false)
            .min_size(vec2(24.0, 20.0));
        let response = ui.add(button);
        crate::ui::widgets::accessible_toggle(&response, &tr("timeline-ducking"), on);
        let response = response.on_hover_text(tr("timeline-ducking"));
        if response.secondary_clicked() {
            actions.push(HeaderAction::Focus(target.clone()));
        }
        if response.clicked() {
            actions.push(HeaderAction::Command(
                super::commands::Command::Ducking,
                target.clone(),
            ));
        }
        response.context_menu(|ui| ducking_settings(ui, track, target, actions));
    });
}

pub(super) fn ducking_settings(
    ui: &mut Ui,
    track: &Track,
    target: &super::commands::TrackTarget,
    actions: &mut Vec<HeaderAction>,
) {
    let mut on = track.ducking.is_some();
    if ui.checkbox(&mut on, tr("audio-ducking")).changed() {
        actions.push(HeaderAction::Command(
            super::commands::Command::Ducking,
            target.clone(),
        ));
    }
    let Some(mut d) = track.ducking else {
        return;
    };
    Grid::new(("ducking", track.id))
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show_in_direction(ui, |ui| {
            let row = |ui: &mut Ui,
                       label: &str,
                       value: &mut f32,
                       range: std::ops::RangeInclusive<f32>,
                       suffix: &str| {
                ui.label(tr(label));
                let slider = Slider::new(value, range)
                    .suffix(suffix)
                    .max_decimals(0)
                    .logarithmic(suffix == " ms");
                let changed = ui.add(slider).changed();
                ui.end_row();
                changed
            };
            let changed = row(ui, "ducking-depth", &mut d.depth_db, 0.0..=40.0, " dB")
                | row(
                    ui,
                    "audio-threshold",
                    &mut d.threshold_db,
                    -70.0..=-10.0,
                    " dB",
                )
                | row(ui, "audio-attack", &mut d.attack_ms, 5.0..=1000.0, " ms")
                | row(ui, "audio-release", &mut d.release_ms, 50.0..=5000.0, " ms");
            if changed {
                actions.push(HeaderAction::Audio(TrackAction::DuckingSettings(
                    target.clone(),
                    d,
                )));
            }
        });
}

pub(super) fn apply_track(app: &mut EditorApp, action: TrackAction) {
    if app.is_focused_scope_locked() {
        return;
    }
    let target = match &action {
        TrackAction::Volume(target, _) | TrackAction::DuckingSettings(target, _) => target,
    };
    let Some(index) = target.resolve(app) else {
        return;
    };
    app.state.focused_track = index;
    let id = app.project().timeline.tracks[index].id;
    let find = |p: &mut ct_model::Project| {
        p.timeline
            .tracks
            .iter()
            .position(|track| track.id == id)
            .ok_or(EditError::NotFound)
    };
    match action {
        TrackAction::Volume(_, gain) => app.edit_project_live("Track volume", |p| {
            let index = find(p)?;
            p.timeline.tracks[index].volume = gain;
            Ok(())
        }),
        TrackAction::DuckingSettings(_, ducking) => app.edit_project_live("Ducking", |p| {
            let index = find(p)?;
            p.timeline.tracks[index].ducking = Some(ducking);
            Ok(())
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_scale() {
        assert_eq!(gain_to_unit(1.0), 0.75);
        assert!((gain_to_unit(db_to_gain(-12.0)) - 0.5).abs() < 1e-6);
        assert!(gain_to_unit(MAX_GAIN) > 0.99);
        assert_eq!(gain_to_unit(10.0), 1.0);
        assert_eq!(gain_to_unit(0.0), 0.0);
        assert_eq!(unit_to_gain(0.0), 0.0, "the bottom is silence");
        assert!((unit_to_gain(1.0) - db_to_gain(12.0)).abs() < 1e-5);
        for unit in [0.1, 0.3, 0.5, 0.75, 0.9] {
            assert!((gain_to_unit(unit_to_gain(unit)) - unit).abs() < 1e-5);
        }
    }

    #[test]
    fn long_fades_draw_only_what_is_on_screen() {
        // A 60 s clip with a 30 s fade out at 4000 px/s (the closest zoom): only its
        // last 1600 points are on screen.
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(60.0),
            ct_model::ClipSource::Color([0; 4]),
            Time::ZERO,
            None,
        );
        clip.audio.fade_out = Time::from_seconds(30.0);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 100.0));
        let view = ClipView {
            rect: Rect::from_min_max(pos2(1600.0 - 60.0 * 4000.0, 10.0), pos2(1600.0, 70.0)),
            editable: true,
            highlighted: true,
            selected_point: None,
        };
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let painter = ui.painter_at(screen);
            clip_overlay(ui, &painter, &clip, &view, &mut Vec::new());
        });
        output.textures_delta.clear();
        let shapes = output.shapes.len();
        let vertices: usize = ctx
            .tessellate(output.shapes, 1.0)
            .iter()
            .map(|p| match &p.primitive {
                egui::epaint::Primitive::Mesh(mesh) => mesh.vertices.len(),
                egui::epaint::Primitive::Callback(_) => 0,
            })
            .sum();
        assert!(shapes < 20, "{shapes} shapes");
        assert!(vertices < 20_000, "{vertices} vertices");
    }

    /// An app with a 3 s sound with points at 0.5 s and 1.5 s, the clip selected.
    fn app_with_points() -> (egui::Context, EditorApp, ClipId) {
        let ctx = egui::Context::default();
        let mut app = EditorApp::new(
            &ctx,
            crate::settings::Settings {
                language: Some(ct_i18n::Language::English),
                ..Default::default()
            },
            None,
            None,
        );
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(3.0),
            ct_model::ClipSource::Media {
                media: ct_model::MediaId(1),
                video_stream: None,
                audio_stream: Some(0),
            },
            Time::ZERO,
            Some(Time::from_seconds(3.0)),
        );
        clip.audio.volume.set_at(Time::from_seconds(0.5), 0.4, true);
        clip.audio.volume.set_at(Time::from_seconds(1.5), 0.8, true);
        let mut project = ct_model::Project::default();
        let id = project.timeline.insert_clip(0, clip).unwrap();
        app.doc.editor = crate::scoped_editor::ScopedEditor::new(project);
        app.state.selection = vec![id];
        (ctx, app, id)
    }

    fn point_times(app: &EditorApp, id: ClipId) -> Vec<Time> {
        let clip = app.project().timeline.clip(id).unwrap();
        clip.audio.volume.keyframes.iter().map(|k| k.time).collect()
    }

    #[test]
    fn delete_removes_the_selected_point_after_undo_and_redo_moved_its_index() {
        let (ctx, mut app, id) = app_with_points();
        let added = Time::from_seconds(1.0);
        apply(&mut app, EnvelopeAction::AddPoint { id, time: added });
        app.execute(&ctx, crate::actions::Action::Undo);
        // The point at 1.5 s is the second one again; Redo puts the added point
        // before it.
        apply(&mut app, EnvelopeAction::SelectPoint { id, index: 1 });
        app.execute(&ctx, crate::actions::Action::Redo);
        assert_eq!(point_times(&app, id).len(), 3);
        assert!(can_remove_selected_point(&app));
        assert!(remove_selected_point(&mut app));
        assert_eq!(
            point_times(&app, id),
            [Time::from_seconds(0.5), added],
            "the point selected at 1.5 s goes, not the one Redo put at its index"
        );

        // A point that Undo removed stays unselected: Delete removes no other point.
        let (ctx, mut app, id) = app_with_points();
        apply(&mut app, EnvelopeAction::AddPoint { id, time: added });
        app.execute(&ctx, crate::actions::Action::Undo);
        assert!(!can_remove_selected_point(&app));
        assert!(!remove_selected_point(&mut app));
        assert_eq!(
            point_times(&app, id),
            [Time::from_seconds(0.5), Time::from_seconds(1.5)]
        );
    }

    #[test]
    fn a_dragged_selected_point_stays_selected() {
        let (_, mut app, id) = app_with_points();
        apply(&mut app, EnvelopeAction::SelectPoint { id, index: 0 });
        let moved = Time::from_seconds(0.75);
        apply(
            &mut app,
            EnvelopeAction::MovePoint {
                id,
                index: 0,
                time: moved,
                gain: 0.5,
            },
        );
        app.finish_live_edit();
        forget_stale_point(&mut app);
        assert_eq!(app.state.timeline.envelope.selected, Some((id, 0)));
        assert!(remove_selected_point(&mut app));
        assert_eq!(point_times(&app, id), [Time::from_seconds(1.5)]);
    }

    #[test]
    fn delete_after_undoing_a_drag_removes_the_point_not_the_clip() {
        // With a frame between Undo and Delete (the timeline follows the point) and
        // without one (Delete looks for it itself).
        for frame in [true, false] {
            let (ctx, mut app, id) = app_with_points();
            apply(&mut app, EnvelopeAction::SelectPoint { id, index: 0 });
            apply(
                &mut app,
                EnvelopeAction::MovePoint {
                    id,
                    index: 0,
                    time: Time::from_seconds(0.75),
                    gain: 0.5,
                },
            );
            app.finish_live_edit();
            forget_stale_point(&mut app);
            // Undo puts the point back at 0.5 s, where no point was seen last: it is
            // the same point all the same, as the envelope still holds two.
            app.execute(&ctx, crate::actions::Action::Undo);
            assert_eq!(
                point_times(&app, id),
                [Time::from_seconds(0.5), Time::from_seconds(1.5)]
            );
            if frame {
                forget_stale_point(&mut app);
                assert_eq!(app.state.timeline.envelope.selected, Some((id, 0)));
            }
            assert!(can_remove_selected_point(&app), "{frame}");
            app.execute(&ctx, crate::actions::Action::Delete);
            assert!(
                app.project().timeline.clip(id).is_some(),
                "{frame}: the clip stays"
            );
            assert_eq!(point_times(&app, id), [Time::from_seconds(1.5)], "{frame}");
        }
    }

    #[test]
    fn dragging_the_line_moves_the_points_around_it() {
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(4.0),
            ct_model::ClipSource::Color([0; 4]),
            Time::ZERO,
            None,
        );
        assert_eq!(neighbours(&clip, Time::ZERO), [None, None]);
        for t in [1.0, 3.0] {
            clip.audio.volume.set_at(Time::from_seconds(t), 1.0, true);
        }
        let at = |t| neighbours(&clip, Time::from_seconds(t));
        assert_eq!(at(0.5), [Some(0), None]);
        assert_eq!(at(2.0), [Some(0), Some(1)]);
        assert_eq!(at(3.5), [Some(1), None]);
    }
}
