use super::*;

pub fn flow() {
    for reason in 0..5 {
        let (project, selected) = project();
        let mut h = harness_for(project, selected);
        if reason == 1 {
            app(&mut h).edit("Generated prior edit", |project| {
                project.timeline.tracks[0].name = Some("Before range drag".into());
                Ok(())
            });
            h.run_idle();
        }
        let held = hold_start(&mut h);
        match reason {
            0 => {
                let same_ids = app(&mut h).root_project().clone();
                let old = app(&mut h).doc.instance_id();
                app(&mut h).doc = Document::new(same_ids, None);
                assert_ne!(app(&mut h).doc.instance_id(), old);
            }
            1 => {
                let epoch = app(&mut h).doc.editor.identity_epoch();
                assert!(app(&mut h).doc.editor.undo());
                assert_ne!(app(&mut h).doc.editor.identity_epoch(), epoch);
            }
            2 => app(&mut h).state.timeline.range = Some((t(2.0), t(4.0))),
            3 => {
                app(&mut h).edit("Generated intervening edit", |project| {
                    project.timeline.tracks[0].name = Some("Changed during range drag".into());
                    Ok(())
                });
            }
            _ => {
                // Exercise the actual document-load/reset route with recycled IDs.
                let same_ids = app(&mut h).root_project().clone();
                app(&mut h).perform(ct_app::app::Pending::FromTemplate(Box::new(same_ids)));
                app(&mut h).state.timeline.range = Some((t(2.0), t(4.0)));
            }
        }
        let range = app(&mut h).state.timeline.range;
        let before = model(&mut h);
        let revision = app(&mut h).doc.editor.revision();
        let selection = app(&mut h).state.selection.clone();
        let playhead = app(&mut h).state.playhead;
        let moved = held + egui::vec2(65.0, 0.0);
        h.hover_at(moved);
        h.step();
        assert!(h.ctx.input(|input| input.pointer.primary_down()));
        assert_eq!(
            app(&mut h).state.timeline.range,
            range,
            "owner reason {reason}"
        );
        assert!(
            !app(&mut h).state.timeline.is_dragging(),
            "owner reason {reason}"
        );
        assert_eq!(app(&mut h).state.selection, selection);
        assert_eq!(app(&mut h).state.playhead, playhead);
        assert_eq!(model(&mut h), before);
        assert_eq!(app(&mut h).doc.editor.revision(), revision);
        release(&mut h, moved);
        assert_eq!(app(&mut h).state.timeline.range, range);
    }
}

pub fn release_flow() {
    let (project, selected) = project();
    let mut h = harness_for(project, selected);
    let held = hold_start(&mut h);
    let range = app(&mut h).state.timeline.range;
    let before = model(&mut h);
    h.event(egui::Event::PointerButton {
        pos: held,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.event(egui::Event::PointerGone);
    h.step();
    h.step();
    // egui keeps interact_pos during the release pass, then clears it next pass.
    assert!(!h.ctx.input(|input| input.pointer.primary_down()));
    assert!(h.ctx.input(|input| input.pointer.interact_pos().is_none()));
    assert!(!app(&mut h).state.timeline.is_dragging());
    assert_eq!(app(&mut h).state.timeline.range, range);
    h.hover_at(held + egui::vec2(90.0, 0.0));
    h.step();
    h.run_idle();
    assert_eq!(app(&mut h).state.timeline.range, range);
    assert_eq!(model(&mut h), before);
    assert!(!app(&mut h).state.timeline.is_dragging());
}
