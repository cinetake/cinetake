//! Independent Fade, Typewriter, Slide In and entrance motion controls for caption
//! cues.

use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use ct_model::captions::Caption;
use egui::{ComboBox, Label, RichText, Ui};

use super::commands::Command;
use crate::app::EditorApp;
use crate::ui::widgets::accessible_name;

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp, cue: &Caption) {
    let before = cue.fade.is_some();
    let mut enabled = before;
    let toggle = if before {
        Command::ClearFade
    } else {
        Command::EnableFade
    };
    ui.horizontal(|ui| {
        if !toggle.enabled_for(app, cue.id) {
            ui.disable();
        }
        ui.label(tr("cap-animation"));
        let response = ComboBox::from_id_salt(("caption_animation", cue.id.0))
            .selected_text(tr(if enabled {
                "cap-animation-fade"
            } else {
                "cap-animation-none"
            }))
            .show_choices(ui, |ui| {
                ui.selectable_value(&mut enabled, false, tr("cap-animation-none"));
                ui.selectable_value(&mut enabled, true, tr("cap-animation-fade"));
            });
        accessible_name(&response.response, &tr("cap-animation"));
    });
    if enabled != before {
        toggle.execute_for(app, cue.id);
    }
    if enabled {
        ui.add(
            Label::new(
                RichText::new(tr("cap-animation-static-output"))
                    .small()
                    .weak(),
            )
            .wrap(),
        );
    }
    if enabled {
        super::fade_durations::show(ui, app, cue.id);
    }
    ui.separator();
}

/// Keep the original text/timing editors above the additional reveal controls.
pub(super) fn show_typewriter(ui: &mut Ui, app: &mut EditorApp, cue: &Caption) {
    // Independent visual text reveal: Fade remains its own unchanged channel.
    let reveal = super::commands::typewriter::checkbox(ui, app, cue);
    if reveal {
        super::typewriter_duration::show(ui, app, cue.id);
    }
    ui.add(Label::new(RichText::new(tr("cap-typewriter-help")).small().weak()).wrap());
    let slide_in = super::commands::typewriter::slide_in_checkbox(ui, app, cue);
    super::motion::show(ui, app, cue);
    let (has_fade, has_motion) = app
        .project()
        .timeline
        .captions
        .cue(cue.id)
        .map_or((false, false), |cue| {
            (cue.fade.is_some(), cue.motion.is_some())
        });
    if (reveal || slide_in || has_motion) && !has_fade {
        ui.add(
            Label::new(
                RichText::new(tr("cap-animation-static-output"))
                    .small()
                    .weak(),
            )
            .wrap(),
        );
    }
}
