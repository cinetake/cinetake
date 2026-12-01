use super::*;

pub(super) const LANGUAGES: [(Language, &str); 3] = [
    (Language::English, "en"),
    (Language::German, "de"),
    (Language::Russian, "ru"),
];

pub(super) fn fresh_localized(language: Language) -> Ui {
    let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
    h.run_idle();
    h
}

pub(super) fn readable(h: &Ui, language: Language) {
    assert_eq!(ct_i18n::language(), language);
    let absent = missing(&h.ctx);
    assert!(
        absent.is_empty(),
        "{}: actual visible marker text needs installed glyphs: {absent:?}",
        language.code()
    );
}

pub(super) fn scale(h: &mut Ui, ppp: f32) {
    h.set_pixels_per_point(ppp);
    h.step();
    h.set_size(egui::vec2(1440.0, 900.0));
    settle(h);
}

pub(super) fn locked_root(h: &mut Ui, fixture: &Fixture) {
    app(h)
        .edit("Lock equal-numbered root clip", |project| {
            let place = project.timeline.find(fixture.clip).unwrap();
            project.timeline.tracks[place.track].locked = true;
            Ok(())
        })
        .unwrap();
    assert_eq!(fixture.nested.clip, Some(fixture.clip));
    assert_eq!(fixture.nested.id, fixture.markers[0]);
}

pub(super) fn expected_label(project: &Project, address: &MarkerAddress, text: &str) -> Project {
    let mut expected = project.clone();
    let timeline = expected.timeline.at_path_mut(&address.path).unwrap();
    let place = timeline.find(address.clip.unwrap()).unwrap();
    timeline.tracks[place.track].clips[place.index]
        .markers
        .iter_mut()
        .find(|marker| marker.id == address.id)
        .unwrap()
        .label = text.to_owned();
    expected.timeline.validate().unwrap();
    expected
}

pub(super) fn one_undo_redo(h: &mut Ui, before: &Project, after: &Project, undo: Option<u64>) {
    app(h).finish_live_edit();
    let edited = app(h).doc.editor.undo_id();
    assert_ne!(edited, undo);
    app(h).state.run(Action::Undo);
    h.run_idle();
    assert!(
        app(h).root_project() == before,
        "one Undo restores full source model"
    );
    assert_eq!(app(h).doc.editor.undo_id(), undo);
    assert_eq!(app(h).doc.editor.redo_id(), edited);
    app(h).state.run(Action::Redo);
    h.run_idle();
    assert!(
        app(h).root_project() == after,
        "one Redo restores only the intended local label"
    );
    assert_eq!(app(h).doc.editor.undo_id(), edited);
}
