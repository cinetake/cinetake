//! The real open Properties body must remain useful without owning unseen text.
use super::*;
use egui::collapsing_header::CollapsingState;

impl Fixture {
    pub fn opened_properties(&mut self) -> usize {
        let name = ct_i18n::tr("marker-clip-list");
        let mut bytes = 0_usize;
        let mut calls = 0;
        let mut open = false;
        let mut output = self.ctx.run_ui(input(), |ui| {
            ui.set_max_width(420.0);
            // Match the existing egui 0.36.2 header's vertical child and salt.
            // This fixture starts open, so there is no closing animation/setup.
            let id = ui
                .id()
                .with(egui::IdSalt::new("child"))
                .with(egui::IdSalt::new(name.as_str()));
            let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, true);
            state.set_open(true);
            state.store(ui.ctx());
            let (_, used) = crate::allocation::measure(|| {
                markers::properties(ui, &mut self.app, self.clip);
            });
            bytes = bytes.saturating_add(used);
            calls += 1;
            open = CollapsingState::load(ui.ctx(), id).is_some_and(|state| state.is_open());
        });
        output.textures_delta.clear();
        assert!(
            calls > 0 && open,
            "the actual persisted header must stay open"
        );
        let visible = format!(
            "{}  {VISIBLE}",
            Time::from_seconds(1.0).timecode(self.app.frame_rate())
        );
        for expected in [&name, &visible] {
            assert!(
                output.shapes.iter().any(|shape| paint::visible_text(
                    &shape.shape,
                    shape.clip_rect,
                    expected
                )),
                "the actual open Properties heading and first source-time row must paint: {expected}"
            );
        }
        assert!(
            !output
                .shapes
                .iter()
                .any(|shape| paint::visible_hidden(&shape.shape, shape.clip_rect)),
            "the generated large later labels must remain outside the actual Properties viewport"
        );
        assert!(
            !self.app.state.markers.open,
            "the measured local Properties body must not silently open the separate Marker window"
        );
        bytes
    }
}
