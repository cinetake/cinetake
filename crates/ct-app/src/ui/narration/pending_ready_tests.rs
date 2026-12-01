//! A completed probe is still pending narration until its owning document adopts it.

use super::*;
use crate::app::Pending;
use crate::media_library::EntryStatus;
use ct_model::{Clip, ClipSource};
use egui::{Event, Modifiers, PointerButton, pos2};
use egui_kittest::Harness;
use std::time::Instant;

type Ui = Harness<'static, Option<EditorApp>>;

fn app(harness: &mut Ui) -> &mut EditorApp {
    harness.state_mut().as_mut().unwrap()
}

fn harness() -> Ui {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                state
                    .get_or_insert_with(|| {
                        let mut app = EditorApp::new(
                            ui.ctx(),
                            crate::settings::Settings {
                                language: Some(ct_i18n::Language::English),
                                ..Default::default()
                            },
                            None,
                            None,
                        );
                        app.state.narration = NarrationState::from_devices(Vec::new(), None);
                        app
                    })
                    .show(ui);
            },
            None,
        );
    harness.run_steps(2);
    harness
}

fn generated_take(path: &Path) {
    let frames = 4_800_u32;
    let data_bytes = frames * 2;
    let mut bytes = Vec::with_capacity((44 + data_bytes) as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&48_000_u32.to_le_bytes());
    bytes.extend_from_slice(&96_000_u32.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_bytes.to_le_bytes());
    for _ in 0..frames {
        bytes.extend_from_slice(&8192_i16.to_le_bytes());
    }
    std::fs::write(path, bytes).unwrap();
}

fn held_pointer(harness: &mut Ui, pressed: bool) {
    // Outside every widget: only the already-open live gesture owns this press.
    let pos = pos2(-10.0, -10.0);
    // Harness::step runs each queued event as its own frame. Do not queue a
    // preceding PointerMoved frame without a held button: app.show would quite
    // correctly finish the live gesture before this press reaches it.
    harness.event(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    harness.step();
    assert_eq!(harness.ctx.input(|input| input.pointer.any_down()), pressed);
}

fn check_pending_ready(pending: Pending, dirty: bool) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("generated-take.wav");
    generated_take(&path);
    let mut harness = harness();
    let clip = app(&mut harness)
        .edit("Existing picture", |project| {
            project.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(3.0),
                    ClipSource::Color([32, 64, 96, 255]),
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    app(&mut harness).doc.editor.mark_saved();
    if dirty {
        app(&mut harness).edit("Existing unsaved change", |project| {
            project.timeline.add_marker(Time::ZERO, "Existing marker");
            Ok(())
        });
    }
    harness.run_steps(2);
    // The real absolute-value control seam opens a gesture without applying an
    // unchanged candidate. Unlike apply_untracked, this does not dirty a clean
    // document merely because a pointer gesture has begun.
    app(&mut harness).edit_project_live_from_start(
        egui::Id::new(("pending narration control", clip)),
        "Unmodified drag",
        |_| Ok(()),
    );
    held_pointer(&mut harness, true);
    assert!(app(&mut harness).is_dragging_edit());
    assert_eq!(app(&mut harness).doc.is_dirty(), dirty);
    let before = app(&mut harness).root_project().clone();
    let owner = app(&mut harness).doc.instance_id();
    let undo_before = app(&mut harness).doc.editor.undo_id();
    let start = Time::from_seconds(0.75);
    import(app(&mut harness), path.clone(), start);
    let id = app(&mut harness)
        .media
        .entries()
        .iter()
        .find(|entry| entry.path == path)
        .unwrap()
        .id;
    let ctx = harness.ctx.clone();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app(&mut harness).media.poll(&ctx);
        let entry = app(&mut harness).media.get(id).unwrap();
        assert!(
            !matches!(entry.status, EntryStatus::Failed(_)),
            "probe failed: {:?}",
            entry.status
        );
        if entry.status == EntryStatus::Ready && entry.waveform.is_some() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "generated take did not finish probing"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    // Exercise the real deferred-adoption branch, rather than just inspecting a
    // hand-built pending state. The pointer stays held and the gesture has no edits.
    harness.step();
    assert!(app(&mut harness).is_dragging_edit());
    assert!(app(&mut harness).root_project().media(id).is_none());
    assert_eq!(app(&mut harness).state.narration.pending.len(), 1);
    assert_eq!(app(&mut harness).doc.is_dirty(), dirty);

    app(&mut harness).request(pending.clone());
    assert_eq!(
        app(&mut harness).state.pending,
        Some(pending.clone()),
        "ready narration must still gate document replacement/close"
    );
    assert_eq!(app(&mut harness).doc.instance_id(), owner);
    assert!(
        app(&mut harness).is_placing_narration(),
        "Save/Don't Save must wait until adoption"
    );
    assert_eq!(app(&mut harness).state.narration.pending[0].path, path);
    assert_eq!(app(&mut harness).root_project(), &before);
    assert_eq!(app(&mut harness).doc.editor.undo_id(), undo_before);

    held_pointer(&mut harness, false);
    assert_eq!(app(&mut harness).doc.instance_id(), owner);
    assert_eq!(app(&mut harness).state.pending, Some(pending));
    assert!(!app(&mut harness).is_placing_narration());
    assert!(app(&mut harness).state.narration.pending.is_empty());
    let placed: Vec<_> = app(&mut harness)
        .root_project()
        .timeline
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| clip.source.media_id() == Some(id))
        .collect();
    assert_eq!(placed.len(), 1);
    assert_eq!(placed[0].start, start);
    assert!(app(&mut harness).root_project().media(id).is_some());
    assert!(app(&mut harness).doc.is_dirty());
    app(&mut harness).doc.editor.undo();
    assert_eq!(
        app(&mut harness).root_project(),
        &before,
        "one undo removes both narration and media adoption"
    );
    assert_eq!(app(&mut harness).doc.editor.undo_id(), undo_before);
    assert_eq!(app(&mut harness).doc.is_dirty(), dirty);
    drop(harness);
    assert!(
        path.is_file(),
        "the owned take is retained until fixture cleanup"
    );
    directory.close().unwrap();
}

#[test]
fn ready_narration_blocks_new_project_during_an_unmodified_clean_drag() {
    check_pending_ready(Pending::NewProject, false);
}

#[test]
fn ready_narration_blocks_new_project_during_an_already_dirty_drag() {
    check_pending_ready(Pending::NewProject, true);
}

#[test]
fn ready_narration_blocks_close_during_an_unmodified_clean_drag() {
    check_pending_ready(Pending::Quit, false);
}

#[test]
fn ready_narration_blocks_close_during_an_already_dirty_drag() {
    check_pending_ready(Pending::Quit, true);
}

fn check_failed_probe(remove_entry: bool) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("invalid-generated-take.wav");
    std::fs::write(&path, b"This generated fixture is not an audio file.").unwrap();
    let mut harness = harness();
    let before = app(&mut harness).root_project().clone();
    let owner = app(&mut harness).doc.instance_id();
    import(app(&mut harness), path.clone(), Time::ZERO);
    let id = app(&mut harness).media.entries()[0].id;
    assert!(in_progress(app(&mut harness)), "analyzing still blocks");
    let ctx = harness.ctx.clone();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app(&mut harness).media.poll(&ctx);
        if matches!(
            app(&mut harness).media.get(id).unwrap().status,
            EntryStatus::Failed(_)
        ) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "invalid generated file did not finish probing"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    if remove_entry {
        app(&mut harness).media.remove_failed(id);
        assert!(app(&mut harness).media.get(id).is_none());
    }
    assert_eq!(app(&mut harness).state.narration.pending.len(), 1);
    assert!(!in_progress(app(&mut harness)));
    assert_eq!(app(&mut harness).root_project(), &before);
    assert!(!app(&mut harness).doc.is_dirty());
    app(&mut harness).request(Pending::NewProject);
    assert!(app(&mut harness).state.pending.is_none());
    assert_ne!(app(&mut harness).doc.instance_id(), owner);
    assert!(app(&mut harness).state.narration.pending.is_empty());
    drop(harness);
    assert!(path.is_file(), "failed input is preserved for the user");
    directory.close().unwrap();
}

#[test]
fn failed_narration_probe_does_not_block_document_replacement() {
    check_failed_probe(false);
}

#[test]
fn removed_failed_narration_entry_does_not_block_document_replacement() {
    check_failed_probe(true);
}
