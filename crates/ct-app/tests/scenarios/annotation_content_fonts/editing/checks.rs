use super::*;
use egui::FontId;

pub(super) fn missing(h: &Harness<'static, Option<EditorApp>>) -> Vec<char> {
    h.ctx.fonts_mut(|fonts| {
        let font = FontId::proportional(14.0);
        "日本語"
            .chars()
            .filter(|ch| !fonts.has_glyph(&font, *ch))
            .collect()
    })
}

pub(super) fn changed(
    h: &mut Harness<'static, Option<EditorApp>>,
    before: &Project,
    id: ClipId,
    language: Language,
) -> Project {
    let mut expected = before.clone();
    let at = expected.timeline.find(id).unwrap();
    let ClipSource::Annotation(annotation) =
        &mut expected.timeline.tracks[at.track].clips[at.index].source
    else {
        panic!("generated annotation source");
    };
    annotation.text.as_mut().unwrap().text = ENTERED.into();
    assert!(
        app(h).root_project() == &expected,
        "only selected annotation text changes; IDs, locks, timing, styles and transforms remain exact"
    );
    assert_eq!(app(h).state.selection, vec![id]);
    assert_eq!(app(h).settings.effective_language(), language);
    assert_eq!(ct_i18n::language(), language);
    let name = ct_i18n::tr("prop-text");
    let field = h.get_by_role_and_label(Role::MultilineTextInput, &name);
    assert_eq!(field.value().as_deref(), Some(ENTERED));
    let area = field.rect();
    assert!(area.is_positive() && h.ctx.viewport_rect().contains_rect(area));
    assert!(
        painted(h, ENTERED, area),
        "the actual named textarea must paint the new second line"
    );
    let unavailable = missing(h);
    assert!(
        unavailable.is_empty(),
        "{} first annotation input must request installed Japanese glyphs: {unavailable:?}",
        language.code()
    );
    expected
}

pub(super) fn history(
    h: &mut Harness<'static, Option<EditorApp>>,
    action: Action,
    expected: &Project,
) {
    app(h).state.run(action);
    h.run_idle();
    assert!(
        app(h).root_project() == expected,
        "one gesture is one history step"
    );
}
