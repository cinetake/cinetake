//! A short editor viewport must keep the complete Media drawer reachable.

use super::*;
use ct_model::{MediaId, MediaItem};
use egui::accesskit::Role;
use std::path::Path;

const LANGUAGES: [(Language, &str); 3] = [
    (Language::English, "en"),
    (Language::German, "de"),
    (Language::Russian, "ru"),
];

pub fn empty_flow() {
    for (language, suffix) in LANGUAGES {
        let mut h = harness(language, ThemeChoice::Dark);
        h.run_idle();
        assert_contained(&h, "empty, normal timeline");
        enlarge_timeline(&mut h);
        assert_contained(&h, "empty, tall timeline");

        let label = ct_i18n::tr("background-bokeh");
        scroll_into_drawer(&mut h, Role::Button, &label);
        screenshot(&mut h, &format!("phase12-media-drawer-empty-{suffix}"));
        let before = app(&mut h).root_project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        h.get_by_role_and_label(Role::Button, &label).click();
        h.run_idle();
        let inserted = app(&mut h).root_project().clone();
        let ids = inserted.timeline.all_clip_ids();
        assert_eq!(
            ids.len(),
            1,
            "the visible background tile receives the click"
        );
        assert!(matches!(
            &inserted.timeline.clip(ids[0]).unwrap().source,
            ct_model::ClipSource::Background(background)
                if background.kind == ct_model::BackgroundKind::Bokeh
        ));
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo, "exactly one undo");
        assert_contained(&h, "empty after undo");
    }
}

pub fn populated_flow() {
    for (language, suffix) in LANGUAGES {
        // The directory outlives the app and all workers holding these generated PNGs.
        let folder = tempfile::tempdir().unwrap();
        let mut h = harness(language, ThemeChoice::Dark);
        h.run_idle();
        let (last_id, last_name) = fixture(&mut h, folder.path(), 0, 10);
        assert_contained(&h, "populated, normal timeline");
        enlarge_timeline(&mut h);
        assert_contained(&h, "populated, tall timeline");
        scroll_into_drawer(&mut h, Role::Button, &last_name);
        screenshot(&mut h, &format!("phase12-media-drawer-populated-{suffix}"));
        add_last_media_and_undo(&mut h, last_id, &last_name);
    }
}

pub fn missing_flow() {
    for (language, suffix) in LANGUAGES {
        let folder = tempfile::tempdir().unwrap();
        let mut h = harness(language, ThemeChoice::Dark);
        h.run_idle();
        assert_contained(&h, "normal-height control before missing sources");
        let (last_id, last_name) = fixture(&mut h, folder.path(), 14, 1);
        enlarge_timeline(&mut h);
        assert_contained(&h, "many missing rows, tall timeline");

        // Missing-source guidance itself must remain reachable. Never invoke its
        // native file picker; the final real PNG supplies the pointer-click check.
        let missing = ct_i18n::tr!("replace-missing", name = "Missing fixture 13.png");
        scroll_into_drawer(&mut h, Role::Label, &missing);
        scroll_into_drawer(&mut h, Role::Button, &last_name);
        screenshot(&mut h, &format!("phase12-media-drawer-missing-{suffix}"));
        add_last_media_and_undo(&mut h, last_id, &last_name);
    }
}

/// Use the real splitter and pointer gesture; changing stored panel geometry would
/// bypass the layout that caused the reported overlap.
fn enlarge_timeline(h: &mut Harness<'static, Option<EditorApp>>) {
    let before = panel(h, "timeline");
    let splitter = egui::pos2(before.center().x, before.top() + 1.0);
    drag_between(h, splitter, splitter - egui::vec2(0.0, 270.0));
    h.run_idle();
    let after = panel(h, "timeline");
    assert!(
        after.height() > before.height() + 180.0,
        "the actual timeline splitter must move: before {before:?}, after {after:?}"
    );
}

fn panel(h: &Harness<'static, Option<EditorApp>>, name: &str) -> egui::Rect {
    egui::containers::panel::PanelState::load(&h.ctx, egui::Id::new(name))
        .unwrap_or_else(|| panic!("missing actual panel {name}"))
        .outer_rect
}

fn assert_contained(h: &Harness<'static, Option<EditorApp>>, case: &str) {
    let drawer = panel(h, "tool_drawer");
    let timeline = panel(h, "timeline");
    assert!(drawer.is_positive());
    assert!(
        h.ctx.viewport_rect().contains_rect(drawer),
        "{} {case}: the drawer must fit the editor viewport: {drawer:?}",
        ct_i18n::language().code()
    );
    assert!(
        drawer.bottom() <= timeline.top() + 1.0,
        "{} {case}: Media must end above the timeline, drawer {drawer:?}, timeline {timeline:?}",
        ct_i18n::language().code()
    );
}

fn scroll_into_drawer(h: &mut Harness<'static, Option<EditorApp>>, role: Role, label: &str) {
    h.get_by_role_and_label(role, label).scroll_to_me();
    h.run_idle();
    let rect = h.get_by_role_and_label(role, label).rect();
    assert!(rect.is_positive());
    assert!(
        panel(h, "tool_drawer").contains_rect(rect),
        "scrolling must reveal the complete widget {label:?}: {rect:?}"
    );
    assert!(
        rect.bottom() < panel(h, "timeline").top(),
        "the following pointer click must reach the drawer, not the timeline"
    );
    assert_contained(h, "after scrolling");
}

/// Missing entries use nonexistent paths inside our own temporary directory.
/// Existing entries are generated still pictures; no external source is read.
fn fixture(
    h: &mut Harness<'static, Option<EditorApp>>,
    folder: &Path,
    missing: usize,
    existing: usize,
) -> (MediaId, String) {
    assert!(existing > 0);
    let picture = image::RgbaImage::from_pixel(32, 24, image::Rgba([30, 160, 220, 255]));
    let mut paths = Vec::new();
    for index in 0..existing {
        let path = folder.join(format!("Visible fixture {index:02}.png"));
        picture.save(&path).unwrap();
        paths.push(path);
    }
    let info = ct_media::probe(&paths[0]).unwrap();
    let mut items = Vec::new();
    for index in 0..missing {
        let name = format!("Missing fixture {index:02}.png");
        items.push(MediaItem {
            id: MediaId(10_000 + items.len() as u64),
            path: folder.join(&name),
            name,
            info: info.clone(),
            cursor: None,
            provenance: None,
        });
    }
    for path in paths {
        items.push(MediaItem {
            id: MediaId(10_000 + items.len() as u64),
            name: path.file_name().unwrap().to_str().unwrap().to_owned(),
            path,
            info: info.clone(),
            cursor: None,
            provenance: None,
        });
    }
    let last = items.last().unwrap();
    let result = (last.id, last.name.clone());
    app(h)
        .edit_root("Media drawer fixture", |project| {
            project.media.extend(items);
            Ok(())
        })
        .unwrap();
    run_until(h, |a| {
        a.media.entries().len() == missing + existing && !a.media.is_busy()
    });
    h.run_idle();
    assert_eq!(app(h).media.entries().len(), missing + existing);
    assert!(!app(h).media.is_busy());
    result
}

fn add_last_media_and_undo(
    h: &mut Harness<'static, Option<EditorApp>>,
    media: MediaId,
    name: &str,
) {
    let before = app(h).root_project().clone();
    let undo = app(h).doc.editor.undo_id();
    h.get_by_role_and_label(Role::Button, name).click();
    h.run_idle();
    assert_eq!(app(h).state.selected_media, Some(media));
    assert_eq!(app(h).root_project(), &before, "selecting does not edit");
    assert_eq!(app(h).doc.editor.undo_id(), undo);

    h.get_by_role_and_label(Role::Button, name)
        .click_secondary();
    h.run_idle();
    h.get_by_label_contains(&ct_i18n::tr("media-add-to-timeline"))
        .click();
    h.run_idle();
    let inserted = app(h).root_project().clone();
    let ids = inserted.timeline.all_clip_ids();
    assert_eq!(ids.len(), 1, "the last tile's real menu inserts one clip");
    assert_eq!(
        inserted.timeline.clip(ids[0]).unwrap().source.media_id(),
        Some(media)
    );
    app(h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(h).root_project(), &before);
    assert_eq!(app(h).doc.editor.undo_id(), undo, "exactly one undo");
    assert_contained(h, "after media insertion and undo");
}
