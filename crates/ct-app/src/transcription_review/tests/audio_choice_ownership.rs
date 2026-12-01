//! Direct command ownership using the existing injected-worker fixture.
//! Extra stream metadata is declared solely for controller admission; this file
//! does not claim that its one-stream generated WAV contains the second stream.
use super::*;
use crate::ui::audio_stream::Request;

fn two_streams(fixture: &Fixture) -> (Context, EditorApp) {
    let (ctx, mut app) = fixture.app();
    app.edit("Declared second stream for ownership", |project| {
        let mut second = project.media[0].info.audio[0].clone();
        second.index = 1;
        second.title = Some("Same title".into());
        project.media[0].info.audio[0].title = Some("Same title".into());
        project.media[0].info.audio.push(second);
        Ok(())
    })
    .unwrap();
    app.media.reset_for(app.doc.root_project());
    assert!(Request::capture(&app).is_some());
    (ctx, app)
}

fn set_name(project: &mut Project, id: ct_model::ClipId, name: Option<String>) {
    let at = project.timeline.find(id).unwrap();
    project.timeline.tracks[at.track].clips[at.index].name = name;
}

fn bound(app: &EditorApp) -> Option<usize> {
    match app
        .project()
        .timeline
        .clip(app.state.selection[0])
        .unwrap()
        .source
    {
        ClipSource::Media { audio_stream, .. } => audio_stream,
        _ => panic!("fixture must remain Media"),
    }
}

#[test]
fn choice_rejects_equal_numbered_equal_content_editor_replacement() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (_, mut app) = two_streams(&fixture);
    let request = Request::capture(&app).unwrap();
    let before = history(&app);
    let epoch = app.doc.editor.identity_epoch();
    let owner = app.doc.editor.owner();
    let path = app.doc.editor.path().to_vec();
    let selection = app.state.selection.clone();
    app.doc.editor = app.doc.editor.clone();
    assert_eq!(history(&app), before);
    assert_eq!(app.doc.editor.identity_epoch(), epoch);
    assert_eq!(app.doc.editor.path(), path);
    assert_eq!(app.state.selection, selection);
    assert_ne!(app.doc.editor.owner(), owner);
    assert!(
        !request.execute(&mut app, 1),
        "old visible intent cannot bind a new editor owner"
    );
    assert_eq!(history(&app), before);
    assert!(Request::capture(&app).unwrap().execute(&mut app, 1));
    assert_eq!(bound(&app), Some(1));
}

#[test]
fn choice_selection_away_back_is_stale_before_any_paint_but_same_selection_is_not() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (_, mut app) = two_streams(&fixture);
    let request = Request::capture(&app).unwrap();
    let before = history(&app);
    let selection = app.state.selection.clone();
    app.set_selection(selection.clone());
    assert_eq!(history(&app), before);
    // Same selection must not rotate the token; the real change is still legal.
    assert!(request.execute(&mut app, 1));
    assert!(app.doc.editor.undo());
    let request = Request::capture(&app).unwrap();
    let before = history(&app);
    let epoch = app.doc.editor.identity_epoch();
    app.set_selection(vec![]);
    app.set_selection(selection);
    assert_eq!(history(&app), before);
    assert_eq!(app.doc.editor.identity_epoch(), epoch);
    assert!(!request.execute(&mut app, 1));
    assert_eq!(history(&app), before);
    assert!(Request::capture(&app).unwrap().execute(&mut app, 1));
}

#[test]
fn stale_choice_does_not_finish_an_intervening_live_edit() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (_, mut app) = two_streams(&fixture);
    let id = app.state.selection[0];
    let request = Request::capture(&app).unwrap();
    let original = history(&app);
    app.edit_clip_live("Keep typing", id, |clip| {
        clip.name = Some("Unfinished name".into())
    });
    let held = history(&app);
    assert_eq!(held.undo, original.undo);
    assert!(held.revision > original.revision);
    assert!(!request.execute(&mut app, 1));
    assert_eq!(history(&app), held, "refusal must precede finish_live_edit");
    assert_eq!(app.clip_before_live_edit(id).unwrap().name, None);
    app.finish_live_edit();
    assert_ne!(app.doc.editor.undo_id(), held.undo);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original.project);
}

#[test]
fn current_choice_preserves_live_noop_and_changed_choice_finishes_two_distinct_undos() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (_, mut app) = two_streams(&fixture);
    let id = app.state.selection[0];
    let original = history(&app);
    app.edit_clip_live("Fresh typed name", id, |clip| {
        clip.name = Some("Typed before opening".into())
    });
    let typed = history(&app);
    let request = Request::capture(&app).unwrap();
    assert!(!request.execute(&mut app, 0));
    assert_eq!(
        history(&app),
        typed,
        "same source must not commit the held gesture"
    );
    assert_eq!(app.clip_before_live_edit(id).unwrap().name, None);
    assert!(
        request.execute(&mut app, 1),
        "fresh current intent survives legitimate end_gesture"
    );
    let changed = app.root_project().clone();
    assert_eq!(bound(&app), Some(1));
    assert!(app.doc.editor.undo());
    assert_eq!(
        app.root_project(),
        &typed.project,
        "first Undo removes only the stream choice"
    );
    assert!(app.doc.editor.undo());
    assert_eq!(
        app.root_project(),
        &original.project,
        "second Undo removes the typed gesture"
    );
    assert_eq!(app.doc.editor.undo_id(), original.undo);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &typed.project);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &changed);
}

#[test]
fn returned_and_cancelled_gestures_do_not_revive_old_choice_requests() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for cancel in [false, true] {
        let fixture = Fixture::new();
        let (_, mut app) = two_streams(&fixture);
        let id = app.state.selection[0];
        let original = history(&app);
        let request = Request::capture(&app).unwrap();
        if cancel {
            let gesture = app.doc.editor.begin_gesture("Actual cancelled gesture");
            app.doc
                .editor
                .apply_untracked(|p| set_name(p, id, Some("Cancelled intermediate".into())));
            app.doc.editor.cancel_gesture(gesture);
        } else {
            app.edit_clip_live("Return to start", id, |c| {
                c.name = Some("Intermediate".into())
            });
            app.edit_clip_live("Return to start", id, |c| c.name = None);
            app.finish_live_edit();
        }
        assert_eq!(app.root_project(), &original.project);
        assert_eq!(app.doc.editor.undo_id(), original.undo);
        let after = history(&app);
        assert!(!request.execute(&mut app, 1), "cancel={cancel}");
        assert_eq!(history(&app), after);
        assert!(Request::capture(&app).unwrap().execute(&mut app, 1));
    }
}

#[test]
fn choice_ready_library_file_and_document_changes_refuse_without_history_effects() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for reason in 0..4 {
        let fixture = Fixture::new();
        let (_, mut app) = two_streams(&fixture);
        let request = Request::capture(&app).unwrap();
        match reason {
            0 => app.media.reset_for(app.doc.root_project()),
            1 => {
                let mut bytes = fixture.original.clone();
                bytes.extend_from_slice(b"different owned source length");
                std::fs::write(&fixture.source, bytes).unwrap();
            }
            2 => {
                app.doc
                    .editor
                    .apply_untracked(|p| p.media[0].info.audio[1].sample_rate = 48_000);
                // Deliberately retain old runtime metadata; admission must refuse.
                assert!(Request::capture(&app).is_none());
            }
            _ => app.doc = crate::document::Document::new(app.root_project().clone(), None),
        }
        let after = history(&app);
        assert!(!request.execute(&mut app, 1), "reason {reason}");
        assert_eq!(history(&app), after);
    }
}

#[test]
fn choice_has_no_speech_duration_cap_and_can_leave_an_unsupported_current_layout() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for long in [false, true] {
        let fixture = Fixture::new();
        let (_, mut app) = two_streams(&fixture);
        app.edit("Declared independent selector domain", |p| {
            if long {
                p.media[0].info.duration = Time::from_millis(600_001);
            } else {
                p.media[0].info.audio[0].channels = 6;
            }
            Ok(())
        })
        .unwrap();
        app.media.reset_for(app.doc.root_project());
        assert!(
            !can_start(&app),
            "fixture must be outside bounded speech admission"
        );
        assert!(Request::capture(&app).unwrap().execute(&mut app, 1));
        assert_eq!(bound(&app), Some(1));
        if long {
            assert!(!can_start(&app));
        } else {
            assert!(can_start(&app));
        }
    }
}

#[test]
fn choice_rejects_unsupported_missing_duplicate_and_cross_kind_target_indices() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for reason in 0..5 {
        let fixture = Fixture::new();
        let (_, mut app) = two_streams(&fixture);
        app.edit("Declared target metadata", |p| {
            match reason {
                0 => p.media[0].info.audio[1].channels = 6,
                1 => p.media[0].info.audio[1].sample_rate = 0,
                2 => {
                    let duplicate = p.media[0].info.audio[1].clone();
                    p.media[0].info.audio.push(duplicate);
                }
                3 => p.media[0]
                    .info
                    .video
                    .push(ct_model::media::VideoStreamInfo {
                        index: 1,
                        width: 16,
                        height: 16,
                        frame_rate: Some(ct_model::FrameRate::FPS_30),
                        codec: "declared-only".into(),
                        pixel_format: "rgba".into(),
                        rotation: 0,
                        bit_rate: None,
                        title: None,
                    }),
                _ => {}
            }
            Ok(())
        })
        .unwrap();
        app.media.reset_for(app.doc.root_project());
        let request = Request::capture(&app).unwrap();
        let before = history(&app);
        assert!(
            !request.execute(&mut app, if reason == 4 { 99 } else { 1 }),
            "reason {reason}"
        );
        assert_eq!(history(&app), before);
        assert_eq!(bound(&app), Some(0));
    }
}

#[test]
fn choice_own_and_ancestor_locks_and_equal_local_scope_remain_authoritative() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (_, mut app) = two_streams(&fixture);
    let id = app.state.selection[0];
    let request = Request::capture(&app).unwrap();
    app.edit("Lock own track", |p| {
        p.timeline.tracks[0].locked = true;
        Ok(())
    })
    .unwrap();
    assert!(Request::capture(&app).is_none());
    let locked = history(&app);
    assert!(!request.execute(&mut app, 1));
    assert_eq!(history(&app), locked);
    assert!(app.doc.editor.undo());

    let mut project = app.root_project().clone();
    let child = std::mem::take(&mut project.timeline);
    project.timeline.add_track(0);
    let mut groups = Vec::new();
    for start in [0, 3000] {
        groups.push(
            project
                .timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::from_millis(start),
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(ct_model::Group::new(child.clone()))),
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
                    ),
                )
                .unwrap(),
        );
    }
    app.doc = crate::document::Document::new(project, None);
    app.media.reset_for(app.doc.root_project());
    crate::ui::groups::navigate(&mut app, vec![groups[0]]);
    app.set_selection(vec![id]);
    let request = Request::capture(&app).unwrap();
    let before = app.root_project().clone();
    crate::ui::groups::navigate(&mut app, vec![groups[1]]);
    app.set_selection(vec![id]);
    crate::ui::groups::navigate(&mut app, vec![groups[0]]);
    assert_eq!(app.state.selection, [id]);
    assert_eq!(app.root_project(), &before);
    let returned = history(&app);
    assert!(!request.execute(&mut app, 1));
    assert_eq!(history(&app), returned);
    let request = Request::capture(&app).unwrap();
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
    assert!(app.is_focused_scope_locked());
    assert!(Request::capture(&app).is_none());
    let locked = history(&app);
    assert!(!request.execute(&mut app, 1));
    assert_eq!(history(&app), locked);
}

#[test]
fn changed_choice_cancels_held_speech_immediately_and_undo_cannot_revive_it() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = two_streams(&fixture);
    let held = begin(&mut app, &ctx);
    let request = Request::capture(&app).unwrap();
    let before = history(&app);
    let serial = app.transcription_review.serial;
    assert!(!request.execute(&mut app, 0));
    assert_eq!(history(&app), before);
    assert!(app.transcription_review.active.is_some());
    assert!(!held.cancelled.load(Ordering::SeqCst));
    assert_eq!(app.transcription_review.serial, serial);
    assert!(request.execute(&mut app, 1));
    assert!(
        held.cancelled.load(Ordering::SeqCst),
        "same-command cancellation cannot wait for a frame"
    );
    assert!(app.transcription_review.active.is_none());
    assert_eq!(app.transcription_review.phase(), Phase::Cancelling);
    assert!(!held.retired.load(Ordering::SeqCst));
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.project);
    assert!(app.transcription_review.active.is_none());
    let restored = history(&app);
    assert!(!start_with(&mut app, &ctx, |_, _| panic!(
        "must await the original child retirement"
    )));
    ready(&mut app, &ctx, &held, cues());
    assert!(held.retired.load(Ordering::SeqCst));
    assert_eq!(app.transcription_review.phase(), Phase::Stale);
    assert!(!apply(&mut app, &ctx));
    assert_eq!(history(&app), restored);
}

#[test]
fn changed_choice_revokes_ready_review_immediately_but_same_choice_preserves_it() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = two_streams(&fixture);
    let held = begin(&mut app, &ctx);
    ready(&mut app, &ctx, &held, cues());
    let accepted = Arc::clone(&app.transcription_review.draft.as_ref().unwrap().accepted);
    let request = Request::capture(&app).unwrap();
    let before = history(&app);
    assert!(!request.execute(&mut app, 0));
    assert_eq!(history(&app), before);
    assert!(can_apply(&app));
    assert!(Arc::ptr_eq(
        &accepted,
        &app.transcription_review.draft.as_ref().unwrap().accepted
    ));
    assert!(request.execute(&mut app, 1));
    assert_eq!(app.transcription_review.phase(), Phase::Stale);
    assert!(app.transcription_review.draft.is_none());
    assert!(app.transcription_review.active.is_none());
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.project);
    assert!(!apply(&mut app, &ctx));
}

#[path = "audio_choice_ownership/automation.rs"]
mod automation;
