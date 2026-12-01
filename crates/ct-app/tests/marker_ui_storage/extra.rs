//! Separate direct marker-Properties and actual shared command predicates.
use super::*;
use egui::collapsing_header::CollapsingState;

impl Fixture {
    pub fn closed_properties(&mut self) -> usize {
        let name = ct_i18n::tr("marker-clip-list");
        let mut bytes = 0_usize;
        let mut calls = 0;
        let mut closed = false;
        let mut output = self.ctx.run_ui(input(), |ui| {
            ui.set_max_width(420.0);
            // egui 0.36.2 shows CollapsingHeader inside a vertical child UI,
            // then uses its prehashed text salt for the persisted state.
            // Seed that actual header before the first measured paint. A raw
            // parent/text ID would close an unrelated state and leave it open.
            let id = ui
                .id()
                .with(egui::IdSalt::new("child"))
                .with(egui::IdSalt::new(name.as_str()));
            let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, false);
            state.set_open(false);
            state.store(ui.ctx());
            let (_, used) = crate::allocation::measure(|| {
                markers::properties(ui, &mut self.app, self.clip);
            });
            bytes = bytes.saturating_add(used);
            calls += 1;
            closed = CollapsingState::load(ui.ctx(), id).is_some_and(|state| !state.is_open());
        });
        output.textures_delta.clear();
        assert!(
            calls > 0 && closed,
            "the actual persisted header must remain closed"
        );
        assert!(
            output
                .shapes
                .iter()
                .any(|s| paint::visible_text(&s.shape, s.clip_rect, &name)),
            "the real closed Properties heading must be painted"
        );
        let visible = format!(
            "{}  {VISIBLE}",
            Time::from_seconds(1.0).timecode(self.app.frame_rate())
        );
        assert!(
            !output
                .shapes
                .iter()
                .any(|s| paint::visible_text(&s.shape, s.clip_rect, &visible)),
            "closed Properties must not paint even the first marker button"
        );
        bytes
    }

    pub fn command_eligibility(&mut self) -> usize {
        use markers::commands::Command;
        let (enabled, bytes) = crate::allocation::measure(|| {
            (
                Command::OpenSelected.enabled(&self.app),
                Command::RemoveSelected.enabled(&self.app),
            )
        });
        assert_eq!(
            enabled,
            (true, true),
            "the real selected visible marker remains actionable"
        );
        let selected = self.app.state.markers.selected.take().unwrap();
        assert!(!Command::OpenSelected.enabled(&self.app));
        assert!(!Command::RemoveSelected.enabled(&self.app));
        let mut missing = selected.clone();
        missing.id = MarkerId(u64::MAX);
        self.app.state.markers.selected = Some(missing);
        assert!(!Command::OpenSelected.enabled(&self.app));
        assert!(!Command::RemoveSelected.enabled(&self.app));
        self.app.state.markers.selected = Some(selected);
        bytes
    }
}
