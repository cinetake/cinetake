//! Exercise a persisted, scrolled-away properties viewport using real palette input.
use super::*;
use egui::{Rect, epaint::Shape};

fn visible_text_clip(h: &Harness<'static, Option<EditorApp>>, label: &str) -> Option<Rect> {
    fn painted(shape: &Shape, clip: Rect, label: &str) -> bool {
        match shape {
            Shape::Text(text) => {
                text.galley.job.text == label && clip.contains(text.visual_bounding_rect().center())
            }
            Shape::Vec(shapes) => shapes.iter().any(|shape| painted(shape, clip, label)),
            _ => false,
        }
    }
    h.output()
        .shapes
        .iter()
        .find_map(|shape| painted(&shape.shape, shape.clip_rect, label).then_some(shape.clip_rect))
}

#[test]
fn keyboard_open_reveals_fade_fields_after_returning_to_a_scrolled_drawer() {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, id) = setup(Language::English, true);
    {
        let a = app(&mut h);
        a.edit("Generated multiline cue", |p| {
            p.timeline.captions.cue_mut(id).unwrap().text =
                "A generated line for the scrolling fixture.\n".repeat(80);
            Ok(())
        })
        .unwrap();
        a.state.active_tool = Tool::Captions;
        a.settings.show_tools = true;
        assert!(captions::fade_durations::open(a, id));
    }
    h.remove_cursor();
    h.run_idle();
    let entry = tr("cap-fade-duration-entry");
    let opener = tr("cap-fade-durations-edit");
    let delete = tr("cap-delete");
    let rect = h.get_by_role_and_label(Role::SpinButton, &entry).rect();
    assert!(
        visible_text_clip(&h, &entry).is_some_and(|clip| clip.contains_rect(rect.shrink(0.5))),
        "fixture must first paint the actual duration field at the top"
    );

    // This is the only ScrollIntoView in the test, before hiding the drawer or invoking Ctrl+K.
    h.get_by_role_and_label(Role::Button, &delete)
        .scroll_to_me();
    h.run_idle();
    let bottom_clip =
        visible_text_clip(&h, &delete).expect("fixture must paint Delete at the bottom");
    let rect = h.get_by_role_and_label(Role::SpinButton, &entry).rect();
    assert!(
        rect.bottom() < bottom_clip.top() && !bottom_clip.intersects(rect),
        "the actual field must start fully above the properties clip: {rect:?} {bottom_clip:?}"
    );
    captions::fade_durations::cancel(app(&mut h));
    h.run_idle();

    // Establish that closing and reopening the drawer on its own retains its scroll.
    // If this control fails, the fixture has not demonstrated the proposed product defect.
    app(&mut h).settings.show_tools = false;
    h.run_idle();
    app(&mut h).settings.show_tools = true;
    h.run_idle();
    let bottom_clip =
        visible_text_clip(&h, &delete).expect("the reopened drawer retained its bottom position");
    let rect = h.get_by_role_and_label(Role::Button, &opener).rect();
    assert!(rect.bottom() < bottom_clip.top() && !bottom_clip.intersects(rect));
    let a = app(&mut h);
    a.settings.show_tools = false;
    let before = a.root_project().clone();
    let undo = a.doc.editor.undo_id();
    let revision = a.doc.editor.revision();
    let playhead = a.state.playhead;
    h.run_idle();

    let command = ct_app::palette_commands::all()
        .into_iter()
        .find(|command| command.stable_id() == "caption.fade.durations")
        .expect("palette opener");
    let search = command.label();
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    h.event(egui::Event::Text(search.clone()));
    h.run_idle();
    let a = app(&mut h);
    let state = a.state.palette.as_ref().expect("opened palette");
    assert_eq!(state.query, search);
    let matches = ct_app::palette_commands::matches_for(a, &search);
    assert_eq!(matches[state.selected].label(), search);
    h.key_press(Key::Enter);
    h.run_idle();
    let a = app(&mut h);
    assert!(a.state.palette.is_none() && a.settings.show_tools);
    assert_eq!(a.state.active_tool, Tool::Captions);
    assert!(captions::fade_durations::values(a).is_some());

    // Read geometry and the actual paint output before directing input to either field.
    let field = h.get_by_role_and_label(Role::SpinButton, &entry).rect();
    let clip = visible_text_clip(&h, &entry);
    assert!(
        field.is_positive()
            && h.ctx.viewport_rect().contains_rect(field)
            && clip.is_some_and(|clip| clip.contains_rect(field.shrink(0.5))),
        "palette must reveal the actual entry field without a test-side scroll: {field:?}, {clip:?}"
    );
    let a = app(&mut h);
    assert_eq!(a.state.timeline.captions.selected, Some(id));
    assert_eq!(a.state.playhead, playhead);
    assert_eq!(a.root_project(), &before);
    assert_eq!(a.doc.editor.undo_id(), undo);
    assert_eq!(a.doc.editor.revision(), revision);
    // After the requested reveal, a user may scroll away again.
    h.get_by_role_and_label(Role::Button, &delete)
        .scroll_to_me();
    h.run_idle();
    let bottom_clip = visible_text_clip(&h, &delete).expect("manual scroll must stay at Delete");
    let rect = h.get_by_role_and_label(Role::SpinButton, &entry).rect();
    assert!(!bottom_clip.intersects(rect));
}
