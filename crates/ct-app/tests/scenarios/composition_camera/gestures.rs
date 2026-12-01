use super::*;
use ct_app::ui::{
    canvas::{self, CanvasMode},
    motion_canvas::{self, MotionEdit},
};
use ct_model::{
    Animatable, ClipId,
    camera::{CameraView, CompositionCamera},
};
use egui::{Pos2, vec2};

pub fn flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let id = fixture(&mut h);
    app(&mut h).edit("Camera gesture fixture", |p| {
        p.timeline.camera = Some(CompositionCamera {
            view: Animatable::constant(CameraView {
                center: [0.4, 0.45],
                extent: 0.5,
            }),
        });
        Ok(())
    });
    h.run_idle();
    for ppp in [1.0, 1.25, 1.5, 1.875, 2.0] {
        h.ctx.set_pixels_per_point(ppp);
        h.step();
        h.set_size(vec2(1440.0, 900.0));
        h.run_idle();
        canvas::set_mode(app(&mut h), CanvasMode::Select);
        h.run_idle();
        let before = app(&mut h).root_project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        let points = screen_points(&mut h, id);
        let delta = vec2(30.0, -16.0);
        let scale = app(&mut h).state.canvas.last_view.width() / 800.0 * 2.0;
        drag_between(&mut h, points[4], points[4] + delta);
        h.run_idle();
        let moved = app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .position
            .value;
        close(moved[0], -40.0 + delta.x / scale);
        close(moved[1], -15.0 + delta.y / scale);
        assert_undo(&mut h, &before, undo);
        let points = screen_points(&mut h, id);
        drag_between(
            &mut h,
            points[0],
            points[4] + (points[0] - points[4]) * 1.15,
        );
        h.run_idle();
        close(
            app(&mut h)
                .project()
                .timeline
                .clip(id)
                .unwrap()
                .transform
                .scale
                .value,
            0.22 * 1.15,
        );
        assert_undo(&mut h, &before, undo);
        let points = screen_points(&mut h, id);
        let middle = points[0].lerp(points[1], 0.5);
        let from = middle + (middle - points[4]).normalized() * 26.0;
        let v = from - points[4];
        let angle = 15.0_f32.to_radians();
        let to = points[4]
            + vec2(
                v.x * angle.cos() - v.y * angle.sin(),
                v.x * angle.sin() + v.y * angle.cos(),
            );
        drag_between(&mut h, from, to);
        h.run_idle();
        close(
            app(&mut h)
                .project()
                .timeline
                .clip(id)
                .unwrap()
                .transform
                .rotation
                .value,
            15.0,
        );
        assert_undo(&mut h, &before, undo);
        canvas::set_mode(app(&mut h), CanvasMode::Crop);
        h.run_idle();
        let from = h.get_by_label("Crop left").rect().center();
        drag_between(&mut h, from, from + vec2(20.0, 0.0));
        h.run_idle();
        close(
            app(&mut h)
                .project()
                .timeline
                .clip(id)
                .unwrap()
                .transform
                .crop
                .value[0],
            20.0 / (800.0 * 0.22 * scale),
        );
        assert_undo(&mut h, &before, undo);
        motion_canvas::begin_edit(app(&mut h), MotionEdit::Draw(id));
        h.run_idle();
        let center = screen_points(&mut h, id)[4];
        let from = center - vec2(28.0, 18.0);
        let to = center + vec2(32.0, 20.0);
        drag_between(&mut h, from, to);
        h.run_idle();
        let path = app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .motion_path
            .as_ref()
            .unwrap();
        assert!(path.points.len() > 1);
        close(path.points[0][0], -28.0 / scale);
        close(path.points[0][1], -18.0 / scale);
        let path_before = app(&mut h).root_project().clone();
        let path_undo = app(&mut h).doc.editor.undo_id();
        let from = h.get_by_label("Path point 1").rect().center();
        drag_between(&mut h, from, from + vec2(12.0, -10.0));
        h.run_idle();
        let moved = app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .motion_path
            .as_ref()
            .unwrap()
            .points[0];
        close(moved[0], -16.0 / scale);
        close(moved[1], -28.0 / scale);
        assert_undo(&mut h, &path_before, path_undo);
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &before);
        motion_canvas::begin_edit(app(&mut h), MotionEdit::Corners(id));
        h.run_idle();
        let pin_before = app(&mut h).root_project().clone();
        let pin_undo = app(&mut h).doc.editor.undo_id();
        let from = h
            .get_by_label("Perspective handle: Top left")
            .rect()
            .center();
        drag_between(&mut h, from, from + vec2(12.0, 10.0));
        h.run_idle();
        let corner = app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .corner_pin
            .as_ref()
            .unwrap()
            .points[0]
            .value;
        close(corner[0], 12.0 / (800.0 * 0.22 * scale));
        close(corner[1], 10.0 / (600.0 * 0.22 * scale));
        assert_undo(&mut h, &pin_before, pin_undo);
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &before);
        motion_canvas::finish_edit(app(&mut h));
    }
}

fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 0.003, "{a} != {b}");
}

fn screen_points(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId) -> [Pos2; 5] {
    let a = app(h);
    let clip = a.project().timeline.clip(id).unwrap();
    let track = a.project().timeline.find(id).unwrap().track;
    let placement =
        ct_engine::composition::placement(a.project(), clip, track, a.shown_time()).unwrap();
    let camera = ct_engine::camera::for_track(a.project(), track, a.shown_time());
    let rect = a.state.canvas.last_view;
    let scale = rect.width() / a.canvas_size()[0] as f32;
    let corners = placement.full_transform.corners();
    std::array::from_fn(|index| {
        let p = if index == 4 {
            placement.full_transform.apply(0.5, 0.5)
        } else {
            corners[index]
        };
        let p = camera.apply(p);
        rect.min + vec2(p[0], p[1]) * scale
    })
}
