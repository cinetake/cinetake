//! Paint-command coverage for the independent content and handle clip rectangles.
use super::*;

fn rectangles(shape: &egui::Shape, clip: Rect, out: &mut Vec<(Rect, Color32, Rect)>) {
    match shape {
        egui::Shape::Rect(rect) => out.push((rect.rect, rect.fill, clip)),
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                rectangles(shape, clip, out);
            }
        }
        _ => {}
    }
}

#[test]
fn enlarged_rest_picture_and_dimming_stay_inside_canvas_while_handles_use_padding() {
    let ctx = egui::Context::default();
    let mut app = EditorApp::new(&ctx, crate::app::tests::settings(), None, None);
    let id = app
        .add_annotation(ct_model::Annotation::text("Fixture"), Some(0), Time::ZERO)
        .unwrap();
    app.doc.editor.apply_untracked(|project| {
        let at = project.timeline.find(id).unwrap();
        let clip = &mut project.timeline.tracks[at.track].clips[at.index];
        clip.source = ct_model::ClipSource::Color([120, 80, 40, 255]);
        clip.transform.zoom_rest = Some(ct_model::zoom::ZoomRest {
            scale: 2.0,
            position: [300.0, -180.0],
        });
        clip.transform.scale.set_at(Time::ZERO, 2.0, true);
        clip.transform
            .position
            .set_at(Time::ZERO, [300.0, -180.0], true);
    });
    for zoom in [1.0, 2.0] {
        app.doc.editor.apply_untracked(|project| {
            let at = project.timeline.find(id).unwrap();
            let transform = &mut project.timeline.tracks[at.track].clips[at.index].transform;
            transform.scale.set_at(Time::ZERO, 2.0 * zoom, true);
            transform
                .position
                .set_at(Time::ZERO, [300.0 * zoom, -180.0 * zoom], true);
        });
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(320.0, 700.0))),
                ..Default::default()
            },
            |ui| {
                show(ui, &mut app, &Palette::DARK);
            },
        );
        output.textures_delta.clear();
        let mut painted = Vec::new();
        for shape in &output.shapes {
            rectangles(&shape.shape, shape.clip_rect, &mut painted);
        }
        let canvas = painted
            .iter()
            .find(|(_, fill, _)| *fill == Color32::BLACK)
            .unwrap()
            .0;
        let placeholder = painted
            .iter()
            .find(|(_, fill, _)| *fill == Color32::from_gray(70))
            .unwrap();
        assert!(
            !canvas.contains_rect(placeholder.0),
            "fixture must overflow the canvas"
        );
        assert_eq!(
            placeholder.2, canvas,
            "rest picture must not paint into handle padding"
        );
        let dimming: Vec<_> = painted
            .iter()
            .filter(|(_, fill, _)| *fill == Color32::from_black_alpha(150))
            .collect();
        if zoom > 1.0 {
            assert!(!dimming.is_empty());
        }
        for (_, _, clip) in dimming {
            assert_eq!(
                *clip, canvas,
                "zoom dimming must not paint into handle padding"
            );
        }
        let handle = painted
            .iter()
            .find(|(rect, fill, _)| *fill == Color32::WHITE && rect.size() == vec2(10.0, 10.0))
            .unwrap();
        assert!(
            handle.2.contains_rect(handle.0),
            "the entire visible handle must remain paintable"
        );
        if zoom == 1.0 {
            assert!(
                !canvas.contains_rect(handle.0),
                "full-frame handle must use its reserved padding"
            );
        }
    }
}
