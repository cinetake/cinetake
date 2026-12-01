use super::*;

pub(super) fn run() {
    host_fonts();
    for (language, suffix) in LANGUAGES {
        let mut h = fresh_localized(language);
        let fixture = Fixture::install(&mut h, 3);
        let address = fixture.nested.clone();
        let text = format!("{CJK}\nFull nested source label – Größe / Источник");
        rename(&mut h, &address, Time::from_seconds(5.0), &text);
        // Lock the real containing root track. Visibility must remain readable,
        // while selecting the row must preserve the existing disabled editor.
        app(&mut h)
            .edit("Lock nested marker owner", |project| {
                let place = project.timeline.find(address.path[0]).unwrap();
                project.timeline.tracks[place.track].locked = true;
                Ok(())
            })
            .unwrap();
        h.remove_cursor();
        assert_unloaded(&h, "nested metadata before the localized row is shown");
        ct_app::ui::markers::open(app(&mut h));
        assert!(app(&mut h).state.markers.selected.is_none());
        let before = Snapshot::take(&mut h);
        settle(&mut h);
        for ppp in [1.0, 1.5] {
            h.remove_cursor();
            scale(&mut h, ppp);
            let full = fixture.row_label(&mut h, &address);
            h.get_by_role_and_label(Role::Button, &full).scroll_to_me();
            h.remove_cursor();
            settle(&mut h);
            let row = h.get_by_role_and_label(Role::Button, &full).rect();
            let first = full.lines().next().unwrap();
            assert!(row.is_positive() && row.height() <= 40.0);
            assert!(h.ctx.viewport_rect().contains_rect(row));
            assert!(
                painted_text(&h, first, row),
                "the actual nested first line must paint"
            );
            assert!(
                app(&mut h).state.markers.selected.is_none(),
                "no selected editor primes fonts"
            );
            readable(&h, language);
            before.assert_same(&mut h);
            h.hover_at(row.center());
            for _ in 0..6 {
                h.step();
            }
            assert!(
                painted_text(&h, &full, h.ctx.viewport_rect()),
                "the actual opened tooltip must retain its complete multiline label"
            );
            before.assert_same(&mut h);
            if ppp == 1.5 {
                screenshot(&mut h, &format!("phase13-marker-font-row-tooltip-{suffix}"));
            }
        }
        h.remove_cursor();
        h.step();
        h.run_idle();
        let full = fixture.row_label(&mut h, &address);
        h.get_by_role_and_label(Role::Button, &full).click();
        settle(&mut h);
        assert_eq!(app(&mut h).state.markers.selected.as_ref(), Some(&address));
        let name = tr("marker-label");
        let field = h.get_by_role_and_label(Role::TextInput, &name);
        assert!(
            field.accesskit_node().is_disabled(),
            "the real ancestor lock remains effective"
        );
        assert_eq!(field.value().as_deref(), Some(text.as_str()));
        readable(&h, language);
        before.assert_same(&mut h);
    }
}
