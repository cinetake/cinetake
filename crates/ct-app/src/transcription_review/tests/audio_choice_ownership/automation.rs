//! Same generated/injected controller fixture; no second-stream decode or inference claim.
use super::*;
use crate::automation::{
    protocol::{self, Code, Command, Outcome, U64},
    session::Session,
};
use ct_model::ClipId;

fn wire(
    session: &Session,
    app: &EditorApp,
    sequence: u64,
    clip: ClipId,
    target: u64,
) -> protocol::Request {
    protocol::Request {
        version: protocol::API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::ChooseAudioStream {
            clip: U64(clip.0),
            audio_stream: U64(target),
        },
    }
}

#[test]
fn automation_audio_choice_requires_actual_selection_idle_binding_and_current_authority() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for reason in 0..13 {
        let fixture = Fixture::new();
        let (ctx, mut app) = two_streams(&fixture);
        let id = app.state.selection[0];
        let mut target = 1;
        match reason {
            0 => app.set_selection(Vec::new()),
            1 => app
                .doc
                .editor
                .apply_untracked(|p| p.timeline.tracks[0].locked = true),
            2 => app.doc.editor.apply_untracked(|p| {
                let ClipSource::Media { audio_stream, .. } =
                    &mut p.timeline.tracks[0].clips[0].source
                else {
                    unreachable!()
                };
                *audio_stream = None;
            }),
            3 => {
                app.doc.editor.apply_untracked(|p| {
                    p.timeline.tracks[0].clips[0].speed = ct_model::Speed::STILL
                });
            }
            4 => target = 99,
            5 => {
                app.doc.editor.apply_untracked(|p| {
                    let duplicate = p.media[0].info.audio[1].clone();
                    p.media[0].info.audio.push(duplicate);
                });
                app.media.reset_for(app.doc.root_project());
            }
            6 => {
                app.doc.editor.apply_untracked(|p| {
                    p.media[0]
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
                        })
                });
                app.media.reset_for(app.doc.root_project());
            }
            7 => app
                .doc
                .editor
                .apply_untracked(|p| p.media[0].info.audio[1].sample_rate = 48_000),
            8 => {
                let absent = fixture.source.with_file_name("declared-absent-choice.wav");
                assert!(!absent.exists());
                app.doc.editor.apply_untracked(|p| p.media[0].path = absent);
                app.media.reset_for(app.doc.root_project());
                assert_eq!(std::fs::read(&fixture.source).unwrap(), fixture.original);
            }
            9 => {
                app.reopen_live_edit(None, "Keep human typing");
                target = 0;
            }
            10 => app.doc.editor.apply_untracked(|p| {
                p.timeline.tracks[0].clips[0].source = ClipSource::Group(Box::new(
                    ct_model::Group::new(ct_model::Timeline::with_tracks(1)),
                ))
            }),
            _ => {}
        }
        let mut session = Session::new(&app, "automation-audio-choice-safety".into()).unwrap();
        let mut request = wire(&session, &app, 1, id, target);
        if reason == 11 {
            request.document.as_mut().unwrap().focus.push(U64(u64::MAX));
        }
        if reason == 12 {
            request.command = Command::ChooseAudioStream {
                clip: U64(id.0 + 1),
                audio_stream: U64(1),
            };
        }
        let before = history(&app);
        let selection = app.state.selection.clone();
        let playhead = app.state.playhead;
        let range = app.state.timeline.range;
        let result = session
            .dispatch(&mut app, &ctx, request)
            .result
            .unwrap_err();
        assert_eq!(
            result.code,
            match reason {
                9 => Code::Busy,
                11 => Code::StaleDocument,
                _ => Code::InvalidEdit,
            },
            "reason {reason}"
        );
        assert_eq!(history(&app), before, "reason {reason}");
        assert_eq!(app.state.selection, selection);
        assert_eq!(app.state.playhead, playhead);
        assert_eq!(app.state.timeline.range, range);
        if reason == 9 {
            assert!(app.has_open_live_edit(), "Busy must not finish typing");
            app.finish_live_edit();
        }
    }
    // Existing selection permits leaving an unsupported current layout and has
    // no recognition-duration cap. The equal saved value still needs admission.
    let fixture = Fixture::new();
    let (ctx, mut app) = two_streams(&fixture);
    app.edit(
        "Declare unsupported current layout outside speech cap",
        |p| {
            p.media[0].info.audio[0].channels = 6;
            p.media[0].info.duration = Time::from_millis(600_001);
            Ok(())
        },
    )
    .unwrap();
    app.media.reset_for(app.doc.root_project());
    let mut session = Session::new(&app, "automation-audio-choice-layout".into()).unwrap();
    let id = app.state.selection[0];
    let before = history(&app);
    let request = wire(&session, &app, 1, id, 0);
    assert!(matches!(
        session.dispatch(&mut app, &ctx, request).result,
        Ok(Outcome::AudioStreamChosen { changed: false, .. })
    ));
    assert_eq!(history(&app), before);
    let request = wire(&session, &app, 2, id, 1);
    assert!(matches!(
        session.dispatch(&mut app, &ctx, request).result,
        Ok(Outcome::AudioStreamChosen { changed: true, .. })
    ));
    assert_eq!(bound(&app), Some(1));
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.project);
    for wire in [
        r#"{"clip":"1","audio_stream":"01"}"#,
        r#"{"clip":1,"audio_stream":"0"}"#,
        r#"{"clip":"1","audio_stream":"-1"}"#,
    ] {
        let value = format!(
            r#"{{"command":"choose_audio_stream",{}}}"#,
            &wire[1..wire.len() - 1]
        );
        assert!(serde_json::from_str::<Command>(&value).is_err(), "{value}");
    }
}

#[test]
fn automation_audio_choice_busy_noop_preserves_ready_but_changed_choice_and_undo_never_revive_it() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = two_streams(&fixture);
    let id = app.state.selection[0];
    let mut session = Session::new(&app, "automation-audio-choice-ready".into()).unwrap();
    let held = begin(&mut app, &ctx);
    let before = history(&app);
    let request = wire(&session, &app, 1, id, 0);
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, request)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert!(!held.cancelled.load(Ordering::SeqCst));
    assert!(!held.retired.load(Ordering::SeqCst));
    assert_eq!(history(&app), before);
    ready(&mut app, &ctx, &held, cues());
    let accepted = Arc::clone(&app.transcription_review.draft.as_ref().unwrap().accepted);
    let serial = app.transcription_review.serial;
    let ready_history = history(&app);
    let request = wire(&session, &app, 2, id, 0);
    assert!(matches!(
        session.dispatch(&mut app, &ctx, request).result,
        Ok(Outcome::AudioStreamChosen { changed: false, .. })
    ));
    assert_eq!(history(&app), ready_history);
    assert_eq!(app.transcription_review.phase(), Phase::Ready);
    assert_eq!(app.transcription_review.serial, serial);
    assert!(can_apply(&app));
    assert!(Arc::ptr_eq(
        &accepted,
        &app.transcription_review.draft.as_ref().unwrap().accepted
    ));
    let request = wire(&session, &app, 3, id, 1);
    let changed = session.dispatch(&mut app, &ctx, request.clone());
    let Outcome::AudioStreamChosen {
        document,
        clip,
        audio_stream,
        changed: true,
    } = changed.result.as_ref().unwrap()
    else {
        panic!("explicit stream change expected")
    };
    assert_eq!((*clip, *audio_stream), (U64(id.0), U64(1)));
    assert_eq!(app.transcription_review.phase(), Phase::Stale);
    assert!(app.transcription_review.draft.is_none() && app.transcription_review.active.is_none());
    let changed_history = history(&app);
    assert_eq!(session.dispatch(&mut app, &ctx, request), changed);
    assert_eq!(history(&app), changed_history);
    let undo = protocol::Request {
        version: protocol::API_VERSION,
        sequence: U64(4),
        document: Some(document.clone()),
        command: Command::Undo {},
    };
    assert!(matches!(
        session.dispatch(&mut app, &ctx, undo).result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(app.root_project(), &before.project);
    let restored = history(&app);
    assert!(!apply(&mut app, &ctx));
    assert_eq!(history(&app), restored);
    assert_eq!(std::fs::read(&fixture.source).unwrap(), fixture.original);
}
