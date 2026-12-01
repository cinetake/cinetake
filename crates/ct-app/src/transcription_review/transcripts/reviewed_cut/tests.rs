//! Generated file/ownership checks; no recognition model or audio device.
use super::*;
use crate::transcription_review as captions;
use egui_kittest::kittest::NodeT;
use std::time::{Duration, Instant};

mod fixture;
mod frame_step_tests;
mod range_preview_tests;
use fixture::{Fixture, reviewed};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

#[test]
fn actual_before_after_buttons_audition_the_literal_manual_cut_without_editing() {
    if crate::isolated_ui_test::run() {
        return;
    }
    use egui::accesskit::Role;
    use egui_kittest::{Harness, kittest::Queryable};
    let fixture = Fixture::new();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1100.0, 1000.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = fixture.app(ui.ctx());
                    app.doc
                        .editor
                        .apply_root_edit("Generated nonmagnetic fixture", |p| {
                            p.timeline.tracks[0].magnetic = false;
                            Ok(())
                        })
                        .unwrap();
                    fixture.authorize(&mut app);
                    reviewed(&mut app);
                    app
                });
                super::super::update(app, ui.ctx());
                show_window(app, ui.ctx());
            },
            None,
        );
    h.run_steps(3);
    let before = h.state().as_ref().unwrap().root_project().clone();
    let history = h.state().as_ref().unwrap().doc.editor.undo_id();
    let playhead = h.state().as_ref().unwrap().state.playhead;
    let timeline_range = h.state().as_ref().unwrap().state.timeline.range;
    for (after, key) in [
        (false, "transcript-cut-original"),
        (true, "transcript-cut-after"),
    ] {
        let (output, sink, mut device) = ct_audio::manual_output(16000);
        assert!(set_audition_output(
            h.state_mut().as_mut().unwrap(),
            output,
            sink
        ));
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr(key))
            .scroll_to_me();
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr(key))
            .click();
        h.run_steps(2);
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            h.run_steps(1);
            let phase = state(h.state().as_ref().unwrap()).audio.phase();
            assert_ne!(phase, audition::Phase::Failed);
            if phase == audition::Phase::Playing {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "widget did not start owned preview: {phase:?}"
            );
            std::thread::yield_now();
        }
        assert!(!panel_view(h.state().as_ref().unwrap()).unwrap().can_apply);
        let context = h.ctx.clone();
        assert!(!apply(h.state_mut().as_mut().unwrap(), &context));
        let mut heard = Vec::new();
        loop {
            let ready = device.ready_frames();
            if ready > 0 {
                let mut samples = vec![0.0; ready * 2];
                device.pull(&mut samples);
                heard.extend(samples);
            }
            h.run_steps(1);
            if state(h.state().as_ref().unwrap()).audio.phase() == audition::Phase::Finished {
                break;
            }
            assert!(Instant::now() < deadline, "owned preview did not drain");
        }
        assert_eq!(heard.len(), 48_000, "1.5s at mono-source/stereo16k output");
        for (frame, samples) in heard.as_chunks::<2>().0.iter().enumerate() {
            let expected = if !after {
                if frame < 12_000 { 0.125 } else { 0.25 }
            } else if frame < 4_000 {
                0.125
            } else if frame < 12_000 {
                0.25
            } else {
                0.0 // The real edited timeline ends at4s; no source padding.
            };
            assert_eq!(
                *samples,
                [expected, expected],
                "after={after}, frame={frame}"
            );
        }
        let app = h.state().as_ref().unwrap();
        assert!(panel_view(app).unwrap().can_apply);
        assert_eq!(app.root_project(), &before);
        assert_eq!(app.doc.editor.undo_id(), history);
        assert_eq!(app.state.playhead, playhead);
        assert_eq!(app.state.timeline.range, timeline_range);
    }
    assert_eq!(std::fs::read(&fixture.path).unwrap(), fixture.original);
}

#[test]
fn open_adopts_no_bounds_and_noop_fields_preserve_confirmation_without_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    app.state.playhead = ms(3_678);
    app.state.timeline.range = Some((ms(3_456), ms(4_567)));
    let before = app.root_project().clone();
    let history = (app.doc.editor.revision(), app.doc.editor.undo_id());
    assert!(open(&mut app));
    let view = panel_view(&app).unwrap();
    assert_eq!((view.start, view.end, view.confirmed), (None, None, false));
    assert!(!view.can_apply && !view.can_audition);
    assert!(!confirm(&mut app, true));
    assert!(!apply(&mut app, &ctx));
    assert!(set_boundary(&mut app, Boundary::Start, ms(3_500)));
    assert!(!confirm(&mut app, true));
    assert!(!apply(&mut app, &ctx));
    assert!(set_boundary(&mut app, Boundary::End, ms(4_500)));
    assert!(
        !apply(&mut app, &ctx),
        "two manual boundaries alone do not authorize Apply"
    );
    assert!(confirm(&mut app, true));
    let captured = Arc::clone(&state(&app).capture.as_ref().unwrap().project);
    for _ in 0..2 {
        assert!(!set_boundary(&mut app, Boundary::Start, ms(3_500)));
        assert!(!set_boundary(&mut app, Boundary::End, ms(4_500)));
        assert!(!set_context(&mut app, 250));
        assert!(!confirm(&mut app, true));
        super::super::update(&mut app, &ctx);
        assert!(panel_view(&app).unwrap().confirmed);
        assert!(Arc::ptr_eq(
            &captured,
            &state(&app).capture.as_ref().unwrap().project
        ));
    }
    assert_eq!(app.root_project(), &before);
    assert_eq!(
        (app.doc.editor.revision(), app.doc.editor.undo_id()),
        history
    );
    assert!(set_context(&mut app, 100));
    assert!(!panel_view(&app).unwrap().confirmed);
    assert!(confirm(&mut app, true));
    assert!(set_boundary(&mut app, Boundary::End, ms(4_250)));
    assert!(!panel_view(&app).unwrap().confirmed);
    close(&mut app);
    assert!(panel_view(&app).is_none());
    assert!(!apply(&mut app, &ctx));
    assert_eq!(app.root_project(), &before);
    assert_eq!(
        (app.doc.editor.revision(), app.doc.editor.undo_id()),
        history
    );
    assert_eq!(app.state.timeline.range, Some((ms(3_456), ms(4_567))));
}

#[test]
fn owner_selection_roundtrip_and_edit_undo_never_revive_a_review() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    for invalidation in 0..3 {
        let mut app = fixture.app(&ctx);
        reviewed(&mut app);
        let before = app.root_project().clone();
        let undo = app.doc.editor.undo_id();
        match invalidation {
            0 => app.doc.editor = app.doc.editor.clone(),
            1 => {
                let selected = app.state.selection.clone();
                app.set_selection(vec![]);
                app.set_selection(selected);
            }
            _ => {
                app.edit("Temporary change", |project| {
                    project.timeline.tracks[0].name = Some("Temporary".into());
                    Ok(())
                })
                .unwrap();
                assert!(app.doc.editor.undo());
            }
        }
        assert_eq!(app.root_project(), &before);
        assert_eq!(app.doc.editor.undo_id(), undo);
        assert!(
            !apply(&mut app, &ctx),
            "an equal restored project is not the old authority"
        );
        assert!(panel_view(&app).is_none());
        assert_eq!(app.root_project(), &before);
        assert_eq!(app.doc.editor.undo_id(), undo);
        assert!(!owns_audition(&app));
    }
}

#[test]
fn locks_invalid_bounds_and_another_live_gesture_refuse_without_cut_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    app.edit("Locked downstream content", |project| {
        project.timeline.insert_clip(
            1,
            Clip::new(
                ms(6_000),
                ms(1_000),
                ct_model::ClipSource::Color([1, 2, 3, 255]),
                Time::ZERO,
                None,
            ),
        )?;
        project.timeline.tracks[1].locked = true;
        Ok(())
    })
    .unwrap();
    fixture.authorize(&mut app);
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(open(&mut app));
    assert!(set_boundary(&mut app, Boundary::Start, ms(3_500)));
    assert!(set_boundary(&mut app, Boundary::End, ms(4_500)));
    assert_eq!(
        panel_view(&app).unwrap().error,
        Some("transcript-cut-locked")
    );
    assert!(!confirm(&mut app, true));
    assert!(!apply(&mut app, &ctx));
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    close(&mut app);

    let mut app = fixture.app(&ctx);
    assert!(open(&mut app));
    assert!(set_boundary(&mut app, Boundary::Start, ms(4_500)));
    assert!(set_boundary(&mut app, Boundary::End, ms(3_500)));
    assert!(!confirm(&mut app, true));
    assert!(!apply(&mut app, &ctx));
    assert!(set_boundary(&mut app, Boundary::Start, ms(3_500)));
    assert!(set_boundary(&mut app, Boundary::End, ms(4_500)));
    assert!(confirm(&mut app, true));
    let id = Fixture::selected(&app);
    app.edit_clip_live("Unfinished field", id, |_| {});
    let before = app.root_project().clone();
    let history = (app.doc.editor.revision(), app.doc.editor.undo_id());
    assert!(!apply(&mut app, &ctx));
    assert!(
        app.has_open_live_edit(),
        "refusal must not finish a foreign gesture"
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(
        (app.doc.editor.revision(), app.doc.editor.undo_id()),
        history
    );
    app.finish_live_edit();
}

#[test]
fn owned_source_is_pinned_and_changed_reopened_bytes_fail_real_hash_verification() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    reviewed(&mut app);
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    #[cfg(windows)]
    assert!(
        std::fs::OpenOptions::new()
            .write(true)
            .open(&fixture.path)
            .is_err(),
        "actual read custody denies mutation during review"
    );
    close(&mut app);
    super::super::close(&mut app);
    assert!(state(&app).capture.is_none());
    assert!(app.transcription_review.transcripts.verified.is_none());
    let mut changed = fixture.original.clone();
    changed[44..46].copy_from_slice(&123_i16.to_le_bytes());
    std::fs::write(&fixture.path, &changed).unwrap();
    super::super::open(&mut app);
    assert!(super::super::verify(&mut app, &ctx));
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.transcription_review.transcripts.job.is_some() {
        super::super::update(&mut app, &ctx);
        assert!(Instant::now() < deadline, "owned hash worker must retire");
        std::thread::yield_now();
    }
    assert!(app.transcription_review.transcripts.verified.is_none());
    assert_eq!(
        app.transcription_review.transcripts.status,
        Some("transcript-unavailable")
    );
    assert!(!open(&mut app));
    assert!(!apply(&mut app, &ctx));
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert_eq!(std::fs::read(&fixture.path).unwrap(), changed);
}

#[test]
fn successful_cut_revokes_only_the_finished_caption_draft_not_source_transcripts() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    let cue = ct_engine::transcription::Cue {
        start: ms(3_500),
        end: ms(4_500),
        text: "Owned ready draft, never recognized".into(),
    };
    let accepted = Arc::new(captions::worker::Report {
        cues: vec![cue.clone()],
        source: SourceSnapshot::capture(&fixture.path).unwrap(),
        analysis: None,
    });
    app.transcription_review.draft = Some(captions::Draft {
        accepted: Arc::clone(&accepted),
        rows: vec![captions::Row {
            cue,
            included: true,
        }],
        selected: Some(0),
    });
    app.transcription_review.phase = captions::Phase::Ready;
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    reviewed(&mut app);
    close(&mut app);
    assert!(Arc::ptr_eq(
        &accepted,
        &app.transcription_review.draft.as_ref().unwrap().accepted
    ));
    assert_eq!(app.doc.editor.undo_id(), undo);
    reviewed(&mut app);
    assert!(apply(&mut app, &ctx));
    assert!(app.transcription_review.draft.is_none());
    assert!(app.transcription_review.active.is_none());
    assert_eq!(app.transcription_review.phase(), captions::Phase::Stale);
    assert!(app.transcription_review.worker.is_none());
    assert!(app.transcription_review.runtime.is_none());
    assert_eq!(app.root_project().transcripts, before.transcripts);
    assert!(app.doc.editor.undo());
    captions::update(&mut app, &ctx);
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(
        app.transcription_review.draft.is_none(),
        "Undo cannot revive ready output authority"
    );
    assert!(!apply(&mut app, &ctx));
    assert_eq!(std::fs::read(&fixture.path).unwrap(), fixture.original);
}

#[test]
fn manual_widgets_apply_one_undo_redo_save_reopen_and_close_without_another_edit() {
    if crate::isolated_ui_test::run() {
        return;
    }
    use egui::accesskit::Role;
    use egui_kittest::{Harness, kittest::Queryable};
    let fixture = Fixture::new();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1100.0, 1000.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = fixture.app(ui.ctx());
                    assert!(open(&mut app));
                    app
                });
                super::super::update(app, ui.ctx());
                show_window(app, ui.ctx());
            },
            None,
        );
    h.run_steps(3);
    let before = h.state().as_ref().unwrap().root_project().clone();
    let undo = h.state().as_ref().unwrap().doc.editor.undo_id();
    assert_eq!(
        (
            panel_view(h.state().as_ref().unwrap()).unwrap().start,
            panel_view(h.state().as_ref().unwrap()).unwrap().end
        ),
        (None, None)
    );
    assert!(
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-cut-apply"))
            .accesskit_node()
            .is_disabled()
    );
    let click = |h: &mut Harness<'_, Option<EditorApp>>, role, key: &str| {
        h.get_by_role_and_label(role, &ct_i18n::tr(key))
            .scroll_to_me();
        h.run_steps(2);
        h.get_by_role_and_label(role, &ct_i18n::tr(key)).click();
        h.run_steps(2);
    };
    h.state_mut().as_mut().unwrap().state.playhead = ms(3_500);
    click(&mut h, Role::Button, "transcript-cut-start-playhead");
    assert_eq!(
        panel_view(h.state().as_ref().unwrap()).unwrap().start,
        Some(ms(3_500))
    );
    h.state_mut().as_mut().unwrap().state.playhead = ms(4_500);
    click(&mut h, Role::Button, "transcript-cut-end-playhead");
    assert!(!panel_view(h.state().as_ref().unwrap()).unwrap().can_apply);
    click(&mut h, Role::CheckBox, "transcript-cut-confirm");
    assert!(panel_view(h.state().as_ref().unwrap()).unwrap().can_apply);
    assert_eq!(h.state().as_ref().unwrap().root_project(), &before);
    assert_eq!(h.state().as_ref().unwrap().doc.editor.undo_id(), undo);
    let mut expected = before.clone();
    expected
        .timeline
        .delete_range(ms(3_500), ms(4_500), None, true)
        .unwrap();
    click(&mut h, Role::Button, "transcript-cut-apply");
    let app = h.state_mut().as_mut().unwrap();
    assert!(panel_view(app).is_none());
    assert_eq!(app.root_project(), &expected);
    assert_eq!(app.root_project().transcripts, before.transcripts);
    assert_eq!(app.root_project().media, before.media);
    assert_eq!(
        app.root_project().timeline.captions.cues[0],
        before.timeline.captions.cues[0]
    );
    assert_eq!(
        app.root_project().timeline.captions.cues[1].text,
        "Manual caption"
    );
    assert_eq!(app.root_project().timeline.captions.cues[1].end, ms(3_750));
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    let saved = fixture.directory.path().join("reviewed-cut.ctproj");
    app.doc.save_as(&saved).unwrap();
    let saved_bytes = std::fs::read(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(
        reopened.root_project().to_json(None).unwrap(),
        expected.to_json(None).unwrap()
    );
    assert_eq!(reopened.root_project().transcripts, before.transcripts);
    fixture.authorize(app);
    assert!(open(app));
    let after_undo = app.doc.editor.undo_id();
    h.run_steps(2);
    click(&mut h, Role::Button, "transcript-cut-close");
    assert!(panel_view(h.state().as_ref().unwrap()).is_none());
    assert_eq!(h.state().as_ref().unwrap().root_project(), &expected);
    assert_eq!(h.state().as_ref().unwrap().doc.editor.undo_id(), after_undo);
    assert_eq!(std::fs::read(&saved).unwrap(), saved_bytes);
    assert_eq!(std::fs::read(&fixture.path).unwrap(), fixture.original);
}
