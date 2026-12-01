//! Actual EditorApp owner/transaction tests with an explicitly injected held worker.
//! The fake backend does not verify model files or establish native recognition.
use super::*;
use ct_model::captions::{CaptionFade, CaptionFormat, CaptionId, CaptionTrack};
use ct_model::{Clip, ClipSource, MediaId, MediaInfo, MediaItem, Project};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn actual_clip_selection_away_and_back_revokes_ready_owner_before_another_paint() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    let original = app.state.selection[0];
    let other = app
        .edit("Second selectable source", |project| {
            let mut clip = project.timeline.clip(original).unwrap().clone();
            clip.start = Time::from_millis(3000);
            project.timeline.insert_clip(0, clip)
        })
        .unwrap();
    let held = begin(&mut app, &ctx);
    ready(&mut app, &ctx, &held, cues());
    let before = history(&app);
    crate::ui::clip_links::select(&mut app, original, false);
    assert!(
        can_apply(&app),
        "a genuine same-selection operation must preserve the draft"
    );
    crate::ui::clip_links::select(&mut app, other, false);
    crate::ui::clip_links::select(&mut app, original, false);
    assert!(
        !can_apply(&app),
        "P4_SELECTION_RETURN_MUST_NOT_REVIVE_READY"
    );
    assert!(!apply(&mut app, &ctx));
    assert_eq!(history(&app), before);
}

struct Fixture {
    _directory: tempfile::TempDir,
    source: PathBuf,
    model: PathBuf,
    vad: PathBuf,
    original: Vec<u8>,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("generated-owner.wav");
        let model = directory.path().join("mock-worker-model.bin");
        let vad = directory.path().join("mock-worker-vad.bin");
        let payload = 32_000u32 * 2;
        let mut original = Vec::with_capacity(44 + payload as usize);
        original.extend_from_slice(b"RIFF");
        original.extend_from_slice(&(36 + payload).to_le_bytes());
        original.extend_from_slice(b"WAVEfmt ");
        original.extend_from_slice(&16u32.to_le_bytes());
        original.extend_from_slice(&1u16.to_le_bytes());
        original.extend_from_slice(&1u16.to_le_bytes());
        original.extend_from_slice(&16_000u32.to_le_bytes());
        original.extend_from_slice(&32_000u32.to_le_bytes());
        original.extend_from_slice(&2u16.to_le_bytes());
        original.extend_from_slice(&16u16.to_le_bytes());
        original.extend_from_slice(b"data");
        original.extend_from_slice(&payload.to_le_bytes());
        for frame in 0..32_000 {
            let sample: i16 = if frame % 32 < 16 { 4096 } else { -4096 };
            original.extend_from_slice(&sample.to_le_bytes());
        }
        std::fs::write(&source, &original).unwrap();
        std::fs::write(&model, b"injected-worker-only model, not a real GGML model").unwrap();
        std::fs::write(&vad, b"injected-worker-only VAD, not a real GGML model").unwrap();
        Self {
            _directory: directory,
            source,
            model,
            vad,
            original,
        }
    }

    fn app(&self) -> (Context, EditorApp) {
        let ctx = Context::default();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: MediaId(1),
            name: "Owned generated source".into(),
            path: self.source.clone(),
            cursor: None,
            info: MediaInfo {
                duration: Time::from_millis(2000),
                container: "wav".into(),
                video: vec![],
                audio: vec![ct_model::media::AudioStreamInfo {
                    index: 0,
                    sample_rate: 16_000,
                    channels: 1,
                    codec: "pcm_s16le".into(),
                    bit_rate: None,
                    title: None,
                }],
                file_size: self.original.len() as u64,
                is_still_image: false,
            },
            provenance: None,
        });
        let clip = project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_millis(2000),
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: None,
                        audio_stream: Some(0),
                    },
                    Time::ZERO,
                    Some(Time::from_millis(2000)),
                ),
            )
            .unwrap();
        project.timeline.captions = CaptionTrack::parse(
            "\u{feff}1\r\n00:00:00,000 --> 00:00:02,000\r\nExisting manual cue\r\n",
            CaptionFormat::Srt,
        )
        .unwrap();
        let manual = &mut project.timeline.captions.cues[0];
        manual.id = CaptionId(u64::MAX);
        manual.fade = Some(CaptionFade::preset(Time::from_millis(2000)));
        manual.style.text.bold = true;
        manual.identifier = Some("kept original identifier".into());
        manual.settings = "align:start".into();
        app.doc = crate::document::Document::new(project, None);
        app.media.reset_for(app.doc.root_project());
        app.set_selection(vec![clip]);
        app.edit("Existing history", |project| {
            project.timeline.tracks[0].name = Some("Existing track".into());
            Ok(())
        })
        .unwrap();
        assert!(configure(&mut app, self.model.clone(), self.vad.clone()));
        (ctx, app)
    }
}

struct Held {
    status: Mutex<worker::Status>,
    finished: AtomicBool,
    cancelled: AtomicBool,
    retired: AtomicBool,
}

struct Fake(Arc<Held>);
impl Running for Fake {
    fn status(&self) -> worker::Status {
        self.0.status.lock().unwrap().clone()
    }
    fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::SeqCst);
    }
    fn is_finished(&self) -> bool {
        self.0.finished.load(Ordering::SeqCst)
    }
    fn retire(&mut self) {
        assert!(
            self.is_finished(),
            "UI must never join an unfinished worker"
        );
        self.0.retired.store(true, Ordering::SeqCst);
    }
}

fn begin(app: &mut EditorApp, ctx: &Context) -> Arc<Held> {
    let held = Arc::new(Held {
        status: Mutex::new(worker::Status::Preparing),
        finished: AtomicBool::new(false),
        cancelled: AtomicBool::new(false),
        retired: AtomicBool::new(false),
    });
    let worker = Arc::clone(&held);
    assert!(start_with(app, ctx, move |request, _| {
        assert_eq!(request.stream, 0);
        assert_eq!(request.crop, Time::ZERO..Time::from_millis(2000));
        assert_eq!(request.clock.start, Time::ZERO);
        Ok(Box::new(Fake(worker)))
    }));
    held
}

fn cues() -> Vec<Cue> {
    vec![
        Cue {
            start: Time::from_millis(250),
            end: Time::from_millis(750),
            text: "First generated cue".into(),
        },
        Cue {
            start: Time::from_millis(500),
            end: Time::from_millis(1000),
            text: "Overlapping generated cue".into(),
        },
    ]
}

fn ready(app: &mut EditorApp, ctx: &Context, held: &Arc<Held>, cues: Vec<Cue>) {
    let source = worker::SourceSnapshot::capture(&app.project().media[0].path).unwrap();
    *held.status.lock().unwrap() = worker::Status::Ready(Arc::new(worker::Report {
        cues,
        source,
        analysis: None,
    }));
    held.finished.store(true, Ordering::SeqCst);
    update(app, ctx);
}

#[derive(Debug, PartialEq)]
struct History {
    project: Project,
    undo: Option<u64>,
    redo: Option<u64>,
    revision: u64,
    dirty: bool,
}
fn history(app: &EditorApp) -> History {
    History {
        project: app.root_project().clone(),
        undo: app.doc.editor.undo_id(),
        redo: app.doc.editor.redo_id(),
        revision: app.doc.editor.revision(),
        dirty: app.doc.is_dirty(),
    }
}

#[test]
fn reviewed_append_preserves_manual_payload_and_has_one_undo_without_restarting() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    let before = history(&app);
    assert!(before.undo.is_some());
    let held = begin(&mut app, &ctx);
    ready(&mut app, &ctx, &held, cues());
    assert_eq!(app.transcription_review.phase(), Phase::Ready);
    assert!(held.retired.load(Ordering::SeqCst));
    let draft = app.transcription_review.draft.as_mut().unwrap();
    draft.rows[0].cue.text = "Reviewed\ncorrection".into();
    draft.rows[1].included = false;
    assert_eq!(
        history(&app),
        before,
        "draft review/edit/exclusion is not a project edit"
    );
    assert!(apply(&mut app, &ctx));
    let after = app.root_project().clone();
    assert_eq!(
        after.timeline.captions.cue(CaptionId(u64::MAX)),
        before.project.timeline.captions.cue(CaptionId(u64::MAX))
    );
    assert_eq!(after.timeline.captions.cues.len(), 2);
    let added = after
        .timeline
        .captions
        .cues
        .iter()
        .find(|cue| cue.id != CaptionId(u64::MAX))
        .unwrap();
    assert_eq!(
        (added.start, added.end, added.text.as_str()),
        (
            Time::from_millis(250),
            Time::from_millis(750),
            "Reviewed\ncorrection"
        )
    );
    assert!(!apply(&mut app, &ctx), "accepted draft is consumed once");
    assert!(app.doc.editor.undo());
    assert_eq!(
        app.root_project(),
        &before.project,
        "one Undo removes all and only generated additions"
    );
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &after);
    update(&mut app, &ctx);
    assert!(app.transcription_review.worker.is_none());
    assert_eq!(std::fs::read(&fixture.source).unwrap(), fixture.original);
}

#[test]
fn cancellation_latches_and_blocks_retry_until_owned_worker_retires() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    let before = history(&app);
    let held = begin(&mut app, &ctx);
    cancel(&mut app);
    assert!(held.cancelled.load(Ordering::SeqCst));
    assert_eq!(app.transcription_review.phase(), Phase::Cancelling);
    assert!(!start_with(&mut app, &ctx, |_, _| panic!(
        "new worker must wait for old teardown"
    )));
    let report = worker::Report {
        cues: cues(),
        analysis: None,
        source: worker::SourceSnapshot::capture(&fixture.source).unwrap(),
    };
    *held.status.lock().unwrap() = worker::Status::Ready(Arc::new(report));
    update(&mut app, &ctx);
    assert_eq!(app.transcription_review.phase(), Phase::Cancelling);
    assert!(!apply(&mut app, &ctx));
    held.finished.store(true, Ordering::SeqCst);
    update(&mut app, &ctx);
    assert_eq!(app.transcription_review.phase(), Phase::Cancelled);
    assert!(held.retired.load(Ordering::SeqCst));
    assert_eq!(history(&app), before);
    let next = begin(&mut app, &ctx);
    update(&mut app, &ctx);
    assert_eq!(app.transcription_review.phase(), Phase::Preparing);
    next.finished.store(true, Ordering::SeqCst);
    cancel(&mut app);
    update(&mut app, &ctx);
}

/// The speech helper's temporary copies (helper, model, VAD) belong to the worker
/// until it ends. Closing the window cancels it and waits for that end.
#[test]
fn closing_cancels_recognition_and_waits_until_its_worker_retired() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    app.doc.editor.mark_saved();
    let held = begin(&mut app, &ctx);
    let frame = |app: &mut EditorApp, close: bool| {
        let mut input = egui::RawInput::default();
        if close {
            input
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .events
                .push(egui::ViewportEvent::Close);
        }
        let mut output = ctx.run_ui(input, |ui| app.show(ui));
        // No renderer takes the font atlas here.
        output.textures_delta.clear();
        output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|viewport| viewport.commands.clone())
            .unwrap_or_default()
    };
    let commands = frame(&mut app, true);
    assert!(commands.contains(&egui::ViewportCommand::CancelClose));
    assert!(!commands.contains(&egui::ViewportCommand::Close));
    assert!(
        held.cancelled.load(Ordering::SeqCst),
        "closing cancels recognition"
    );
    let commands = frame(&mut app, false);
    assert!(
        !commands.contains(&egui::ViewportCommand::Close),
        "the worker still owns its temporary files"
    );
    assert!(!held.retired.load(Ordering::SeqCst));
    held.finished.store(true, Ordering::SeqCst);
    let commands = frame(&mut app, false);
    assert!(commands.contains(&egui::ViewportCommand::Close));
    assert!(held.retired.load(Ordering::SeqCst));
    assert!(!app.transcription_review.is_busy());
}

#[test]
fn equal_numbered_cloned_editor_cannot_apply_an_old_ready_draft() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    let held = begin(&mut app, &ctx);
    ready(&mut app, &ctx, &held, cues());
    let previous = history(&app);
    let epoch = app.doc.editor.identity_epoch();
    let owner = app.doc.editor.owner();
    app.doc.editor = app.doc.editor.clone();
    assert_eq!(history(&app), previous);
    assert_eq!(app.doc.editor.identity_epoch(), epoch);
    assert_ne!(
        app.doc.editor.owner(),
        owner,
        "Clone is a different editor instance"
    );
    assert!(
        !apply(&mut app, &ctx),
        "no intervening paint may be required"
    );
    assert_eq!(app.transcription_review.phase(), Phase::Stale);
    assert_eq!(history(&app), previous);
}

#[test]
fn observed_owner_transitions_and_same_path_configuration_are_sticky() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for reason in 0..10 {
        let fixture = Fixture::new();
        let (ctx, mut app) = fixture.app();
        let held = begin(&mut app, &ctx);
        ready(&mut app, &ctx, &held, cues());
        match reason {
            0 => {
                let ids = app.state.selection.clone();
                app.set_selection(vec![]);
                app.set_selection(ids);
            }
            1 => {
                set_language(&mut app, backend::Language::German);
                set_language(&mut app, backend::Language::English);
            }
            2 => {
                assert!(configure(
                    &mut app,
                    fixture.model.clone(),
                    fixture.vad.clone()
                ));
            }
            3 => {
                app.media
                    .reload_path(app.doc.root_project(), &fixture.source);
            }
            4 => {
                app.edit("Other edit", |project| {
                    project.timeline.tracks[0].name = Some("different".into());
                    Ok(())
                })
                .unwrap();
                assert!(app.doc.editor.undo());
            }
            5 => {
                std::fs::write(
                    &fixture.model,
                    b"different model length, invalidating the captured metadata owner",
                )
                .unwrap();
            }
            6 => {
                let mut bytes = fixture.original.clone();
                bytes.extend_from_slice(b"source changed");
                std::fs::write(&fixture.source, bytes).unwrap();
            }
            7 => {
                std::fs::write(&fixture.vad, b"different VAD metadata and size").unwrap();
            }
            8 => {
                app.edit("Lock source track", |project| {
                    project.timeline.tracks[0].locked = true;
                    Ok(())
                })
                .unwrap();
            }
            _ => {
                app.doc = crate::document::Document::new(app.root_project().clone(), None);
            }
        }
        let after_transition = history(&app);
        assert!(!apply(&mut app, &ctx), "reason {reason}");
        assert_eq!(
            history(&app),
            after_transition,
            "no stale append for reason {reason}"
        );
    }
}

#[test]
fn invalid_report_is_all_or_none_and_sub_millisecond_times_are_not_widened() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for reason in 0..5 {
        let fixture = Fixture::new();
        let (ctx, mut app) = fixture.app();
        let before = history(&app);
        let held = begin(&mut app, &ctx);
        let mut result = cues();
        match reason {
            0 => result[1].end = result[1].start,
            1 => result[1].end = Time(result[1].start.ticks() + 1),
            2 => result[1].end = Time::from_millis(2001),
            3 => result[1].text = " \n\t".into(),
            _ => result[1].text = "x".repeat(64 * 1024 + 1),
        }
        ready(&mut app, &ctx, &held, result);
        assert_eq!(
            app.transcription_review.phase(),
            Phase::Failed,
            "reason {reason}"
        );
        assert!(!apply(&mut app, &ctx));
        assert_eq!(history(&app), before);
    }
}

#[test]
fn empty_or_excluded_drafts_are_zero_edit_and_exact_one_millisecond_is_preserved() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    let before = history(&app);
    let held = begin(&mut app, &ctx);
    ready(&mut app, &ctx, &held, vec![]);
    assert_eq!(app.transcription_review.phase(), Phase::Ready);
    assert!(!apply(&mut app, &ctx));
    assert_eq!(history(&app), before);
    let held = begin(&mut app, &ctx);
    ready(
        &mut app,
        &ctx,
        &held,
        vec![Cue {
            start: Time::from_millis(500),
            end: Time::from_millis(501),
            text: "Exact millisecond".into(),
        }],
    );
    app.transcription_review.draft.as_mut().unwrap().rows[0].included = false;
    assert!(!apply(&mut app, &ctx));
    assert_eq!(history(&app), before);
    app.transcription_review.draft.as_mut().unwrap().rows[0].included = true;
    assert!(apply(&mut app, &ctx));
    let cue = app
        .project()
        .timeline
        .captions
        .cues
        .iter()
        .find(|cue| cue.id != CaptionId(u64::MAX))
        .unwrap();
    assert_eq!(
        (cue.start, cue.end),
        (Time::from_millis(500), Time::from_millis(501))
    );
}

#[test]
fn equal_local_ids_and_ancestor_lock_never_retarget_a_ready_draft() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    let selected = app.state.selection.clone();
    let mut project = app.root_project().clone();
    let child = std::mem::take(&mut project.timeline);
    project.timeline.add_track(0);
    let first = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(ct_model::Group::new(child.clone()))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    let second = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(3000),
                Time::from_millis(2000),
                ClipSource::Group(Box::new(ct_model::Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    app.doc = crate::document::Document::new(project, None);
    app.media.reset_for(app.doc.root_project());
    assert!(app.doc.editor.focus(vec![first]));
    app.set_selection(selected);
    let held = begin(&mut app, &ctx);
    ready(&mut app, &ctx, &held, cues());
    assert!(app.doc.editor.focus(vec![second]));
    assert!(app.doc.editor.focus(vec![first]));
    let current = history(&app);
    assert!(!apply(&mut app, &ctx));
    assert_eq!(history(&app), current);
    let held = begin(&mut app, &ctx);
    ready(&mut app, &ctx, &held, cues());
    app.doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = true);
    let current = history(&app);
    assert!(!apply(&mut app, &ctx));
    assert_eq!(history(&app), current);
}

#[test]
fn exact_minimum_near_max_is_admitted_without_add_overflow_or_widening() {
    let cue = Cue {
        start: Time(i64::MAX - 705_600),
        end: Time::MAX,
        text: "Exact final millisecond".into(),
    };
    assert!(validate_cues(std::slice::from_ref(&cue), cue.start, Time::MAX).is_ok());
    let mut captions = CaptionTrack::default();
    let id = captions.add(cue.start, cue.end, cue.text.clone());
    let added = captions.cue(id).unwrap();
    assert_eq!(
        (added.start, added.end),
        (Time(i64::MAX - 705_600), Time::MAX)
    );
    assert!(
        validate_cues(
            &[Cue {
                start: Time(i64::MAX - 1),
                end: Time::MAX,
                text: "Too short".into()
            }],
            Time::ZERO,
            Time::MAX
        )
        .is_err()
    );
}

fn registered_generation_command(id: &str) -> crate::palette_commands::Command {
    let found: Vec<_> = crate::palette_commands::all()
        .into_iter()
        .filter(|command| command.stable_id() == id)
        .collect();
    assert_eq!(
        found.len(),
        1,
        "exactly one actual registered command for {id}"
    );
    found[0]
}

#[test]
fn palette_setup_opens_without_runtime_or_finishing_a_real_live_edit() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    app.transcription_review.runtime = None;
    app.transcription_review.open = false;
    let original = history(&app);
    let id = app.state.selection[0];
    let original_name = app.project().timeline.clip(id).unwrap().name.clone();
    app.edit_clip_live("Held ordinary name edit", id, |clip| {
        clip.name = Some("Still typing this name".into());
    });
    let held = history(&app);
    assert_eq!(
        held.undo, original.undo,
        "fixture must retain an unfinished edit"
    );
    assert_ne!(held.project, original.project);
    let open = registered_generation_command("caption.generate");
    assert!(
        open.enabled(&app),
        "setup remains available without a runtime"
    );
    open.execute(&mut app, &ctx);
    assert!(app.transcription_review.open);
    assert!(app.transcription_review.worker.is_none());
    assert!(app.transcription_review.runtime.is_none());
    assert_eq!(
        history(&app),
        held,
        "P4_SETUP_MUST_NOT_FINISH_GENERIC_EDIT_BOUNDARY"
    );
    assert_eq!(app.clip_before_live_edit(id).unwrap().name, original_name);
    app.finish_live_edit();
    assert_ne!(
        app.doc.editor.undo_id(),
        held.undo,
        "the explicit finish still owns this edit"
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original.project);
    assert_eq!(std::fs::read(&fixture.source).unwrap(), fixture.original);
}

#[test]
fn registered_cancel_keeps_live_history_and_registered_apply_is_one_owned_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    let original = app.root_project().clone();
    let held = begin(&mut app, &ctx);
    let id = app.state.selection[0];
    app.edit_clip_live("Held edit during generation", id, |clip| {
        clip.name = Some("An uncommitted ordinary name".into());
    });
    let during = history(&app);
    let cancel_command = registered_generation_command("caption.generate.cancel");
    assert!(cancel_command.enabled(&app));
    cancel_command.execute(&mut app, &ctx);
    assert!(held.cancelled.load(Ordering::SeqCst));
    assert_eq!(app.transcription_review.phase(), Phase::Cancelling);
    assert_eq!(
        history(&app),
        during,
        "P4_CANCEL_MUST_NOT_FINISH_GENERIC_EDIT_BOUNDARY"
    );
    held.finished.store(true, Ordering::SeqCst);
    update(&mut app, &ctx);
    assert_eq!(app.transcription_review.phase(), Phase::Cancelled);
    assert!(!cancel_command.enabled(&app));
    app.finish_live_edit();
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);

    let before = history(&app);
    let held = begin(&mut app, &ctx);
    ready(&mut app, &ctx, &held, cues());
    let apply_command = registered_generation_command("caption.generate.apply");
    assert!(apply_command.enabled(&app));
    apply_command.execute(&mut app, &ctx);
    assert_eq!(app.transcription_review.phase(), Phase::Applied);
    let after = app.root_project().clone();
    assert_eq!(
        after.timeline.captions.cues.len(),
        before.project.timeline.captions.cues.len() + 2
    );
    assert_eq!(
        after.timeline.captions.cue(CaptionId(u64::MAX)),
        before.project.timeline.captions.cue(CaptionId(u64::MAX))
    );
    assert!(!apply_command.enabled(&app));
    let once = history(&app);
    apply_command.execute(&mut app, &ctx);
    assert_eq!(history(&app), once, "consumed review cannot apply twice");
    assert!(app.doc.editor.undo());
    assert_eq!(
        app.root_project(),
        &before.project,
        "one Undo removes the complete reviewed append"
    );
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &after);
    assert_eq!(std::fs::read(&fixture.source).unwrap(), fixture.original);
}

#[test]
fn actual_group_local_view_roundtrip_revokes_old_review_and_fresh_apply_stays_local() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    let selected = app.state.selection.clone();
    let mut project = app.root_project().clone();
    let child = std::mem::take(&mut project.timeline);
    project.timeline.add_track(0);
    let first = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(ct_model::Group::new(child.clone()))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    let second = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(3000),
                Time::from_millis(2000),
                ClipSource::Group(Box::new(ct_model::Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    app.doc = crate::document::Document::new(project, None);
    app.media.reset_for(app.doc.root_project());
    crate::ui::groups::navigate(&mut app, vec![first]);
    app.set_selection(selected.clone());
    let held = begin(&mut app, &ctx);
    ready(&mut app, &ctx, &held, cues());
    let before = history(&app);
    crate::ui::groups::navigate(&mut app, vec![first]);
    crate::ui::groups::sync(&mut app);
    assert_eq!(
        history(&app),
        before,
        "same-path navigation/sync remain no-ops"
    );
    assert!(
        can_apply(&app),
        "same-path observation retains accepted review"
    );
    crate::ui::groups::navigate(&mut app, vec![second]);
    app.set_selection(selected.clone());
    crate::ui::groups::navigate(&mut app, vec![first]);
    assert_eq!(app.doc.editor.path(), &[first]);
    assert_eq!(
        app.state.selection, selected,
        "actual saved local view restores equal local IDs"
    );
    assert_eq!(app.root_project(), &before.project);
    assert_eq!(app.doc.editor.undo_id(), before.undo);
    assert_eq!(app.doc.editor.redo_id(), before.redo);
    assert_eq!(app.doc.is_dirty(), before.dirty);
    assert!(
        !can_apply(&app),
        "P4_ACTUAL_GROUP_RETURN_MUST_NOT_REVIVE_READY"
    );
    assert_eq!(app.transcription_review.phase(), Phase::Stale);

    let held = begin(&mut app, &ctx);
    ready(&mut app, &ctx, &held, cues());
    let apply_command = registered_generation_command("caption.generate.apply");
    assert!(apply_command.enabled(&app));
    apply_command.execute(&mut app, &ctx);
    let root = app.root_project();
    assert_eq!(
        root.timeline.at_path(&[first]).unwrap().captions.cues.len(),
        3
    );
    assert_eq!(
        root.timeline.at_path(&[second]).unwrap().captions,
        before.project.timeline.at_path(&[second]).unwrap().captions
    );
    assert_eq!(root.timeline.captions, before.project.timeline.captions);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.project);
}

#[path = "tests/streams.rs"]
mod streams;

#[path = "tests/stream_choice.rs"]
mod stream_choice;

#[path = "tests/audio_choice_ownership.rs"]
mod audio_choice_ownership;

#[path = "tests/long_crop.rs"]
mod long_crop;

#[path = "tests/alignment_invalidation.rs"]
mod alignment_invalidation;

#[path = "tests/profiles.rs"]
mod profiles;

#[path = "tests/transcripts.rs"]
mod transcripts;

#[path = "tests/typewriter_invalidation.rs"]
mod typewriter_invalidation;

#[path = "tests/automation_caption_text.rs"]
mod automation_caption_text;
