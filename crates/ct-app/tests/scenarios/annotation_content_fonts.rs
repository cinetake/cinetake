//! Initial generated annotation-content glyph regressions in fresh English contexts.
use super::*;
use ct_model::{Annotation, Time};
use egui::{Rect, accesskit::Role};

#[path = "annotation_content_fonts/checks.rs"]
mod checks;
use checks::{Snapshot, glyphs, host_fonts, painted};

pub fn editor() {
    host_fonts();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let text = "ASCII annotation heading\n日本語";
    let id = app(&mut h)
        .add_annotation(Annotation::text(text), None, Time::from_seconds(100.0))
        .unwrap();
    app(&mut h).settings.show_tools = false;
    app(&mut h).settings.show_properties = true;
    app(&mut h).state.selection = vec![id];
    app(&mut h).state.playhead = Time::ZERO;
    app(&mut h).state.timeline.pixels_per_second = 120.0;
    app(&mut h).state.timeline.scroll_seconds = 0.0;
    let before = Snapshot::of(app(&mut h));
    h.run_idle();
    assert_eq!(h.query_all_by_role(Role::MultilineTextInput).count(), 1);
    // The existing editor is unnamed on the old code. A role lookup allows the
    // intended font assertion to run, independently of the later naming repair.
    h.get_by_role(Role::MultilineTextInput).scroll_to_me();
    h.run_idle();
    h.step();
    h.run_idle();
    let field = h.get_by_role(Role::MultilineTextInput);
    assert_eq!(field.value().as_deref(), Some(text));
    let area = field.rect();
    assert!(area.is_positive() && h.ctx.viewport_rect().contains_rect(area));
    assert!(
        painted(&h, text, area),
        "the actual annotation textarea must paint its content"
    );
    before.check(app(&mut h));
    glyphs(&h, "visible annotation editor second line");
}

pub fn timeline() {
    host_fonts();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    app(&mut h)
        .add_annotation(Annotation::text("日本語"), None, Time::from_seconds(1.0))
        .unwrap();
    app(&mut h).settings.show_tools = false;
    app(&mut h).settings.show_properties = false;
    app(&mut h).state.selection.clear();
    app(&mut h).state.playhead = Time::ZERO;
    app(&mut h).state.timeline.pixels_per_second = 120.0;
    app(&mut h).state.timeline.scroll_seconds = 0.0;
    let before = Snapshot::of(app(&mut h));
    h.run_idle();
    h.step();
    h.run_idle();
    let label = ct_i18n::tr_args("timeline-clip-name", &[("name", "日本語".into())]);
    let node = h.get_by_role_and_label(Role::Button, &label);
    let area = node.rect();
    assert!(area.is_positive() && h.ctx.viewport_rect().contains_rect(area));
    assert!(h.query_by_role(Role::MultilineTextInput).is_none());
    assert!(
        painted(&h, "日本語", area),
        "the timeline must paint the annotation label, not merely expose its accessible name"
    );
    before.check(app(&mut h));
    glyphs(&h, "visible unselected annotation timeline label");
}

#[path = "annotation_content_fonts/names.rs"]
mod names;

pub fn accessible_name() {
    names::run();
}

#[path = "annotation_content_fonts/editing.rs"]
mod editing;

pub fn first_typing() {
    editing::run(false);
}

pub fn first_paste() {
    editing::run(true);
}

#[path = "annotation_content_fonts/visibility.rs"]
pub(super) mod visibility;
