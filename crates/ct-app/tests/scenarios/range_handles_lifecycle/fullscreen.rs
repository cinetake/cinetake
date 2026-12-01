use super::*;

pub fn flow() {
    for released in [true, false] {
        let (project, selected) = project();
        let mut h = harness_for(project, selected);
        let held = hold_start(&mut h);
        let range = app(&mut h).state.timeline.range;
        let before = model(&mut h);
        let playhead = app(&mut h).state.playhead;
        assert!(ct_app::ui::fullscreen_preview::can_open(app(&mut h)));
        // The ordinary shortcut/command is allowed for this non-editing drag.
        h.key_press(Key::F11);
        h.step();
        h.step();
        assert!(app(&mut h).state.fullscreen_preview.is_open());
        assert!(
            h.query_by_role_and_label(Role::Button, "Range start")
                .is_none()
        );
        assert_eq!(app(&mut h).state.timeline.range, range);
        if released {
            // Timeline continuation is not called on this release pass.
            h.event(egui::Event::PointerButton {
                pos: held,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            });
            h.step();
        }
        let elsewhere = held + egui::vec2(95.0, 0.0);
        h.hover_at(elsewhere);
        h.step();
        assert_eq!(h.ctx.input(|input| input.pointer.primary_down()), !released);
        assert_eq!(app(&mut h).state.timeline.range, range);
        h.key_press(Key::Escape);
        h.step();
        h.step();
        assert!(!app(&mut h).state.fullscreen_preview.is_open());
        assert!(
            h.query_by_role_and_label(Role::Button, "Range start")
                .is_some()
        );
        assert_eq!(
            app(&mut h).state.timeline.range,
            range,
            "fullscreen must not replay a stale endpoint delta; released={released}"
        );
        assert!(
            !app(&mut h).state.timeline.is_dragging(),
            "timeline controller survived fullscreen ownership; released={released}"
        );
        assert_eq!(app(&mut h).state.playhead, playhead);
        assert_eq!(model(&mut h), before);
        if !released {
            release(&mut h, elsewhere);
        } else {
            h.run_idle();
        }
        assert_eq!(app(&mut h).state.timeline.range, range);
    }
}
