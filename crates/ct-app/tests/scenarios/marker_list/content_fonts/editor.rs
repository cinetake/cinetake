use super::*;

pub(super) fn run(paste: bool) {
    host_fonts();
    {
        let mut h = fresh();
        let fixture = Fixture::install(&mut h, 3);
        let address = fixture.address(0);
        // This valid stored point precedes source_in=10. It remains editable but
        // has neither a resolved list row nor a timeline flag to load its font.
        rename(&mut h, &address, Time::from_seconds(9.0), "ASCII");
        ct_app::ui::markers::open_clip(app(&mut h), fixture.clip, fixture.markers[0]);
        settle(&mut h);
        assert!(
            app(&mut h)
                .project()
                .timeline
                .resolved_markers()
                .iter()
                .all(|m| m.address != address)
        );
        assert!(!app(&mut h).settings.show_properties);
        assert_unloaded(&h, "ASCII editor before first input");
        let before = app(&mut h).root_project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        let document = app(&mut h).doc.instance_id();
        let field = tr("marker-label");
        h.get_by_role_and_label(Role::TextInput, &field).click();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        if paste {
            h.event(egui::Event::Paste(CJK.to_owned()));
        } else {
            h.get_by_role_and_label(Role::TextInput, &field)
                .type_text(CJK);
        }
        settle(&mut h);
        let rect = h.get_by_role_and_label(Role::TextInput, &field).rect();
        assert!(rect.is_positive() && h.ctx.viewport_rect().contains_rect(rect));
        assert_eq!(
            h.get_by_role_and_label(Role::TextInput, &field)
                .value()
                .as_deref(),
            Some(CJK)
        );
        assert!(
            painted_text(&h, CJK, rect),
            "the actual single-line label editor paints the entered value"
        );
        let mut expected = before.clone();
        let place = expected.timeline.find(fixture.clip).unwrap();
        expected.timeline.tracks[place.track].clips[place.index]
            .markers
            .iter_mut()
            .find(|m| m.id == fixture.markers[0])
            .unwrap()
            .label = CJK.to_owned();
        assert!(
            app(&mut h).root_project() == &expected,
            "first input changes only this marker label, preserving its exact outside-trim source time"
        );
        assert_eq!(app(&mut h).state.markers.selected.as_ref(), Some(&address));
        assert_eq!(app(&mut h).doc.instance_id(), document);
        glyphs(
            &h,
            if paste {
                "first marker label Paste"
            } else {
                "first marker label typing"
            },
        );
        app(&mut h).finish_live_edit();
        let edited = app(&mut h).doc.editor.undo_id();
        assert_ne!(edited, undo);
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert!(app(&mut h).root_project() == &before);
        assert_eq!(
            app(&mut h).doc.editor.undo_id(),
            undo,
            "one input gesture adds exactly one Undo"
        );
        app(&mut h).state.run(Action::Redo);
        h.run_idle();
        assert!(app(&mut h).root_project() == &expected);
        assert_eq!(app(&mut h).doc.editor.undo_id(), edited);
        screenshot(
            &mut h,
            if paste {
                "phase13-marker-content-font-paste-en"
            } else {
                "phase13-marker-content-font-typing-en"
            },
        );
    }
}
