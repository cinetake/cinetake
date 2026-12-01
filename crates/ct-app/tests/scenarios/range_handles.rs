//! Real endpoint pointer interaction; all media is generated in memory.
use super::*;
use ct_model::{Clip, ClipId, ClipSource, Project, Time};
use egui::accesskit::Role;

#[path = "range_handles/support.rs"]
mod support;
use support::*;

#[path = "range_handles/edges.rs"]
mod edges;
#[path = "range_handles/interference.rs"]
mod interference;
#[path = "range_handles/quiet.rs"]
mod quiet;

pub fn geometry_flow() {
    edges::flow();
    interference::flow();
}
pub fn quiet_flow() {
    quiet::flow();
}

pub fn flow() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let id = install(&mut h);
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        let original = (
            Time::from_seconds(1.0) + Time(1),
            Time::from_seconds(4.0) + Time(1),
        );
        configure(&mut h, original, 150.0, 0.0);
        assert_eq!(app(&mut h).state.selection, vec![id]);
        let snapshot = Snapshot::take(&mut h);
        for start in [true, false] {
            let rect = grip(&h, start);
            assert!(h.ctx.viewport_rect().contains_rect(rect));
            // Press away from the actual endpoint; a click must not round either
            // exact tick or fall through to the ruler's playhead action.
            let press = rect.center() + egui::vec2(rect.width() * 0.2, 0.0);
            press_at(&mut h, press);
            assert_eq!(app(&mut h).state.timeline.range, Some(original));
            release_at(&mut h, press);
            assert_eq!(app(&mut h).state.timeline.range, Some(original));
            snapshot.assert_unchanged(&mut h);
        }

        // Dragging is measured from the accessible hit region, not from a
        // production drawing helper. Both roles are independently exercised.
        move_edge(&mut h, true, 75.0);
        assert_eq!(
            app(&mut h).state.timeline.range,
            Some((Time::from_seconds(1.5), original.1))
        );
        snapshot.assert_unchanged(&mut h);
        move_edge(&mut h, false, -75.0);
        assert_eq!(
            app(&mut h).state.timeline.range,
            Some((Time::from_seconds(1.5), Time::from_seconds(3.5)))
        );
        snapshot.assert_unchanged(&mut h);
        screenshot(&mut h, &format!("phase13-range-handles-{suffix}"));
    }
}
