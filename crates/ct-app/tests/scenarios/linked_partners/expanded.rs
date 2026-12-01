//! Independent, model-only relationship controls. No native playback or media.
use super::*;
use egui::accesskit::Role;

mod history;
mod ownership;

type Ui = Harness<'static, Option<EditorApp>>;

fn install(project: Project) -> Ui {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    app(&mut h).doc = ct_app::document::Document::new(project, None);
    app(&mut h).state.selection.clear();
    app(&mut h).state.playhead = Time::ZERO;
    h.run_idle();
    let panel =
        egui::containers::panel::PanelState::load(&h.ctx, egui::Id::new("timeline")).unwrap();
    let splitter = egui::pos2(panel.outer_rect.center().x, panel.outer_rect.top() + 1.0);
    drag_between(&mut h, splitter, splitter - egui::vec2(0.0, 150.0));
    zoom(&mut h, 120.0);
    h
}

fn zoom(h: &mut Ui, pixels_per_second: f32) {
    app(h).state.timeline.pixels_per_second = pixels_per_second;
    app(h).state.timeline.scroll_seconds = 0.0;
    app(h).state.timeline.snapping = false;
    h.hover_at(egui::pos2(10.0, 10.0));
    h.run_idle();
}

fn click_clip(h: &mut Ui, track: usize) {
    let point = app(h)
        .state
        .timeline
        .screen_pos(Time::from_seconds(2.5), track, 4);
    h.hover_at(point);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    h.hover_at(egui::pos2(10.0, 10.0));
    h.run_idle();
}

fn description(h: &Ui, name: &str, selected: bool, key: Option<&str>) {
    let label = clip_label(name);
    let node = h.get_by_role_and_label(Role::Button, &label);
    let raw = node.accesskit_node();
    assert_eq!(
        raw.toggled(),
        Some(if selected {
            egui::accesskit::Toggled::True
        } else {
            egui::accesskit::Toggled::False
        }),
        "actual selection for {name}"
    );
    let description = raw.description();
    if let Some(key) = key {
        let description =
            description.expect("relationship must remain accessible without the glyph");
        assert!(
            description.starts_with(&ct_i18n::tr(key)),
            "{name}: {description}"
        );
        assert!(description.contains(&ct_i18n::tr("timeline-linked-scope")));
        if key == "timeline-linked-locked" {
            assert!(description.contains(&ct_i18n::tr("timeline-linked-locked-hint")));
        }
    } else {
        assert_eq!(
            description, None,
            "unrelated clip {name} must not retain a description"
        );
    }
}

fn clip_label(name: &str) -> String {
    ct_i18n::tr_args("timeline-clip-name", &[("name", name.into())])
}

fn indications(h: &mut Ui, ids: &[ClipId; 4], partners: &[usize]) {
    let before_model = app(h).root_project().clone();
    let before_history = {
        let a = app(h);
        (
            a.doc.editor.revision(),
            a.doc.editor.undo_id(),
            a.doc.editor.redo_id(),
            a.doc.is_dirty(),
        )
    };
    app(h).state.selection.clear();
    h.run_idle();
    let rects = std::array::from_fn::<_, 4, _>(|track| clip_rect(h, track));
    let before = h.render().unwrap();
    click_clip(h, 0);
    assert_eq!(app(h).state.selection, [ids[0]]);
    let after = h.render().unwrap();
    assert!(changed_outline(&before, &after, rects[0]) > 20);
    for (track, rect) in rects.iter().enumerate().skip(1) {
        let changed = changed_outline(&before, &after, *rect);
        if partners.contains(&track) {
            assert!(
                changed > 20,
                "literal partner track {track} lacks an outline"
            );
        } else {
            assert_eq!(changed, 0, "unrelated/excluded track {track} was outlined");
        }
    }
    assert_eq!(app(h).root_project(), &before_model);
    let a = app(h);
    assert_eq!(
        (
            a.doc.editor.revision(),
            a.doc.editor.undo_id(),
            a.doc.editor.redo_id(),
            a.doc.is_dirty()
        ),
        before_history
    );
}

pub fn locks() {
    let (mut project, ids) = fixture();
    project.timeline.link_clips(&[ids[1], ids[3]]).unwrap();
    project.timeline.tracks[2].locked = true;
    project.timeline.tracks[3].locked = true;
    project.timeline.validate().unwrap();
    // A -> unlocked recording B -> explicit locked D; locked recording C is
    // excluded even though its saved sync id and clock match A and B.
    assert_eq!(
        project.timeline.edit_group_ids(&[ids[0]]),
        [ids[0], ids[1], ids[3]]
    );
    assert_eq!(project.timeline.edit_group_ids(&[ids[2]]), [ids[2]]);
    let mut h = install(project);
    indications(&mut h, &ids, &[1, 3]);
    description(&h, "Anchor", true, Some("timeline-linked-clip"));
    description(&h, "Companion A", false, Some("timeline-linked-partner"));
    description(&h, "Companion B", false, None);
    description(
        &h,
        "Independent copy",
        false,
        Some("timeline-linked-locked"),
    );
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    assert!(!ct_app::ui::clip_links::can_link(app(&mut h)));
    // Relationship indication does not authorize an edit through a locked link.
    let from = clip_rect(&mut h, 0).center();
    drag_between(&mut h, from, from + egui::vec2(60.0, 0.0));
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    app(&mut h).edit("Unlock generated track", |project| {
        project.timeline.tracks[2].locked = false;
        Ok::<_, ct_model::timeline::EditError>(())
    });
    h.run_idle();
    indications(&mut h, &ids, &[1, 2, 3]);
    description(&h, "Companion B", false, Some("timeline-linked-partner"));
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    indications(&mut h, &ids, &[1, 3]);
    description(&h, "Companion B", false, None);
}

pub fn ownership() {
    ownership::flow();
}
pub fn history() {
    history::flow();
}

pub fn narrow() {
    let (project, ids) = fixture();
    let mut h = install(project);
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        for ppp in [1.0, 1.25, 1.5, 2.0] {
            h.set_pixels_per_point(ppp);
            h.step();
            h.set_size(egui::vec2(1440.0, 900.0));
            h.run_idle();
            // Twelve logical pixels: the existing clip remains clickable even
            // where trim hit areas overlap; its full glyph/name need not fit.
            zoom(&mut h, 4.0);
            app(&mut h).state.selection.clear();
            h.run_idle();
            click_clip(&mut h, 0);
            assert_eq!(app(&mut h).state.selection, [ids[0]]);
            description(&h, "Anchor", true, Some("timeline-linked-clip"));
            description(&h, "Companion A", false, Some("timeline-linked-partner"));
            description(&h, "Companion B", false, Some("timeline-linked-partner"));
            description(&h, "Independent copy", false, None);
            let body = h
                .get_by_role_and_label(Role::Button, &clip_label("Anchor"))
                .rect();
            assert!((body.width() - 12.0).abs() < 0.1, "DPI {ppp}: {body:?}");
        }
        screenshot(&mut h, &format!("phase13-linked-partners-narrow-{suffix}"));
        h.set_pixels_per_point(1.0);
        h.step();
        h.set_size(egui::vec2(1440.0, 900.0));
        zoom(&mut h, 120.0);
        screenshot(&mut h, &format!("phase13-linked-partners-wide-{suffix}"));
        let point = h
            .get_by_role_and_label(Role::Button, &clip_label("Companion A"))
            .rect()
            .center();
        h.hover_at(point);
        for _ in 0..5 {
            h.step();
        }
        screenshot(
            &mut h,
            &format!("phase13-linked-partners-description-{suffix}"),
        );
    }
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}
