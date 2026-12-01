use super::*;
use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};

#[test]
fn caption_slide_in_widget_changes_only_its_channel_and_roundtrips_with_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (mut before, id) = project();
    before.timeline.captions.cue_mut(id).unwrap().typewriter =
        Some(CaptionTypewriter::preset(ms(2000)));
    let mut h = Harness::builder()
        .with_size(egui::vec2(660.0, 520.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        crate::app::tests::settings(),
                        None,
                        None,
                    );
                    app.doc = Document::new(before.clone(), None);
                    captions::select(&mut app, Some(id));
                    app
                });
                let cue = app.project().timeline.captions.cue(id).unwrap().clone();
                captions::animation::show_typewriter(ui, app, &cue);
            },
            None,
        );
    h.run_steps(3);
    let label = ct_i18n::tr("cap-slide-in");
    h.get_by_role_and_label(Role::CheckBox, &label).click();
    h.run_steps(3);
    let mut expected = before.clone();
    expected.timeline.captions.cue_mut(id).unwrap().slide_in =
        Some(CaptionSlideIn::preset(ms(2000)));
    let app = h.state_mut().as_mut().unwrap();
    assert_eq!(app.root_project(), &expected);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    let json = app.root_project().to_json(None).unwrap();
    assert_eq!(Project::from_json(&json, None).unwrap(), expected);
    assert_eq!(
        app.project()
            .timeline
            .captions
            .export(CaptionFormat::WebVtt),
        ORIGINAL
    );
    assert!(command("caption.slide_in.clear").enabled(app));
    assert!(!command("caption.slide_in.enable").enabled(app));
}
