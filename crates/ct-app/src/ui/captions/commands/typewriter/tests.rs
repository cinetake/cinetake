//! Focused command/history custody; generated data only, no capture device.
use super::*;
use crate::{document::Document, palette_commands, ui::captions};
use ct_model::{
    Clip, ClipSource, Group, Project,
    captions::{CaptionFade, CaptionFormat, CaptionTrack},
};
use egui::Context;

mod gui;
mod slide_in;

const ORIGINAL: &str = "\u{feff}WEBVTT\r\n\r\nsource-id\r\n00:01.000 --> 00:03.000 align:start\r\nVisual typewriter sample\r\n";

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn project() -> (Project, CaptionId) {
    let mut project = Project::default();
    project.settings.canvas = [640, 360];
    project.settings.background = [0, 0, 0, 255];
    project.timeline.captions = CaptionTrack::parse(ORIGINAL, CaptionFormat::WebVtt).unwrap();
    let cue = &mut project.timeline.captions.cues[0];
    let id = cue.id;
    cue.fade = Some(CaptionFade::preset(ms(2000)));
    cue.fade.as_mut().unwrap().shift(Time(7));
    cue.style.background = None;
    cue.style.text.size = 36.0;
    cue.style.margin = 24.0;
    (project, id)
}
fn setup() -> (Context, EditorApp, CaptionId) {
    let ctx = Context::default();
    let (project, id) = project();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(project, None);
    captions::select(&mut app, Some(id));
    (ctx, app, id)
}
fn command(id: &str) -> palette_commands::Command {
    let mut found = palette_commands::all()
        .into_iter()
        .filter(|c| c.stable_id() == id);
    let command = found
        .next()
        .unwrap_or_else(|| panic!("missing command {id}"));
    assert!(found.next().is_none(), "duplicate {id}");
    command
}
#[derive(Debug, PartialEq)]
struct Snapshot {
    project: Project,
    revision: u64,
    epoch: u64,
    undo: Option<u64>,
    redo: Option<u64>,
    dirty: bool,
    live: bool,
    selected: Option<CaptionId>,
    playhead: Time,
    range: Option<(Time, Time)>,
}
fn snapshot(app: &EditorApp) -> Snapshot {
    Snapshot {
        project: app.root_project().clone(),
        revision: app.doc.editor.revision(),
        epoch: app.doc.editor.identity_epoch(),
        undo: app.doc.editor.undo_id(),
        redo: app.doc.editor.redo_id(),
        dirty: app.doc.is_dirty(),
        live: app.has_open_live_edit(),
        selected: app.state.timeline.captions.selected,
        playhead: app.state.playhead,
        range: app.state.timeline.range,
    }
}

#[test]
fn palette_typewriter_changes_only_its_channel_and_preserves_static_import_bytes() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (ctx, mut app, id) = setup();
    let before = app.root_project().clone();
    let enable = command("caption.typewriter.enable");
    let clear = command("caption.typewriter.clear");
    assert!(enable.enabled(&app));
    assert!(!clear.enabled(&app));
    enable.execute(&mut app, &ctx);
    let mut expected = before.clone();
    expected.timeline.captions.cue_mut(id).unwrap().typewriter =
        Some(CaptionTypewriter::preset(ms(2000)));
    assert_eq!(app.root_project(), &expected);
    assert_eq!(
        app.project()
            .timeline
            .captions
            .export(CaptionFormat::WebVtt),
        ORIGINAL
    );
    let enabled = snapshot(&app);
    enable.execute(&mut app, &ctx);
    assert_eq!(snapshot(&app), enabled, "same enabled value is not a reset");
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    clear.execute(&mut app, &ctx);
    assert_eq!(app.root_project(), &before);
    let cleared = snapshot(&app);
    clear.execute(&mut app, &ctx);
    assert_eq!(snapshot(&app), cleared);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &expected);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &before);

    // A Typewriter-only cue must explain the actual static file writer too.
    expected.timeline.captions.cue_mut(id).unwrap().fade = None;
    app.doc = Document::new(expected.clone(), None);
    let directory = tempfile::tempdir().unwrap();
    for (format, extension) in [(CaptionFormat::Srt, "srt"), (CaptionFormat::WebVtt, "vtt")] {
        app.state.notice = None;
        let path = directory.path().join(format!("static.{extension}"));
        crate::caption_notices::export_file(&mut app, format, &path);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            before.timeline.captions.export(format)
        );
        let notice = app
            .state
            .notice
            .as_ref()
            .expect("Typewriter-only static export notice");
        assert!(!notice.is_error);
        assert_eq!(notice.text, ct_i18n::tr(crate::caption_notices::KEY));
        assert_eq!(app.root_project(), &expected);
        assert!(!app.doc.editor.can_undo());
    }
}

#[test]
fn immediate_authority_noops_live_typing_owners_scopes_and_pending_capture_are_safe() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (_, mut app, id) = setup();
    assert!(execute(&mut app, id, true, "Enable generated typewriter"));
    app.edit_project_live("Unfinished typing", |p| {
        p.timeline.captions.cue_mut(id).unwrap().text.push('!');
        Ok(())
    });
    let before = snapshot(&app);
    assert!(!execute(&mut app, id, true, "No-op"));
    assert_eq!(
        snapshot(&app),
        before,
        "no-op must not finish another gesture"
    );
    app.finish_live_edit();
    let typed = app.root_project().clone();
    assert!(execute(&mut app, id, false, "Clear generated typewriter"));
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &typed);

    for invalidation in 0..5 {
        let (_, mut app, id) = setup();
        let request = Request::capture(&app, id, true).unwrap();
        match invalidation {
            0 => app.doc.editor = app.doc.editor.clone(),
            1 => captions::select(&mut app, None),
            2 => {
                app.edit_project_live("Later typing", |p| {
                    p.timeline.captions.cue_mut(id).unwrap().text.push('?');
                    Ok(())
                });
            }
            3 => app.doc = Document::new(app.root_project().clone(), None),
            _ => app.state.pending = Some(crate::app::Pending::Quit),
        }
        let before = snapshot(&app);
        assert!(!request.apply(&mut app, "Stale typewriter action"));
        assert_eq!(snapshot(&app), before, "invalidation {invalidation}");
    }

    // The concrete checkbox also rejects an old press after a same-numbered
    // public editor replacement, rather than freshly authorizing its release.
    {
        use egui_kittest::{Harness, kittest::Queryable};
        let mut h = Harness::builder()
            .with_size(egui::vec2(500.0, 200.0))
            .build_ui_state(
                |ui, app: &mut Option<EditorApp>| {
                    let app = app.get_or_insert_with(|| {
                        let (project, id) = project();
                        let mut app = EditorApp::new_without_playback(
                            ui.ctx(),
                            crate::app::tests::settings(),
                            None,
                            None,
                        );
                        app.doc = Document::new(project, None);
                        captions::select(&mut app, Some(id));
                        app
                    });
                    let id = app.state.timeline.captions.selected.unwrap();
                    let cue = app.project().timeline.captions.cue(id).unwrap().clone();
                    checkbox(ui, app, &cue);
                },
                None,
            );
        h.run_steps(3);
        let at = h
            .get_by_role_and_label(
                egui::accesskit::Role::CheckBox,
                &ct_i18n::tr("cap-typewriter"),
            )
            .rect()
            .center();
        h.event(egui::Event::PointerMoved(at));
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(1);
        let app = h.state_mut().as_mut().unwrap();
        app.doc.editor = app.doc.editor.clone();
        let before = snapshot(app);
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(2);
        assert_eq!(snapshot(h.state().as_ref().unwrap()), before);
    }

    // An explicit change finishes older typing as its own Undo, then changes
    // only the new optional channel, with no cached whole-cue writeback.
    let (_, mut app, id) = setup();
    let initial = app.root_project().clone();
    app.edit_project_live("Earlier typing", |p| {
        p.timeline.captions.cue_mut(id).unwrap().text.push('!');
        Ok(())
    });
    let typed = app.root_project().clone();
    assert!(execute(
        &mut app,
        id,
        true,
        "Enable typewriter after typing"
    ));
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &typed);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &initial);

    for locked in [false, true] {
        let (_, mut app, id) = setup();
        let child = app.project().timeline.clone();
        let mut root = app.root_project().clone();
        let group = root
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    ms(5000),
                    ms(4000),
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(ms(4000)),
                ),
            )
            .unwrap();
        root.timeline.tracks[0].locked = locked;
        app.doc = Document::new(root, None);
        assert!(app.doc.editor.focus(vec![group]));
        captions::select(&mut app, Some(id));
        let before = app.root_project().clone();
        assert_eq!(execute(&mut app, id, true, "Focused typewriter"), !locked);
        assert_eq!(
            app.root_project().timeline.captions,
            before.timeline.captions
        );
        if !locked {
            assert!(
                app.project()
                    .timeline
                    .captions
                    .cue(id)
                    .unwrap()
                    .typewriter
                    .is_some()
            );
            assert!(app.doc.editor.undo());
        }
        assert_eq!(app.root_project(), &before);
    }

    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("generated-pending.wav");
    let data = 3200_u32;
    let mut wav = b"RIFF".to_vec();
    wav.extend_from_slice(&(36 + data).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    for value in [16_u32, 0x0001_0001, 16000, 32000, 0x0010_0002] {
        wav.extend_from_slice(&value.to_le_bytes());
    }
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data.to_le_bytes());
    wav.resize(44 + data as usize, 0);
    std::fs::write(&source, &wav).unwrap();
    for narration in [false, true] {
        let (_, mut app, id) = setup();
        if narration {
            crate::ui::narration::import(&mut app, source.clone(), Time::ZERO);
            assert!(app.is_placing_narration());
        } else {
            app.import_recording(source.clone(), directory.path().join("unused.cursor"));
            assert!(app.is_placing_recording());
        }
        let before = snapshot(&app);
        assert!(!execute(&mut app, id, true, "Pending capture refuses"));
        assert_eq!(snapshot(&app), before);
    }
    assert_eq!(std::fs::read(source).unwrap(), wav);
}
