//! Entrance motion of the selected cue (Pop, Grow, Bounce, Rise): style, duration
//! and an optional matching exit. Each change is one Undo step; a drag of the
//! duration is one step too. Locked scopes keep the motion read-only. Style and
//! exit edits keep the entrance phase that split, trim and retime preserved.

use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use ct_model::captions::{Caption, CaptionId, CaptionMotion, CaptionMotionStyle};
use ct_model::{EditError, Time};
use egui::{Checkbox, ComboBox, DragValue, Label, RichText, Ui};

use super::commands::Command;
use crate::actions::Action;
use crate::app::EditorApp;
use crate::ui::widgets::accessible_name;

/// The cue's length, when it is positive.
fn cue_duration(cue: &Caption) -> Option<Time> {
    cue.end
        .ticks()
        .checked_sub(cue.start.ticks())
        .filter(|ticks| *ticks > 0)
        .map(Time)
}

/// Whether the selected cue's motion may change now, like its other animation
/// controls: not in a locked scope, during a drag, capture or narration placement.
fn available(app: &EditorApp, id: CaptionId) -> bool {
    !app.is_focused_scope_locked()
        && !app.is_recorder_open()
        && !app.is_placing_narration()
        && !app.is_placing_recording()
        && app.state.pending.is_none()
        && app.is_enabled(Action::AddMarker)
        && app.state.timeline.captions.selected == Some(id)
}

/// Whether choosing `style` (`None`: no motion) would change the selected cue.
pub(super) fn enabled_for(
    app: &EditorApp,
    id: CaptionId,
    style: Option<CaptionMotionStyle>,
) -> bool {
    available(app, id)
        && !app.is_dragging_edit()
        && app.project().timeline.captions.cue(id).is_some_and(|cue| {
            cue.motion.as_ref().map(|motion| motion.style) != style
                && (style.is_none() || cue_duration(cue).is_some())
        })
}

/// Sets the entrance style. Changing between styles keeps the curve (its
/// duration, exit and any trimmed phase); a new motion starts with the style's
/// default entrance.
pub(super) fn set_style(
    app: &mut EditorApp,
    id: CaptionId,
    style: Option<CaptionMotionStyle>,
    label: &str,
) -> bool {
    if !enabled_for(app, id, style) {
        return false;
    }
    app.edit(label, |project| {
        let cue = project
            .timeline
            .captions
            .cue_mut(id)
            .ok_or(EditError::NotFound)?;
        let duration = cue_duration(cue).ok_or(EditError::InvalidTime)?;
        let next = style.map(|style| match &cue.motion {
            Some(motion) => motion.with_style(style),
            None => CaptionMotion::preset(style, duration),
        });
        if next == cue.motion {
            return Err(EditError::Nothing);
        }
        // Only the motion channel changes: text, timing, Fade, Typewriter and
        // Slide In stay as they are.
        cue.motion = next;
        Ok(())
    })
    .is_some()
}

/// Sets the entrance (and exit) duration as a live edit, so that the whole drag is
/// one Undo step. An explicit duration authors a fresh canonical entrance from the
/// cue's start, like applying Fade durations; the panel says so when the current
/// curve still keeps the phase of a split, trim or retime.
pub(super) fn set_duration(app: &mut EditorApp, id: CaptionId, duration: Time) {
    if !available(app, id) {
        return;
    }
    app.edit_project_live(&tr("cap-motion-duration"), |project| {
        let cue = project
            .timeline
            .captions
            .cue_mut(id)
            .ok_or(EditError::NotFound)?;
        let length = cue_duration(cue).ok_or(EditError::InvalidTime)?;
        let motion = cue.motion.as_ref().ok_or(EditError::Nothing)?;
        // The field writes its shown value back when it loses focus. The shown
        // duration is not a request to restart a kept curve.
        if duration == motion.duration() {
            return Err(EditError::Nothing);
        }
        let next = CaptionMotion::new(motion.style, length, duration, motion.has_exit(length));
        if &next == motion {
            return Err(EditError::Nothing);
        }
        cue.motion = Some(next);
        Ok(())
    });
}

/// The selected cue's motion with the matching exit set to `exit`, when that is a
/// change that fits the cue. Only the exit edge changes; the entrance keeps its
/// keys and any phase a split, trim or retime kept.
fn exit_change(cue: &Caption, exit: bool) -> Option<CaptionMotion> {
    let motion = cue.motion.as_ref()?;
    let next = motion.with_exit(cue_duration(cue)?, exit)?;
    (&next != motion).then_some(next)
}

/// Whether the exit can be set to `exit` now (also: whether it fits the cue).
fn exit_enabled(app: &EditorApp, id: CaptionId, exit: bool) -> bool {
    available(app, id)
        && !app.is_dragging_edit()
        && app
            .project()
            .timeline
            .captions
            .cue(id)
            .is_some_and(|cue| exit_change(cue, exit).is_some())
}

/// Adds or removes the matching exit as one Undo step.
pub(super) fn set_exit(app: &mut EditorApp, id: CaptionId, exit: bool) -> bool {
    if !exit_enabled(app, id, exit) {
        return false;
    }
    app.edit(&tr("cap-motion-exit"), |project| {
        let cue = project
            .timeline
            .captions
            .cue_mut(id)
            .ok_or(EditError::NotFound)?;
        let next = exit_change(cue, exit).ok_or(EditError::Nothing)?;
        cue.motion = Some(next);
        Ok(())
    })
    .is_some()
}

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp, cue: &Caption) {
    let current = cue.motion.as_ref().map(|motion| motion.style);
    let mut chosen = current;
    let name = |style: Option<CaptionMotionStyle>| {
        tr(style.map_or("cap-animation-none", CaptionMotionStyle::label))
    };
    ui.horizontal(|ui| {
        if !available(app, cue.id) {
            ui.disable();
        }
        ui.label(tr("cap-motion"));
        let response = ComboBox::from_id_salt(("caption_motion", cue.id.0))
            .selected_text(name(current))
            .show_choices(ui, |ui| {
                ui.selectable_value(&mut chosen, None, name(None));
                for style in CaptionMotionStyle::ALL {
                    ui.selectable_value(&mut chosen, Some(style), name(Some(style)));
                }
            });
        accessible_name(&response.response, &tr("cap-motion"));
    });
    if chosen != current {
        let command = chosen.map_or(Command::ClearMotion, Command::SetMotion);
        set_style(app, cue.id, chosen, &command.label());
    }
    let Some((motion, length, exit_fits)) =
        app.project().timeline.captions.cue(cue.id).and_then(|cue| {
            let motion = cue.motion.clone()?;
            let length = cue_duration(cue);
            let exit = length.is_some_and(|length| motion.has_exit(length));
            Some((motion, length, exit_change(cue, !exit).is_some()))
        })
    else {
        return;
    };
    // A curve that is not the canonical one of this cue keeps an earlier edit's
    // phase; a duration change replaces it (see `set_duration`).
    if length.is_some_and(|length| motion.progress.durations(length).is_none()) {
        ui.add(Label::new(RichText::new(tr("cap-motion-custom")).small().weak()).wrap());
    }
    ui.horizontal(|ui| {
        if !available(app, cue.id) {
            ui.disable();
        }
        ui.label(tr("cap-motion-duration"));
        let shown = motion.duration().as_seconds();
        let mut seconds = shown;
        let response = ui.add(
            DragValue::new(&mut seconds)
                .speed(0.01)
                .range(
                    CaptionMotion::MIN_DURATION.as_seconds()
                        ..=CaptionMotion::MAX_DURATION.as_seconds(),
                )
                .min_decimals(2)
                .max_decimals(3),
        );
        accessible_name(&response, &tr("cap-motion-duration"));
        // The field writes its rounded text back when it loses focus (Enter, Tab,
        // a click elsewhere). Within the shown precision that is no request to
        // restart a kept curve or to round an odd entrance.
        if response.changed() && seconds.is_finite() && (seconds - shown).abs() > 0.0005 {
            set_duration(app, cue.id, Time::from_seconds(seconds));
        }
        let mut exit = length.is_some_and(|length| motion.has_exit(length));
        let mut response = ui.add_enabled(
            exit_enabled(app, cue.id, !exit),
            Checkbox::new(&mut exit, tr("cap-motion-exit")),
        );
        if !exit_fits {
            // The cue ends before its entrance settles: an exit would cut into it.
            response = response.on_disabled_hover_text(tr("cap-motion-exit-no-room"));
        }
        if response.changed() {
            set_exit(app, cue.id, exit);
        }
    });
}

#[cfg(test)]
mod tests;
