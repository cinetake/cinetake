use super::{fixture::*, *};

#[test]
fn no_multi_missing_selection_and_hidden_panel_release_retained_payload() {
    for case in 0..4 {
        let (_, mut app, id, group) = fixture();
        let held = get(&mut app, id).unwrap();
        let weak = Arc::downgrade(&held);
        drop(held);
        match case {
            0 => app.state.selection.clear(),
            1 => app.state.selection = vec![id, group],
            2 => app.doc.editor = ScopedEditor::new(Project::default()),
            3 => app.settings.show_properties = false,
            _ => unreachable!(),
        }
        retire(&mut app);
        assert!(
            weak.upgrade().is_none(),
            "case {case}: unshown payload remains retained"
        );
        assert!(
            get(&mut app, id).is_none(),
            "case {case}: no single visible current owner"
        );
    }
}

#[test]
fn complete_app_frame_retires_hidden_and_multi_selection_snapshots() {
    for hidden in [true, false] {
        let (ctx, mut app, id, group) = fixture();
        app_frame(&ctx, &mut app);
        let held = get(&mut app, id).unwrap();
        let weak = Arc::downgrade(&held);
        drop(held);
        if hidden {
            app.settings.show_properties = false;
        } else {
            app.state.selection = vec![id, group];
        }
        // No direct retire() call: this checks the actual complete app-frame wiring.
        app_frame(&ctx, &mut app);
        assert!(
            weak.upgrade().is_none(),
            "actual app frame retained a hidden inspector owner"
        );
    }
}

#[test]
fn offscreen_fullscreen_and_region_modes_retire_without_device_access() {
    for region in [false, true] {
        let (ctx, mut app, id, _) = fixture();
        let held = get(&mut app, id).unwrap();
        let weak = Arc::downgrade(&held);
        drop(held);
        if region {
            app.state
                .recorder_region
                .open(
                    &ctx,
                    ct_capture::region::Monitor {
                        id: "generated-offscreen-display".into(),
                        origin: [0, 0],
                        size: [1200, 1000],
                    },
                    [0, 0, 600, 400],
                    None,
                )
                .unwrap();
            assert!(app.state.recorder_region.owns_frame());
        } else {
            crate::ui::fullscreen_preview::toggle(&ctx, &mut app);
            assert!(app.state.fullscreen_preview.owns_frame());
        }
        // No native viewport/window backend consumes these generated egui commands.
        app_frame(&ctx, &mut app);
        assert!(
            weak.upgrade().is_none(),
            "early-return/review mode retained the snapshot"
        );
        assert!(get(&mut app, id).is_none());
    }
}
