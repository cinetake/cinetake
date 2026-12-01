use super::*;
use ct_app::ui::{cursor_edit, picture_region};
use ct_model::{
    Animatable, Time,
    camera::{CameraView, CompositionCamera},
    cursor::{CursorRecord, CursorWriter},
};
use egui::vec2;

pub fn flow() {
    let recording = generate_fixture(
        "camera-source-points.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=0x153048:s=640x360:r=10:d=3",
            "-c:v",
            "ffv1",
            "-metadata:s:v:0",
            "title=Screen",
        ],
    );
    let sidecar = recording.with_extension(ct_brand::CURSOR_EXT);
    let mut writer = CursorWriter::new(std::fs::File::create(&sidecar).unwrap(), 640, 360).unwrap();
    for (t, x, y) in [
        (0.0, 250.0, 160.0),
        (1.0, 320.0, 180.0),
        (2.0, 390.0, 200.0),
    ] {
        writer
            .write(&CursorRecord::Move {
                t: Time::from_seconds(t),
                x,
                y,
                image: 0,
                visible: true,
            })
            .unwrap();
    }
    writer.flush().unwrap();
    drop(writer);
    let source = std::fs::read(&sidecar).unwrap();
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![recording]);
    run_until(&mut h, |a| {
        !a.media.is_busy() && !a.root_project().media.is_empty()
    });
    let media = app(&mut h).project().media[0].id;
    let id = app(&mut h)
        .add_media_to_timeline(media, 0, Time::ZERO)
        .unwrap();
    app(&mut h).edit("Camera source fixture", |p| {
        p.settings.canvas = [640, 360];
        p.timeline.camera = Some(CompositionCamera {
            view: Animatable::constant(CameraView {
                center: [0.5, 0.5],
                extent: 0.5,
            }),
        });
        let at = p.timeline.find(id).unwrap();
        p.timeline.tracks[at.track].clips[at.index]
            .transform
            .scale
            .value = 0.4;
        Ok(())
    });
    app(&mut h).state.selection = vec![id];
    h.run_idle();
    for ppp in [1.0, 1.25, 1.5, 1.875, 2.0] {
        h.ctx.set_pixels_per_point(ppp);
        h.step();
        h.set_size(vec2(1440.0, 900.0));
        h.run_idle();
        cursor_edit::open(app(&mut h), id);
        h.run_idle();
        let before = app(&mut h).root_project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        let name = ct_i18n::tr!("cursor-point-handle", time = "1.000");
        let from = h.get_by_label(&name).rect().center();
        drag_between(&mut h, from, from + vec2(18.0, -12.0));
        h.run_idle();
        assert_undo(&mut h, &before, undo);
        assert_eq!(
            std::fs::read(&sidecar).unwrap(),
            source,
            "source log remains immutable"
        );
        ct_app::ui::canvas::set_mode(app(&mut h), ct_app::ui::canvas::CanvasMode::Select);
        app(&mut h).edit("Freeze region fixture", |p| {
            let at = p.timeline.find(id).unwrap();
            p.timeline.tracks[at.track].clips[at.index].effects.freeze =
                Some(ct_model::effects::FreezeRegion {
                    rect: [0.2, 0.2, 0.6, 0.6],
                    ..Default::default()
                });
            Ok(())
        });
        app(&mut h).state.canvas.region_edit = Some(id);
        h.run_idle();
        let before = app(&mut h).root_project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        let a = app(&mut h);
        let view = a.state.canvas.last_view;
        let scale = view.width() / 640.0;
        let editor = picture_region::RegionEditor::of(a, id, Time::ZERO, view.min, scale).unwrap();
        let point = picture_region::handle_point([0.2, 0.2, 0.6, 0.6], picture_region::Grab::Body);
        let camera = ct_engine::camera::for_track(a.project(), 0, Time::ZERO);
        let clip = a.project().timeline.clip(id).unwrap();
        let pl = ct_engine::composition::placement(a.project(), clip, 0, Time::ZERO).unwrap();
        let p = camera.apply(pl.full_transform.apply(point[0], point[1]));
        let from = view.min + vec2(p[0], p[1]) * scale;
        assert_eq!(editor.hit(from), Some(picture_region::Grab::Body));
        drag_between(&mut h, from, from + vec2(14.0, 9.0));
        h.run_idle();
        let rect = app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .effects
            .freeze
            .as_ref()
            .unwrap()
            .rect;
        assert!((rect[0] - (0.2 + 14.0 / (640.0 * 0.4 * scale * 2.0))).abs() < 0.003);
        assert_undo(&mut h, &before, undo);
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
    }
}
