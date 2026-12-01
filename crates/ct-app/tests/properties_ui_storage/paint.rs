use super::*;
use egui::epaint::Shape;

impl Fixture {
    pub fn paint(&mut self) -> usize {
        let mut bytes = 0_usize;
        let mut calls = 0;
        let mut output = self.ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 1000.0))),
                ..Default::default()
            },
            |ui| {
                let (_, used) = crate::allocation::measure(|| properties::show(ui, &mut self.app));
                bytes = bytes.saturating_add(used);
                calls += 1;
            },
        );
        // The direct egui pass has no GPU uploader. Clear even before a failed
        // oracle so a FullOutput drop cannot mask the intended assertion.
        output.textures_delta.clear();
        assert!(calls > 0);
        for expected in [
            OWNER.to_owned(),
            ct_i18n::tr("panel-properties"),
            ct_i18n::tr("prop-transform"),
        ] {
            assert!(
                output.shapes.iter().any(|shape| visible(
                    &shape.shape,
                    shape.clip_rect,
                    |text| text == expected
                )),
                "actual selected Properties controls must paint: {expected}"
            );
        }
        // Own marker rows may show their short first line. The large second
        // line remains hidden without a tooltip; do not fake an empty marker Vec.
        assert!(
            !output
                .shapes
                .iter()
                .any(|shape| visible(&shape.shape, shape.clip_rect, |text| text
                    .contains("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"))),
            "the hidden second-line payload must not be painted"
        );
        if matches!(
            self.app.project().timeline.clip(self.owner).unwrap().source,
            ClipSource::Group(_)
        ) {
            assert!(
                !output
                    .shapes
                    .iter()
                    .any(|shape| visible(&shape.shape, shape.clip_rect, |text| text
                        .contains(CHILD_PREFIX))),
                "the Group child's marker text must not be presented by its wrapper inspector"
            );
        }
        bytes
    }
}

fn visible(shape: &Shape, clip: Rect, matches: impl Fn(&str) -> bool + Copy) -> bool {
    match shape {
        Shape::Text(text) => {
            matches(&text.galley.job.text)
                && clip.intersect(shape.visual_bounding_rect()).is_positive()
        }
        Shape::Vec(shapes) => shapes.iter().any(|shape| visible(shape, clip, matches)),
        _ => false,
    }
}
