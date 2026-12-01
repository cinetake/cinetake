//! Actual searched palette buttons, independently of the captions drawer.
use super::*;
use ct_app::ui::{captions, tools::Tool};
use ct_i18n::tr;
use ct_model::{
    Time,
    captions::{CaptionFade, CaptionId},
};
use egui::accesskit::Role;

fn setup(language: Language, with_fade: bool) -> (Harness<'static, Option<EditorApp>>, CaptionId) {
    let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
    h.run_idle();
    let a = app(&mut h);
    let id = a
        .edit("Generated cue", |p| {
            let id = p.timeline.captions.add(
                Time::from_millis(1000),
                Time::from_millis(3000),
                "Generated cue".into(),
            );
            if with_fade {
                p.timeline.captions.cue_mut(id).unwrap().fade =
                    Some(CaptionFade::preset(Time::from_millis(2000)));
            }
            Ok(id)
        })
        .unwrap();
    captions::select(a, Some(id));
    a.state.active_tool = Tool::Media;
    a.settings.show_tools = false;
    a.settings.show_properties = false;
    a.state.playhead = Time::from_millis(1250);
    h.run_idle();
    (h, id)
}

fn choose(h: &mut Harness<'static, Option<EditorApp>>, label: &str) {
    // A background button must never masquerade as the missing search result.
    assert!(h.query_by_role_and_label(Role::Button, label).is_none());
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    h.event(egui::Event::Text(label.to_owned()));
    h.run_idle();
    assert_eq!(app(h).state.palette.as_ref().unwrap().query, label);
    super::palette_canvas_media::palette_row(h, label).scroll_to_me();
    h.run_idle();
    super::palette_canvas_media::palette_row(h, label).click();
    h.run_idle();
    assert!(app(h).state.palette.is_none());
}

fn preset_label(preset: &str) -> String {
    ct_i18n::tr!(
        "palette-named-command",
        category = tr("tool-captions"),
        name = format!("{} · {}", tr("cap-animation"), tr(preset))
    )
}

#[test]
fn searched_presets_edit_the_selected_cue_and_undo_once() {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    for language in [Language::English, Language::German, Language::Russian] {
        let (mut h, id) = setup(language, false);
        let before = app(&mut h).root_project().clone();
        let history = app(&mut h).doc.editor.undo_id();
        let mut expected = before.clone();
        expected.timeline.captions.cue_mut(id).unwrap().fade =
            Some(CaptionFade::preset(Time::from_millis(2000)));
        choose(&mut h, &preset_label("cap-animation-fade"));
        assert_eq!(app(&mut h).root_project(), &expected);
        let enabled_history = app(&mut h).doc.editor.undo_id();
        choose(&mut h, &preset_label("cap-animation-none"));
        assert_eq!(app(&mut h).root_project(), &before);
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &expected);
        assert_eq!(app(&mut h).doc.editor.undo_id(), enabled_history);
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    }
    ct_i18n::set_language(Language::English);
}

#[test]
fn searched_duration_editor_reveals_draft_and_cancel_without_undo() {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    for language in [Language::English, Language::German, Language::Russian] {
        let (mut h, id) = setup(language, true);
        let a = app(&mut h);
        let before = a.root_project().clone();
        let revision = a.doc.editor.revision();
        let history = a.doc.editor.undo_id();
        choose(&mut h, &tr("cap-fade-durations-edit"));
        let a = app(&mut h);
        assert_eq!(a.state.active_tool, Tool::Captions);
        assert!(a.settings.show_tools && a.state.caption_fade.is_some());
        assert_eq!(a.state.timeline.captions.selected, Some(id));
        assert_eq!(a.state.playhead, Time::from_millis(1250));
        screenshot(
            &mut h,
            &format!("phase13-caption-palette-draft-{}", language.code()),
        );
        for key in ["cap-fade-duration-entry", "cap-fade-duration-exit"] {
            h.get_by_role_and_label(Role::SpinButton, &tr(key))
                .scroll_to_me();
            h.run_idle();
        }
        let cancel = tr("cap-fade-durations-cancel");
        h.get_by_role_and_label(Role::Button, &cancel)
            .scroll_to_me();
        h.run_idle();
        h.get_by_role_and_label(Role::Button, &cancel).click();
        h.run_idle();
        let a = app(&mut h);
        assert!(a.state.caption_fade.is_none());
        assert_eq!(a.root_project(), &before);
        assert_eq!(a.doc.editor.revision(), revision);
        assert_eq!(a.doc.editor.undo_id(), history);
    }
    ct_i18n::set_language(Language::English);
}

#[path = "caption_fade_palette/reveal.rs"]
mod reveal;
