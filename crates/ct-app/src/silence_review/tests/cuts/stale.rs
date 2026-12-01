use super::*;

#[test]
fn apply_rechecks_each_identity_without_an_intervening_poll_or_destructive_update() {
    let fixture = fixture::Fixture::new();
    for reason in 0..5 {
        let (ctx, mut app) = setup(&fixture);
        ready(&mut app, &ctx);
        choose_inward(&mut app);
        match reason {
            0 => app.doc = crate::document::Document::new(app.root_project().clone(), None),
            1 => {
                let original = app.root_project().clone();
                app.edit("Generated independent edit", |project| {
                    project.timeline.tracks[0].name = Some("Changed".into());
                    Ok(())
                });
                assert!(app.doc.editor.undo());
                assert_eq!(app.root_project(), &original);
            }
            2 => {
                let generation = app.media.get(MediaId(1)).unwrap().generation();
                app.media.reload_path(app.doc.root_project(), &fixture.path);
                assert_ne!(app.media.get(MediaId(1)).unwrap().generation(), generation);
            }
            3 => app.state.selection.clear(),
            _ => app.silence_review.settings.padding_ms += 1,
        }
        assert!(current_cut(&app).is_err(), "identity reason {reason}");
        assert!(!commands::Command::Apply.enabled(&app));
        assert_rejected_preserves_review(&mut app, &ctx);
        finish_assets(&mut app, &ctx);
    }
}
