//! Visible track names and cancellable rename drafts use installed fallback fonts.
#[path = "track_name_fonts/extras.rs"]
mod extras;
use super::*;
use ct_model::{Clip, ClipSource, Project, Time, Timeline};
use egui::{Context, FontId, Rect, accesskit::Role, epaint::Shape};

type H = Harness<'static, Option<EditorApp>>;
const ASCII: &str = "Generated ASCII track";
const CJK: &str = "\u{65e5}\u{672c}\u{8a9e}";

fn missing(ctx: &Context) -> bool {
    ctx.fonts_mut(|fonts| {
        CJK.chars()
            .any(|ch| !fonts.has_glyph(&FontId::proportional(14.0), ch))
    })
}

fn fresh() -> H {
    let control = Context::default();
    let mut fonts = ct_app::fonts::FontState::install(&control, Language::English);
    fonts.ensure_cjk(&control, Language::English);
    control
        .run_ui(Default::default(), |_| {})
        .drop_without_applying_deltas();
    assert!(
        !missing(&control),
        "HOST FONT PREREQUISITE, not product RED"
    );
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(1);
    project.timeline.tracks[0].name = Some(ASCII.into());
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(6000),
                ClipSource::Color([35, 80, 125, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.validate().unwrap();
    app(&mut h)
        .edit("Generated track-name fixture", |p| {
            *p = project;
            Ok(())
        })
        .unwrap();
    app(&mut h).settings.show_tools = false;
    app(&mut h).settings.show_properties = false;
    app(&mut h).state.selection.clear();
    app(&mut h).state.focused_track = 0;
    h.remove_cursor();
    h.run_idle();
    assert!(
        missing(&h.ctx),
        "fresh ASCII app must remain separate from host font control"
    );
    h
}

fn painted(h: &H, text: &str, area: Rect) -> bool {
    fn found(shape: &Shape, clip: Rect, text: &str, area: Rect) -> bool {
        match shape {
            Shape::Text(t) => {
                t.galley.job.text == text
                    && clip
                        .intersect(shape.visual_bounding_rect())
                        .intersect(area)
                        .is_positive()
            }
            Shape::Vec(v) => v.iter().any(|s| found(s, clip, text, area)),
            _ => false,
        }
    }
    h.output()
        .shapes
        .iter()
        .any(|s| found(&s.shape, s.clip_rect, text, area))
}

fn settle(h: &mut H) {
    h.run_idle();
    h.step();
    h.run_idle();
}

pub fn header() {
    let mut h = fresh();
    let header = h.get_by_label(ASCII).rect();
    assert!(
        painted(&h, ASCII, header),
        "actual ASCII header must paint before CJK fixture edit"
    );
    app(&mut h)
        .edit("Generated displayed track name", |p| {
            p.timeline.tracks[0].name = Some(CJK.into());
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let bytes = before.to_json(None).unwrap();
    let (revision, undo, dirty) = (
        app(&mut h).doc.editor.revision(),
        app(&mut h).doc.editor.undo_id(),
        app(&mut h).doc.is_dirty(),
    );
    settle(&mut h);
    let header = h.get_by_label(CJK).rect();
    assert!(header.is_positive() && h.ctx.viewport_rect().contains_rect(header));
    assert!(
        painted(&h, CJK, header),
        "actual track header name must paint"
    );
    assert!(
        h.query_by_role(Role::TextInput).is_none(),
        "no rename input alternative"
    );
    assert!(app(&mut h).state.track_settings.is_none());
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).root_project().to_json(None).unwrap(), bytes);
    assert_eq!(app(&mut h).doc.editor.revision(), revision);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert_eq!(app(&mut h).doc.is_dirty(), dirty);
    assert!(
        !missing(&h.ctx),
        "visible track header alone must request installed CJK glyphs"
    );
}

pub fn editor() {
    let mut h = fresh();
    let before = app(&mut h).root_project().clone();
    let bytes = before.to_json(None).unwrap();
    let (revision, undo, dirty) = (
        app(&mut h).doc.editor.revision(),
        app(&mut h).doc.editor.undo_id(),
        app(&mut h).doc.is_dirty(),
    );
    let label = ct_i18n::tr("track-settings-name");
    app(&mut h).state.run(Action::TrackSettings);
    h.run_steps(3);
    h.run_idle();
    let input = h.get_by_role_and_label(Role::TextInput, &label);
    assert_eq!(input.value().as_deref(), Some(ASCII));
    assert!(painted(&h, ASCII, input.rect()));
    assert!(missing(&h.ctx));
    input.click();
    h.step();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Paste(CJK.into()));
    h.step();
    settle(&mut h);
    let input = h.get_by_role_and_label(Role::TextInput, &label);
    assert_eq!(input.value().as_deref(), Some(CJK));
    assert!(painted(&h, CJK, input.rect()));
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "rename input changes only its cancellable draft"
    );
    assert_eq!(app(&mut h).root_project().to_json(None).unwrap(), bytes);
    assert_eq!(app(&mut h).doc.editor.revision(), revision);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert_eq!(app(&mut h).doc.is_dirty(), dirty);
    assert!(
        !missing(&h.ctx),
        "first Paste in track-name draft must request installed CJK glyphs before Apply"
    );
    let cancel = ct_i18n::tr("dialog-cancel");
    h.get_by_role_and_label(Role::Button, &cancel).click();
    h.run_idle();
    assert!(app(&mut h).state.track_settings.is_none());
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    // Already-loaded second open is only Apply/history coverage, not another
    // independent first-load claim.
    app(&mut h).state.run(Action::TrackSettings);
    h.run_steps(3);
    h.run_idle();
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, &label)
            .value()
            .as_deref(),
        Some(ASCII)
    );
    h.get_by_role_and_label(Role::TextInput, &label).click();
    h.step();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Text(CJK.into()));
    h.step();
    let apply = ct_i18n::tr("track-settings-apply");
    h.get_by_role_and_label(Role::Button, &apply).click();
    h.run_idle();
    assert!(app(&mut h).state.track_settings.is_none());
    let mut expected = before.clone();
    expected.timeline.tracks[0].name = Some(CJK.into());
    assert_eq!(
        app(&mut h).root_project(),
        &expected,
        "only name changes; track ID/height/camera/flags/clips stay exact"
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        undo,
        "one Apply is one Undo"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &expected);
}
