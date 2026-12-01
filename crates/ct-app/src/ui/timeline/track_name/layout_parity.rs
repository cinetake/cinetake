use super::*;
use egui::{Context, Pos2, Rect, Vec2, epaint::Shape, vec2};

#[derive(Debug, PartialEq)]
struct Layout {
    hit: Rect,
    intrinsic: Option<Vec2>,
    text: Rect,
    glyphs: Vec<(char, Pos2)>,
}

fn sample(name: &str, standard: bool) -> Layout {
    let ctx = Context::default();
    let mut hit = Rect::NOTHING;
    let mut intrinsic = None;
    let output = ctx.run_ui(Default::default(), |ui| {
        ui.horizontal_centered(|ui| {
            let response = ui.add_sized(vec2(88.0, 24.0), |ui: &mut Ui| {
                if standard {
                    ui.add(
                        Label::new(RichText::new(name).strong().color(Color32::WHITE))
                            .truncate()
                            .sense(Sense::click()),
                    )
                } else {
                    let mut needs_cjk = false;
                    label(
                        ui,
                        name,
                        Color32::WHITE,
                        &FontState::default(),
                        &mut needs_cjk,
                    )
                }
            });
            hit = response.rect;
            intrinsic = response.intrinsic_size();
        });
    });
    let t = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.job.text == name => Some(t),
            _ => None,
        })
        .expect("the header label must produce its actual text shape");
    let text = t.galley.rect.translate(t.pos.to_vec2());
    let glyphs = t
        .galley
        .rows
        .iter()
        .flat_map(|row| {
            row.glyphs
                .iter()
                .map(move |g| (g.chr, g.pos + row.pos.to_vec2() + t.pos.to_vec2()))
        })
        .collect();
    output.drop_without_applying_deltas();
    Layout {
        hit,
        intrinsic,
        text,
        glyphs,
    }
}

#[test]
fn preserves_standard_truncated_label_layout_and_click_target() {
    for name in ["  Voice  ", "Original name with a long hidden tail"] {
        let expected = sample(name, true);
        assert!(expected.hit.is_positive() && expected.text.is_positive());
        assert!(!expected.glyphs.is_empty());
        assert_eq!(sample(name, false), expected, "track label {name:?}");
    }
}
