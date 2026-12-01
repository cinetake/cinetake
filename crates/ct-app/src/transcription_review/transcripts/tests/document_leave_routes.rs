//! Real TextEdit/document entry points; headless Close only, no picker or device.
use super::*;
use crate::app::Pending;
use egui::{PointerButton, ViewportCommand, ViewportEvent, ViewportId, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};

fn pcm_fixture() -> (Fixture, MediaInfo) {
    let mut fixture = Fixture::new();
    let path = fixture._dir.path().join("owned-document-route.wav");
    let payload = 32_000u32 * 2;
    let mut bytes = Vec::with_capacity(44 + payload as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + payload).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&16_000u32.to_le_bytes());
    bytes.extend_from_slice(&32_000u32.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&payload.to_le_bytes());
    for frame in 0..32_000 {
        let sample: i16 = if frame % 32 < 16 { 2048 } else { -2048 };
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::write(&path, &bytes).unwrap();
    let info = ct_media::probe(&path).unwrap();
    assert_eq!(info.duration, Time::from_millis(2000));
    assert_eq!(info.file_size, 64_044);
    assert_eq!(info.container, "wav");
    assert!(info.video.is_empty());
    assert!(!info.is_still_image);
    assert_eq!(info.audio.len(), 1);
    assert_eq!(
        (
            info.audio[0].index,
            info.audio[0].sample_rate,
            info.audio[0].channels
        ),
        (0, 16_000, 1)
    );
    assert_eq!(info.audio[0].codec, "pcm_s16le");
    let pin = verification::SourcePin::open(&path, &AtomicBool::new(false)).unwrap();
    fixture.path = path;
    fixture.record.stream = info.audio[0].clone();
    fixture.record.analysis.fingerprint = pin.fingerprint().clone();
    fixture.record.validate().unwrap();
    (fixture, info)
}

fn fixture_app(fixture: &Fixture, info: &MediaInfo, ctx: &Context) -> EditorApp {
    let mut app = fixture.app(ctx);
    let mut project = app.root_project().clone();
    project.media[0].info = info.clone();
    project.timeline.tracks[0].clips[0].source = ClipSource::Media {
        media: fixture.record.media,
        video_stream: None,
        audio_stream: Some(fixture.record.stream.index),
    };
    let clip = project.timeline.tracks[0].clips[0].id;
    app.load_document(crate::document::Document::new(project, None));
    app.set_selection(vec![clip]);
    open(&mut app);
    select_record(&mut app, fixture.record.id);
    app
}

fn app<'a>(h: &'a Harness<'_, Option<EditorApp>>) -> &'a EditorApp {
    h.state().as_ref().unwrap()
}
fn app_mut<'a>(h: &'a mut Harness<'_, Option<EditorApp>>) -> &'a mut EditorApp {
    h.state_mut().as_mut().unwrap()
}
fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}
fn text(h: &Harness<'_, Option<EditorApp>>) -> String {
    app(h).transcription_review.transcripts.text.clone()
}
fn select_opened_source(h: &mut Harness<'_, Option<EditorApp>>) {
    // Normal Open starts with no selection; choose its actual fixture occurrence
    // only during fresh setup, before Verify and every document-leave question.
    let clip = &app(h).project().timeline.tracks[0].clips[0];
    assert!(matches!(
        &clip.source,
        ClipSource::Media {
            media: MediaId(1),
            video_stream: None,
            audio_stream: Some(0),
        }
    ));
    let id = clip.id;
    app_mut(h).set_selection(vec![id]);
    assert_eq!(app(h).state.selection, [id]);
}
fn type_draft(h: &mut Harness<'_, Option<EditorApp>>, suffix: &str) -> String {
    // Normal source verification is required before the real editor permits typing.
    if current(app(h)).is_none() {
        let verify_label = ct_i18n::tr("transcript-verify");
        h.get_by_role_and_label(Role::Button, &verify_label)
            .scroll_to_me();
        h.run_steps(10);
        assert!(
            can_verify(app(h)),
            "real Verify admission ({suffix}): status={:?}, preview={}, selection={:?}, idle={}",
            app(h).transcription_review.transcripts.status,
            app(h).preview.is_some(),
            app(h).state.selection,
            authority::idle(app(h))
        );
        h.get_by_role_and_label(Role::Button, &verify_label).click();
        h.run_steps(3);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while app(h).transcription_review.transcripts.job.is_some() {
            h.run_steps(1);
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert!(
            current(app(h)).is_some(),
            "Verify result ({suffix}): status={:?}, verified={}, stamp_current={}, preview={}, selection={:?}, idle={}",
            app(h).transcription_review.transcripts.status,
            app(h).transcription_review.transcripts.verified.is_some(),
            app(h)
                .transcription_review
                .transcripts
                .verified
                .as_ref()
                .is_some_and(|(stamp, _)| stamp.current(app(h))),
            app(h).preview.is_some(),
            app(h).state.selection,
            authority::idle(app(h))
        );
    }
    let label = ct_i18n::tr("transcript-reviewed");
    h.get_by_role_and_label(Role::MultilineTextInput, &label)
        .scroll_to_me();
    h.run_steps(10);
    h.get_by_role_and_label(Role::MultilineTextInput, &label)
        .click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::MultilineTextInput, &label)
        .type_text(suffix);
    h.run_steps(3);
    let draft = text(h);
    assert!(draft.contains(suffix));
    assert!(has_uncommitted_correction(app(h)));
    draft
}
fn keep(h: &mut Harness<'_, Option<EditorApp>>) {
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-draft-switch-keep"))
        .click();
    h.run_steps(3);
    assert!(!transition_pending(app(h)));
}
fn discard(h: &mut Harness<'_, Option<EditorApp>>) {
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-leave-discard"))
        .click();
    h.run_steps(3);
    assert!(!transition_pending(app(h)));
}
fn headless_close(h: &mut Harness<'_, Option<EditorApp>>) {
    h.input_mut()
        .viewports
        .entry(ViewportId::ROOT)
        .or_default()
        .events
        .push(ViewportEvent::Close);
    h.step();
    assert!(
        h.output().viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::CancelClose)
    );
    h.run_steps(2);
}

#[test]
fn actual_textedit_new_open_close_keep_discard_preserves_drafts_and_normal_document_prompts() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (fixture, info) = pcm_fixture();
    let reopened = fixture._dir.path().join("owned-reopen.ctproj");
    let other = fixture._dir.path().join("other-generated.ctproj");
    let ctx = Context::default();
    let seeded = fixture_app(&fixture, &info, &ctx);
    let original = seeded.root_project().clone();
    original.save(&reopened).unwrap();
    Project::default().save(&other).unwrap();
    let source_bytes = std::fs::read(&fixture.path).unwrap();
    let reopen_bytes = std::fs::read(&reopened).unwrap();
    let other_bytes = std::fs::read(&other).unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 1400.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                state
                    .get_or_insert_with(|| fixture_app(&fixture, &info, ui.ctx()))
                    .show(ui);
            },
            None,
        );
    h.run_steps(3);
    let original_document = app(&h).doc.instance_id();
    let initial_history = history(app(&h));
    let draft = type_draft(&mut h, " unapplied New correction");
    assert_eq!(history(app(&h)), initial_history);
    app_mut(&mut h).request(Pending::NewProject);
    h.run_steps(3);
    assert!(transition_pending(app(&h)));
    assert!(app(&h).state.pending.is_none());
    assert_eq!(text(&h), draft);
    assert_eq!(app(&h).root_project(), &original);
    assert_eq!(app(&h).doc.instance_id(), original_document);
    keep(&mut h);
    assert_eq!(text(&h), draft);
    assert_eq!(history(app(&h)), initial_history);

    // Hiding the viewer does not make its unaccepted work disposable.
    close(app_mut(&mut h));
    headless_close(&mut h);
    assert!(transition_pending(app(&h)));
    assert!(app(&h).state.pending.is_none());
    keep(&mut h);
    assert_eq!(text(&h), draft);
    assert_eq!(app(&h).root_project(), &original);
    assert_eq!(history(app(&h)), initial_history);
    app_mut(&mut h).request(Pending::NewProject);
    h.run_steps(3);
    discard(&mut h);
    assert_ne!(app(&h).doc.instance_id(), original_document);
    assert_eq!(app(&h).root_project(), &Project::default());
    assert!(app(&h).state.pending.is_none());

    // Open uses an explicit owned fixture path; settings_path is None throughout.
    app_mut(&mut h).perform(Pending::Open(Some(reopened.clone())));
    open(app_mut(&mut h));
    select_record(app_mut(&mut h), fixture.record.id);
    select_opened_source(&mut h);
    h.run_steps(3);
    assert_eq!(app(&h).root_project(), &original);
    let opened_document = app(&h).doc.instance_id();
    let opened_history = history(app(&h));
    let draft = type_draft(&mut h, " unapplied Open correction");
    app_mut(&mut h).perform(Pending::Open(Some(other.clone())));
    h.run_steps(3);
    assert!(transition_pending(app(&h)));
    keep(&mut h);
    assert_eq!(text(&h), draft);
    assert_eq!(app(&h).doc.instance_id(), opened_document);
    assert_eq!(history(app(&h)), opened_history);
    app_mut(&mut h).perform(Pending::Open(Some(other.clone())));
    h.run_steps(3);
    discard(&mut h);
    assert_eq!(app(&h).root_project(), &Project::default());
    assert_eq!(app(&h).doc.path.as_deref(), Some(other.as_path()));

    app_mut(&mut h).perform(Pending::Open(Some(reopened.clone())));
    open(app_mut(&mut h));
    select_record(app_mut(&mut h), fixture.record.id);
    select_opened_source(&mut h);
    h.run_steps(3);
    let draft = type_draft(&mut h, " newer while discard is queued");
    app_mut(&mut h).request(Pending::NewProject);
    h.run_steps(3);
    let point = h
        .get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-leave-discard"))
        .rect()
        .center();
    h.event(egui::Event::PointerButton {
        pos: point,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(1);
    let newer = format!("{draft} and another edit");
    app_mut(&mut h).transcription_review.transcripts.text = newer.clone();
    h.event(egui::Event::PointerButton {
        pos: point,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(3);
    assert!(!transition_pending(app(&h)));
    assert_eq!(text(&h), newer);
    assert_eq!(app(&h).root_project(), &original);

    // Public numbers can match while the strong editor owner is new.
    app_mut(&mut h).request(Pending::NewProject);
    h.run_steps(3);
    let point = h
        .get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-leave-discard"))
        .rect()
        .center();
    h.event(egui::Event::PointerButton {
        pos: point,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(1);
    let before_numbers = history(app(&h));
    let old_owner = app(&h).doc.editor.owner();
    let replacement = app(&h).doc.editor.clone();
    app_mut(&mut h).doc.editor = replacement;
    assert!(app(&h).doc.editor.owner() != old_owner);
    assert_eq!(history(app(&h)), before_numbers);
    open(app_mut(&mut h));
    select_record(app_mut(&mut h), fixture.record.id);
    app_mut(&mut h).transcription_review.transcripts.text = "New owner correction".into();
    h.event(egui::Event::PointerButton {
        pos: point,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(3);
    assert!(!transition_pending(app(&h)));
    assert_eq!(text(&h), "New owner correction");
    assert_eq!(app(&h).root_project(), &original);

    // Explicit draft discard re-enters the ordinary dirty-model question.
    app_mut(&mut h)
        .edit("Generated manual marker", |project| {
            project.timeline.add_marker(Time(17), "retained marker");
            Ok(())
        })
        .unwrap();
    let dirty_project = app(&h).root_project().clone();
    let dirty_history = history(app(&h));
    headless_close(&mut h);
    assert!(transition_pending(app(&h)));
    assert!(app(&h).state.pending.is_none());
    discard(&mut h);
    assert!(matches!(app(&h).state.pending, Some(Pending::Quit)));
    assert_eq!(text(&h), fixture.record.analysis.segments[0].reviewed_text);
    assert_eq!(app(&h).root_project(), &dirty_project);
    assert_eq!(history(app(&h)), dirty_history);
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("dialog-cancel"))
        .click();
    h.run_steps(3);
    assert!(app(&h).state.pending.is_none());
    assert_eq!(app(&h).root_project(), &dirty_project);
    assert_eq!(history(app(&h)), dirty_history);
    assert_eq!(std::fs::read(&fixture.path).unwrap(), source_bytes);
    assert_eq!(std::fs::read(&reopened).unwrap(), reopen_bytes);
    assert_eq!(std::fs::read(&other).unwrap(), other_bytes);
}
