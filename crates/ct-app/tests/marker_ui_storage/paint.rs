use super::*;
use egui::{Color32, FullOutput, Pos2, epaint::Shape};

impl Fixture {
    pub fn warm(&mut self, surface: Surface) {
        let _ = self.render(surface);
    }

    pub fn paint(&mut self, surface: Surface) -> usize {
        let (bytes, output) = self.render(surface);
        match surface {
            Surface::List => {
                let expected = format!(
                    "{} · {} · {VISIBLE}",
                    Time::from_seconds(1.0).timecode(self.app.frame_rate()),
                    ct_i18n::tr("marker-scope-clip")
                );
                assert!(
                    output
                        .shapes
                        .iter()
                        .any(|s| visible_text(&s.shape, s.clip_rect, &expected)),
                    "the actual marker row must be visibly painted, not just its selected editor"
                );
                assert!(
                    !output
                        .shapes
                        .iter()
                        .any(|s| visible_hidden(&s.shape, s.clip_rect)),
                    "large later labels must be outside the list's actual painter clip"
                );
            }
            Surface::Flags => {
                let tracks = &self.app.project().timeline.tracks;
                let track_count = tracks.len();
                let track = &tracks[0];
                let at =
                    self.app
                        .state
                        .timeline
                        .screen_pos(Time::from_seconds(1.0), 0, track_count)
                        + vec2(0.0, track.display_height() / 2.0 - 11.5);
                let viewport = self.ctx.viewport_rect();
                assert!(
                    viewport.contains(at),
                    "the visible marker must be inside the viewport"
                );
                let hidden =
                    self.app
                        .state
                        .timeline
                        .screen_pos(Time::from_seconds(600.0), 0, track_count);
                assert!(
                    hidden.x > viewport.right(),
                    "hidden labels belong to offscreen flags"
                );
                assert!(
                    output
                        .shapes
                        .iter()
                        .any(|s| visible_flag(&s.shape, s.clip_rect, at)),
                    "the actual filled clip-marker flag must be painted at the visible source point"
                );
                assert!(
                    !self.app.state.markers.open,
                    "lane measurement excludes the marker window"
                );
            }
        }
        bytes
    }

    fn render(&mut self, surface: Surface) -> (usize, FullOutput) {
        let mut bytes = 0_usize;
        let mut calls = 0;
        let mut output = self.ctx.run_ui(input(), |ui| {
            let (_, used) = crate::allocation::measure(|| match surface {
                Surface::List => markers::editor::show(ui, &mut self.app),
                Surface::Flags => timeline::show(ui, &mut self.app),
            });
            bytes = bytes.saturating_add(used);
            calls += 1;
        });
        // This direct offscreen pass has no uploader. Clear deltas before any
        // assertions, so failed oracles cannot cause a second FullOutput panic.
        output.textures_delta.clear();
        assert!(calls > 0, "real marker widgets must execute");
        (bytes, output)
    }
}

pub(super) fn visible_text(shape: &Shape, clip: Rect, expected: &str) -> bool {
    match shape {
        Shape::Text(text) => {
            text.galley.job.text == expected
                && clip.intersect(shape.visual_bounding_rect()).is_positive()
        }
        Shape::Vec(shapes) => shapes
            .iter()
            .any(|shape| visible_text(shape, clip, expected)),
        _ => false,
    }
}

fn visible_flag(shape: &Shape, clip: Rect, at: Pos2) -> bool {
    match shape {
        Shape::Path(path) => {
            let bounds = shape.visual_bounding_rect();
            path.fill == Color32::from_rgb(0x2D, 0xD4, 0xBF)
                && path.points.len() == 5
                && (bounds.width() - 10.0).abs() < 0.1
                && (bounds.height() - 11.0).abs() < 0.1
                && clip.intersect(bounds).contains(at)
        }
        Shape::Vec(shapes) => shapes.iter().any(|shape| visible_flag(shape, clip, at)),
        _ => false,
    }
}

pub(super) fn visible_hidden(shape: &Shape, clip: Rect) -> bool {
    match shape {
        Shape::Text(text) => {
            text.galley.job.text.contains("Hidden marker ")
                && clip.intersect(shape.visual_bounding_rect()).is_positive()
        }
        Shape::Vec(shapes) => shapes.iter().any(|shape| visible_hidden(shape, clip)),
        _ => false,
    }
}
