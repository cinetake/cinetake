//! The real inspector offers the radial and line spectrum styles next to the band
//! choice; a style choice is one Undo step. EN/DE/RU screenshots for review.
use super::*;
use ct_app::ui::annotations::{Category, commands::Command, presets};
use ct_model::annotation::SpectrumStyle;
use ct_model::{ClipId, ClipSource, Time};
use egui::accesskit::Role;

fn style(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId) -> SpectrumStyle {
    match &app(h).project().timeline.clip(id).unwrap().source {
        ClipSource::Annotation(annotation) => annotation.spectrum_style,
        _ => panic!("spectrum"),
    }
}

/// Opens the combo box labelled `combo` and picks `option` in its popup.
fn choose(h: &mut Harness<'static, Option<EditorApp>>, combo: &str, option: &str) {
    h.get_by_role_and_label(Role::ComboBox, combo)
        .scroll_to_me();
    h.run_idle();
    let below = h.get_by_role_and_label(Role::ComboBox, combo).rect();
    h.get_by_role_and_label(Role::ComboBox, combo).click();
    h.run_steps(3);
    h.get_all_by_role_and_label(Role::Button, option)
        .min_by(|a, b| {
            let distance = |node: &egui_kittest::Node<'_>| {
                node.rect().left_top().distance(below.left_bottom())
            };
            distance(a).total_cmp(&distance(b))
        })
        .expect("option in the popup")
        .click();
    h.run_idle();
}

pub fn flow() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let ctx = h.ctx.clone();
    Command::Open(Category::Visualizers).execute(app(&mut h));
    let radial = presets(Category::Visualizers)[3].clone();
    let id = app(&mut h)
        .add_annotation(radial, Some(0), Time::ZERO)
        .unwrap();
    app(&mut h).state.selection = vec![id];
    h.run_idle();
    assert_eq!(style(&mut h, id), SpectrumStyle::RADIAL);
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        let label = ct_i18n::tr("audio-spectrum-inner-radius");
        h.get_by_role_and_label(Role::ComboBox, &label)
            .scroll_to_me();
        h.run_idle();
        screenshot(&mut h, &format!("spectrum-styles-radial-{suffix}"));
    }
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    choose(&mut h, "Spectrum style", "Line");
    assert_eq!(style(&mut h, id), SpectrumStyle::LINE);
    let changed = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before, "one Undo step");
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &changed);
    h.get_by_label("Fill below line").scroll_to_me();
    h.run_idle();
    screenshot(&mut h, "spectrum-styles-line-en");
}
