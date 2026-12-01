use super::super::*;
use crate::transcription_review::commands::Command;
use ct_model::transcript::*;
use ct_model::{Clip, ClipSource, MediaId, Project};

fn record(id: u8, media: u64, stream: usize) -> SourceTranscript {
    SourceTranscript::new(
        TranscriptId::from_bytes([id; 16]).unwrap(),
        MediaId(media),
        ct_model::media::AudioStreamInfo {
            index: stream,
            sample_rate: 16000,
            channels: 1,
            codec: "synthetic".into(),
            bit_rate: None,
            title: None,
        },
        TranscriptAnalysis {
            word_points: None,
            fingerprint: FileFingerprint {
                sha256: "e".repeat(64),
                bytes: 42,
            },
            provenance: TranscriptProvenance {
                language: "en".into(),
                engine_revision: "a".repeat(40),
                helper_build: "b".repeat(64),
                model_sha256: "c".repeat(64),
                vad_sha256: "d".repeat(64),
                decoder_policy: "synthetic".into(),
                recognition_policy: "synthetic".into(),
            },
            timing: TranscriptTiming {
                rate: 16000,
                precision: TranscriptTimingPrecision::Exact,
                source_origin: Time::ZERO,
                source_frames: 32000,
                retained_start: 0,
                retained_end: 32000,
                requested_start: Time::ZERO,
                requested_end: Time::from_millis(2000),
            },
            segments: vec![TranscriptSegmentData {
                start_sample: 8000,
                end_sample: 16000,
                original_text: "Original retained source text".into(),
                reviewed_text: "Reviewed source text".into(),
            }],
        },
        vec![TranscriptSegmentId::from_bytes([id + 1; 16]).unwrap()],
    )
    .unwrap()
}

#[test]
fn orphan_transcript_widgets_cancel_revoke_and_confirm_one_undo_without_sources() {
    if crate::isolated_ui_test::run() {
        return;
    }
    use ct_model::captions::{CaptionFormat, CaptionTrack};
    use egui::accesskit::Role;
    use egui_kittest::{Harness, kittest::Queryable};
    let first = record(1, 77, 7);
    let second = record(3, 88, 9);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 1200.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        crate::app::tests::settings(),
                        None,
                        None,
                    );
                    let mut project = Project::default();
                    project.transcripts.upsert(first.clone(), false).unwrap();
                    project.transcripts.upsert(second.clone(), false).unwrap();
                    project
                        .timeline
                        .insert_clip(
                            0,
                            Clip::new(
                                Time::ZERO,
                                Time::from_millis(2000),
                                ClipSource::Color([20, 60, 100, 255]),
                                Time::ZERO,
                                None,
                            ),
                        )
                        .unwrap();
                    project.timeline.captions = CaptionTrack::parse(
                        "1\n00:00:00,000 --> 00:00:02,000\nUnchanged manual caption\n",
                        CaptionFormat::Srt,
                    )
                    .unwrap();
                    app.doc = crate::document::Document::new(project, None);
                    app.media.reset_for(app.doc.root_project());
                    app.state.playhead = Time::from_millis(500);
                    app.state.timeline.range =
                        Some((Time::from_millis(250), Time::from_millis(1000)));
                    open(&mut app);
                    select_record(&mut app, first.id);
                    app
                });
                update(app, ui.ctx());
                super::contents(ui, app);
            },
            None,
        );
    h.run_steps(3);
    let app = h.state().as_ref().unwrap();
    assert!(app.root_project().media.is_empty());
    assert!(app.transcription_review.runtime.is_none());
    assert!(!can_verify(app));
    assert!(Command::RemoveSaved.enabled(app));
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    let selection = app.state.selection.clone();
    let playhead = app.state.playhead;
    let range = app.state.timeline.range;

    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-remove"))
        .click();
    h.run_steps(2);
    assert_eq!(removal::pending(h.state().as_ref().unwrap()), Some(&first));
    h.get_by_label(&ct_i18n::tr!(
        "transcript-remove-source",
        media = "77",
        stream = "7"
    ));
    h.get_by_label(&ct_i18n::tr!(
        "transcript-remove-record",
        id = first.id.as_hex(),
        revision = "0"
    ));
    h.get_by_label(&ct_i18n::tr!(
        "transcript-coverage",
        start = Time::ZERO.clock(),
        end = Time::from_millis(2000).clock()
    ));
    assert_eq!(*h.state().as_ref().unwrap().root_project(), before);
    assert_eq!(h.state().as_ref().unwrap().doc.editor.undo_id(), undo);
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-remove-cancel"))
        .click();
    h.run_steps(2);
    assert!(removal::pending(h.state().as_ref().unwrap()).is_none());
    assert_eq!(*h.state().as_ref().unwrap().root_project(), before);
    assert_eq!(h.state().as_ref().unwrap().doc.editor.undo_id(), undo);

    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-remove"))
        .click();
    h.run_steps(2);
    h.get_by_role_and_label(
        Role::Button,
        &ct_i18n::tr!("transcript-source", media = "88", stream = "9"),
    )
    .click();
    h.run_steps(2);
    assert!(removal::pending(h.state().as_ref().unwrap()).is_none());
    assert!(!Command::ConfirmRemove.enabled(h.state().as_ref().unwrap()));
    Command::ConfirmRemove.execute(h.state_mut().as_mut().unwrap(), &egui::Context::default());
    assert_eq!(*h.state().as_ref().unwrap().root_project(), before);
    assert_eq!(h.state().as_ref().unwrap().doc.editor.undo_id(), undo);
    h.get_by_role_and_label(
        Role::Button,
        &ct_i18n::tr!("transcript-source", media = "77", stream = "7"),
    )
    .click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-remove"))
        .click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-remove-confirm"))
        .click();
    h.run_steps(2);
    let app = h.state_mut().as_mut().unwrap();
    assert_eq!(
        app.root_project().transcripts.records(),
        std::slice::from_ref(&second)
    );
    assert_eq!(app.root_project().timeline, before.timeline);
    assert_eq!(app.root_project().media, before.media);
    assert_eq!(app.root_project().settings, before.settings);
    assert_eq!(app.state.selection, selection);
    assert_eq!(app.state.playhead, playhead);
    assert_eq!(app.state.timeline.range, range);
    assert!(app.doc.editor.undo());
    assert_eq!(*app.root_project(), before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(!app.doc.editor.undo());
    for command in [
        Command::RemoveSaved,
        Command::ConfirmRemove,
        Command::CancelRemove,
    ] {
        assert!(
            crate::palette_commands::all()
                .contains(&crate::palette_commands::Command::Transcription(command))
        );
    }
    // No media paths/files, models, verification jobs or output devices exist in this flow.
}
