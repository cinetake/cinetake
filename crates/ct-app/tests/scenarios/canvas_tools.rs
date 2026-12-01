use super::*;
use ct_app::ui::canvas::{CanvasMode, CanvasZoom};
use ct_model::{Clip, ClipId, ClipSource, Time};
use egui::accesskit::Role;

pub fn flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let id = app(&mut h)
        .edit("Canvas fixture", |p| {
            p.settings.canvas = [800, 600];
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(5.0),
                ClipSource::Color([35, 130, 230, 255]),
                Time::ZERO,
                None,
            );
            clip.transform.scale.value = 0.55;
            clip.transform.position.value = [-105.0, 0.0];
            p.timeline.insert_clip(0, clip)
        })
        .unwrap();
    app(&mut h).state.selection = vec![id];
    h.run_idle();
    let before = app(&mut h).project().clone();
    let undo = app(&mut h).doc.editor.undo_id();

    h.get_by_label("Pan").click();
    h.run_idle();
    let from = app(&mut h).state.canvas.last_view.center();
    drag_between(&mut h, from, from + egui::vec2(65.0, -25.0));
    h.run_idle();
    assert_ne!(app(&mut h).state.canvas.pan, [0.0; 2]);
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    h.get_by_role_and_label(Role::ComboBox, "Zoom").click();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, "Fit").click();
    h.run_idle();
    assert_eq!(app(&mut h).state.canvas.pan, [0.0; 2]);
    h.get_by_label("Safe areas (5% / 10%)").click();
    h.run_idle();
    assert!(app(&mut h).state.canvas.safe_areas);
    h.get_by_label("Select").click();
    h.run_idle();
    // The temporary middle-button hand preserves the active tool and project.
    let from = app(&mut h).state.canvas.last_view.center();
    middle_pan(&mut h, from, from + egui::vec2(-30.0, 20.0));
    assert_eq!(app(&mut h).state.canvas.mode, CanvasMode::Select);
    assert_ne!(app(&mut h).state.canvas.pan, [0.0; 2]);
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    h.get_by_role_and_label(Role::ComboBox, "Zoom").click();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, "Fit").click();
    h.run_idle();

    // An almost centered move snaps exactly; one undo restores the whole gesture.
    let from = screen_points(&mut h, id)[4];
    let to = app(&mut h).state.canvas.last_view.center() - egui::vec2(2.0, 0.0);
    drag_between(&mut h, from, to);
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .position
            .value[0]
            .abs()
            < 0.01
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);

    let from = screen_points(&mut h, id)[4];
    let to = app(&mut h).state.canvas.last_view.center() - egui::vec2(2.0, 0.0);
    drag_between_with(&mut h, from, to, Modifiers::ALT);
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .position
            .value[0]
            .abs()
            > 1.0,
        "Alt bypasses the visible canvas snap target"
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);

    h.get_by_role_and_label(Role::Button, "Crop").click();
    h.run_idle();
    let from = h.get_by_label("Crop left").rect().center();
    drag_between(&mut h, from, from + egui::vec2(45.0, 0.0));
    h.run_idle();
    let cropped = app(&mut h).project().clone();
    let crop = cropped.timeline.clip(id).unwrap().transform.crop.value;
    assert!(crop[0] > 0.1 && crop[0] < 0.4, "{crop:?}");
    assert_eq!(&crop[1..], &[0.0; 3]);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &cropped);
    h.get_by_label("Reset crop").click();
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .crop
            .value,
        [0.0; 4]
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &cropped);

    // Crop follows the displayed perspective, not the outer decorative frame.
    app(&mut h).edit("Perspective", |p| {
        let at = p.timeline.find(id).unwrap();
        let transform = &mut p.timeline.tracks[at.track].clips[at.index].transform;
        transform.rotation.value = 18.0;
        let mut pin = ct_model::motion::CornerPin::default();
        pin.points[0].value = [0.08, 0.1];
        transform.corner_pin = Some(pin);
        Ok(())
    });
    h.run_idle();
    let pinned = app(&mut h).project().clone();
    let from = h.get_by_label("Crop bottom right").rect().center();
    drag_between(&mut h, from, from - egui::vec2(24.0, 25.0));
    h.run_idle();
    let changed = app(&mut h)
        .project()
        .timeline
        .clip(id)
        .unwrap()
        .transform
        .crop
        .value;
    assert!(changed[2] > crop[2] && changed[3] > crop[3]);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &pinned);

    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.run_idle();
        screenshot(&mut h, &format!("phase10d-canvas-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_steps(3);
    locked_drags(&mut h, id);
    group_views(&mut h, id);
    drop(h);
}

/// Reuse one live editor across DPI changes, including actual pointer hit tests and
/// multi-frame gestures. Physical 100% canvas zoom must remain one picture pixel per
/// output pixel while controls retain their logical size.
pub fn dpi_flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let id = app(&mut h)
        .edit("DPI fixture", |p| {
            p.settings.canvas = [800, 600];
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Color([35, 130, 230, 255]),
                Time::ZERO,
                None,
            );
            clip.transform.scale.value = 0.4;
            p.timeline.insert_clip(0, clip)
        })
        .unwrap();
    app(&mut h).state.canvas.zoom = CanvasZoom::Percent(100);
    for ppp in [1.0, 1.25, 1.5, 2.0] {
        h.set_pixels_per_point(ppp);
        h.step();
        // A native DPI move supplies the resized client rectangle after egui's
        // zoom transition. Keep the editor at its supported logical window size.
        h.set_size(egui::vec2(1440.0, 900.0));
        app(&mut h).state.selection.clear();
        ct_app::ui::canvas::set_mode(app(&mut h), CanvasMode::Select);
        h.run_idle();
        let screen = h.ctx.viewport_rect();
        for label in ["Select", "Pan", "Crop", "Zoom"] {
            assert!(
                screen.contains_rect(h.get_by_label(label).rect()),
                "{label} at {ppp}"
            );
        }
        let width = app(&mut h).state.canvas.last_view.width();
        assert!((width * ppp - 800.0).abs() < 0.01);
        let from = screen_points(&mut h, id)[4];
        h.event(egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        h.step();
        h.event(egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        });
        h.step();
        h.run_idle();
        assert_eq!(app(&mut h).state.selection, vec![id], "hit at {ppp}");
        let before = app(&mut h).project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        let delta = egui::vec2(27.0, -19.0);
        drag_between_with(&mut h, from, from + delta, Modifiers::ALT);
        h.run_idle();
        let position = app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .position
            .value;
        assert!(
            (position[0] - delta.x * ppp).abs() < 0.02,
            "move x at {ppp}: {position:?}"
        );
        assert!(
            (position[1] - delta.y * ppp).abs() < 0.02,
            "move y at {ppp}: {position:?}"
        );
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);

        h.get_by_role_and_label(Role::Button, "Crop").click();
        h.run_idle();
        assert!(
            h.query_by_label("Crop left").is_some(),
            "crop handle at {ppp}"
        );
        let handle = h.get_by_label("Crop left").rect();
        assert!(screen.contains_rect(handle));
        let from = handle.center();
        drag_between(&mut h, from, from + egui::vec2(16.0, 0.0));
        h.run_idle();
        let crop = app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .crop
            .value;
        assert!(
            (crop[0] - 16.0 * ppp / 320.0).abs() < 0.002,
            "crop at {ppp}: {crop:?}"
        );
        assert_eq!(&crop[1..], &[0.0; 3]);
        if ppp == 1.25 || ppp == 2.0 {
            screenshot(
                &mut h,
                &format!("block3-canvas-dpi-{}-en", (ppp * 100.0) as u32),
            );
        }
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    }
}

fn middle_pan(h: &mut Harness<'static, Option<EditorApp>>, from: egui::Pos2, to: egui::Pos2) {
    h.hover_at(from);
    h.step();
    h.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Middle,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.step();
    h.hover_at(to);
    h.step();
    h.event(egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Middle,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.step();
    h.run_idle();
}

/// Corners plus center of the full picture in screen coordinates.
fn screen_points(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId) -> [egui::Pos2; 5] {
    let a = app(h);
    let clip = a.project().timeline.clip(id).unwrap();
    let track = a.project().timeline.find(id).unwrap().track;
    let placement =
        ct_engine::composition::placement(a.project(), clip, track, a.shown_time()).unwrap();
    let view = a.state.canvas.last_view;
    let scale = view.width() / a.canvas_size()[0] as f32;
    let points = placement.full_transform.corners();
    std::array::from_fn(|index| {
        let p = if index == 4 {
            placement.full_transform.apply(0.5, 0.5)
        } else {
            points[index]
        };
        view.min + egui::vec2(p[0], p[1]) * scale
    })
}

fn locked_drags(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId) {
    app(h).edit("Lock fixture", |p| {
        let at = p.timeline.find(id).unwrap();
        p.timeline.tracks[at.track].clips[at.index]
            .transform
            .corner_pin = None;
        p.timeline.tracks[at.track].locked = true;
        Ok(())
    });
    ct_app::ui::canvas::set_mode(app(h), CanvasMode::Select);
    h.run_idle();
    let before = app(h).project().clone();
    let undo = app(h).doc.editor.undo_id();
    let points = screen_points(h, id);
    let midpoint = (points[0].to_vec2() + points[1].to_vec2()) / 2.0;
    let rotate = egui::Pos2::ZERO + midpoint + (midpoint - points[4].to_vec2()).normalized() * 26.0;
    for from in [points[4], points[0], rotate] {
        drag_between(h, from, from + egui::vec2(30.0, 20.0));
        h.run_idle();
        assert_eq!(
            app(h).project(),
            &before,
            "locked move/scale/rotate changes nothing"
        );
        assert_eq!(app(h).doc.editor.undo_id(), undo);
    }
    app(h).state.selection = vec![id];
    h.get_by_role_and_label(Role::Button, "Crop").click();
    h.run_idle();
    assert!(h.query_by_label("Crop left").is_none());
    drag_between(h, points[0], points[0] + egui::vec2(30.0, 20.0));
    h.run_idle();
    assert_eq!(app(h).project(), &before);
    assert_eq!(app(h).doc.editor.undo_id(), undo);
}

fn group_views(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId) {
    let group = app(h)
        .edit("Group fixture", |p| {
            let at = p.timeline.find(id).unwrap();
            p.timeline.tracks[at.track].locked = false;
            p.timeline.group_clips(&[id])
        })
        .unwrap();
    app(h).state.canvas.pan = [42.0, -15.0];
    app(h).state.canvas.zoom = CanvasZoom::Percent(150);
    ct_app::ui::groups::open(app(h), group);
    h.run_idle();
    assert_eq!(app(h).state.canvas.pan, [0.0; 2]);
    app(h).state.canvas.pan = [-23.0, 17.0];
    ct_app::ui::groups::navigate(app(h), vec![]);
    h.run_idle();
    assert_eq!(app(h).state.canvas.pan, [42.0, -15.0]);
    assert_eq!(app(h).state.canvas.zoom, CanvasZoom::Percent(150));
    ct_app::ui::groups::open(app(h), group);
    h.run_idle();
    assert_eq!(app(h).state.canvas.pan, [-23.0, 17.0]);
    // Old projects can contain overlapping crop edges. Merely displaying the
    // stricter controls must not change those projects or add an undo step.
    app(h).edit("Legacy crop", |p| {
        let at = p.timeline.find(id).unwrap();
        p.timeline.tracks[at.track].clips[at.index].transform.crop =
            ct_model::Animatable::constant([0.7, 0.0, 0.7, 0.0]);
        Ok(())
    });
    app(h).state.selection = vec![id];
    let legacy = app(h).project().clone();
    let legacy_undo = app(h).doc.editor.undo_id();
    h.run_idle();
    assert_eq!(app(h).project(), &legacy);
    assert_eq!(app(h).doc.editor.undo_id(), legacy_undo);
    let annotation = app(h)
        .edit("Annotation fixture", |p| {
            p.timeline.insert_clip(
                0,
                Clip::new(
                    Time::from_seconds(5.0),
                    Time::from_seconds(1.0),
                    ClipSource::Annotation(Box::new(ct_model::Annotation::shape(
                        ct_model::annotation::ShapeKind::Ellipse,
                        [240, 100, 20, 255],
                    ))),
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    app(h).state.playhead = Time::from_seconds(5.0);
    app(h).state.selection = vec![annotation];
    ct_app::ui::canvas::set_mode(app(h), CanvasMode::Crop);
    h.run_idle();
    assert!(h.query_by_label("Crop left").is_none());
    assert!(!ct_app::ui::stage::can_reset_crop(app(h)));
    let before = app(h).project().clone();
    let undo = app(h).doc.editor.undo_id();
    ct_app::ui::stage::reset_crop(app(h));
    assert_eq!(app(h).project(), &before);
    assert_eq!(app(h).doc.editor.undo_id(), undo);
}
