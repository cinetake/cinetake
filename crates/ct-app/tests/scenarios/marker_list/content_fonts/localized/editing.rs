use super::*;

pub(super) fn run() {
    host_fonts();
    for (language, suffix) in LANGUAGES {
        for paste in [false, true] {
            let mut h = fresh_localized(language);
            let fixture = Fixture::install(&mut h, 3);
            let address = fixture.nested.clone();
            locked_root(&mut h, &fixture);
            // Stored at child-source1, before ancestor source_in2. No resolved
            // row or flag for this address can prime fonts before the input.
            rename(
                &mut h,
                &address,
                Time::from_seconds(1.0),
                "ASCII local marker",
            );
            app(&mut h).state.markers.selected = Some(address.clone());
            ct_app::ui::markers::open(app(&mut h));
            h.remove_cursor();
            scale(&mut h, if paste { 1.5 } else { 1.0 });
            assert!(
                app(&mut h)
                    .project()
                    .timeline
                    .resolved_markers()
                    .iter()
                    .all(|marker| marker.address != address)
            );
            assert!(!app(&mut h).settings.show_properties);
            assert_unloaded(&h, "localized ASCII marker before independent first input");
            let name = tr("marker-label");
            let field = h.get_by_role_and_label(Role::TextInput, &name);
            assert!(
                !field.accesskit_node().is_disabled(),
                "a locked equal-ID root clip must not disable this other nested owner"
            );
            assert_eq!(field.value().as_deref(), Some("ASCII local marker"));
            let before = app(&mut h).root_project().clone();
            let document = app(&mut h).doc.instance_id();
            let undo = app(&mut h).doc.editor.undo_id();
            let path = app(&mut h).doc.editor.path().to_vec();
            h.get_by_role_and_label(Role::TextInput, &name).click();
            h.key_press_modifiers(Modifiers::COMMAND, Key::A);
            if paste {
                h.event(egui::Event::Paste(CJK.to_owned()));
            } else {
                h.get_by_role_and_label(Role::TextInput, &name)
                    .type_text(CJK);
            }
            settle(&mut h);
            let expected = expected_label(&before, &address, CJK);
            for ppp in [1.0, 1.5] {
                scale(&mut h, ppp);
                let field = h.get_by_role_and_label(Role::TextInput, &name);
                let rect = field.rect();
                assert_eq!(field.value().as_deref(), Some(CJK));
                assert!(rect.is_positive() && h.ctx.viewport_rect().contains_rect(rect));
                assert!(
                    painted_text(&h, CJK, rect),
                    "the actual localized TextInput must paint"
                );
                readable(&h, language);
                assert!(
                    app(&mut h).root_project() == &expected,
                    "input/scale changes only the addressed nested label, never clocks/locks/styles"
                );
                assert_eq!(app(&mut h).state.markers.selected.as_ref(), Some(&address));
                assert_eq!(app(&mut h).doc.instance_id(), document);
                assert_eq!(app(&mut h).doc.editor.path(), path);
                assert_eq!(fixture.marker(&mut h, &address).0, Time::from_seconds(1.0));
            }
            one_undo_redo(&mut h, &before, &expected, undo);
            let route = if paste { "paste" } else { "typing" };
            screenshot(&mut h, &format!("phase13-marker-font-{route}-{suffix}"));
        }
    }
}
