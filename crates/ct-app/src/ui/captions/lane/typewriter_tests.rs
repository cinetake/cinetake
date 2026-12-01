//! Existing lane controller clocks: whole moves keep phase, start trims shift it.
use super::*;
use ct_model::{
    Project,
    captions::{CaptionFade, CaptionTypewriter},
};

#[test]
fn lane_move_and_start_trim_keep_typewriter_and_fade_phases_with_one_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = egui::Context::default();
    for edge in [0, -1] {
        let mut project = Project::default();
        let id = project.timeline.captions.add(
            Time::from_millis(1000),
            Time::from_millis(3000),
            "Exact text".into(),
        );
        let cue = project.timeline.captions.cue_mut(id).unwrap();
        cue.fade = Some(CaptionFade::preset(Time::from_millis(2000)));
        cue.typewriter = Some(CaptionTypewriter::preset(Time::from_millis(2000)));
        cue.identifier = Some("imported-id".into());
        cue.settings = "align:start".into();
        let original = cue.clone();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        app.doc = crate::document::Document::new(project.clone(), None);
        super::super::select(&mut app, Some(id));
        app.state.timeline.pixels_per_second = 1000.0;
        app.state.timeline.captions.drag = Some(Drag {
            id,
            origin: pos2(200.0, 40.0),
            start: original.start,
            end: original.end,
            edge,
        });
        // Feed the already-started lane gesture a new position. Releasing this
        // synthetic pointer finishes the ordinary existing one-Undo controller.
        ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::PointerMoved(pos2(300.0, 40.0))],
                ..Default::default()
            },
            |ui| {
                show(
                    ui,
                    &mut app,
                    Rect::from_min_max(pos2(100.0, 20.0), pos2(1200.0, 70.0)),
                    Rect::from_min_max(pos2(0.0, 20.0), pos2(100.0, 70.0)),
                    &Palette::DARK,
                );
            },
        )
        .drop_without_applying_deltas();
        let changed = app.project().timeline.captions.cue(id).unwrap();
        assert_eq!(changed.start, Time::from_millis(1100));
        assert_eq!(
            changed.end,
            Time::from_millis(if edge == 0 { 3100 } else { 3000 })
        );
        assert_eq!(changed.text, original.text);
        assert_eq!(changed.identifier, original.identifier);
        assert_eq!(changed.settings, original.settings);
        if edge == 0 {
            assert_eq!(changed.fade, original.fade);
            assert_eq!(changed.typewriter, original.typewriter);
        } else {
            let local = changed.start - original.start;
            assert_eq!(
                changed.fade.as_ref().unwrap().opacity_at(Time::ZERO),
                original.fade.as_ref().unwrap().opacity_at(local)
            );
            assert_eq!(
                changed.typewriter.as_ref().unwrap().progress_at(Time::ZERO),
                original.typewriter.as_ref().unwrap().progress_at(local)
            );
        }
        assert!(app.state.timeline.captions.drag.is_none());
        assert!(app.doc.editor.undo());
        assert_eq!(app.root_project(), &project);
        assert!(!app.doc.editor.can_undo());
    }
}
