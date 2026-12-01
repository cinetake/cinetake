use super::*;
use ct_app::{theme::Palette, ui::captions};
use egui::{FullOutput, Rect, epaint::Shape, pos2, vec2};

impl Fixture {
    pub fn paint(&mut self, surface: Surface) -> usize {
        let mut bytes = 0_usize;
        let mut calls = 0;
        let mut output = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 1000.0))),
                ..Default::default()
            },
            |ui| {
                let (_, used) = crate::allocation::measure(|| match surface {
                    Surface::Drawer => {
                        ui.set_max_width(520.0);
                        captions::show(ui, &mut self.app, &Palette::DARK);
                    }
                    Surface::Lane => captions::lane::show(
                        ui,
                        &mut self.app,
                        Rect::from_min_max(pos2(100.0, 40.0), pos2(760.0, 80.0)),
                        Rect::from_min_max(pos2(0.0, 40.0), pos2(100.0, 80.0)),
                        &Palette::DARK,
                    ),
                });
                bytes = bytes.saturating_add(used);
                calls += 1;
            },
        );
        // Nothing uploads these offscreen-pass textures. Clear before assertions
        // so an oracle failure cannot trigger FullOutput's unapplied-delta panic.
        output.textures_delta.clear();
        assert!(calls > 0, "the real widget function must execute");
        let expected = match surface {
            Surface::Drawer => {
                format!("{} · {VISIBLE}", Time::ZERO.timecode(self.app.frame_rate()))
            }
            Surface::Lane => VISIBLE.to_owned(),
        };
        assert!(
            visible_text(&output, &expected),
            "{surface:?} must paint the actual small visible caption, not just an empty panel"
        );
        bytes
    }
}

fn visible_text(output: &FullOutput, expected: &str) -> bool {
    output
        .shapes
        .iter()
        .any(|clipped| text_in_shape(&clipped.shape, clipped.clip_rect, expected))
}

fn text_in_shape(shape: &Shape, clip: Rect, expected: &str) -> bool {
    match shape {
        Shape::Text(text) => {
            let visible = clip.intersect(shape.visual_bounding_rect());
            text.galley.job.text == expected && visible.width() > 0.0 && visible.height() > 0.0
        }
        Shape::Vec(shapes) => shapes
            .iter()
            .any(|shape| text_in_shape(shape, clip, expected)),
        _ => false,
    }
}
