//! Generated model-only timeline: selection is separate from editing companions.
use super::*;
use ct_model::{Clip, ClipId, ClipSource, Project, Time, Timeline};

#[path = "linked_partners/expanded.rs"]
pub(super) mod expanded;

fn fixture() -> (Project, [ClipId; 4]) {
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(4);
    project.settings.canvas = [640, 360];
    let link = project.timeline.new_link_id();
    let mut ids = Vec::new();
    for (track, name) in ["Anchor", "Companion A", "Companion B", "Independent copy"]
        .into_iter()
        .enumerate()
    {
        let mut clip = Clip::new(
            Time::from_seconds(1.0),
            Time::from_seconds(3.0),
            ClipSource::Color([32, 96, 160, 255]),
            Time::ZERO,
            None,
        );
        clip.name = Some(name.into());
        clip.link = Some(link);
        // A same-link/same-clock clip can explicitly opt out. The paint must not
        // reconstruct coupling from media/link equality or matching placement.
        clip.auto_sync_disabled = track == 3;
        ids.push(project.timeline.insert_clip(track, clip).unwrap());
    }
    project.timeline.validate().unwrap();
    let ids: [ClipId; 4] = ids.try_into().unwrap();
    assert_eq!(project.timeline.edit_group_ids(&[ids[0]]), ids[..3]);
    assert_eq!(project.timeline.edit_group_ids(&[ids[3]]), [ids[3]]);
    (project, ids)
}

fn clip_rect(h: &mut Harness<'static, Option<EditorApp>>, track: usize) -> egui::Rect {
    let state = &app(h).state.timeline;
    let left = state.screen_pos(Time::from_seconds(1.0), track, 4);
    let right = state.screen_pos(Time::from_seconds(4.0), track, 4);
    // Default equal row heights are obtained from the actual laid-out centers,
    // rather than assumed from a fixture-only drawing path.
    let row = (state.screen_pos(Time::ZERO, 0, 4).y - state.screen_pos(Time::ZERO, 1, 4).y).abs();
    assert!(
        row > 40.0 && right.x - left.x > 100.0,
        "row={row}, left={left:?}, right={right:?}"
    );
    egui::Rect::from_min_max(
        egui::pos2(left.x, left.y - row / 2.0 + 3.0),
        egui::pos2(right.x, right.y + row / 2.0 - 3.0),
    )
}

fn changed_outline(before: &image::RgbaImage, after: &image::RgbaImage, rect: egui::Rect) -> usize {
    assert_eq!(before.dimensions(), after.dimensions());
    assert!(rect.left() >= 0.0 && rect.top() >= 0.0);
    assert!(rect.right() < before.width() as f32 && rect.bottom() < before.height() as f32);
    let x0 = rect.left().ceil() as u32;
    let x1 = rect.right().floor() as u32;
    let y0 = rect.top().ceil() as u32;
    let y1 = rect.bottom().floor() as u32;
    // Straight outline segments only: exclude rounded corners, clip text, fill,
    // header, playhead and all canvas/property-panel changes.
    let horizontal =
        (x0 + 10..x1 - 10).flat_map(|x| (y0..y0 + 4).chain(y1 - 4..y1).map(move |y| (x, y)));
    let vertical =
        (y0 + 10..y1 - 10).flat_map(|y| (x0..x0 + 4).chain(x1 - 4..x1).map(move |x| (x, y)));
    horizontal
        .chain(vertical)
        .filter(|&(x, y)| {
            let a = before.get_pixel(x, y).0;
            let b = after.get_pixel(x, y).0;
            (0..3).any(|channel| a[channel].abs_diff(b[channel]) > 12)
        })
        .count()
}

pub fn flow() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let (project, ids) = fixture();
    app(&mut h).doc = ct_app::document::Document::new(project, None);
    app(&mut h).state.selection.clear();
    app(&mut h).state.playhead = Time::ZERO;
    h.run_idle();
    let panel =
        egui::containers::panel::PanelState::load(&h.ctx, egui::Id::new("timeline")).unwrap();
    let splitter = egui::pos2(panel.outer_rect.center().x, panel.outer_rect.top() + 1.0);
    drag_between(&mut h, splitter, splitter - egui::vec2(0.0, 150.0));
    app(&mut h).state.timeline.pixels_per_second = 120.0;
    app(&mut h).state.timeline.scroll_seconds = 0.0;
    h.run_idle();
    let before_project = app(&mut h).root_project().clone();
    let before_history = {
        let a = app(&mut h);
        (
            a.doc.editor.revision(),
            a.doc.editor.undo_id(),
            a.doc.editor.redo_id(),
            a.doc.is_dirty(),
        )
    };
    let rects = std::array::from_fn::<_, 4, _>(|track| clip_rect(&mut h, track));
    h.hover_at(egui::pos2(10.0, 10.0));
    h.run_idle();
    let before = h.render().expect("generated timeline before selection");
    let point = rects[0].center();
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
    assert_eq!(
        app(&mut h).state.selection,
        [ids[0]],
        "recording companions remain unselected"
    );
    assert_eq!(app(&mut h).root_project(), &before_project);
    let a = app(&mut h);
    assert_eq!(
        (
            a.doc.editor.revision(),
            a.doc.editor.undo_id(),
            a.doc.editor.redo_id(),
            a.doc.is_dirty()
        ),
        before_history
    );
    for (track, rect) in rects.iter().enumerate() {
        assert_eq!(
            clip_rect(&mut h, track),
            *rect,
            "selection must not move the pixel oracle"
        );
    }
    let after = h
        .render()
        .expect("generated timeline with one selected clip");
    assert!(
        changed_outline(&before, &after, rects[0]) > 20,
        "positive control: actual selected outline changed"
    );
    assert_eq!(
        changed_outline(&before, &after, rects[3]),
        0,
        "opted-out same-link copy has no companion indication"
    );
    for (track, rect) in rects.iter().enumerate().take(3).skip(1) {
        assert!(
            changed_outline(&before, &after, *rect) > 20,
            "unselected editing companion {track} needs a visible secondary outline"
        );
    }
    screenshot(&mut h, "phase13-linked-editing-partners-en");
}
