//! Actual groups::show(), with only the target button's padding inside the clip.
use super::*;
use ct_model::{Group, Timeline};
use egui::{Rect, accesskit::Role, epaint::Shape};
use egui_kittest::{Harness, kittest::Queryable as _};

const ASCII: &str = "Generated group name";
const CJK: &str = "\u{65e5}\u{672c}\u{8a9e}";
struct State {
    app: Option<EditorApp>,
    breadcrumb: bool,
    clip: Option<Rect>,
}
type H = Harness<'static, State>;

fn make_app(ctx: &egui::Context, breadcrumb: bool) -> EditorApp {
    let mut app = EditorApp::new_without_playback(
        ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Default::default()
        },
        None,
        None,
    );
    let duration = Time::from_millis(4000);
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                duration,
                ClipSource::Color([30, 80, 130, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(1);
    let mut wrapper = Clip::new(
        Time::ZERO,
        duration,
        ClipSource::Group(Box::new(Group::new(child))),
        Time::ZERO,
        Some(duration),
    );
    wrapper.name = Some(ASCII.into());
    let id = project.timeline.insert_clip(0, wrapper).unwrap();
    project.timeline.validate().unwrap();
    app.doc = Document::new(project, None);
    app.state.groups.tabs = vec![vec![id]];
    if breadcrumb {
        assert!(app.doc.editor.focus(vec![id]));
        app.state.groups.active = vec![id];
    }
    app
}

fn app(h: &mut H) -> &mut EditorApp {
    h.state_mut().app.as_mut().unwrap()
}
fn label(breadcrumb: bool, name: &str) -> String {
    if breadcrumb {
        name.to_owned()
    } else {
        ct_i18n::tr!("group-tab", name = name)
    }
}

fn text_rect(shape: &Shape, text: &str, within: Rect, layout: bool) -> Option<Rect> {
    match shape {
        Shape::Text(t) if t.galley.job.text == text => {
            let rect = if layout {
                // Button atom visibility uses its laid-out box, not glyph ink
                // side bearings. The padding fixture must use that same boundary.
                t.galley.rect.translate(t.pos.to_vec2())
            } else {
                shape.visual_bounding_rect()
            };
            rect.intersects(within).then_some(rect)
        }
        Shape::Vec(shapes) => shapes
            .iter()
            .find_map(|s| text_rect(s, text, within, layout)),
        _ => None,
    }
}
fn painted(h: &H, text: &str) -> bool {
    h.output().shapes.iter().any(|s| {
        text_rect(&s.shape, text, s.clip_rect, false)
            .is_some_and(|r| r.intersect(s.clip_rect).is_positive())
    })
}

fn run(breadcrumb: bool) {
    let mut h = Harness::builder()
        .with_size(egui::vec2(800.0, 200.0))
        .build_ui_state(
            |ui, state: &mut State| {
                if state.app.is_none() {
                    state.app = Some(make_app(ui.ctx(), state.breadcrumb));
                }
                if let Some(clip) = state.clip {
                    ui.set_clip_rect(ui.clip_rect().intersect(clip));
                }
                show(ui, state.app.as_mut().unwrap());
            },
            State {
                app: None,
                breadcrumb,
                clip: None,
            },
        );
    h.run();
    let response = h
        .get_by_role_and_label(Role::Button, &label(breadcrumb, ASCII))
        .rect();
    let text = h
        .output()
        .shapes
        .iter()
        .find_map(|s| text_rect(&s.shape, ASCII, response, true))
        .unwrap();
    assert!(
        response.contains_rect(text),
        "fixture: text rectangle must belong to its actual button"
    );
    assert!(painted(&h, ASCII));
    assert!(
        text.left() - response.left() > 1.0,
        "fixture: button needs a measurable padding strip"
    );
    let padding = Rect::from_min_max(
        egui::pos2(response.left() + 0.25, text.top() + 0.25),
        egui::pos2(text.left() - 0.25, text.bottom() - 0.25),
    );
    assert!(padding.is_positive() && response.intersects(padding) && !text.intersects(padding));
    h.state_mut().clip = Some(padding);
    h.run();
    assert!(
        !painted(&h, ASCII),
        "fixture: only padding is visible before introducing CJK"
    );
    assert!(
        app(&mut h).fonts.needs_cjk_for_text(CJK),
        "fresh English font state"
    );
    let id = app(&mut h).state.groups.tabs[0][0];
    app(&mut h).edit_root_project_live("Generated CJK name", |p| {
        let at = p.timeline.find(id).unwrap();
        p.timeline.tracks[at.track].clips[at.index].name = Some(CJK.into());
        Ok(())
    });
    app(&mut h).finish_live_edit();
    let before = app(&mut h).root_project().clone();
    let history = (
        app(&mut h).doc.editor.undo_id(),
        app(&mut h).doc.editor.redo_id(),
    );
    let path = app(&mut h).doc.editor.path().to_vec();
    h.run();
    let actual = h
        .get_by_role_and_label(Role::Button, &label(breadcrumb, CJK))
        .rect();
    assert!(
        actual.intersects(padding),
        "fixture: target button itself still intersects the clip"
    );
    assert!(
        !painted(&h, CJK),
        "fixture: no CJK text is painted in padding-only view"
    );
    assert!(
        app(&mut h).fonts.needs_cjk_for_text(CJK),
        "padding alone must not request optional fonts for an invisible navigation name"
    );
    assert_eq!(app(&mut h).root_project(), &before);
    // Reveal just this row. In breadcrumb mode the tab bar remains wholly clipped.
    h.state_mut().clip = Some(response.expand(0.5));
    h.run();
    assert!(
        painted(&h, CJK),
        "actual navigation label must paint after its own reveal"
    );
    if breadcrumb {
        let tab = h
            .get_by_role_and_label(Role::Button, &label(false, CJK))
            .rect();
        assert!(
            !tab.intersects(h.state().clip.unwrap()),
            "only breadcrumb, never tab text, is visible"
        );
    }
    assert!(
        !app(&mut h).fonts.needs_cjk_for_text(CJK),
        "visible navigation text must request and settle the optional-font attempt"
    );
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(
        (
            app(&mut h).doc.editor.undo_id(),
            app(&mut h).doc.editor.redo_id()
        ),
        history
    );
    assert_eq!(app(&mut h).doc.editor.path(), path);
}

#[test]
fn tab_padding_does_not_request_fonts_but_its_text_does() {
    run(false);
}
#[test]
fn breadcrumb_padding_does_not_request_fonts_but_its_text_does() {
    run(true);
}
