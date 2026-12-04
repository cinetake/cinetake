//! Clip speed and freeze frames: the Speed and Freeze frame sections of the clip
//! properties, and the speed commands shared by menus, shortcuts and the timeline.
//!
//! Speed commands act on the selected clips together with the clips on other tracks
//! that play in sync with them (the microphone of a screen recording, see
//! [`ct_model::Timeline::linked_partners`]), so picture and sound stay together.

pub mod commands;

use crate::ui::direction::GridExt as _;
use std::ops::RangeInclusive;

use ct_i18n::tr;
use ct_model::{Clip, ClipId, Edge, EditError, FrameRate, Speed, Time, Timeline};
use egui::{DragValue, Grid, RichText, Slider, Ui};
use egui_phosphor::regular as icon;

use crate::app::EditorApp;
use crate::theme::Palette;
use crate::ui::widgets::accessible_name;

/// Default length of freeze frames and held frames.
const DEFAULT_FREEZE: Time = Time::from_millis(2_000);

/// Lengths offered for freeze frames, in seconds.
const FREEZE_CHIPS: [i64; 4] = [1, 2, 3, 5];

/// Whether speech is hard to follow at `speed`: below 0.5× or above 4×.
fn is_hard_to_follow(speed: Speed) -> bool {
    speed < Speed::from_ppm(500_000) || speed > Speed::from_ppm(4_000_000)
}

/// Speed settings of the editor session.
#[derive(Debug, Clone)]
pub struct SpeedUiState {
    /// Length of new freeze frames and held frames: the last one chosen.
    pub freeze_length: Time,
    /// Moves the keyboard focus to the speed field once it is shown (Custom…).
    pub focus_speed: bool,
    /// The ranges of the Speed of Range steps in the history, the latest last.
    range_steps: Vec<RangeStep>,
}

impl Default for SpeedUiState {
    fn default() -> Self {
        Self {
            freeze_length: DEFAULT_FREEZE,
            focus_speed: false,
            range_steps: Vec::new(),
        }
    }
}

/// The range band before and after a Speed of Range step: Undo and Redo put it back.
#[derive(Debug, Clone, Copy)]
struct RangeStep {
    /// The undo step (see [`ct_model::Editor::undo_id`]).
    step: u64,
    before: (Time, Time),
    after: (Time, Time),
}

/// A choice from a speed menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpeedChoice {
    Speed(Speed),
    /// Type a speed of one's own: the speed field in the properties.
    Custom,
}

/// `ids` with the clips edited with them (their explicit edit partners and the parts of
/// their recordings, with the recordings of those partners, see
/// [`Timeline::edit_group_ids`]), followed by the clips on other tracks that play in
/// sync with them.
pub fn with_partners(timeline: &Timeline, ids: &[ClipId]) -> Vec<ClipId> {
    let mut all = timeline.edit_group_ids(ids);
    let partners = timeline.linked_partners(&all);
    all.extend(partners);
    all
}

/// Selected clips whose speed can change.
fn selected_speed_clips(app: &EditorApp) -> Vec<ClipId> {
    let timeline = &app.project().timeline;
    app.state
        .selection
        .iter()
        .copied()
        .filter(|id| timeline.clip(*id).is_some_and(Clip::can_change_speed))
        .collect()
}

/// Selected clips whose first or last frame can be held.
fn selected_video_clips(app: &EditorApp) -> Vec<ClipId> {
    let timeline = &app.project().timeline;
    app.state
        .selection
        .iter()
        .copied()
        .filter(|id| timeline.clip(*id).is_some_and(Clip::can_hold_frame))
        .collect()
}

/// Whether a selected clip can change its speed (`not_normal`: and plays at another
/// speed than normal).
pub fn can_change_speed(app: &EditorApp, not_normal: bool) -> bool {
    let timeline = &app.project().timeline;
    if commands::editable_speed_group(app, &app.state.selection).is_none() {
        return false;
    }
    selected_speed_clips(app)
        .iter()
        .any(|id| !not_normal || timeline.clip(*id).is_some_and(|c| !c.speed.is_normal()))
}

/// Whether a selected clip can hold its first or last frame.
pub fn can_hold_frame(app: &EditorApp) -> bool {
    !selected_video_clips(app).is_empty()
}

/// Whether the timeline has a video clip whose frame can be frozen (the playhead
/// decides which one; without one there a notice says so).
pub fn can_freeze(app: &EditorApp) -> bool {
    let timeline = &app.project().timeline;
    let has_video = timeline
        .tracks
        .iter()
        .filter(|t| !t.locked)
        .any(|t| t.clips.iter().any(Clip::can_hold_frame));
    if !has_video {
        return false;
    }
    let time = app.state.playhead;
    let has_target = timeline
        .tracks
        .iter()
        .filter(|track| !track.locked)
        .any(|track| track.clip_at(time).is_some_and(Clip::can_hold_frame));
    // Preserve the existing helpful no-video notice when the playhead is outside
    // the available video. With a target, inserting time must respect every
    // explicit link touched by the freeze or by the later material it shifts.
    if !has_target {
        return true;
    }
    let touched: Vec<_> = timeline
        .tracks
        .iter()
        .filter(|track| !track.locked)
        .flat_map(|track| &track.clips)
        .filter(|clip| clip.end() > time)
        .map(|clip| clip.id)
        .collect();
    timeline.edit_linked_ids(&touched).iter().all(|id| {
        timeline
            .find(*id)
            .is_some_and(|at| !timeline.tracks[at.track].locked)
    })
}

/// Plays the selected clips and their in-sync partners at `speed` (one undo step).
pub fn set_speed(app: &mut EditorApp, speed: Speed) {
    commands::set_speed_for(app, &app.state.selection.clone(), speed);
}

/// Faster / Slower: a selected range plays twice as fast or half as fast; otherwise
/// every selected clip (with its partners) goes to the next or previous of
/// [`Speed::STEPS`].
pub fn step_speed(app: &mut EditorApp, faster: bool) {
    if app.state.timeline.range.is_some() {
        let factor = if faster { 2.0 } else { 0.5 };
        speed_of_range(app, Speed::from_factor(factor));
        return;
    }
    let ids = selected_speed_clips(app);
    if commands::editable_speed_group(app, &ids).is_none() {
        return;
    }
    let rate = app.frame_rate();
    app.edit("Change speed", |p| {
        let mut done: Vec<ClipId> = Vec::new();
        let mut changed = false;
        for id in &ids {
            if done.contains(id) {
                continue;
            }
            let current = p.timeline.clip(*id).ok_or(EditError::NotFound)?.speed;
            let next = if faster {
                current.step_up()
            } else {
                current.step_down()
            };
            let group = with_partners(&p.timeline, &[*id]);
            match p.timeline.set_speed(&group, next, Some(rate)) {
                Ok(()) => changed = true,
                Err(EditError::Nothing) => {}
                Err(err) => return Err(err),
            }
            done.extend(group);
        }
        if changed {
            Ok(())
        } else {
            Err(EditError::Nothing)
        }
    });
}

/// Plays the selected range of all unlocked tracks `factor` times as fast; the range
/// then covers the new extent.
pub fn speed_of_range(app: &mut EditorApp, factor: Speed) {
    if !commands::range_editable(app) {
        return;
    }
    let Some((start, end)) = app.state.timeline.range else {
        return;
    };
    let rate = app.frame_rate();
    if let Some(range) = app.edit("Speed of range", |p| {
        p.timeline.speed_range(start, end, factor, Some(rate), None)
    }) {
        app.state.timeline.range = Some(range);
        app.prune_selection();
        if let Some(step) = app.doc.editor.undo_id() {
            let steps = &mut app.state.speed.range_steps;
            steps.push(RangeStep {
                step,
                before: (start, end),
                after: range,
            });
        }
    }
}

/// After Undo (`redone` false) or Redo of the history step `step`: a Speed of Range
/// step puts its range band back, as it was before or after it.
pub(crate) fn range_after_history(app: &mut EditorApp, step: Option<u64>, redone: bool) {
    if let Some(range) = app.state.speed.range_for_history(step, redone) {
        app.state.timeline.range = Some(range);
    }
    app.state.groups.range_after_history(step, redone);
}

impl SpeedUiState {
    pub(crate) fn range_for_history(
        &self,
        step: Option<u64>,
        redone: bool,
    ) -> Option<(Time, Time)> {
        self.range_steps
            .iter()
            .find(|s| Some(s.step) == step)
            .map(|s| if redone { s.after } else { s.before })
    }
}

/// Freeze Frame at Playhead: every video clip there shows its frame for the freeze
/// length while everything after it waits. The new stills are selected.
pub fn freeze_frame(app: &mut EditorApp) {
    let (at, length) = (app.state.playhead, app.state.speed.freeze_length);
    app.finish_live_edit();
    match app
        .doc
        .editor
        .apply("Freeze frame", |p| p.timeline.freeze_frame(at, length))
    {
        Ok(stills) => app.set_selection(stills),
        Err(EditError::Nothing) => app.notify(tr("freeze-no-video"), false),
        Err(err) => app.notify_edit_error(&err),
    }
}

/// Hold First/Last Frame of every selected video clip (one undo step; clips that hold
/// at the same time, like the screen and the webcam of a recording, wait together for
/// one hold). The stills are selected.
pub fn hold_frame(app: &mut EditorApp, edge: Edge) {
    let ids = selected_video_clips(app);
    if ids.is_empty() {
        return;
    }
    let (length, rate) = (app.state.speed.freeze_length, app.frame_rate());
    if let Some(stills) = app.edit("Hold frame", |p| {
        p.timeline.hold_frames(&ids, edge, length, rate)
    }) {
        app.set_selection(stills);
    }
}

/// Custom… speed: selects the clip and puts the keyboard focus into its speed field.
pub fn custom_speed(app: &mut EditorApp, id: ClipId) {
    commands::Command::Custom.execute_on(app, &[id]);
}

/// Short label of a speed: fractions for the common ones ("½×", "1½×").
pub fn chip_label(speed: Speed) -> String {
    match speed.ppm() {
        250_000 => "¼×".to_owned(),
        500_000 => "½×".to_owned(),
        1_500_000 => "1½×".to_owned(),
        _ => speed.label(),
    }
}

/// A pitch shift in semitones as shown on badges and sliders: "+3", "-1.5", "0".
pub fn semitones(pitch: f32) -> String {
    let tenths = (pitch * 10.0).round() as i32;
    let magnitude = format!("{}", tenths.abs() as f32 / 10.0);
    match tenths.signum() {
        1 => format!("+{magnitude}"),
        -1 => format!("-{magnitude}"),
        _ => "0".to_owned(),
    }
}

/// The entries of a Speed menu (clip context menu, speed badge): the common speeds
/// with the current one checked, and Custom….
pub fn speed_menu(ui: &mut Ui, current: Option<Speed>) -> Option<SpeedChoice> {
    speed_menu_enabled(ui, current, true)
}

/// Read-only Custom remains reachable when numeric changes are blocked by locks.
pub fn speed_menu_enabled(
    ui: &mut Ui,
    current: Option<Speed>,
    editable: bool,
) -> Option<SpeedChoice> {
    let mut choice = None;
    for speed in Speed::CHIPS {
        let label = if speed.is_normal() {
            tr("speed-normal")
        } else {
            chip_label(speed)
        };
        if ui
            .add_enabled(
                editable,
                egui::RadioButton::new(current == Some(speed), label),
            )
            .clicked()
        {
            choice = Some(SpeedChoice::Speed(speed));
            ui.close();
        }
    }
    ui.separator();
    if ui.button(tr("speed-custom")).clicked() {
        choice = Some(SpeedChoice::Custom);
        ui.close();
    }
    choice
}

fn weak(ui: &mut Ui, text: impl Into<String>, palette: &Palette) {
    ui.label(RichText::new(text.into()).color(palette.text_weak));
}

/// A length in seconds as the length fields show it.
fn seconds_text(seconds: f64) -> String {
    format!("{seconds:.2}")
}

/// Typed seconds: "2.5", "2,5", "2.5 s".
fn parse_seconds(text: &str) -> Option<f64> {
    let number = text.trim().trim_end_matches('s').trim().replace(',', ".");
    number.parse().ok().filter(|v: &f64| v.is_finite())
}

/// Whether a number field changed `value` because of the user. A field that loses
/// the keyboard focus parses the text it shows once more, so going through it
/// without typing would apply its rounded text (`reparsed`): that is no change.
fn is_users_change(response: &egui::Response, value: f64, reparsed: Option<f64>) -> bool {
    response.changed() && (!response.lost_focus() || Some(value) != reparsed)
}

/// The steps number field `id` gets this frame: the arrow keys while it has the
/// keyboard focus, and a screen reader's Increment and Decrement. They are taken from
/// the input, so the field does not step by itself.
fn take_steps(ui: &mut Ui, id: egui::Id) -> i64 {
    use egui::accesskit::Action;
    use egui::{Key, Modifiers};
    let focused = ui.is_enabled() && ui.memory(|m| m.has_focus(id));
    ui.input_mut(|input| {
        let mut steps = 0;
        if focused {
            steps += input.count_and_consume_key(Modifiers::NONE, Key::ArrowUp) as i64;
            steps -= input.count_and_consume_key(Modifiers::NONE, Key::ArrowDown) as i64;
        }
        input.consume_accesskit_action_requests(id, |request| match request.action {
            Action::Increment => {
                steps += 1;
                true
            }
            Action::Decrement => {
                steps -= 1;
                true
            }
            _ => false,
        });
        steps
    })
}

/// A length field in seconds within `range` (an existing length outside it stays).
/// Lengths the user types or drags go to the frames of `rate`; while typing, the field
/// keeps the number as typed (remembered under `key`). The arrow keys and screen
/// readers step a frame. Returns the field and the new length when the user changed
/// it.
fn length_field(
    ui: &mut Ui,
    key: egui::Id,
    length: Time,
    range: RangeInclusive<f64>,
    rate: FrameRate,
) -> (egui::Response, Option<Time>) {
    let on_frames = |seconds: f64| {
        rate.snap_nearest(Time::from_seconds(seconds))
            .max(rate.frame_duration())
    };
    // Steps go from frame to frame of the length. The field's own steps of 0.02 s
    // would round back to the same frame at 25 fps and below, and steps from the
    // typed number would drift off the length.
    let steps = take_steps(ui, ui.next_auto_id());
    let stepped = (steps != 0)
        .then(|| {
            let frame = if steps > 0 {
                rate.frame_at(length)
            } else {
                rate.frame_at(rate.snap_ceil(length))
            };
            let seconds = rate.time_of_frame(frame + steps).as_seconds();
            on_frames(seconds.clamp(*range.start(), *range.end()))
        })
        .filter(|t| *t != length);
    // The stepped length, or the number typed last as long as it gives the length.
    let shown = match stepped {
        Some(stepped) => {
            ui.data_mut(|d| d.remove::<f64>(key));
            stepped.as_seconds()
        }
        None => ui
            .data(|d| d.get_temp::<f64>(key))
            .filter(|typed| on_frames(*typed) == length)
            .unwrap_or_else(|| length.as_seconds()),
    };
    let mut seconds = shown;
    let response = ui.add(
        DragValue::new(&mut seconds)
            .range(range.clone())
            .clamp_existing_to_range(false)
            .speed(0.02)
            .suffix(" s")
            .custom_formatter(|v, _| seconds_text(v))
            .custom_parser(parse_seconds),
    );
    let step = rate.frame_duration().as_seconds();
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_numeric_value_step(step));
    let reparsed =
        parse_seconds(&seconds_text(shown)).map(|v| v.clamp(*range.start(), *range.end()));
    // Typed and dragged values are within the range already. A screen reader's Set
    // Value is not, since the field keeps an existing length outside the range.
    let changed = is_users_change(&response, seconds, reparsed)
        .then(|| on_frames(seconds.clamp(*range.start(), *range.end())))
        .filter(|t| *t != length)
        .or(stepped);
    if !response.has_focus() {
        ui.data_mut(|d| d.remove::<f64>(key));
    } else if response.changed() {
        ui.data_mut(|d| d.insert_temp(key, seconds));
    }
    (response, changed)
}

/// Whether a clip's sound is turned off for good (volume 0 without keyframes).
fn is_silenced(clip: &Clip) -> bool {
    !clip.audio.volume.is_animated() && clip.audio.volume.value == 0.0
}

/// Plays clip `id` and its partners at `speed`: a live edit of `control`.
fn live_speed(app: &mut EditorApp, control: egui::Id, id: ClipId, speed: Speed) {
    let rate = app.frame_rate();
    app.edit_project_live_from_start(control, "Change speed", |p| {
        let group = with_partners(&p.timeline, &[id]);
        p.timeline.set_speed(&group, speed, Some(rate))
    });
}

/// After an edit, the controls further down show and change the clip as it is now.
fn refresh(app: &EditorApp, id: ClipId, clip: &mut TimingValues) {
    if let Some(now) = app.project().timeline.clip(id) {
        *clip = TimingValues::from(now);
    }
}

/// Only the scalar values these controls present; no markers or Group descendants.
struct TimingValues {
    start: Time,
    duration: Time,
    source_in: Time,
    source_span: Time,
    speed: Speed,
}

impl From<&Clip> for TimingValues {
    fn from(clip: &Clip) -> Self {
        Self {
            start: clip.start,
            duration: clip.duration,
            source_in: clip.source_in,
            source_span: clip.source_span(),
            speed: clip.speed,
        }
    }
}

/// The Speed section of a clip that can change speed.
pub fn section(ui: &mut Ui, app: &mut EditorApp, id: ClipId, clip: &Clip, palette: &Palette) {
    crate::ui::properties::section(ui, icon::GAUGE, "prop-speed");
    // The fields get ids of their own for every clip (a grid's id does not go into
    // the ids of its widgets). A live edit belongs to its field (see
    // [`EditorApp::edit_project_live_from_start`]), so the speed typed for one clip
    // stays when the field of another one takes the keyboard (Custom…).
    let enabled = commands::editable_speed_group(app, &[id]).is_some();
    ui.push_id(id, |ui| {
        ui.add_enabled_ui(enabled, |ui| speed_controls(ui, app, id, clip, palette))
    });
}

fn speed_controls(ui: &mut Ui, app: &mut EditorApp, id: ClipId, clip: &Clip, palette: &Palette) {
    let rate = app.frame_rate();
    let partners = app.project().timeline.linked_partners(&[id]);
    let mut clip = TimingValues::from(clip);
    // Labels on the left, as wide in both grids.
    let label_width = 64.0;
    Grid::new(("clip_speed", id))
        .num_columns(2)
        .spacing([8.0, 6.0])
        .min_col_width(label_width)
        .show_in_direction(ui, |ui| {
            crate::ui::direction::cells(
                ui,
                |ui| {
                    weak(ui, tr("prop-speed"), palette);
                },
                |ui| {
                    ui.horizontal(|ui| {
                        let mut slider = clip.speed.factor();
                        let response = ui.add(
                            Slider::new(&mut slider, 0.1..=10.0)
                                .logarithmic(true)
                                .show_value(false),
                        );
                        accessible_name(&response, &tr("prop-speed"));
                        if response.changed() {
                            // The slider moves in hundredths, so its label is exact.
                            let chosen = Speed::from_factor((slider * 100.0).round() / 100.0);
                            live_speed(app, response.id, id, chosen);
                            refresh(app, id, &mut clip);
                        }
                        // Typed speeds: "2", "2x", "200%", "0,5".
                        let speed = clip.speed;
                        let mut typed = speed.factor();
                        let field = ui.add(
                            DragValue::new(&mut typed)
                                .range(0.1..=10.0)
                                .clamp_existing_to_range(false)
                                .speed(0.01)
                                .custom_formatter(|v, _| Speed::from_factor(v).label())
                                .custom_parser(|text| Speed::parse(text).map(Speed::factor)),
                        );
                        accessible_name(&field, &tr("prop-speed"));
                        if app.state.speed.focus_speed {
                            field.request_focus();
                            app.state.speed.focus_speed = false;
                        }
                        let reparsed = Speed::parse(&speed.label()).map(Speed::factor);
                        let chosen = Speed::from_factor(typed);
                        if is_users_change(&field, typed, reparsed) && chosen != speed {
                            live_speed(app, field.id, id, chosen);
                            refresh(app, id, &mut clip);
                        }
                    });
                },
            );
        });
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        // Narrow chips, so all of them fit into one row of the panel.
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.spacing_mut().button_padding = egui::vec2(4.0, 1.0);
        for chip in Speed::CHIPS {
            if ui
                .selectable_label(clip.speed == chip, chip_label(chip))
                .clicked()
            {
                commands::Command::for_speed(chip)
                    .expect("speed chip")
                    .execute_on(app, &[id]);
                refresh(app, id, &mut clip);
            }
        }
    });
    ui.label(
        RichText::new(ct_i18n::tr!(
            "speed-plays",
            media = clip.source_span.timecode(rate),
            length = clip.duration.timecode(rate)
        ))
        .small()
        .color(palette.text_weak),
    );
    ui.add_space(2.0);
    Grid::new(("clip_speed_fit", id))
        .num_columns(2)
        .spacing([8.0, 6.0])
        .min_col_width(label_width)
        .show_in_direction(ui, |ui| {
            crate::ui::direction::cells(
                ui,
                |ui| {
                    weak(ui, tr("speed-fit"), palette);
                },
                |ui| {
                    // From 10× to 0.1× of the media range.
                    let span = clip.source_span.as_seconds();
                    let shortest = (span / 10.0).max(0.001);
                    let (response, length) = length_field(
                        ui,
                        egui::Id::new(("speed_fit", id)),
                        clip.duration,
                        shortest..=(span * 10.0).max(shortest),
                        rate,
                    );
                    let response = response.on_hover_text(tr("speed-fit-hint"));
                    accessible_name(&response, &tr("speed-fit"));
                    if let Some(length) = length {
                        let end = clip.start + length;
                        app.edit_project_live_from_start(response.id, "Change speed", |p| {
                            let group = with_partners(&p.timeline, &[id]);
                            p.timeline.retime_edge(&group, Edge::End, end).map(|_| ())
                        });
                        refresh(app, id, &mut clip);
                    }
                },
            );
        });
    if !partners.is_empty() {
        ui.label(
            RichText::new(format!("{}  {}", icon::LINK, tr("speed-linked")))
                .small()
                .color(palette.text_weak),
        );
    }
    // Speech of the clip or of a clip in sync with it: the microphone of a screen
    // recording without system audio is the screen clip's partner.
    let timeline = &app.project().timeline;
    let audible = with_partners(timeline, &[id])
        .iter()
        .filter_map(|id| timeline.clip(*id))
        .any(|c| c.source.has_audio() && !is_silenced(c));
    if audible && is_hard_to_follow(clip.speed) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("{}  {}", icon::WARNING, tr("speed-extreme-hint")))
                    .small()
                    .color(palette.text_weak),
            );
            if ui
                .button(format!(
                    "{}  {}",
                    icon::SPEAKER_SLASH,
                    tr("speed-silence-audio")
                ))
                .clicked()
            {
                commands::Command::Silence.execute_on(app, &[id]);
            }
        });
    }
}

/// The Freeze frame section of a still: its length (changed on all tracks, so what
/// follows keeps in sync) and the media time it shows.
pub fn freeze_section(
    ui: &mut Ui,
    app: &mut EditorApp,
    id: ClipId,
    clip: &Clip,
    palette: &Palette,
) {
    crate::ui::properties::section(ui, icon::SNOWFLAKE, "prop-freeze");
    // Ids of their own for every still, as in the Speed section.
    ui.push_id(id, |ui| freeze_controls(ui, app, id, clip, palette));
}

fn freeze_controls(ui: &mut Ui, app: &mut EditorApp, id: ClipId, clip: &Clip, palette: &Palette) {
    let rate = app.frame_rate();
    let mut clip = TimingValues::from(clip);
    Grid::new(("clip_freeze", id))
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show_in_direction(ui, |ui| {
            crate::ui::direction::cells(
                ui,
                |ui| {
                    weak(ui, tr("prop-duration"), palette);
                },
                |ui| {
                    // From a frame to an hour (or as long as the still is held already).
                    let longest = clip.duration.as_seconds().max(3600.0);
                    let (response, length) = length_field(
                        ui,
                        egui::Id::new(("freeze_length", id)),
                        clip.duration,
                        rate.frame_duration().as_seconds()..=longest,
                        rate,
                    );
                    accessible_name(&response, &tr("prop-duration"));
                    if let Some(length) = length {
                        app.state.speed.freeze_length = length;
                        app.edit_project_live_from_start(response.id, "Freeze length", |p| {
                            p.timeline.set_still_length(id, length)
                        });
                        refresh(app, id, &mut clip);
                    }
                },
            );

            ui.label("");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for chip in FREEZE_CHIPS {
                    let length = Time::from_millis(chip * 1_000);
                    let command = commands::Command::for_still(chip).expect("still chip");
                    if ui
                        .add_enabled(
                            command.enabled_on(app, &[id]),
                            egui::Button::selectable(clip.duration == length, format!("{chip} s")),
                        )
                        .clicked()
                    {
                        command.execute_on(app, &[id]);
                    }
                }
            });
            ui.end_row();
        });
    ui.label(
        RichText::new(ct_i18n::tr!(
            "prop-freeze-frame",
            time = clip.source_in.timecode(rate)
        ))
        .small()
        .color(palette.text_weak),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{TestHarness, app, click_at, harness, secs, type_into};
    use ct_model::{Animatable, ClipSource, FrameRate, MediaId};
    use egui::accesskit::{Action, ActionRequest, Role};
    use egui::{Key, Modifiers};
    use egui_kittest::kittest::Queryable;

    fn frames(n: i64) -> Time {
        FrameRate::FPS_30.time_of_frame(n)
    }

    #[test]
    fn speed_changes_take_the_recordings_of_explicit_partners_along() {
        // Two recordings one after another on tracks of their own; the first one's
        // screen is linked (E13) to the second one's microphone, on another clock.
        let mut timeline = Timeline::with_tracks(4);
        let record = |timeline: &mut Timeline, media: u64, start: f64| {
            let link = Some(timeline.new_link_id());
            let low = 2 * (media as usize - 1);
            [(low, Some(0), None), (low + 1, None, Some(1))].map(|(track, video, audio)| {
                let source = ClipSource::Media {
                    media: MediaId(media),
                    video_stream: video,
                    audio_stream: audio,
                };
                let clip = Clip::new(secs(start), secs(4.0), source, Time::ZERO, Some(secs(4.0)));
                timeline.insert_clip(track, Clip { link, ..clip }).unwrap()
            })
        };
        let first = record(&mut timeline, 1, 0.0);
        let second = record(&mut timeline, 2, 4.0);
        timeline.link_clips(&[first[0], second[1]]).unwrap();
        let group = with_partners(&timeline, &[first[1]]);
        for id in first.iter().chain(&second) {
            assert!(group.contains(id), "{id:?} in {group:?}");
        }
        let faster = Speed::from_factor(2.0);
        timeline.set_speed(&group, faster, None).unwrap();
        for recording in [first, second] {
            let clips: Vec<&Clip> = recording
                .iter()
                .map(|id| timeline.clip(*id).unwrap())
                .collect();
            let clock = |c: &Clip| (c.start, c.source_in, c.speed);
            assert!(
                clips.iter().all(|c| clock(c) == clock(clips[0])),
                "{recording:?}"
            );
            assert_eq!(clips[0].speed, faster);
        }
        timeline.validate().unwrap();
    }

    /// A clip of `length` frames of a video at `speed`, selected.
    fn media_clip(h: &mut TestHarness, length: i64, speed: Speed) -> ClipId {
        let id = crate::app::tests::media_clip(h, frames(length), false);
        if !speed.is_normal() {
            app(h)
                .doc
                .editor
                .apply("Setup", |p| {
                    p.timeline.set_speed(&[id], speed, Some(FrameRate::FPS_30))
                })
                .unwrap();
            h.run();
        }
        id
    }

    fn clip_of(h: &mut TestHarness, id: ClipId) -> Clip {
        app(h).project().timeline.clip(id).unwrap().clone()
    }

    /// The labels of the undo steps after the setup, the latest first (they are undone).
    fn undo_labels(h: &mut TestHarness) -> Vec<String> {
        let a = app(h);
        a.finish_live_edit();
        let mut labels = Vec::new();
        while let Some(label) = a.doc.editor.undo_label().map(str::to_owned)
            && label != "Setup"
        {
            labels.push(label);
            a.doc.editor.undo();
        }
        labels
    }

    /// The center of the first number field below "Fit to": X of the position.
    fn position_x_field(h: &TestHarness) -> egui::Pos2 {
        let fit = h.get_by_role_and_label(Role::SpinButton, "Fit to").rect();
        h.query_all_by_role(Role::SpinButton)
            .map(|n| n.rect())
            .filter(|r| r.top() > fit.bottom() + 1.0)
            .min_by(|a, b| a.top().total_cmp(&b.top()))
            .unwrap()
            .center()
    }

    #[test]
    fn the_fit_to_field_leaves_clips_at_the_speed_limits_alone() {
        // 10 frames at 10× and 100 frames at 0.1×: lengths whose seconds lie a rounding
        // error outside the field's range.
        for (media, speed, beyond, chip, typed) in [
            (100, Speed::MAX, Action::Decrement, "2×", "4"),
            (10, Speed::MIN, Action::Increment, "1×", "3"),
        ] {
            let mut h = harness();
            let id = media_clip(&mut h, media, speed);
            let selected = clip_of(&mut h, id);
            for _ in 0..3 {
                h.step();
            }
            // A step beyond the limit stays at the limit.
            screen_reader_step(&mut h, "Fit to", beyond);
            let a = app(&mut h);
            a.finish_live_edit();
            assert_eq!(
                a.doc.editor.undo_label(),
                Some("Setup"),
                "selecting edits nothing"
            );
            assert_eq!(clip_of(&mut h, id), selected);
            // The chips, the typed speed and the other properties all work.
            h.get_by_label(chip).click();
            h.run();
            let chosen = Speed::parse(chip).unwrap();
            assert_eq!(clip_of(&mut h, id).speed, chosen, "{chip} at {speed:?}");
            type_into(&mut h, "Speed", typed);
            let typed_speed = Speed::parse(typed).unwrap();
            assert_eq!(clip_of(&mut h, id).speed, typed_speed, "typed at {speed:?}");
            let x = position_x_field(&h);
            click_at(&mut h, x);
            h.key_press_modifiers(Modifiers::COMMAND, Key::A);
            h.event(egui::Event::Text("50".into()));
            h.step();
            h.key_press(Key::Enter);
            h.run();
            assert_eq!(clip_of(&mut h, id).transform.position.value[0], 50.0);
            assert_eq!(
                undo_labels(&mut h),
                ["Change property", "Change speed", "Change speed"]
            );
        }
    }

    /// A clip of 60 s of media Ctrl+dragged to 35 s and a frame: a speed and a length
    /// with more digits than the fields show.
    fn retimed_clip(h: &mut TestHarness) -> ClipId {
        let id = media_clip(h, 1800, Speed::NORMAL);
        app(h)
            .doc
            .editor
            .apply("Ctrl+drag", |p| {
                p.timeline
                    .retime_edge(&[id], Edge::End, secs(35.0) + frames(1))
            })
            .unwrap();
        h.run();
        id
    }

    #[test]
    fn focusing_and_leaving_the_speed_fields_changes_nothing() {
        for label in ["Speed", "Fit to"] {
            for click_elsewhere in [false, true] {
                let mut h = harness();
                let id = retimed_clip(&mut h);
                let before = clip_of(&mut h, id);
                let field = h.get_by_role_and_label(Role::SpinButton, label).rect();
                click_at(&mut h, field.center());
                if click_elsewhere {
                    let text = h.get_by_label_contains("of media in").rect().center();
                    click_at(&mut h, text);
                } else {
                    h.key_press(Key::Enter);
                    h.run();
                }
                let after = clip_of(&mut h, id);
                assert_eq!(
                    (after.speed, after.duration),
                    (before.speed, before.duration),
                    "{label}, clicked elsewhere: {click_elsewhere}"
                );
                assert_eq!(undo_labels(&mut h), ["Ctrl+drag"], "{label}");
            }
        }
        // Custom… puts the focus into the speed field; Tab leaves it.
        let mut h = harness();
        let id = retimed_clip(&mut h);
        let before = clip_of(&mut h, id);
        custom_speed(app(&mut h), id);
        h.run();
        h.key_press(Key::Tab);
        h.run();
        assert_eq!(clip_of(&mut h, id).speed, before.speed);
        assert_eq!(undo_labels(&mut h), ["Ctrl+drag"]);
    }

    #[test]
    fn a_speed_typed_for_one_clip_stays_when_the_field_goes_to_another() {
        // Custom… of the other clip's speed badge, or another selection that leaves
        // the keyboard where it is. That needs a clip shown before: the first frame of
        // a new grid takes the keyboard focus away.
        for (custom, shown_before) in [(true, false), (true, true), (false, true)] {
            let case = format!("Custom…: {custom}, B shown before: {shown_before}");
            // Clip A from 0 to 6 s at 1×, clip B from 20 to 26 s at 2×; A is selected.
            let mut h = harness();
            let a = app(&mut h);
            let (clip_a, clip_b) = a
                .doc
                .editor
                .apply("Setup", |p| {
                    let clip = |start: Time| {
                        let source = ClipSource::Media {
                            media: MediaId(1),
                            video_stream: Some(0),
                            audio_stream: None,
                        };
                        Clip::new(start, secs(6.0), source, Time::ZERO, Some(secs(6.0)))
                    };
                    let a = p.timeline.insert_clip(0, clip(Time::ZERO))?;
                    let b = p.timeline.insert_clip(0, clip(secs(20.0)))?;
                    p.timeline
                        .set_speed(&[b], Speed::from_factor(2.0), Some(FrameRate::FPS_30))?;
                    Ok::<_, EditError>((a, b))
                })
                .unwrap();
            a.state.timeline.request_fit();
            if shown_before {
                a.state.selection = vec![clip_b];
                h.run();
            }
            app(&mut h).state.selection = vec![clip_a];
            h.run();
            // A screen reader types 4 into A's speed field.
            h.get_by_role_and_label(Role::SpinButton, "Speed").focus();
            h.run();
            h.event(egui::Event::Text("4".into()));
            h.run();
            assert_eq!(clip_of(&mut h, clip_a).speed, Speed::from_factor(4.0));
            if custom {
                h.get_by(|n| {
                    n.label()
                        .is_some_and(|l| l.contains("click to change") && l.contains("2×"))
                })
                .click_accesskit();
                h.run();
                h.get_by_role_and_label(Role::Button, "Custom…")
                    .click_accesskit();
                h.run();
            } else {
                app(&mut h).state.selection = vec![clip_b];
                h.run();
                h.get_by_role_and_label(Role::SpinButton, "Speed").focus();
                h.run();
            }
            assert_eq!(app(&mut h).state.selection, [clip_b], "{case}");
            let field_b = h.get_by_role_and_label(Role::SpinButton, "Speed");
            assert!(field_b.is_focused(), "{case}");
            assert_eq!(field_b.value().as_deref(), Some("2×"), "{case}");
            h.key_press_modifiers(Modifiers::COMMAND, Key::A);
            h.event(egui::Event::Text("3".into()));
            h.run();
            h.key_press(Key::Enter);
            h.run();
            assert_eq!(
                clip_of(&mut h, clip_a).speed,
                Speed::from_factor(4.0),
                "{case}"
            );
            assert_eq!(
                clip_of(&mut h, clip_b).speed,
                Speed::from_factor(3.0),
                "{case}"
            );
            assert_eq!(
                undo_labels(&mut h),
                ["Change speed", "Change speed"],
                "{case}"
            );
        }
    }

    /// A still of `length` held after a clip of 6 s (the still is selected).
    fn held_still(h: &mut TestHarness, length: Time) -> ClipId {
        let id = media_clip(h, 180, Speed::NORMAL);
        let a = app(h);
        let still = a
            .doc
            .editor
            .apply("Hold", |p| {
                p.timeline
                    .hold_frame(id, Edge::End, length, FrameRate::FPS_30)
            })
            .unwrap();
        a.state.selection = vec![still];
        h.run();
        still
    }

    #[test]
    fn focusing_and_leaving_the_freeze_length_changes_nothing() {
        for click_elsewhere in [false, true] {
            let mut h = harness();
            let still = held_still(&mut h, frames(61));
            let field = h
                .get_by_role_and_label(Role::SpinButton, "Duration")
                .rect()
                .center();
            click_at(&mut h, field);
            if click_elsewhere {
                let text = h
                    .get_by_label_contains("Shows the media at")
                    .rect()
                    .center();
                click_at(&mut h, text);
            } else {
                h.key_press(Key::Enter);
                h.run();
            }
            assert_eq!(clip_of(&mut h, still).duration, frames(61));
            assert_eq!(undo_labels(&mut h), ["Hold"]);
        }
    }

    #[test]
    fn typed_lengths_land_on_frames() {
        let mut h = harness();
        let id = media_clip(&mut h, 180, Speed::NORMAL);
        type_into(&mut h, "Fit to", "3.01");
        let fitted = clip_of(&mut h, id);
        assert_eq!(fitted.duration, frames(90));
        assert_eq!(fitted.speed, Speed::from_factor(2.0));

        let mut h = harness();
        let still = held_still(&mut h, frames(61));
        type_into(&mut h, "Duration", "2.51");
        assert_eq!(clip_of(&mut h, still).duration, frames(75));
        assert_eq!(app(&mut h).state.speed.freeze_length, frames(75));
    }

    /// A selected clip of about 6 s of video, in a project at `rate`.
    fn clip_at_rate(h: &mut TestHarness, rate: FrameRate) -> ClipId {
        app(h)
            .doc
            .editor
            .apply("Setup", |p| {
                p.settings.frame_rate = rate;
                Ok::<_, EditError>(())
            })
            .unwrap();
        crate::app::tests::media_clip(h, rate.snap_nearest(secs(6.0)), false)
    }

    /// Selects a still of `length` held after clip `id`.
    fn hold_at_rate(h: &mut TestHarness, id: ClipId, length: Time, rate: FrameRate) -> ClipId {
        let a = app(h);
        let still = a
            .doc
            .editor
            .apply("Hold", |p| {
                p.timeline.hold_frame(id, Edge::End, length, rate)
            })
            .unwrap();
        a.state.selection = vec![still];
        h.run();
        still
    }

    /// Sends a screen reader's Increment or Decrement to the number field `label`.
    fn screen_reader_step(h: &mut TestHarness, label: &str, action: Action) {
        use egui_kittest::kittest::NodeT;
        let (target_node, target_tree) = h
            .get_by_role_and_label(Role::SpinButton, label)
            .accesskit_node()
            .locate();
        h.event(egui::Event::AccessKitActionRequest(ActionRequest {
            action,
            target_node,
            target_tree,
            data: None,
        }));
        h.run();
    }

    #[test]
    fn screen_reader_steps_change_the_lengths_by_a_frame() {
        use egui_kittest::kittest::NodeT;
        let rates = [
            FrameRate::FPS_23_976,
            FrameRate::FPS_24,
            FrameRate::FPS_25,
            FrameRate::FPS_30,
            FrameRate::FPS_60,
        ];
        for rate in rates {
            let mut h = harness();
            let id = clip_at_rate(&mut h, rate);
            let n = rate.frame_at(clip_of(&mut h, id).duration);
            for (action, frames) in [
                (Action::Increment, n + 1),
                (Action::Decrement, n),
                (Action::Decrement, n - 1),
            ] {
                screen_reader_step(&mut h, "Fit to", action);
                assert_eq!(
                    clip_of(&mut h, id).duration,
                    rate.time_of_frame(frames),
                    "Fit to at {} fps, {action:?}",
                    rate.label()
                );
            }
            let still = hold_at_rate(&mut h, id, rate.time_of_frame(48), rate);
            for (action, frames) in [
                (Action::Increment, 49),
                (Action::Decrement, 48),
                (Action::Decrement, 47),
            ] {
                screen_reader_step(&mut h, "Duration", action);
                assert_eq!(
                    clip_of(&mut h, still).duration,
                    rate.time_of_frame(frames),
                    "Duration at {} fps, {action:?}",
                    rate.label()
                );
            }
            // Screen readers announce the step as a frame.
            let step = h
                .get_by_role_and_label(Role::SpinButton, "Duration")
                .accesskit_node()
                .numeric_value_step();
            assert_eq!(step, Some(rate.frame_duration().as_seconds()));
        }
    }

    #[test]
    fn arrow_keys_change_the_lengths_by_a_frame() {
        for rate in [FrameRate::FPS_24, FrameRate::FPS_30] {
            let mut h = harness();
            let id = clip_at_rate(&mut h, rate);
            let n = rate.frame_at(clip_of(&mut h, id).duration);
            let still = hold_at_rate(&mut h, id, rate.time_of_frame(48), rate);
            for (label, clip, n) in [("Duration", still, 48), ("Fit to", id, n)] {
                app(&mut h).state.selection = vec![clip];
                h.run();
                let field = h.get_by_role_and_label(Role::SpinButton, label).rect();
                click_at(&mut h, field.center());
                for (key, frames) in [
                    (Key::ArrowUp, n + 1),
                    (Key::ArrowUp, n + 2),
                    (Key::ArrowUp, n + 3),
                    (Key::ArrowDown, n + 2),
                ] {
                    h.key_press(key);
                    h.run();
                    let length = clip_of(&mut h, clip).duration;
                    let at = format!("{label} at {} fps, {key:?}", rate.label());
                    assert_eq!(length, rate.time_of_frame(frames), "{at}");
                    // The field shows the length the clip has now.
                    let shown = h.get_by_role_and_label(Role::SpinButton, label).value();
                    assert_eq!(shown, Some(seconds_text(length.as_seconds())), "{at}");
                }
                h.key_press(Key::Enter);
                h.run();
                assert_eq!(clip_of(&mut h, clip).duration, rate.time_of_frame(n + 2));
            }
            assert_eq!(
                undo_labels(&mut h),
                ["Change speed", "Freeze length", "Hold"]
            );
        }
    }

    /// Sends a screen reader's Set Value of `value` to the number field `label`.
    fn screen_reader_set(h: &mut TestHarness, label: &str, value: f64) {
        use egui::accesskit::ActionData;
        use egui_kittest::kittest::NodeT;
        let (target_node, target_tree) = h
            .get_by_role_and_label(Role::SpinButton, label)
            .accesskit_node()
            .locate();
        h.event(egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::SetValue,
            target_node,
            target_tree,
            data: Some(ActionData::NumericValue(value)),
        }));
        h.run();
    }

    #[test]
    fn screen_readers_set_lengths_within_the_fields_range() {
        use egui_kittest::kittest::NodeT;
        let mut h = harness();
        let id = clip_at_rate(&mut h, FrameRate::FPS_30);
        // Fit to: at most 10 times the 6 s of media.
        screen_reader_set(&mut h, "Fit to", 1000.0);
        assert_eq!(clip_of(&mut h, id).duration, secs(60.0));
        screen_reader_set(&mut h, "Fit to", -5.0);
        assert_eq!(clip_of(&mut h, id).duration, frames(18));
        // Duration of a still: at most an hour, at least a frame.
        let still = hold_at_rate(&mut h, id, secs(2.0), FrameRate::FPS_30);
        screen_reader_set(&mut h, "Duration", 100_000.0);
        assert_eq!(clip_of(&mut h, still).duration, secs(3600.0));
        let max = h
            .get_by_role_and_label(Role::SpinButton, "Duration")
            .accesskit_node()
            .max_numeric_value();
        assert_eq!(max, Some(3600.0), "the field announces its limit");
        screen_reader_set(&mut h, "Duration", -5.0);
        assert_eq!(clip_of(&mut h, still).duration, frames(1));
    }

    #[test]
    fn selecting_a_still_of_more_than_an_hour_keeps_its_length() {
        let mut h = harness();
        let still = held_still(&mut h, secs(7200.0));
        for _ in 0..3 {
            h.step();
        }
        assert_eq!(clip_of(&mut h, still).duration, secs(7200.0));
        assert_eq!(undo_labels(&mut h), ["Hold"]);
    }

    #[test]
    fn the_hard_to_follow_hint_counts_the_linked_microphone() {
        // A screen recording without system audio: the screen clip is silent, its
        // microphone plays in sync on the track above.
        let mut h = harness();
        let a = app(&mut h);
        let (screen, voice) = a
            .doc
            .editor
            .apply("Recording", |p| {
                let clip = |video: bool| {
                    let source = ClipSource::Media {
                        media: MediaId(1),
                        video_stream: video.then_some(0),
                        audio_stream: (!video).then_some(1),
                    };
                    Clip::new(
                        Time::ZERO,
                        frames(300),
                        source,
                        Time::ZERO,
                        Some(frames(300)),
                    )
                };
                let screen = p.timeline.insert_clip(0, clip(true))?;
                let voice = p.timeline.insert_clip(1, clip(false))?;
                Ok::<_, EditError>((screen, voice))
            })
            .unwrap();
        assert_eq!(a.project().timeline.linked_partners(&[screen]), [voice]);
        a.state.selection = vec![screen];
        h.run();
        h.get_by_label("8×").click();
        h.run();
        assert_eq!(clip_of(&mut h, voice).speed, Speed::from_factor(8.0));
        h.get_by_label_contains("Silence audio").click();
        h.run();
        assert_eq!(
            clip_of(&mut h, voice).audio.volume,
            Animatable::constant(0.0)
        );
        assert!(h.query_by_label_contains("Silence audio").is_none());
    }

    #[test]
    fn chip_labels_use_fractions() {
        let labels: Vec<String> = Speed::CHIPS.into_iter().map(chip_label).collect();
        assert_eq!(labels, ["¼×", "½×", "1×", "1½×", "2×", "4×", "8×"]);
        assert_eq!(chip_label(Speed::from_factor(0.75)), "0.75×");
    }

    #[test]
    fn semitones_have_a_sign_and_at_most_one_decimal() {
        assert_eq!(semitones(3.0), "+3");
        assert_eq!(semitones(-1.5), "-1.5");
        assert_eq!(semitones(0.04), "0");
        assert_eq!(semitones(-0.0), "0");
        assert_eq!(semitones(12.0), "+12");
        assert_eq!(semitones(2.25), "+2.3");
    }

    #[test]
    fn speech_is_hard_to_follow_below_half_and_above_four_times() {
        for (factor, hard) in [(0.25, true), (0.49, true), (0.5, false), (1.0, false)] {
            assert_eq!(
                is_hard_to_follow(Speed::from_factor(factor)),
                hard,
                "{factor}"
            );
        }
        for (factor, hard) in [(4.0, false), (4.01, true), (10.0, true)] {
            assert_eq!(
                is_hard_to_follow(Speed::from_factor(factor)),
                hard,
                "{factor}"
            );
        }
    }
}
