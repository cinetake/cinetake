use super::*;

#[test]
fn late_linked_lock_rolls_back_the_already_valid_later_cut() {
    let fixture = fixture::BatchFixture::new();
    let (ctx, mut app) = setup(&fixture);
    let selected = app.state.selection[0];
    let mut project = app.root_project().clone();
    while project.timeline.tracks.len() < 3 {
        project.timeline.add_track(project.timeline.tracks.len());
    }
    let first = project
        .timeline
        .insert_clip(1, color(ms(5_000), ms(500)))
        .unwrap();
    let locked = project
        .timeline
        .insert_clip(2, color(ms(5_000), ms(500)))
        .unwrap();
    project.timeline.link_clips(&[first, locked]).unwrap();
    project.timeline.tracks[2].locked = true;
    replace(&mut app, &ctx, project, selected);
    analyzed(&mut app, &ctx);
    two_marks(&mut app);
    let original = app.root_project().clone();
    let mut witness = original.clone();
    witness
        .timeline
        .delete_range(ms(6_850), ms(6_950), None, true)
        .unwrap();
    assert_ne!(
        witness, original,
        "the first tentative step really changes content"
    );
    assert_eq!(
        witness
            .timeline
            .delete_range(ms(5_050), ms(5_150), None, true),
        Err(ct_model::EditError::Locked)
    );
    assert!(
        can_apply(&app).is_ok(),
        "enabled query does not simulate transactions"
    );
    rejected(&mut app, BatchError::Edit);
    assert!(
        app.state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.is_error)
    );
}

#[test]
fn evolving_submillisecond_island_rejects_atomically_but_exact_minimum_survives() {
    let fixture = fixture::BatchFixture::new();
    for below in [true, false] {
        let (ctx, mut app) = setup(&fixture);
        analyzed(&mut app, &ctx);
        // Adversarial candidate metadata inside a genuinely analyzed quiet span.
        // The 10 ms native detector does not claim to emit this sub-window split.
        let later = ms(5_101) - Time::from_ticks(i64::from(below));
        app.silence_review.ranges = vec![ms(5_020)..ms(5_100), later..ms(5_180)];
        mark(&mut app, 0, ms(5_020)..ms(5_100));
        mark(&mut app, 1, later..ms(5_180));
        let original = app.root_project().clone();
        assert!(can_apply(&app).is_ok());
        if below {
            rejected(&mut app, BatchError::Cut(CutError::Fragment));
        } else {
            apply_marked(&mut app).unwrap();
            let clips = &app.project().timeline.tracks[0].clips;
            assert_eq!(clips[1].duration, ms(1));
            assert_eq!(clips[1].source_in, ms(700));
            assert!(app.doc.editor.undo());
            assert_eq!(app.root_project(), &original);
            assert!(!app.doc.editor.can_undo());
        }
    }
}

#[test]
fn malformed_saved_ranges_and_overlap_are_rejected_before_any_edit() {
    let fixture = fixture::BatchFixture::new();
    for variant in 0..4 {
        let (ctx, mut app) = setup(&fixture);
        analyzed(&mut app, &ctx);
        two_marks(&mut app);
        // Corrupt private state only to exercise Apply's defensive validation.
        match variant {
            0 => {
                app.silence_review
                    .marked
                    .ranges
                    .insert(usize::MAX, ms(5_050)..ms(5_150));
            }
            1 => {
                app.silence_review
                    .marked
                    .ranges
                    .insert(0, ms(5_050)..ms(5_050));
            }
            2 => {
                app.silence_review
                    .marked
                    .ranges
                    .insert(0, ms(4_999)..ms(5_150));
            }
            _ => {
                app.silence_review.ranges[2] = ms(5_000)..ms(5_200);
                app.silence_review
                    .marked
                    .ranges
                    .insert(2, ms(5_100)..ms(5_180));
            }
        }
        rejected(
            &mut app,
            if variant == 3 {
                BatchError::Overlap
            } else {
                BatchError::Cut(CutError::Range)
            },
        );
    }
}
