//! Bottom: timeline with toolbar, ruler, markers, track headers, clips and playhead.

use std::sync::Arc;

use crate::scoped_editor::Gesture;
use ct_i18n::tr;
use ct_model::snap::{snap, snap_span, snap_targets};
use ct_model::{ClipId, ClipSource, FrameRate, MarkerId, MediaId, MediaKind, Speed, Time};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Id, Margin, Panel, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use egui_phosphor::regular as icon;

use crate::actions::Action;
use crate::app::EditorApp;
use crate::media_library::MediaEntry;
use crate::theme::{Palette, brand};
use crate::ui::speed::SpeedChoice;
use crate::ui::widgets::{accessible_name, accessible_toggle, action_icon_button};

pub mod audio;
pub mod clip_markers;
pub mod commands;
mod filmstrips;
mod partners;
mod range_handles;
mod row_layout;
mod speed;
mod track_name;
use row_layout::RowLayout;

pub const MIN_PIXELS_PER_SECOND: f32 = 0.5;
pub const MAX_PIXELS_PER_SECOND: f32 = 4000.0;
// Leave enough room for the default track name and number in every core locale.
const HEADER_WIDTH: f32 = 200.0;
/// Room the buttons right of a track name take in its header.
const HEADER_BUTTONS: f32 = 112.0;
const RULER_HEIGHT: f32 = 30.0;
const TRACK_HEIGHT: f32 = 58.0;
/// Width of the trim handles at clip edges.
const EDGE_GRAB: f32 = 7.0;
/// Snap distance in screen points.
const SNAP_PX: f32 = 8.0;
/// Visible span of an empty project when fitting.
const EMPTY_FIT_SECONDS: f32 = 60.0;

mod colors {
    use egui::Color32;
    pub const VIDEO: Color32 = Color32::from_rgb(0x3E, 0x6F, 0xD8);
    pub const AUDIO: Color32 = Color32::from_rgb(0x2F, 0x9E, 0x6E);
    pub const IMAGE: Color32 = Color32::from_rgb(0x8E, 0x5B, 0xD6);
    pub const ANNOTATION: Color32 = Color32::from_rgb(0xD9, 0x7A, 0x2B);
    pub const EFFECT: Color32 = Color32::from_rgb(0x5A, 0x6B, 0x80);
    pub const MARKER: Color32 = Color32::from_rgb(0x2D, 0xD4, 0xBF);
}

#[derive(Debug)]
enum Drag {
    Playhead,
    Range {
        anchor: Time,
    },
    RangeEdge(range_handles::RangeDrag),
    Move {
        ids: Vec<ClipId>,
        grab: Time,
        grab_track: usize,
        gesture: Gesture,
    },
    TrimStart {
        id: ClipId,
        gesture: Gesture,
    },
    TrimEnd {
        id: ClipId,
        gesture: Gesture,
    },
    /// Ctrl+drag of an edge: the speed of the clip and its in-sync partners (the
    /// dragged clip first) changes so that its media fills the new length.
    Retime {
        ids: Vec<ClipId>,
        edge: ct_model::Edge,
        gesture: Gesture,
    },
    /// The end edge of a still: how long its frame stays (time on all tracks).
    StillLength {
        id: ClipId,
        gesture: Gesture,
    },
    Marker {
        id: MarkerId,
        gesture: Gesture,
    },
}

#[derive(Debug)]
pub struct TimelineState {
    pub captions: crate::ui::captions::State,
    pub pixels_per_second: f32,
    /// Leftmost visible time in seconds.
    pub scroll_seconds: f32,
    /// Vertical scroll offset of the track area in points.
    pub scroll_y: f32,
    /// Selected time range for range edits (delete, ripple delete, copy).
    pub range: Option<(Time, Time)>,
    pub snapping: bool,
    /// Playback repeats the range (or the whole timeline without one).
    pub loop_playback: bool,
    /// Track and time of the last right click on empty lane space, for its menu.
    pub(crate) context_at: Option<(usize, Time)>,
    fit_requested: bool,
    drag: Option<Drag>,
    /// Time a snap line is shown at during drags.
    snap_line: Option<Time>,
    /// Screen area of the track lanes in the last frame (for tests and tooltips).
    tracks_rect: Rect,
    rows: RowLayout,
    pub envelope: audio::EnvelopeState,
    pub ducking_editor: Option<commands::TrackTarget>,
    /// Label shown next to the pointer during an edge drag (speed, hints).
    drag_label: Option<(Pos2, String)>,
    /// Where the media of a clip whose edge is dragged begins or ends: track and time.
    media_tick: Option<(usize, Time)>,
}

impl Default for TimelineState {
    fn default() -> Self {
        Self {
            captions: Default::default(),
            pixels_per_second: 40.0,
            scroll_seconds: 0.0,
            scroll_y: 0.0,
            range: None,
            snapping: true,
            loop_playback: false,
            context_at: None,
            fit_requested: true,
            drag: None,
            snap_line: None,
            tracks_rect: Rect::NOTHING,
            rows: RowLayout::default(),
            envelope: Default::default(),
            ducking_editor: None,
            drag_label: None,
            media_tick: None,
        }
    }
}

impl TimelineState {
    /// View gestures cannot survive a change of composition owner.
    pub(crate) fn cancel_range_drag(&mut self) {
        if matches!(self.drag, Some(Drag::RangeEdge(_))) {
            self.drag = None;
            self.snap_line = None;
        }
    }

    /// Whether a clip, edge or marker drag is in progress (its undo step is still open).
    pub fn is_dragging_edit(&self) -> bool {
        self.captions.drag.is_some()
            || matches!(
                self.drag,
                Some(
                    Drag::Move { .. }
                        | Drag::TrimStart { .. }
                        | Drag::TrimEnd { .. }
                        | Drag::Retime { .. }
                        | Drag::StillLength { .. }
                        | Drag::Marker { .. }
                )
            )
    }

    pub fn zoom_by(&mut self, factor: f32) {
        self.pixels_per_second =
            (self.pixels_per_second * factor).clamp(MIN_PIXELS_PER_SECOND, MAX_PIXELS_PER_SECOND);
    }

    /// Zooms while keeping the time under `anchor_x` (pixels from the lanes' left edge) fixed.
    pub fn zoom_at(&mut self, factor: f32, anchor_x: f32) {
        let anchor_time = self.scroll_seconds + anchor_x / self.pixels_per_second;
        self.zoom_by(factor);
        self.scroll_seconds = (anchor_time - anchor_x / self.pixels_per_second).max(0.0);
    }

    pub fn request_fit(&mut self) {
        self.fit_requested = true;
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some() || self.captions.drag.is_some()
    }

    /// Screen position of time `t` on model track `track` (center of the lane), as laid
    /// out in the last frame.
    pub fn screen_pos(&self, t: Time, track: usize, track_count: usize) -> Pos2 {
        let center = if self.rows.len() == track_count {
            let (top, height) = self.rows.row(track);
            top + height / 2.0
        } else {
            (track_count.saturating_sub(1 + track) as f32 + 0.5) * TRACK_HEIGHT
        };
        pos2(
            self.x_of(t, self.tracks_rect.left()),
            self.tracks_rect.top() + center - self.scroll_y,
        )
    }

    fn x_of(&self, t: Time, lanes_left: f32) -> f32 {
        lanes_left + (t.as_seconds() as f32 - self.scroll_seconds) * self.pixels_per_second
    }

    fn time_at(&self, x: f32, lanes_left: f32) -> Time {
        Time::from_seconds(
            ((x - lanes_left) / self.pixels_per_second + self.scroll_seconds).max(0.0) as f64,
        )
    }

    fn snap_threshold(&self) -> Time {
        Time::from_seconds((SNAP_PX / self.pixels_per_second) as f64)
    }
}

/// Ruler spacing: the major tick interval and how many minor subdivisions it has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RulerStep {
    pub major: Time,
    pub minor_divisions: u32,
}

/// Chooses the smallest "nice" major tick interval whose labels are at least `min_px`
/// apart at the given zoom.
pub fn ruler_step(pixels_per_second: f32, rate: FrameRate, min_px: f32) -> RulerStep {
    let frame = rate.frame_duration();
    let frame_steps = [(1, 1), (2, 2), (5, 5), (10, 2)];
    let second_steps: [(i64, u32); 13] = [
        (1, 2),
        (2, 2),
        (5, 5),
        (10, 2),
        (15, 3),
        (30, 3),
        (60, 2),
        (120, 2),
        (300, 5),
        (600, 2),
        (900, 3),
        (1800, 3),
        (3600, 2),
    ];
    let candidates = frame_steps
        .iter()
        .map(|&(f, d)| (Time(frame.ticks() * f), d))
        .filter(|(t, _)| *t < Time::from_seconds(1.0))
        .chain(
            second_steps
                .iter()
                .map(|&(s, d)| (Time::from_seconds(s as f64), d)),
        );
    for (major, minor_divisions) in candidates {
        if major.as_seconds() as f32 * pixels_per_second >= min_px {
            return RulerStep {
                major,
                minor_divisions,
            };
        }
    }
    RulerStep {
        major: Time::from_seconds(7200.0),
        minor_divisions: 2,
    }
}

/// Screen geometry of the timeline body for one frame.
struct Geo {
    headers: Rect,
    ruler: Rect,
    tracks: Rect,
    track_count: usize,
    rows: RowLayout,
    scroll_y: f32,
}

impl Geo {
    /// Row rectangle of model track `index` (the highest track is drawn on top).
    fn row(&self, index: usize) -> Rect {
        let (top, height) = self.rows.row(index);
        Rect::from_min_size(
            pos2(self.tracks.left(), self.tracks.top() + top - self.scroll_y),
            vec2(self.tracks.width(), height),
        )
    }

    fn header_row(&self, index: usize) -> Rect {
        let lane = self.row(index);
        Rect::from_min_max(
            pos2(self.headers.left(), lane.top()),
            pos2(self.headers.right(), lane.bottom()),
        )
    }

    /// Model track index under screen `y` (clamped to existing tracks).
    fn track_at(&self, y: f32) -> usize {
        if self.track_count == 0 {
            return 0;
        }
        self.rows.track_at(y - self.tracks.top() + self.scroll_y)
    }

    fn content_height(&self) -> f32 {
        self.rows.total
    }
}

pub fn show(ui: &mut Ui, app: &mut EditorApp) {
    commands::ducking_editor(ui.ctx(), app);
    let palette = Palette::of(ui);
    // Keep enough editor height for a wrapped canvas toolbar, transport and a
    // useful preview at the supported 960 × 600 window size.
    let max_height = (ui.available_height() * 0.7).min((ui.available_height() - 300.0).max(150.0));
    Panel::bottom("timeline")
        .resizable(true)
        .default_size(300.0)
        .min_size(150.0)
        .max_size(max_height)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .stroke(Stroke::new(1.0, palette.border)),
        )
        .show(ui, |ui| {
            crate::ui::groups::show(ui, app);
            toolbar(ui, app, &palette);
            body(ui, app, &palette);
        });
}

fn toolbar(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    Frame::new()
        .fill(palette.panel_raised)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                for action in [Action::Undo, Action::Redo] {
                    action_icon_button(ui, app, action);
                }
                ui.separator();
                for action in [Action::Cut, Action::Copy, Action::Paste, Action::Split] {
                    action_icon_button(ui, app, action);
                }
                action_icon_button(ui, app, Action::GroupSelection);
                ui.separator();
                action_icon_button(ui, app, Action::AddMarker);
                action_icon_button(ui, app, Action::AddTrack);
                ui.separator();
                let snapping = app.state.timeline.snapping;
                let label = RichText::new(icon::ARROWS_IN_LINE_HORIZONTAL).size(17.0);
                let response = ui.selectable_label(snapping, label);
                accessible_toggle(&response, &tr("timeline-snapping"), snapping);
                if response.on_hover_text(tr("timeline-snapping")).clicked() {
                    commands::Command::Snapping.execute(app, ui.ctx());
                }
                if let Some((start, end)) = app.state.timeline.range {
                    let rate = app.frame_rate();
                    ui.label(
                        RichText::new(format!("{} – {}", start.timecode(rate), end.timecode(rate)))
                            .monospace()
                            .color(brand::ACCENT_HOVER),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    action_icon_button(ui, app, Action::TimelineZoomFit);
                    action_icon_button(ui, app, Action::TimelineZoomIn);
                    let mut log_zoom = app.state.timeline.pixels_per_second.ln();
                    let slider = egui::Slider::new(
                        &mut log_zoom,
                        MIN_PIXELS_PER_SECOND.ln()..=MAX_PIXELS_PER_SECOND.ln(),
                    )
                    .show_value(false);
                    let response = ui.add_sized(vec2(140.0, 18.0), slider);
                    accessible_name(&response, &tr("timeline-zoom"));
                    if response.changed() {
                        app.state.timeline.pixels_per_second = log_zoom.exp();
                    }
                    action_icon_button(ui, app, Action::TimelineZoomOut);
                });
            });
        });
}

/// Track-header requests collected while drawing, applied afterwards.
enum HeaderAction {
    Command(commands::Command, commands::TrackTarget),
    Settings(commands::TrackTarget),
    Focus(commands::TrackTarget),
    Audio(audio::TrackAction),
}

/// Clip requests collected while drawing.
enum ClipAction {
    Click {
        id: ClipId,
        track: usize,
        toggle: bool,
    },
    StartDrag {
        id: ClipId,
        edge: Edge,
        pointer: Pos2,
        modifiers: egui::Modifiers,
    },
    /// A command picked from the clip's context menu.
    Menu {
        id: ClipId,
        action: Action,
    },
    /// A speed picked from the clip's context menu or its speed badge.
    Speed {
        id: ClipId,
        speed: Speed,
    },
    /// Custom… speed: the clip's speed field in the properties.
    CustomSpeed(ClipId),
    DetachAudio(ClipId),
    Preview(MediaId),
    OpenGroup(ClipId),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Edge {
    Start,
    End,
    Body,
}

fn body(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    let rect = ui.available_rect_before_wrap();
    let (rect, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
    let track_count = app.project().timeline.tracks.len();
    let caption_height = if !app.project().timeline.captions.cues.is_empty()
        || app.state.active_tool == crate::ui::tools::Tool::Captions
    {
        40.0
    } else {
        0.0
    };
    let headers = Rect::from_min_max(
        pos2(rect.left(), rect.top() + RULER_HEIGHT + caption_height),
        pos2(rect.left() + HEADER_WIDTH, rect.bottom()),
    );
    let ruler = Rect::from_min_max(
        pos2(headers.right(), rect.top()),
        pos2(rect.right(), rect.top() + RULER_HEIGHT),
    );
    let tracks = Rect::from_min_max(
        pos2(headers.right(), ruler.bottom() + caption_height),
        rect.max,
    );
    let rows = RowLayout::new(
        app.project()
            .timeline
            .tracks
            .iter()
            .map(ct_model::Track::display_height),
    );
    let max_scroll_y = (rows.total - tracks.height()).max(0.0);
    app.state.timeline.scroll_y = app.state.timeline.scroll_y.clamp(0.0, max_scroll_y);
    let geo = Geo {
        headers,
        ruler,
        tracks,
        track_count,
        rows: rows.clone(),
        scroll_y: app.state.timeline.scroll_y,
    };
    app.state.timeline.tracks_rect = tracks;
    app.state.timeline.rows = rows;

    fit_if_requested(app, &geo);
    handle_wheel(ui, app, &geo, rect);
    if caption_height > 0.0 {
        let lane = Rect::from_min_max(
            pos2(headers.right(), ruler.bottom()),
            pos2(rect.right(), tracks.top()),
        );
        let header = Rect::from_min_max(
            pos2(rect.left(), ruler.bottom()),
            pos2(headers.right(), tracks.top()),
        );
        crate::ui::captions::lane::show(ui, app, lane, header, palette);
    }

    let ctx = ui.ctx().clone();
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let modifiers = ui.input(|i| i.modifiers);

    // Background interactions first: clips created later take precedence.
    let lanes_response = ui.interact(tracks, ui.id().with("lanes"), Sense::click_and_drag());
    let ruler_response = ui.interact(ruler, ui.id().with("ruler"), Sense::click_and_drag());

    let painter = ui.painter_at(tracks);
    draw_lanes(&painter, &geo, app, palette);

    // Clips.
    audio::forget_stale_point(app);
    let assets = crate::media_library::asset_index(&app.media);
    let mut clip_actions = Vec::new();
    let mut envelope_actions = Vec::new();
    let mut needs_cjk = false;
    let scope_editable = !app.is_focused_scope_locked();
    let timeline = &app.doc.project().timeline;
    let partners = partners::Partners::new(timeline, &app.state.selection);
    for (track_index, track) in timeline.tracks.iter().enumerate() {
        let row = geo.row(track_index);
        if !row.intersects(tracks) {
            continue;
        }
        for clip in &track.clips {
            let x0 = app.state.timeline.x_of(clip.start, tracks.left());
            let x1 = app.state.timeline.x_of(clip.end(), tracks.left());
            if x1 < tracks.left() || x0 > tracks.right() {
                continue;
            }
            let clip_rect = Rect::from_min_max(
                pos2(x0, row.top() + 3.0),
                pos2(x1.max(x0 + 2.0), row.bottom() - 3.0),
            );
            let selected = app.state.selection.contains(&clip.id);
            let related = partners.contains(clip.id);
            let entry = clip.source.media_id().and_then(|m| assets.get(&m).copied());
            let name = clip
                .name
                .clone()
                .or_else(|| entry.map(|e| e.name.clone()))
                .or_else(|| match &clip.source {
                    ClipSource::Annotation(a) => {
                        Some(crate::ui::annotation_props::annotation_label(a))
                    }
                    ClipSource::Background(bg) => Some(crate::ui::backgrounds::label(bg)),
                    ClipSource::Svg(artwork) => Some(artwork.name.clone()),
                    ClipSource::Lottie(artwork) => Some(artwork.name.clone()),
                    ClipSource::Group(_) => Some(tr("group-default-name")),
                    _ => None,
                })
                .unwrap_or_default();
            let name = if clip.is_still() {
                format!("{} {} · {name}", icon::SNOWFLAKE, tr("timeline-freeze"))
            } else {
                name
            };
            let display_name = if related {
                format!("{} {name}", icon::LINK)
            } else {
                name.clone()
            };
            let label_visible = draw_clip(
                &painter,
                clip_rect,
                clip,
                entry,
                ClipAppearance {
                    palette,
                    name: &display_name,
                    selected,
                    dimmed: track.hidden && track.muted,
                },
                &mut app.filmstrips,
            );
            if label_visible
                && ui.is_rect_visible(clip_rect)
                && app.fonts.needs_cjk_for_text(&display_name)
            {
                needs_cjk = true;
            }
            if related && !selected {
                partners::outline(&painter, clip_rect, track.locked || !scope_editable);
            }

            let editable = scope_editable && !track.locked;
            let response = ui.interact(
                clip_rect.intersect(tracks),
                Id::new(("clip", clip.id)),
                if editable {
                    Sense::click_and_drag()
                } else {
                    Sense::click()
                },
            );
            let accessible_label = if name.is_empty() {
                tr("prop-clip")
            } else {
                name.clone()
            };
            // Distinguish an instance on the timeline from its same-named
            // library asset or annotation preset in other panels.
            let accessible_label = ct_i18n::tr_args(
                "timeline-clip-name",
                &[("name", accessible_label.as_str().into())],
            );
            let response =
                partners::describe(response, &accessible_label, selected, related, !editable);
            let edge = pointer.map_or(Edge::Body, |p| edge_at(clip_rect, p));
            let on_edge = editable && edge != Edge::Body;
            if on_edge && (response.hovered() || response.dragged()) {
                // Ctrl+drag changes the speed.
                let retime = modifiers.command && clip.can_change_speed();
                ctx.set_cursor_icon(if retime {
                    CursorIcon::ResizeColumn
                } else {
                    CursorIcon::ResizeHorizontal
                });
            }
            let response = match edge_hint(clip, edge) {
                Some(hint) if on_edge && app.state.timeline.drag.is_none() => {
                    response.on_hover_text(hint)
                }
                _ => response,
            };
            if response.clicked() {
                clip_actions.push(ClipAction::Click {
                    id: clip.id,
                    track: track_index,
                    toggle: modifiers.command || modifiers.shift,
                });
            }
            if response.double_clicked() {
                if matches!(clip.source, ClipSource::Group(_)) {
                    clip_actions.push(ClipAction::OpenGroup(clip.id));
                } else if let Some(media) = clip.source.media_id() {
                    clip_actions.push(ClipAction::Preview(media));
                }
            }
            // Use where the button went down, not where the drag threshold was crossed,
            // so the clip follows the pointer exactly.
            if response.drag_started()
                && editable
                && let Some(p) = ui
                    .input(|i| i.pointer.press_origin())
                    .or_else(|| response.interact_pointer_pos())
            {
                clip_actions.push(ClipAction::StartDrag {
                    id: clip.id,
                    edge: edge_at(clip_rect, p),
                    pointer: p,
                    modifiers,
                });
            }
            let hovered = response.hovered();
            response
                .context_menu(|ui| clip_context_menu(ui, app, clip, editable, &mut clip_actions));
            if clip.source.has_audio() {
                let point = app.state.timeline.envelope.selected;
                let view = audio::ClipView {
                    rect: clip_rect,
                    editable,
                    highlighted: selected || hovered,
                    selected_point: point.filter(|(c, _)| *c == clip.id).map(|(_, i)| i),
                };
                audio::clip_overlay(ui, &painter, clip, &view, &mut envelope_actions);
            }
            // Over the volume line, so that they stay readable.
            let inner = clip_rect.shrink(2.0);
            let badges = painter.with_clip_rect(inner.intersect(painter.clip_rect()));
            if let Some(badge) = speed::draw_badges(&badges, inner, clip) {
                speed_badge(ui, app, clip, badge.intersect(tracks), &mut clip_actions);
            }
        }
        // Over the clips, so that transitions between clips cover both.
        for index in 0..track.clips.len() {
            draw_transitions(
                &painter,
                &app.state.timeline,
                tracks.left(),
                row,
                track,
                index,
            );
        }
    }
    drop(assets);
    if needs_cjk {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
    for action in clip_actions {
        apply_clip_action(app, &ctx, &geo, action);
    }
    for action in envelope_actions {
        audio::apply(app, action);
    }
    clip_markers::show(ui, app, &geo);

    let range_claimed = range_handles::interact(ui, app, &geo);
    // Empty-lane and ruler clicks/drags move the playhead (Shift on the ruler: range).
    if !range_claimed && app.state.timeline.drag.is_none() {
        if ruler_response.drag_started() {
            let origin = ui.input(|i| i.pointer.press_origin()).or(pointer);
            app.state.timeline.drag = Some(if modifiers.shift {
                let anchor = origin.map_or(Time::ZERO, |p| snapped_time(app, p.x, &geo, &[]));
                Drag::Range { anchor }
            } else {
                Drag::Playhead
            });
        } else if lanes_response.drag_started() {
            app.state.timeline.drag = Some(Drag::Playhead);
        }
    }
    if !range_claimed
        && (ruler_response.clicked() || lanes_response.clicked())
        && let Some(p) = pointer
    {
        if lanes_response.clicked() {
            app.set_selection(Vec::new());
            app.state.focused_track = geo.track_at(p.y);
        }
        if !modifiers.shift {
            app.state.timeline.range = None;
        }
        app.state.playhead = app
            .frame_rate()
            .snap_floor(app.state.timeline.time_at(p.x, tracks.left()));
    }
    if app.state.timeline.range.is_some() {
        ruler_response.context_menu(|ui| range_menu(ui, app));
    }
    if lanes_response.secondary_clicked()
        && let Some(p) = pointer
    {
        app.state.timeline.context_at = Some((
            geo.track_at(p.y),
            app.state.timeline.time_at(p.x, tracks.left()),
        ));
    }
    lanes_response.context_menu(|ui| {
        if app.state.timeline.range.is_some() {
            range_menu(ui, app);
            ui.separator();
        }
        if let Some((track, at)) = app.state.timeline.context_at {
            let label = format!(
                "{}  {}",
                icon::ARROWS_IN_LINE_HORIZONTAL,
                tr("timeline-close-gap")
            );
            if ui
                .add_enabled(
                    commands::can_close_gap(app, track, at),
                    egui::Button::new(label),
                )
                .clicked()
            {
                commands::close_gap(app, track, at);
                ui.close();
            }
        }
        if ui
            .add_enabled(
                app.is_enabled(Action::AddTrack),
                egui::Button::new(format!("{}  {}", icon::PLUS, Action::AddTrack.label())),
            )
            .clicked()
        {
            app.state.run(Action::AddTrack);
            ui.close();
        }
        if ui
            .add_enabled(
                app.is_enabled(Action::Paste),
                egui::Button::new(format!("{}  {}", icon::CLIPBOARD, Action::Paste.label())),
            )
            .clicked()
        {
            app.state.run(Action::Paste);
            ui.close();
        }
    });

    continue_drag(ui, app, &geo, pointer);
    media_drop(ui, app, &geo, &painter, pointer);
    transition_drop(ui, app, &geo, &painter, pointer);
    visual_fx_drop(ui, app, &geo, &painter, pointer);
    behavior_drop(ui, app, &geo, pointer);
    library_drop(ui, app, &geo, &painter, pointer);

    // Range band, snap line, markers, ruler, playhead, headers.
    if let Some((start, end)) = app.state.timeline.range {
        let x0 = app.state.timeline.x_of(start, tracks.left());
        let x1 = app.state.timeline.x_of(end, tracks.left());
        let band = Rect::from_min_max(pos2(x0, ruler.top()), pos2(x1, tracks.bottom()));
        ui.painter_at(Rect::from_min_max(ruler.min, tracks.max))
            .rect_filled(band, 0, brand::ACCENT.gamma_multiply(0.18));
    }
    if let Some(t) = app.state.timeline.snap_line {
        let x = app.state.timeline.x_of(t, tracks.left());
        painter.vline(x, tracks.y_range(), Stroke::new(1.0, brand::ACCENT_HOVER));
    }
    let ruler_painter = ui.painter_at(ruler);
    draw_ruler(
        &ruler_painter,
        ruler,
        &app.state.timeline,
        app.frame_rate(),
        palette,
    );
    markers(ui, app, &geo);
    draw_playhead(ui, app, &geo, rect);
    range_handles::paint(ui, app, &geo);
    let header_actions = track_headers(ui, app, &geo, palette);
    for action in header_actions {
        apply_header_action(app, action);
    }
    if let Some((track, t)) = app.state.timeline.media_tick
        && track < geo.track_count
    {
        let x = app.state.timeline.x_of(t, tracks.left());
        speed::draw_media_tick(
            &ui.painter_at(tracks),
            x,
            geo.row(track),
            &tr("timeline-media-end"),
        );
    }
    if let Some((at, text)) = &app.state.timeline.drag_label {
        speed::draw_drag_label(ui.painter(), *at, text);
    }
}

fn clip_context_menu(
    ui: &mut Ui,
    app: &EditorApp,
    clip: &ct_model::Clip,
    editable: bool,
    actions: &mut Vec<ClipAction>,
) {
    let id = clip.id;
    let menu_item = |ui: &mut Ui, actions: &mut Vec<ClipAction>, action: Action, enabled: bool| {
        let label = format!("{}  {}", action.icon(), action.label());
        if ui
            .add_enabled(
                enabled && app.is_enabled_for_clip(action, id),
                egui::Button::new(label),
            )
            .clicked()
        {
            actions.push(ClipAction::Menu { id, action });
            ui.close();
        }
    };
    for action in [
        Action::Cut,
        Action::Copy,
        Action::Delete,
        Action::RippleDelete,
        Action::Split,
    ] {
        menu_item(ui, actions, action, true);
    }
    ui.separator();
    menu_item(ui, actions, Action::GroupSelection, true);
    menu_item(ui, actions, Action::LinkSelection, true);
    menu_item(ui, actions, Action::UnlinkSelection, true);
    if matches!(clip.source, ClipSource::Group(_)) {
        menu_item(ui, actions, Action::OpenGroup, true);
        menu_item(ui, actions, Action::Ungroup, true);
    }
    ui.separator();
    if clip.can_change_speed() {
        ui.menu_button(format!("{}  {}", icon::GAUGE, tr("prop-speed")), |ui| {
            let ids = app.clip_context_selection(id);
            let editable = crate::ui::speed::commands::Command::Double.enabled_on(app, &ids);
            match crate::ui::speed::speed_menu_enabled(ui, Some(clip.speed), editable) {
                Some(SpeedChoice::Speed(speed)) => actions.push(ClipAction::Speed { id, speed }),
                Some(SpeedChoice::Custom) => actions.push(ClipAction::CustomSpeed(id)),
                None => {}
            }
        });
    }
    menu_item(
        ui,
        actions,
        Action::FreezeFrame,
        editable && clip.can_hold_frame() && clip.contains(app.state.playhead),
    );
    if clip.can_hold_frame() {
        menu_item(ui, actions, Action::HoldFirstFrame, true);
        menu_item(ui, actions, Action::HoldLastFrame, true);
    }
    let can_detach = matches!(
        clip.source,
        ClipSource::Media {
            video_stream: Some(_),
            audio_stream: Some(_),
            ..
        }
    );
    if can_detach {
        ui.separator();
        if ui
            .add_enabled(
                editable && app.state.canvas.cursor_edit.is_none(),
                egui::Button::new(format!("{}  {}", icon::WAVEFORM, tr("clip-detach-audio"))),
            )
            .clicked()
        {
            actions.push(ClipAction::DetachAudio(id));
            ui.close();
        }
    }
}

/// What dragging the `edge` of `clip` does, for its tooltip.
fn edge_hint(clip: &ct_model::Clip, edge: Edge) -> Option<String> {
    match edge {
        Edge::End if clip.is_still() => Some(tr("timeline-still-edge-hint")),
        Edge::Start | Edge::End if clip.can_change_speed() => {
            let key = if cfg!(target_os = "macos") {
                "Cmd".to_owned()
            } else {
                tr("key-ctrl")
            };
            Some(ct_i18n::tr!("timeline-edge-hint", key = key))
        }
        _ => None,
    }
}

/// The clickable speed badge of a clip: opens a menu of speeds.
fn speed_badge(
    ui: &mut Ui,
    app: &EditorApp,
    clip: &ct_model::Clip,
    rect: Rect,
    actions: &mut Vec<ClipAction>,
) {
    let response = ui.interact(rect, Id::new(("speed_badge", clip.id)), Sense::click());
    let hint = ct_i18n::tr!("speed-badge-hint", speed = clip.speed.label());
    // A button for assistive technology (UI Automation can invoke it).
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &hint));
    let response = response.on_hover_text(hint);
    egui::Popup::menu(&response).show(|ui| {
        let ids = app.clip_context_selection(clip.id);
        let editable = crate::ui::speed::commands::Command::Double.enabled_on(app, &ids);
        match crate::ui::speed::speed_menu_enabled(ui, Some(clip.speed), editable) {
            Some(SpeedChoice::Speed(speed)) => {
                actions.push(ClipAction::Speed { id: clip.id, speed })
            }
            Some(SpeedChoice::Custom) => actions.push(ClipAction::CustomSpeed(clip.id)),
            None => {}
        }
    });
}

/// Speed of Range, in the menus of the lanes and the ruler while a range is selected.
fn range_menu(ui: &mut Ui, app: &mut EditorApp) {
    if app.state.timeline.range.is_none() {
        return;
    }
    ui.menu_button(format!("{}  {}", icon::GAUGE, tr("speed-of-range")), |ui| {
        for (faster, factor) in [(true, 2), (true, 4), (true, 8), (false, 2)] {
            let (label, speed) = if faster {
                (
                    ct_i18n::tr!("speed-range-faster", factor = factor),
                    Speed::from_factor(factor as f64),
                )
            } else {
                (
                    ct_i18n::tr!("speed-range-slower", factor = factor),
                    Speed::from_factor(1.0 / factor as f64),
                )
            };
            let command =
                crate::ui::speed::commands::Command::for_range(speed).expect("range menu choice");
            if ui
                .add_enabled(command.enabled(app), egui::Button::new(label))
                .clicked()
            {
                command.execute(app, ui.ctx());
                ui.close();
            }
        }
    });
}

fn apply_clip_action(app: &mut EditorApp, ctx: &egui::Context, geo: &Geo, action: ClipAction) {
    if matches!(
        action,
        ClipAction::Click { .. }
            | ClipAction::Menu { .. }
            | ClipAction::StartDrag { .. }
            | ClipAction::Speed { .. }
    ) {
        // The clip itself was clicked, not its volume envelope: Delete and the clip's
        // menu act on the clip, not on an audio point selected before.
        app.state.timeline.envelope.clear();
    }
    match action {
        ClipAction::Click { id, track, toggle } => {
            crate::ui::clip_links::select(app, id, toggle);
            app.state.focused_track = track;
            if !toggle {
                // A plain click selects just the clip, as one on the empty lanes
                // selects nothing: Delete and the other commands act on the clip, not
                // on a range set before.
                app.state.timeline.range = None;
            }
        }
        ClipAction::Menu { id, action } => {
            // Commands from the context menu apply to the clicked clip (and the
            // selection it belongs to).
            if !app.state.selection.contains(&id) {
                app.set_selection(vec![id]);
            }
            crate::ui::clip_links::sync_selection(app);
            app.state.timeline.range = None;
            app.state.run(action);
        }
        ClipAction::Speed { id, speed } => {
            if !app.state.selection.contains(&id) {
                app.set_selection(vec![id]);
            }
            crate::ui::speed::set_speed(app, speed);
        }
        ClipAction::CustomSpeed(id) => crate::ui::speed::custom_speed(app, id),
        ClipAction::StartDrag {
            id,
            edge,
            pointer,
            modifiers,
        } => {
            if !app.state.selection.contains(&id) {
                app.set_selection(vec![id]);
            }
            crate::ui::clip_links::sync_selection(app);
            let timeline = &app.project().timeline;
            let (Some(r), Some(clip)) = (timeline.find(id), timeline.clip(id)) else {
                return;
            };
            // Ctrl+drag of an edge changes the speed of the clip and its partners;
            // the end of a still sets how long it stays.
            let retime = (edge != Edge::Body && modifiers.command && clip.can_change_speed())
                .then(|| crate::ui::speed::with_partners(timeline, &[id]));
            let still_end = edge == Edge::End && clip.is_still();
            app.state.focused_track = r.track;
            // A value still being typed is its own undo step, before the drag.
            app.finish_live_edit();
            let label = match edge {
                _ if retime.is_some() => "Change speed",
                _ if still_end => "Freeze length",
                Edge::Start | Edge::End => "Trim",
                Edge::Body => "Move",
            };
            let gesture = app.doc.editor.begin_gesture(label);
            let model_edge = match edge {
                Edge::Start => ct_model::Edge::Start,
                Edge::End | Edge::Body => ct_model::Edge::End,
            };
            app.state.timeline.drag = Some(match (edge, retime) {
                (_, Some(ids)) => Drag::Retime {
                    ids,
                    edge: model_edge,
                    gesture,
                },
                (Edge::End, None) if still_end => Drag::StillLength { id, gesture },
                (Edge::Start, None) => Drag::TrimStart { id, gesture },
                (Edge::End, None) => Drag::TrimEnd { id, gesture },
                (Edge::Body, None) => Drag::Move {
                    // The parts of a recording move along; their own edges are no targets.
                    ids: app.project().timeline.edit_group_ids(&app.state.selection),
                    grab: app.state.timeline.time_at(pointer.x, geo.tracks.left()),
                    grab_track: r.track,
                    gesture,
                },
            });
        }
        ClipAction::DetachAudio(id) => {
            if let Some(audio) = app.edit("Separate audio", |p| p.timeline.detach_audio(id)) {
                app.set_selection(vec![id, audio]);
            }
        }
        ClipAction::Preview(media) => app.open_preview(ctx, media),
        ClipAction::OpenGroup(id) => crate::ui::groups::open(app, id),
    }
}

fn edge_at(rect: Rect, p: Pos2) -> Edge {
    let grab = EDGE_GRAB.min(rect.width() / 3.0);
    if p.x <= rect.left() + grab {
        Edge::Start
    } else if p.x >= rect.right() - grab {
        Edge::End
    } else {
        Edge::Body
    }
}

/// Time under screen `x`, snapped to edges/markers/playhead when snapping is on.
fn snapped_time(app: &mut EditorApp, x: f32, geo: &Geo, ignore: &[ClipId]) -> Time {
    let targets = snap_targets(&app.project().timeline, ignore, app.state.playhead);
    snap_to(app, x, geo, &targets)
}

/// Time under screen `x`, snapped to `targets` when snapping is on, else to a frame.
fn snap_to(app: &mut EditorApp, x: f32, geo: &Geo, targets: &[Time]) -> Time {
    let t = app.state.timeline.time_at(x, geo.tracks.left());
    snap_time(app, t, targets)
}

fn snap_time(app: &mut EditorApp, t: Time, targets: &[Time]) -> Time {
    // The next frame after the final representable frame would overflow Time.
    let rate = app.frame_rate();
    let nearest_frame = || {
        let last = rate.snap_floor(Time::MAX);
        if t >= last {
            last
        } else {
            rate.snap_nearest(t)
        }
    };
    if !app.state.timeline.snapping {
        app.state.timeline.snap_line = None;
        return nearest_frame();
    }
    match snap(t, targets, app.state.timeline.snap_threshold()) {
        Some(s) => {
            app.state.timeline.snap_line = Some(s);
            s
        }
        None => {
            app.state.timeline.snap_line = None;
            nearest_frame()
        }
    }
}

fn continue_drag(ui: &Ui, app: &mut EditorApp, geo: &Geo, pointer: Option<Pos2>) {
    let Some(drag) = app.state.timeline.drag.take() else {
        app.state.timeline.snap_line = None;
        return;
    };
    app.state.timeline.drag_label = None;
    app.state.timeline.media_tick = None;
    if let Drag::RangeEdge(drag) = drag {
        range_handles::continue_drag(ui, app, geo, pointer, drag);
        return;
    }
    let down = ui.input(|i| i.pointer.primary_down());
    let Some(p) = pointer else {
        app.state.timeline.drag = Some(drag);
        return;
    };
    // Auto-scroll when dragging beyond the visible area.
    if p.x > geo.tracks.right() - 10.0 {
        app.state.timeline.scroll_seconds += 4.0 / app.state.timeline.pixels_per_second;
    } else if p.x < geo.tracks.left() + 10.0 && !matches!(drag, Drag::Playhead | Drag::Range { .. })
    {
        app.state.timeline.scroll_seconds = (app.state.timeline.scroll_seconds
            - 4.0 / app.state.timeline.pixels_per_second)
            .max(0.0);
    }
    let drag = match drag {
        Drag::RangeEdge(_) => unreachable!("range edges have their own view-only controller"),
        Drag::Playhead => {
            app.state.playhead = app
                .frame_rate()
                .snap_floor(app.state.timeline.time_at(p.x, geo.tracks.left()));
            Drag::Playhead
        }
        Drag::Range { anchor } => {
            let t = snapped_time(app, p.x, geo, &[]);
            let (a, b) = if t < anchor { (t, anchor) } else { (anchor, t) };
            app.state.timeline.range = (b > a).then_some((a, b));
            app.state.playhead = a;
            Drag::Range { anchor }
        }
        Drag::Move {
            ids,
            grab,
            grab_track,
            gesture,
        } => {
            let before = &gesture.before().timeline;
            let t = app.state.timeline.time_at(p.x, geo.tracks.left());
            let mut delta = t - grab;
            // Snap the moved group's outer edges.
            let starts: Vec<(Time, Time)> = ids
                .iter()
                .filter_map(|id| before.clip(*id))
                .map(|c| (c.start, c.end()))
                .collect();
            if let (Some(first), Some(last)) = (
                starts.iter().map(|s| s.0).min(),
                starts.iter().map(|s| s.1).max(),
            ) {
                let mut start = (first + delta).clamp_min(Time::ZERO);
                if app.state.timeline.snapping {
                    let targets = snap_targets(before, &ids, app.state.playhead);
                    match snap_span(
                        start,
                        last - first,
                        &targets,
                        app.state.timeline.snap_threshold(),
                    ) {
                        Some(snapped) => {
                            // The start edge snapped when it sits on a target, else the end edge did.
                            let line = if targets.contains(&snapped) {
                                snapped
                            } else {
                                snapped + (last - first)
                            };
                            app.state.timeline.snap_line = Some(line);
                            start = snapped;
                        }
                        None => app.state.timeline.snap_line = None,
                    }
                }
                delta = start - first;
            }
            let track_delta = geo.track_at(p.y) as isize - grab_track as isize;
            let mut candidate = gesture.before().clone();
            if candidate
                .timeline
                .move_clips(&ids, delta, track_delta)
                .is_ok()
                || (track_delta != 0 && {
                    candidate = gesture.before().clone();
                    candidate.timeline.move_clips(&ids, delta, 0).is_ok()
                })
            {
                app.doc
                    .editor
                    .apply_untracked(|project| *project = candidate);
            }
            Drag::Move {
                ids,
                grab,
                grab_track,
                gesture,
            }
        }
        Drag::TrimStart { id, gesture } => {
            edge_drag(app, geo, p, id, ct_model::Edge::Start, &gesture);
            Drag::TrimStart { id, gesture }
        }
        Drag::TrimEnd { id, gesture } => {
            edge_drag(app, geo, p, id, ct_model::Edge::End, &gesture);
            Drag::TrimEnd { id, gesture }
        }
        Drag::Retime { ids, edge, gesture } => {
            let snap = !ui.input(|i| i.modifiers.shift);
            retime_drag(app, geo, p, &ids, edge, &gesture, snap);
            ui.ctx().set_cursor_icon(CursorIcon::ResizeColumn);
            Drag::Retime { ids, edge, gesture }
        }
        Drag::StillLength { id, gesture } => {
            still_drag(app, geo, p, id, &gesture);
            Drag::StillLength { id, gesture }
        }
        Drag::Marker { id, gesture } => {
            let targets = ct_model::snap::snap_targets_except_marker(
                &app.project().timeline,
                &[],
                app.state.playhead,
                &ct_model::MarkerAddress {
                    path: Vec::new(),
                    clip: None,
                    id,
                },
            );
            let t = snap_to(app, p.x, geo, &targets);
            let mut candidate = gesture.before().clone();
            if !app.is_focused_scope_locked() && candidate.timeline.move_marker(id, t).is_ok() {
                app.doc
                    .editor
                    .apply_untracked(|project| *project = candidate);
            }
            Drag::Marker { id, gesture }
        }
    };
    if down {
        app.state.timeline.drag = Some(drag);
        ui.ctx().request_repaint();
    } else {
        app.state.timeline.snap_line = None;
        app.state.timeline.drag_label = None;
        app.state.timeline.media_tick = None;
        match drag {
            Drag::StillLength { id, gesture } => {
                // The next freeze frame gets the length chosen last.
                if let Some(still) = app.project().timeline.clip(id) {
                    app.state.speed.freeze_length = still.duration;
                }
                app.state.preview_time = None;
                app.doc.editor.end_gesture(gesture);
            }
            Drag::TrimStart { gesture, .. }
            | Drag::TrimEnd { gesture, .. }
            | Drag::Retime { gesture, .. } => {
                app.state.preview_time = None;
                app.doc.editor.end_gesture(gesture);
            }
            Drag::Move { gesture, .. } | Drag::Marker { gesture, .. } => {
                app.doc.editor.end_gesture(gesture);
            }
            Drag::Playhead | Drag::Range { .. } | Drag::RangeEdge(_) => {}
        }
    }
}

/// Shows the frame under a dragged edge on the canvas (the playhead stays): the last
/// frame before an end edge, the first one after a start edge.
fn preview_edge(app: &mut EditorApp, edge: ct_model::Edge, at: Time) {
    let t = match edge {
        ct_model::Edge::Start => at,
        ct_model::Edge::End => at - app.frame_rate().frame_duration(),
    };
    app.state.preview_time = Some(t.clamp_min(Time::ZERO));
}

/// A plain edge drag: a trim that sticks at the edge of the media for a moment and
/// then holds the frame there as a still ([`ct_model::Timeline::extend_edge`]). Each
/// move starts from the project before the drag, so the still keeps its id.
fn edge_drag(
    app: &mut EditorApp,
    geo: &Geo,
    p: Pos2,
    id: ClipId,
    edge: ct_model::Edge,
    gesture: &Gesture,
) {
    let before = gesture.before();
    let Some(r) = before.timeline.find(id) else {
        return;
    };
    let clip = &before.timeline.tracks[r.track].clips[r.index];
    let media = before
        .timeline
        .media_edges(id)
        .map(|(start, end)| match edge {
            ct_model::Edge::Start => start,
            ct_model::Edge::End => end,
        });
    let holds = clip.source.has_video();
    // The parts of a recording are trimmed along: their edges are no targets.
    let group = before.timeline.edit_group_ids(&[id]);
    let targets = snap_targets(&before.timeline, &group, app.state.playhead);
    let t = snap_to(app, p.x, geo, &targets);
    let detent =
        Time::from_seconds((speed::DETENT_PX / app.state.timeline.pixels_per_second) as f64);
    let reach = speed::reach(edge, t, media.filter(|_| holds), detent);
    let rate = app.frame_rate();
    let mut candidate = before.clone();
    if let Ok(at) = candidate.timeline.extend_edge(id, edge, reach.time(), rate) {
        app.doc
            .editor
            .apply_untracked(|project| *project = candidate);
        preview_edge(app, edge, at);
    }
    let timeline = &mut app.state.timeline;
    timeline.media_tick = media.map(|t| (r.track, t));
    if matches!(reach, speed::Reach::Detent(_)) {
        timeline.drag_label = Some((p, tr("timeline-extend-hint")));
    }
}

/// Ctrl+drag of an edge: the clips play at the speed that fills the new length
/// (snapped to the common speeds unless `snap` is off), shown next to the pointer.
fn retime_drag(
    app: &mut EditorApp,
    geo: &Geo,
    p: Pos2,
    ids: &[ClipId],
    edge: ct_model::Edge,
    gesture: &Gesture,
    snap: bool,
) {
    let before = gesture.before();
    let Some(clip) = ids.first().and_then(|id| before.timeline.clip(*id)) else {
        return;
    };
    let anchor = match edge {
        ct_model::Edge::Start => clip.end(),
        ct_model::Edge::End => clip.start,
    };
    let rate = app.frame_rate();
    let t = app.state.timeline.time_at(p.x, geo.tracks.left());
    let t = speed::retime_target(clip.source_span(), edge, anchor, t, rate, snap);
    let mut candidate = before.clone();
    if let Ok(at) = candidate.timeline.retime_edge(ids, edge, t) {
        let retimed = candidate.timeline.clip(ids[0]).cloned();
        app.doc
            .editor
            .apply_untracked(|project| *project = candidate);
        preview_edge(app, edge, at);
        if let Some(clip) = retimed {
            let label = ct_i18n::tr!(
                "speed-drag",
                speed = clip.speed.label(),
                length = clip.duration.timecode(rate)
            );
            app.state.timeline.drag_label = Some((p, label));
        }
    }
    app.state.timeline.snap_line = None;
}

/// Dragging the end of a still: how long its frame stays, with the time inserted or
/// removed on all tracks ([`ct_model::Timeline::set_still_length`]).
fn still_drag(app: &mut EditorApp, geo: &Geo, p: Pos2, id: ClipId, gesture: &Gesture) {
    let before = gesture.before();
    let Some(still) = before.timeline.clip(id) else {
        return;
    };
    let start = still.start;
    let targets = snap_targets(&before.timeline, &[id], app.state.playhead);
    let t = snap_to(app, p.x, geo, &targets);
    let length = (t - start).max(app.frame_rate().frame_duration());
    let mut candidate = before.clone();
    match candidate.timeline.set_still_length(id, length) {
        // `Nothing`: the length it had.
        Ok(()) | Err(ct_model::EditError::Nothing) => {
            app.doc
                .editor
                .apply_untracked(|project| *project = candidate);
            preview_edge(app, ct_model::Edge::End, start + length);
        }
        // Something stays in the way: the last length that fitted.
        Err(_) => {}
    }
}

/// What is being dragged onto the timeline from a drawer.
enum DropItem {
    Media(MediaId),
    Annotation(ct_model::Annotation),
}

/// Media dragged from the bin (or an annotation from its drawer): shows a ghost clip
/// and adds it on release.
fn media_drop(
    ui: &Ui,
    app: &mut EditorApp,
    geo: &Geo,
    painter: &egui::Painter,
    pointer: Option<Pos2>,
) {
    let ctx = ui.ctx();
    let item = if let Some(media) = egui::DragAndDrop::payload::<MediaId>(ctx) {
        DropItem::Media(*media)
    } else if let Some(a) = egui::DragAndDrop::payload::<ct_model::Annotation>(ctx) {
        DropItem::Annotation((*a).clone())
    } else {
        return;
    };
    let Some(p) = pointer else { return };
    if !geo.tracks.contains(p) {
        return;
    }
    let duration = match &item {
        DropItem::Media(media) => {
            let Some(media_item) = app.project().media(*media).cloned() else {
                return;
            };
            EditorApp::clip_for_media(&media_item, Time::ZERO).duration
        }
        DropItem::Annotation(_) => ct_model::timeline::DEFAULT_STILL_DURATION,
    };
    let track = geo.track_at(p.y);
    let mut start = app.state.timeline.time_at(p.x, geo.tracks.left());
    if app.state.timeline.snapping {
        let targets = snap_targets(&app.project().timeline, &[], app.state.playhead);
        if let Some(s) = snap_span(
            start,
            duration,
            &targets,
            app.state.timeline.snap_threshold(),
        ) {
            start = s;
        }
    }
    start = app.frame_rate().snap_nearest(start);
    let row = geo.row(track.min(geo.track_count.saturating_sub(1)));
    let x0 = app.state.timeline.x_of(start, geo.tracks.left());
    let x1 = app.state.timeline.x_of(start + duration, geo.tracks.left());
    let ghost = Rect::from_min_max(pos2(x0, row.top() + 3.0), pos2(x1, row.bottom() - 3.0));
    painter.rect_filled(ghost, 6, brand::ACCENT.gamma_multiply(0.35));
    painter.rect_stroke(
        ghost,
        6,
        Stroke::new(1.5, brand::ACCENT_HOVER),
        StrokeKind::Inside,
    );
    ctx.set_cursor_icon(CursorIcon::Copy);
    if ui.input(|i| i.pointer.any_released()) {
        egui::DragAndDrop::clear_payload(ctx);
        match item {
            DropItem::Media(media) => {
                app.add_media_to_timeline(media, track, start);
            }
            DropItem::Annotation(a) => {
                let track = track.min(geo.track_count.saturating_sub(1));
                app.add_annotation(a, Some(track), start);
            }
        }
    }
}

/// Marks transitions on clip edges (centred on the cut between two clips).
fn draw_transitions(
    painter: &egui::Painter,
    view: &TimelineState,
    left: f32,
    row: Rect,
    track: &ct_model::Track,
    index: usize,
) {
    let clip = &track.clips[index];
    let mut spans = Vec::new();
    let paired_before = index
        .checked_sub(1)
        .and_then(|i| track.transition_between(i))
        .is_some();
    if !paired_before && let Some(t) = clip.transitions.start {
        spans.push((clip.start, clip.start + t.duration));
    }
    match track.transition_between(index) {
        Some(t) => {
            let from = clip.end() - t.duration / 2;
            spans.push((from, from + t.duration));
        }
        None => {
            if let Some(t) = clip.transitions.end {
                spans.push((clip.end() - t.duration, clip.end()));
            }
        }
    }
    for (from, to) in spans {
        let x0 = view.x_of(from, left);
        let x1 = view.x_of(to, left).max(x0 + 4.0);
        let r = Rect::from_min_max(pos2(x0, row.top() + 3.0), pos2(x1, row.bottom() - 3.0));
        painter.rect_filled(r, 4, Color32::from_white_alpha(40));
        painter.line_segment(
            [r.left_bottom(), r.right_top()],
            Stroke::new(1.0, Color32::from_white_alpha(110)),
        );
        painter.rect_stroke(
            r,
            4,
            Stroke::new(1.5, Color32::from_white_alpha(190)),
            StrokeKind::Inside,
        );
        if r.width() > 18.0 {
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                icon::SWAP,
                FontId::proportional(12.0),
                Color32::WHITE,
            );
        }
    }
}

/// A transition dragged from its drawer: highlights the clip edge under the pointer
/// and puts the transition there on release.
fn transition_drop(
    ui: &Ui,
    app: &mut EditorApp,
    geo: &Geo,
    painter: &egui::Painter,
    pointer: Option<Pos2>,
) {
    let ctx = ui.ctx();
    let Some(payload) =
        egui::DragAndDrop::payload::<crate::ui::transitions::TransitionPayload>(ctx)
    else {
        return;
    };
    let Some(p) = pointer else { return };
    if !geo.tracks.contains(p) {
        return;
    }
    let track_index = geo.track_at(p.y);
    let t = app.state.timeline.time_at(p.x, geo.tracks.left());
    let Some(clip) = app
        .project()
        .timeline
        .tracks
        .get(track_index)
        .and_then(|track| track.clip_at(t))
        .filter(|c| c.source.has_video())
        .cloned()
    else {
        return;
    };
    let transition = app.state.transitions.transition(payload.0);
    let edge = if t < clip.start + clip.duration / 2 {
        ct_model::Edge::Start
    } else {
        ct_model::Edge::End
    };
    let length = transition.duration.min(clip.duration);
    let (from, to) = match edge {
        ct_model::Edge::Start => (clip.start, clip.start + length),
        ct_model::Edge::End => (clip.end() - length, clip.end()),
    };
    let row = geo.row(track_index);
    let x0 = app.state.timeline.x_of(from, geo.tracks.left());
    let x1 = app.state.timeline.x_of(to, geo.tracks.left());
    let ghost = Rect::from_min_max(pos2(x0, row.top() + 3.0), pos2(x1, row.bottom() - 3.0));
    painter.rect_filled(ghost, 4, brand::ACCENT.gamma_multiply(0.45));
    painter.rect_stroke(
        ghost,
        4,
        Stroke::new(1.5, brand::ACCENT_HOVER),
        StrokeKind::Inside,
    );
    ctx.set_cursor_icon(CursorIcon::Copy);
    if ui.input(|i| i.pointer.any_released()) {
        egui::DragAndDrop::clear_payload(ctx);
        app.edit("Add transition", |p| {
            p.timeline.set_transition(clip.id, edge, Some(transition))
        });
        app.set_selection(vec![clip.id]);
    }
}

/// A visual effect or color look dragged from its drawer: highlights the clip under the
/// pointer when it can take it and applies it there on release. Over a clip with a
/// picture that cannot (a freeze region on a color clip), a drop says why.
fn visual_fx_drop(
    ui: &Ui,
    app: &mut EditorApp,
    geo: &Geo,
    painter: &egui::Painter,
    pointer: Option<Pos2>,
) {
    let ctx = ui.ctx();
    let Some(payload) = egui::DragAndDrop::payload::<crate::ui::visual_fx::FxPayload>(ctx) else {
        return;
    };
    let Some(p) = pointer else { return };
    if !geo.tracks.contains(p) {
        return;
    }
    let track_index = geo.track_at(p.y);
    let t = app.state.timeline.time_at(p.x, geo.tracks.left());
    let Some(clip) = app
        .project()
        .timeline
        .tracks
        .get(track_index)
        .and_then(|track| track.clip_at(t))
        .filter(|c| ct_engine::layer_style::has_visual_effects(&c.source))
        .cloned()
    else {
        return;
    };
    if !payload.fits(&clip) {
        // No highlight; dropped here, `apply` only tells why.
        ctx.set_cursor_icon(CursorIcon::NoDrop);
        if ui.input(|i| i.pointer.any_released()) {
            egui::DragAndDrop::clear_payload(ctx);
            crate::ui::visual_fx::apply(app, &[clip.id], *payload);
        }
        return;
    }
    let row = geo.row(track_index);
    let x0 = app.state.timeline.x_of(clip.start, geo.tracks.left());
    let x1 = app.state.timeline.x_of(clip.end(), geo.tracks.left());
    let ghost = Rect::from_min_max(pos2(x0, row.top() + 3.0), pos2(x1, row.bottom() - 3.0));
    painter.rect_filled(ghost, 6, brand::ACCENT.gamma_multiply(0.3));
    painter.rect_stroke(
        ghost,
        6,
        Stroke::new(1.5, brand::ACCENT_HOVER),
        StrokeKind::Inside,
    );
    ctx.set_cursor_icon(CursorIcon::Copy);
    if ui.input(|i| i.pointer.any_released()) {
        egui::DragAndDrop::clear_payload(ctx);
        app.set_selection(vec![clip.id]);
        crate::ui::visual_fx::apply(app, &[clip.id], *payload);
    }
}

fn behavior_drop(ui: &Ui, app: &mut EditorApp, geo: &Geo, pointer: Option<Pos2>) {
    let Some(payload) =
        egui::DragAndDrop::payload::<crate::ui::behaviors::BehaviorPreset>(ui.ctx())
    else {
        return;
    };
    let Some(pointer) = pointer.filter(|p| geo.tracks.contains(*p)) else {
        return;
    };
    let track = geo.track_at(pointer.y);
    let t = app.state.timeline.time_at(pointer.x, geo.tracks.left());
    let Some(id) = app
        .project()
        .timeline
        .tracks
        .get(track)
        .and_then(|track| track.clip_at(t))
        .filter(|clip| clip.source.has_video())
        .map(|clip| clip.id)
    else {
        return;
    };
    ui.ctx().set_cursor_icon(CursorIcon::Copy);
    if ui.input(|input| input.pointer.any_released()) {
        egui::DragAndDrop::clear_payload(ui.ctx());
        crate::ui::behaviors::apply(app, &[id], *payload);
        app.set_selection(vec![id]);
    }
}

fn library_drop(
    ui: &Ui,
    app: &mut EditorApp,
    geo: &Geo,
    painter: &egui::Painter,
    pointer: Option<Pos2>,
) {
    let Some(payload) = egui::DragAndDrop::payload::<crate::ui::library::LibraryPayload>(ui.ctx())
    else {
        return;
    };
    let Some(pointer) = pointer.filter(|p| geo.tracks.contains(*p)) else {
        return;
    };
    let track = geo.track_at(pointer.y);
    let at = snapped_time(app, pointer.x, geo, &[]);
    let hit = app
        .project()
        .timeline
        .tracks
        .get(track)
        .and_then(|t| t.clip_at(at))
        .map(|c| c.id);
    let row = geo.row(track);
    let start = app.state.timeline.x_of(at, geo.tracks.left());
    let end = app
        .state
        .timeline
        .x_of(at + payload.0.duration, geo.tracks.left());
    let ghost = Rect::from_min_max(
        pos2(start, row.top() + 3.0),
        pos2(end.max(start + 12.0), row.bottom() - 3.0),
    );
    painter.rect_filled(ghost, 6, brand::ACCENT.gamma_multiply(0.3));
    painter.rect_stroke(
        ghost,
        6,
        Stroke::new(1.5, brand::ACCENT_HOVER),
        StrokeKind::Inside,
    );
    ui.ctx().set_cursor_icon(CursorIcon::Copy);
    if ui.input(|i| i.pointer.any_released()) {
        egui::DragAndDrop::clear_payload(ui.ctx());
        crate::ui::library::apply_entry(app, &payload.0, Some((track, at)), hit);
    }
}

fn markers(ui: &mut Ui, app: &mut EditorApp, geo: &Geo) {
    let painter = ui.painter_at(geo.ruler);
    let editable = !app.is_focused_scope_locked();
    let mut remove = None;
    let mut start_drag = None;
    let mut jump = None;
    let mut edit = None;
    let mut needs_cjk = false;
    for marker in &app.project().timeline.markers {
        let x = app.state.timeline.x_of(marker.time, geo.tracks.left());
        if x < geo.ruler.left() - 8.0 || x > geo.ruler.right() + 8.0 {
            continue;
        }
        let flag = Rect::from_min_size(pos2(x - 5.0, geo.ruler.top() + 2.0), vec2(10.0, 12.0));
        painter.add(egui::Shape::convex_polygon(
            vec![
                flag.left_top(),
                flag.right_top(),
                flag.right_bottom() - vec2(0.0, 4.0),
                pos2(x, flag.bottom()),
                flag.left_bottom() - vec2(0.0, 4.0),
            ],
            colors::MARKER,
            Stroke::NONE,
        ));
        ui.painter_at(geo.tracks).vline(
            x,
            geo.tracks.y_range(),
            Stroke::new(1.0, colors::MARKER.gamma_multiply(0.5)),
        );
        let response = ui.interact(
            flag.expand(2.0),
            Id::new(("marker", marker.id)),
            Sense::click_and_drag(),
        );
        let name = format!(
            "{}: {}",
            tr("marker-scope-timeline"),
            if marker.label.is_empty() {
                tr("marker-untitled")
            } else {
                marker.label.clone()
            }
        );
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
        accessible_name(&response, &name);
        let response = if marker.label.is_empty() {
            response
        } else {
            response.on_hover_ui(|ui| {
                needs_cjk |= super::widgets::content_tooltip(ui, &app.fonts, &marker.label);
            })
        };
        if editable && response.drag_started() {
            start_drag = Some(marker.id);
        }
        if response.clicked() {
            jump = Some(marker.time);
        }
        if response.double_clicked() {
            edit = Some(marker.id);
        }
        let id = marker.id;
        response.context_menu(|ui| {
            if ui.button(tr("marker-edit-title")).clicked() {
                edit = Some(id);
                ui.close();
            }
            if ui
                .add_enabled(
                    editable,
                    egui::Button::new(format!("{}  {}", icon::TRASH, tr("marker-remove"))),
                )
                .clicked()
            {
                remove = Some(id);
                ui.close();
            }
        });
    }
    if needs_cjk {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
    if let Some(t) = jump {
        app.state.playhead = t;
    }
    if let Some(id) = start_drag {
        app.finish_live_edit();
        let gesture = app.doc.editor.begin_gesture("Move marker");
        app.state.timeline.drag = Some(Drag::Marker { id, gesture });
    }
    if let Some(id) = remove.filter(|_| editable) {
        app.edit("Remove marker", |p| p.timeline.remove_marker(id));
    }
    if let Some(id) = edit {
        crate::ui::markers::open_timeline(app, id);
    }
}

fn fit_if_requested(app: &mut EditorApp, geo: &Geo) {
    let end = app.timeline_end();
    let state = &mut app.state.timeline;
    if state.fit_requested && geo.tracks.width() > 10.0 {
        // Show all content with some room to the right; empty projects show a minute.
        let span = if end > Time::ZERO {
            (end.as_seconds() as f32 * 1.1).max(2.0)
        } else {
            EMPTY_FIT_SECONDS
        };
        state.pixels_per_second =
            (geo.tracks.width() * 0.95 / span).clamp(MIN_PIXELS_PER_SECOND, MAX_PIXELS_PER_SECOND);
        state.scroll_seconds = 0.0;
        state.fit_requested = false;
    }
}

/// Wheel: Ctrl/Cmd zooms around the pointer, Shift (or a horizontal wheel) scrolls
/// in time, the plain wheel scrolls tracks when they overflow, else time.
fn handle_wheel(ui: &Ui, app: &mut EditorApp, geo: &Geo, body: Rect) {
    let (scroll, modifiers, hover) =
        ui.input(|i| (i.smooth_scroll_delta, i.modifiers, i.pointer.hover_pos()));
    let Some(hover) = hover else { return };
    if !body.contains(hover) || scroll == egui::Vec2::ZERO {
        return;
    }
    let state = &mut app.state.timeline;
    if modifiers.command {
        if scroll.y != 0.0 {
            state.zoom_at((scroll.y / 200.0).exp(), hover.x - geo.tracks.left());
        }
        return;
    }
    let overflow = geo.content_height() > geo.tracks.height();
    let horizontal = if scroll.x != 0.0 {
        scroll.x
    } else if modifiers.shift || !overflow {
        scroll.y
    } else {
        0.0
    };
    if horizontal != 0.0 {
        state.scroll_seconds =
            (state.scroll_seconds - horizontal / state.pixels_per_second).max(0.0);
    } else if overflow {
        state.scroll_y =
            (state.scroll_y - scroll.y).clamp(0.0, geo.content_height() - geo.tracks.height());
    }
}

fn draw_lanes(painter: &egui::Painter, geo: &Geo, app: &EditorApp, palette: &Palette) {
    painter.rect_filled(geo.tracks, 0, palette.backdrop.gamma_multiply(0.6));
    for index in 0..geo.track_count {
        let lane = geo.row(index);
        let fill = if index % 2 == 0 {
            palette.track
        } else {
            palette.track_alt
        };
        let fill = if index == app.state.focused_track {
            fill.lerp_to_gamma(brand::ACCENT, 0.04)
        } else {
            fill
        };
        painter.rect_filled(lane, 0, fill);
        painter.hline(
            lane.x_range(),
            lane.bottom(),
            Stroke::new(1.0, palette.border),
        );
        if app.project().timeline.tracks[index].locked {
            // Diagonal hatching on locked tracks.
            let mut x = lane.left() - lane.height();
            while x < lane.right() {
                painter.line_segment(
                    [pos2(x, lane.bottom()), pos2(x + lane.height(), lane.top())],
                    Stroke::new(1.0, palette.border.gamma_multiply(0.6)),
                );
                x += 14.0;
            }
        }
    }
    if app
        .project()
        .timeline
        .tracks
        .iter()
        .all(|t| t.clips.is_empty())
    {
        painter.text(
            geo.tracks.left_top() + vec2(geo.tracks.width() / 2.0, TRACK_HEIGHT * 0.5 + 6.0),
            Align2::CENTER_CENTER,
            tr("timeline-empty-hint"),
            FontId::proportional(13.0),
            palette.text_weak,
        );
    }
}

fn clip_color(clip: &ct_model::Clip, entry: Option<&MediaEntry>) -> Color32 {
    match &clip.source {
        ClipSource::Color(rgba) => Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], 255),
        ClipSource::Background(bg) => {
            let [r, g, b, _] = bg.average_color();
            Color32::from_rgb(r, g, b)
        }
        ClipSource::Annotation(a) if a.is_drawn() => colors::ANNOTATION,
        ClipSource::Annotation(_) => colors::EFFECT,
        ClipSource::Group(_) | ClipSource::Svg(_) => colors::IMAGE,
        ClipSource::Lottie(_) => colors::VIDEO,
        ClipSource::Media { video_stream, .. } => {
            match (entry.and_then(MediaEntry::kind), video_stream) {
                (Some(MediaKind::Image), _) => colors::IMAGE,
                (_, None) => colors::AUDIO,
                _ => colors::VIDEO,
            }
        }
    }
}

struct ClipAppearance<'a> {
    palette: &'a Palette,
    name: &'a str,
    selected: bool,
    dimmed: bool,
}

fn draw_clip(
    painter: &egui::Painter,
    rect: Rect,
    clip: &ct_model::Clip,
    entry: Option<&MediaEntry>,
    appearance: ClipAppearance<'_>,
    filmstrips: &mut crate::filmstrip::FilmstripCache,
) -> bool {
    let ClipAppearance {
        palette,
        name,
        selected,
        dimmed,
    } = appearance;
    let base = clip_color(clip, entry);
    let fill = palette.track.lerp_to_gamma(base, palette.clip_tint);
    let fill = if dimmed {
        fill.lerp_to_gamma(palette.track, 0.65)
    } else {
        fill
    };
    let text = if dimmed {
        palette.text_weak
    } else {
        palette.text
    };
    let radius = CornerRadius::same(7);
    painter.rect_filled(rect, radius, fill);
    let inner = rect.shrink(2.0);
    let content = painter.with_clip_rect(inner.intersect(painter.clip_rect()));

    filmstrips::draw(&content, inner, rect, clip, entry, filmstrips, dimmed);
    let text_left = inner.left() + 4.0;

    // Waveform in the lower half for clips with audio (of the stream the clip plays).
    if let ClipSource::Media {
        audio_stream: Some(stream),
        ..
    } = clip.source
        && let Some(waveform) = entry.and_then(|e| e.stream_waveform(stream))
    {
        let wave_rect = if clip.source.has_video() {
            Rect::from_min_max(pos2(inner.left(), inner.center().y + 4.0), inner.max)
        } else {
            Rect::from_min_max(pos2(inner.left(), inner.top() + 14.0), inner.max)
        };
        let (from, to) = waveform_span(clip);
        // Scaled by the envelope and the fades, so the picture matches what plays.
        draw_waveform_span_scaled(
            &content,
            wave_rect,
            waveform,
            (from, to),
            text.gamma_multiply(0.65),
            &|t| audio::waveform_gain(clip, waveform_local_time(clip, t)),
        );
    }

    if clip.is_still() {
        speed::draw_still(&content, inner);
    }
    let label_visible = if inner.width() > 24.0 {
        let bounds = content.text(
            pos2(text_left, inner.top() + 1.0),
            Align2::LEFT_TOP,
            name,
            FontId::proportional(11.0),
            text,
        );
        bounds.intersect(content.clip_rect()).is_positive()
    } else {
        false
    };
    let stroke = if selected {
        Stroke::new(2.0, palette.text)
    } else {
        Stroke::new(
            1.0,
            base.lerp_to_gamma(palette.border, if dimmed { 0.75 } else { 0.25 }),
        )
    };
    painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
    draw_keyframes(&content, rect, clip, selected);
    label_visible
}

/// The media a clip plays, in seconds: the waveform drawn over the clip.
fn waveform_span(clip: &ct_model::Clip) -> (f64, f64) {
    (clip.source_in.as_seconds(), clip.source_out().as_seconds())
}

/// Clip-relative timeline seconds at which media second `t` of the waveform plays.
fn waveform_local_time(clip: &ct_model::Clip, t: f64) -> f64 {
    (t - clip.source_in.as_seconds()) / clip.speed.factor().max(1e-9)
}

/// Small diamonds at the clip's keyframe times (any animated property), joined by a
/// line over each animated stretch; brighter on selected clips.
fn draw_keyframes(painter: &egui::Painter, rect: Rect, clip: &ct_model::Clip, selected: bool) {
    let tr = &clip.transform;
    let mut times: Vec<Time> = tr
        .position
        .keyframes
        .iter()
        .map(|k| k.time)
        .chain(tr.scale.keyframes.iter().map(|k| k.time))
        .chain(tr.rotation.keyframes.iter().map(|k| k.time))
        .chain(tr.opacity.keyframes.iter().map(|k| k.time))
        .chain(tr.crop.keyframes.iter().map(|k| k.time))
        .chain(clip.audio.volume.keyframes.iter().map(|k| k.time))
        .filter(|t| *t >= Time::ZERO && *t <= clip.duration)
        .collect();
    times.sort();
    times.dedup();
    let y = rect.bottom() - 7.0;
    let xs: Vec<f32> = times
        .iter()
        .map(|t| {
            rect.left()
                + rect.width() * (t.as_seconds() / clip.duration.as_seconds().max(1e-9)) as f32
        })
        .collect();
    let alpha = if selected { 1.0 } else { 0.55 };
    for pair in xs.windows(2) {
        painter.line_segment(
            [pos2(pair[0], y), pos2(pair[1], y)],
            Stroke::new(2.0, brand::ACCENT_HOVER.gamma_multiply(alpha)),
        );
    }
    for x in xs {
        let r = 4.0;
        painter.add(egui::Shape::convex_polygon(
            vec![
                pos2(x, y - r),
                pos2(x + r, y),
                pos2(x, y + r),
                pos2(x - r, y),
            ],
            Color32::WHITE.gamma_multiply(alpha),
            Stroke::new(1.0, Color32::BLACK),
        ));
    }
}

/// Peaks of `waveform` between `from` and `to` seconds, drawn mirrored into `rect`.
pub fn draw_waveform_span(
    painter: &egui::Painter,
    rect: Rect,
    waveform: &Arc<ct_media::Waveform>,
    from: f64,
    to: f64,
    color: Color32,
) {
    draw_waveform_span_scaled(painter, rect, waveform, (from, to), color, &|_| 1.0);
}

/// Like [`draw_waveform_span`], with the peaks multiplied by `gain` (a function of
/// the source time in seconds).
fn draw_waveform_span_scaled(
    painter: &egui::Painter,
    rect: Rect,
    waveform: &Arc<ct_media::Waveform>,
    (from, to): (f64, f64),
    color: Color32,
    gain: &dyn Fn(f64) -> f32,
) {
    if waveform.peaks.is_empty() || to <= from {
        return;
    }
    let bps = waveform.buckets_per_second as f64;
    let visible = rect.intersect(painter.clip_rect());
    if visible.width() <= 0.0 {
        return;
    }
    let seconds_per_px = (to - from) / rect.width() as f64;
    let mid = rect.center().y;
    let mut x = visible.left().floor();
    while x < visible.right() {
        let t0 = from + (x - rect.left()) as f64 * seconds_per_px;
        let t1 = t0 + seconds_per_px;
        let b0 = ((t0 * bps) as usize).min(waveform.peaks.len() - 1);
        let b1 = ((t1 * bps).ceil() as usize).clamp(b0 + 1, waveform.peaks.len());
        let peak = waveform.peaks[b0..b1].iter().copied().max().unwrap_or(0) as f32 / 255.0;
        let peak = (peak * gain(t0)).min(1.0);
        let h = (peak * rect.height() / 2.0).max(0.5);
        painter.vline(x + 0.5, (mid - h)..=(mid + h), Stroke::new(1.0, color));
        x += 1.0;
    }
}

fn draw_ruler(
    painter: &egui::Painter,
    rect: Rect,
    state: &TimelineState,
    rate: FrameRate,
    palette: &Palette,
) {
    painter.rect_filled(rect, 0, palette.ruler);
    painter.hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0, palette.border),
    );
    let step = ruler_step(state.pixels_per_second, rate, 90.0);
    let major = step.major.ticks();
    let minor = (major / step.minor_divisions as i64).max(1);
    let first = Time::from_seconds(state.scroll_seconds as f64).ticks();
    let mut t = first - first.rem_euclid(minor);
    loop {
        let x = state.x_of(Time(t), rect.left());
        if x > rect.right() {
            break;
        }
        let is_major = t % major == 0;
        let height = if is_major { 10.0 } else { 5.0 };
        painter.vline(
            x,
            (rect.bottom() - height)..=rect.bottom(),
            Stroke::new(1.0, palette.text_weak),
        );
        if is_major {
            painter.text(
                Pos2::new(x + 4.0, rect.top() + 14.0),
                Align2::LEFT_TOP,
                Time(t).timecode(rate),
                FontId::monospace(10.5),
                palette.text_weak,
            );
        }
        t += minor;
    }
}

fn draw_playhead(ui: &Ui, app: &EditorApp, geo: &Geo, body: Rect) {
    let x = app
        .state
        .timeline
        .x_of(app.state.playhead, geo.tracks.left());
    if !geo.tracks.x_range().contains(x) {
        return;
    }
    let painter = ui.painter_at(body);
    painter.vline(
        x,
        geo.ruler.top()..=geo.tracks.bottom(),
        Stroke::new(1.5, brand::PLAYHEAD),
    );
    let label = app.state.playhead.timecode(app.frame_rate());
    let galley = painter.layout_no_wrap(label, FontId::monospace(11.0), Color32::BLACK);
    let tag = Rect::from_center_size(
        pos2(x, geo.ruler.top() + 8.0),
        galley.size() + vec2(10.0, 3.0),
    );
    let tag = tag.translate(vec2((geo.tracks.left() - tag.left()).max(0.0), 0.0));
    painter.rect_filled(tag, CornerRadius::same(4), brand::PLAYHEAD);
    painter.galley(tag.center() - galley.size() / 2.0, galley, Color32::BLACK);
}

fn track_headers(
    ui: &mut Ui,
    app: &mut EditorApp,
    geo: &Geo,
    palette: &Palette,
) -> Vec<HeaderAction> {
    let painter = ui.painter_at(geo.headers);
    painter.rect_filled(geo.headers, 0, palette.panel);
    painter.vline(
        geo.headers.right(),
        geo.headers.y_range(),
        Stroke::new(1.0, palette.border),
    );
    let corner = Rect::from_min_max(
        pos2(geo.headers.left(), geo.ruler.top()),
        pos2(geo.headers.right(), geo.ruler.bottom()),
    );
    ui.painter().rect_filled(corner, 0, palette.ruler);
    ui.painter().hline(
        corner.x_range(),
        corner.bottom(),
        Stroke::new(1.0, palette.border),
    );

    let mut actions = Vec::new();
    let mut needs_cjk = false;
    for (index, track) in app.project().timeline.tracks.iter().enumerate() {
        let target = commands::TrackTarget::at(app, index).expect("listed track");
        let row = geo.header_row(index);
        if !row.intersects(geo.headers) {
            continue;
        }
        painter.hline(
            row.x_range(),
            row.bottom(),
            Stroke::new(1.0, palette.border),
        );
        let row_clip = row.intersect(geo.headers);
        let (name_row, controls_row) = audio::split_header(row);
        let response = ui.interact(
            row_clip,
            Id::new(("track_header", track.id)),
            Sense::click(),
        );
        if response.clicked() || response.secondary_clicked() {
            actions.push(HeaderAction::Focus(target.clone()));
        }
        response.context_menu(|ui| {
            if ui.button(tr("track-settings-title")).clicked() {
                actions.push(HeaderAction::Settings(target.clone()));
                ui.close();
            }
            ui.separator();
            if ui
                .add_enabled(
                    commands::Command::InsertAbove.enabled_at(app, &target),
                    egui::Button::new(format!(
                        "{}  {}",
                        icon::ARROW_LINE_UP,
                        tr("timeline-insert-track-above")
                    )),
                )
                .clicked()
            {
                actions.push(HeaderAction::Command(
                    commands::Command::InsertAbove,
                    target.clone(),
                ));
                ui.close();
            }
            if ui
                .add_enabled(
                    commands::Command::InsertBelow.enabled_at(app, &target),
                    egui::Button::new(format!(
                        "{}  {}",
                        icon::ARROW_LINE_DOWN,
                        tr("timeline-insert-track-below")
                    )),
                )
                .clicked()
            {
                actions.push(HeaderAction::Command(
                    commands::Command::InsertBelow,
                    target.clone(),
                ));
                ui.close();
            }
            let check = if track.magnetic { icon::CHECK } else { " " };
            // A locked track keeps its clips where they are, packed or not.
            if ui
                .add_enabled(
                    commands::Command::Magnetic.enabled_at(app, &target),
                    egui::Button::new(format!("{check}  {}", tr("timeline-magnetic"))),
                )
                .clicked()
            {
                actions.push(HeaderAction::Command(
                    commands::Command::Magnetic,
                    target.clone(),
                ));
                ui.close();
            }
            ui.separator();
            if ui
                .add_enabled(
                    commands::Command::Remove.enabled_at(app, &target),
                    egui::Button::new(format!("{}  {}", icon::TRASH, tr("timeline-remove-track"))),
                )
                .clicked()
            {
                actions.push(HeaderAction::Command(
                    commands::Command::Remove,
                    target.clone(),
                ));
                ui.close();
            }
        });
        // Header widgets are overlays inside the already allocated viewport.
        // A scrolled row must not enlarge the panel through its child layout.
        {
            let mut header =
                ui.new_child(egui::UiBuilder::new().max_rect(name_row.shrink2(vec2(8.0, 4.0))));
            let ui = &mut header;
            ui.set_clip_rect(row_clip);
            ui.horizontal_centered(|ui| {
                let name = track
                    .name
                    .clone()
                    .unwrap_or_else(|| ct_i18n::tr!("timeline-track", index = index as i64 + 1));
                let color = if index == app.state.focused_track {
                    palette.text
                } else {
                    palette.text_weak
                };
                let name_response = ui.add_sized(
                    vec2((name_row.width() - HEADER_BUTTONS).max(24.0), 24.0),
                    |ui: &mut Ui| track_name::label(ui, &name, color, &app.fonts, &mut needs_cjk),
                );
                if name_response.clicked() {
                    actions.push(HeaderAction::Focus(target.clone()));
                }
                if name_response.double_clicked() {
                    actions.push(HeaderAction::Settings(target.clone()));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let toggles = [
                        (
                            track.muted,
                            icon::SPEAKER_SIMPLE_X,
                            icon::SPEAKER_HIGH,
                            "timeline-mute-track",
                            HeaderAction::Command(commands::Command::Muted, target.clone()),
                        ),
                        (
                            track.hidden,
                            icon::EYE_SLASH,
                            icon::EYE,
                            "timeline-hide-track",
                            HeaderAction::Command(commands::Command::Hidden, target.clone()),
                        ),
                        (
                            track.locked,
                            icon::LOCK,
                            icon::LOCK_OPEN,
                            "timeline-lock-track",
                            HeaderAction::Command(commands::Command::Lock, target.clone()),
                        ),
                        (
                            track.magnetic,
                            icon::MAGNET,
                            icon::MAGNET,
                            "timeline-magnetic",
                            HeaderAction::Command(commands::Command::Magnetic, target.clone()),
                        ),
                    ];
                    for (value, on, off, label, action) in toggles {
                        let glyph = if value { on } else { off };
                        let mut text = RichText::new(glyph).size(16.0);
                        if value {
                            text = text.color(brand::ACCENT_HOVER);
                        }
                        let button = egui::Button::new(text)
                            .frame(false)
                            .min_size(vec2(24.0, 24.0));
                        // A locked track keeps its clips where they are, packed or not.
                        let enabled = match &action {
                            HeaderAction::Command(command, target) => {
                                command.enabled_at(app, target)
                            }
                            _ => true,
                        };
                        let response = ui.add_enabled(enabled, button);
                        accessible_toggle(&response, &tr(label), value);
                        let response = response
                            .on_hover_text(tr(label))
                            .on_disabled_hover_text(tr(label));
                        if response.clicked() {
                            actions.push(action);
                        }
                    }
                });
            });
        }
        audio::track_controls(
            ui,
            controls_row,
            row_clip,
            track,
            &target,
            !app.is_focused_scope_locked(),
            &mut actions,
        );
    }
    if needs_cjk {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
    actions
}

fn apply_header_action(app: &mut EditorApp, action: HeaderAction) {
    match action {
        HeaderAction::Command(command, target) => command.execute_at(app, &target),
        HeaderAction::Audio(action) => audio::apply_track(app, action),
        HeaderAction::Settings(target) => {
            if let Some(index) = target.resolve(app) {
                app.state.focused_track = index;
                crate::ui::track_settings::open(app, index);
            }
        }
        HeaderAction::Focus(target) => {
            if let Some(index) = target.resolve(app) {
                app.state.focused_track = index;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names a placed recording gives its tracks fit into the track header in every
    /// core language.
    #[test]
    fn recording_part_names_fit_into_the_track_header() {
        let ctx = egui::Context::default();
        crate::fonts::FontState::install(&ctx, ct_i18n::Language::English);
        crate::theme::apply(&ctx, crate::settings::ThemeChoice::Dark);
        let mut output = ctx.run_ui(Default::default(), |_| {});
        output.textures_delta.clear();
        let font = egui::TextStyle::Body.resolve(&ctx.global_style());
        let room = HEADER_WIDTH - HEADER_BUTTONS;
        for language in ct_i18n::Language::ALL.into_iter().filter(|l| l.is_core()) {
            let translator = ct_i18n::Translator::new(language);
            let labels = crate::recording_placement::RecordingLabels::in_language(&translator);
            let names = [
                labels.screen,
                labels.microphone,
                labels.system_audio,
                labels.camera,
                labels.audio,
            ];
            for name in names {
                let width = ctx.fonts_mut(|fonts| {
                    fonts
                        .layout_no_wrap(name.clone(), font.clone(), Color32::WHITE)
                        .size()
                        .x
                });
                assert!(width <= room, "{language:?}: {name:?} is {width} wide");
            }
        }
    }

    #[test]
    fn waveforms_show_the_media_a_clip_plays() {
        let mut clip = ct_model::Clip::new(
            Time::from_seconds(10.0),
            Time::from_seconds(4.0),
            ClipSource::Media {
                media: MediaId(1),
                video_stream: None,
                audio_stream: Some(0),
            },
            Time::from_seconds(3.0),
            Some(Time::from_seconds(60.0)),
        );
        assert_eq!(waveform_span(&clip), (3.0, 7.0));
        assert_eq!(waveform_local_time(&clip, 5.0), 2.0);
        // Twice as fast: twice the media over the same clip, and media second 7 plays
        // two seconds into the clip.
        clip.speed = ct_model::Speed::from_factor(2.0);
        assert_eq!(waveform_span(&clip), (3.0, 11.0));
        assert_eq!(waveform_local_time(&clip, 7.0), 2.0);
    }

    #[test]
    fn ruler_steps_reference_values() {
        let r = FrameRate::FPS_30;
        assert_eq!(ruler_step(80.0, r, 80.0).major, Time::from_seconds(1.0));
        assert_eq!(ruler_step(1000.0, r, 80.0).major, r.time_of_frame(5));
        assert_eq!(ruler_step(4000.0, r, 80.0).major, r.time_of_frame(1));
        assert_eq!(ruler_step(2.0, r, 80.0).major, Time::from_seconds(60.0));
        assert_eq!(ruler_step(0.01, r, 80.0).major, Time::from_seconds(7200.0));
    }

    #[test]
    fn ruler_step_respects_min_spacing() {
        for pps in [0.5_f32, 1.0, 3.0, 17.0, 60.0, 250.0, 999.0, 3999.0] {
            let step = ruler_step(pps, FrameRate::FPS_29_97, 90.0);
            assert!(
                step.major.as_seconds() as f32 * pps >= 90.0
                    || step.major == Time::from_seconds(7200.0)
            );
            assert!(step.minor_divisions >= 1);
        }
    }

    #[test]
    fn zoom_keeps_anchor_time_fixed() {
        let mut s = TimelineState {
            pixels_per_second: 100.0,
            scroll_seconds: 10.0,
            ..Default::default()
        };
        let anchor_x = 300.0;
        let before = s.scroll_seconds + anchor_x / s.pixels_per_second;
        s.zoom_at(2.0, anchor_x);
        let after = s.scroll_seconds + anchor_x / s.pixels_per_second;
        assert!((before - after).abs() < 1e-4);
        assert_eq!(s.pixels_per_second, 200.0);
    }

    #[test]
    fn zoom_is_clamped() {
        let mut s = TimelineState::default();
        s.zoom_by(1e9);
        assert_eq!(s.pixels_per_second, MAX_PIXELS_PER_SECOND);
        s.zoom_by(1e-12);
        assert_eq!(s.pixels_per_second, MIN_PIXELS_PER_SECOND);
    }

    #[test]
    fn pixel_time_roundtrip() {
        let s = TimelineState {
            pixels_per_second: 50.0,
            scroll_seconds: 2.0,
            ..Default::default()
        };
        let t = Time::from_seconds(5.0);
        let x = s.x_of(t, 100.0);
        assert!((x - 250.0).abs() < 1e-3);
        assert!((s.time_at(x, 100.0).as_seconds() - 5.0).abs() < 1e-6);
    }

    #[test]
    fn only_clip_edge_and_marker_drags_edit() {
        let mut editor = crate::scoped_editor::ScopedEditor::new(Default::default());
        let id = ClipId(1);
        let state = |drag| TimelineState {
            drag: Some(drag),
            ..Default::default()
        };
        assert!(!TimelineState::default().is_dragging_edit());
        assert!(!state(Drag::Playhead).is_dragging_edit());
        assert!(!state(Drag::Range { anchor: Time::ZERO }).is_dragging_edit());
        let edits = [
            Drag::Move {
                ids: vec![id],
                grab: Time::ZERO,
                grab_track: 0,
                gesture: editor.begin_gesture("Move"),
            },
            Drag::TrimStart {
                id,
                gesture: editor.begin_gesture("Trim"),
            },
            Drag::TrimEnd {
                id,
                gesture: editor.begin_gesture("Trim"),
            },
            Drag::Retime {
                ids: vec![id],
                edge: ct_model::Edge::End,
                gesture: editor.begin_gesture("Change speed"),
            },
            Drag::StillLength {
                id,
                gesture: editor.begin_gesture("Freeze length"),
            },
            Drag::Marker {
                id: MarkerId(1),
                gesture: editor.begin_gesture("Move marker"),
            },
        ];
        for drag in edits {
            assert!(state(drag).is_dragging_edit());
        }
    }

    #[test]
    fn rows_are_drawn_top_down_from_the_highest_track() {
        let geo = Geo {
            headers: Rect::NOTHING,
            ruler: Rect::NOTHING,
            tracks: Rect::from_min_size(pos2(0.0, 100.0), vec2(500.0, 300.0)),
            track_count: 3,
            rows: RowLayout::new([TRACK_HEIGHT; 3]),
            scroll_y: 0.0,
        };
        assert_eq!(geo.row(2).top(), 100.0);
        assert_eq!(geo.row(0).top(), 100.0 + 2.0 * TRACK_HEIGHT);
        assert_eq!(geo.track_at(101.0), 2);
        assert_eq!(geo.track_at(100.0 + 2.5 * TRACK_HEIGHT), 0);
        assert_eq!(geo.track_at(1000.0), 0, "below the last row clamps");
        assert_eq!(geo.track_at(0.0), 2, "above the first row clamps");
    }

    #[test]
    fn clicking_a_clip_drops_the_range_so_delete_removes_only_that_clip() {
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
        let secs = Time::from_seconds;
        let color = |start: f64| {
            ct_model::Clip::new(
                secs(start),
                secs(4.0),
                ClipSource::Color([40, 80, 120, 255]),
                Time::ZERO,
                None,
            )
        };
        // Two tracks.
        let mut project = ct_model::Project::default();
        let clicked = project.timeline.insert_clip(0, color(0.0)).unwrap();
        let other = project.timeline.insert_clip(1, color(0.0)).unwrap();
        app.doc.editor = crate::scoped_editor::ScopedEditor::new(project);
        let before = app.project().clone();
        let geo = Geo {
            headers: Rect::NOTHING,
            ruler: Rect::NOTHING,
            tracks: Rect::from_min_size(pos2(0.0, 0.0), vec2(500.0, 300.0)),
            track_count: 2,
            rows: RowLayout::new([TRACK_HEIGHT; 2]),
            scroll_y: 0.0,
        };
        let range = Some((secs(1.0), secs(2.0)));
        let click = |toggle| ClipAction::Click {
            id: clicked,
            track: 0,
            toggle,
        };

        // Ctrl- or Shift-clicking adds to the selection and keeps the range.
        app.state.timeline.range = range;
        apply_clip_action(&mut app, &ctx, &geo, click(true));
        assert_eq!(app.state.timeline.range, range);

        app.state.selection.clear();
        apply_clip_action(&mut app, &ctx, &geo, click(false));
        assert_eq!(app.state.selection, [clicked]);
        assert_eq!(app.state.timeline.range, None);
        app.execute(&ctx, Action::Delete);
        let timeline = &app.project().timeline;
        assert!(timeline.clip(clicked).is_none());
        assert_eq!(
            timeline.clip(other),
            before.timeline.clip(other),
            "the other track keeps its clip whole"
        );
    }
}
