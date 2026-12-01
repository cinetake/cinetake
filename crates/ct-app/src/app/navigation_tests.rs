//! Transport jumps, go to time, range marks, loop playback, nudges, gaps, snapping
//! and the chapter list, through actions, shortcuts and the dialog.
use super::tests::{app, harness, secs, settings};
use super::*;
use egui::{Key, Modifiers};

fn color(start: f64, length: f64) -> Clip {
    Clip::new(
        secs(start),
        secs(length),
        ClipSource::Color([20, 40, 60, 255]),
        Time::ZERO,
        None,
    )
}

/// Track 0: [0,2) [3,5). Track 1: [1,4). Markers at 1.5 and 4.5.
fn editor(ctx: &Context) -> (EditorApp, [ClipId; 3]) {
    let mut a = EditorApp::new(ctx, settings(), None, None);
    let ids = a
        .doc
        .editor
        .apply("Setup", |p| {
            let first = p.timeline.insert_clip(0, color(0.0, 2.0))?;
            let second = p.timeline.insert_clip(0, color(3.0, 2.0))?;
            let other = p.timeline.insert_clip(1, color(1.0, 3.0))?;
            p.timeline.add_marker(secs(4.5), "Later");
            p.timeline.add_marker(secs(1.5), "Early");
            Ok::<_, EditError>([first, second, other])
        })
        .unwrap();
    (a, ids)
}

fn start(a: &EditorApp, id: ClipId) -> Time {
    a.project().timeline.clip(id).unwrap().start
}

#[test]
fn edit_points_and_markers_jump_both_ways_and_stop_at_the_ends() {
    let ctx = Context::default();
    let (mut a, _) = editor(&ctx);
    let revision = a.doc.editor.revision();
    a.state.playhead = secs(1.2);
    a.execute(&ctx, Action::NextEditPoint);
    assert_eq!(a.state.playhead, secs(2.0));
    a.execute(&ctx, Action::NextEditPoint);
    assert_eq!(a.state.playhead, secs(3.0));
    a.execute(&ctx, Action::PrevEditPoint);
    assert_eq!(a.state.playhead, secs(2.0));
    a.execute(&ctx, Action::NextMarker);
    assert_eq!(a.state.playhead, secs(4.5));
    assert!(
        !a.is_enabled(Action::NextMarker),
        "no marker after the last"
    );
    a.execute(&ctx, Action::PrevMarker);
    assert_eq!(a.state.playhead, secs(1.5));
    assert!(!a.is_enabled(Action::PrevMarker));
    a.state.playhead = secs(5.0);
    assert!(
        !a.is_enabled(Action::NextEditPoint),
        "the end is the last edit point"
    );
    a.state.playhead = Time::ZERO;
    assert!(!a.is_enabled(Action::PrevEditPoint));
    assert_eq!(a.doc.editor.revision(), revision, "navigation never edits");
}

#[test]
fn mark_in_and_out_set_the_range_around_the_playhead() {
    let ctx = Context::default();
    let (mut a, _) = editor(&ctx);
    let revision = a.doc.editor.revision();
    a.state.playhead = secs(1.0);
    a.execute(&ctx, Action::MarkIn);
    assert_eq!(
        a.state.timeline.range,
        Some((secs(1.0), secs(5.0))),
        "to the end"
    );
    a.state.playhead = secs(3.0);
    a.execute(&ctx, Action::MarkOut);
    assert_eq!(a.state.timeline.range, Some((secs(1.0), secs(3.0))));
    a.state.playhead = secs(2.0);
    a.execute(&ctx, Action::MarkIn);
    assert_eq!(
        a.state.timeline.range,
        Some((secs(2.0), secs(3.0))),
        "keeps the out point"
    );
    a.state.playhead = secs(4.0);
    a.execute(&ctx, Action::MarkIn);
    assert_eq!(
        a.state.timeline.range,
        Some((secs(4.0), secs(5.0))),
        "an in after the out"
    );
    a.state.playhead = secs(0.5);
    a.execute(&ctx, Action::MarkOut);
    assert_eq!(
        a.state.timeline.range,
        Some((Time::ZERO, secs(0.5))),
        "an out before the in"
    );
    a.state.playhead = Time::ZERO;
    assert!(!a.is_enabled(Action::MarkOut), "nothing before zero");
    a.state.playhead = secs(5.0);
    assert!(!a.is_enabled(Action::MarkIn), "nothing after the end");
    assert_eq!(a.doc.editor.revision(), revision, "the range is no edit");
}

#[test]
fn nudging_moves_the_selection_one_frame_as_one_undo_step() {
    let ctx = Context::default();
    let (mut a, [first, second, other]) = editor(&ctx);
    let frame = a.frame_rate().frame_duration();
    a.state.selection = vec![second];
    a.execute(&ctx, Action::NudgeRight);
    assert_eq!(start(&a, second), secs(3.0) + frame);
    a.execute(&ctx, Action::NudgeLeft);
    a.execute(&ctx, Action::NudgeLeft);
    assert_eq!(start(&a, second), secs(3.0) - frame);
    a.execute(&ctx, Action::Undo);
    assert_eq!(start(&a, second), secs(3.0), "each nudge is one step");
    assert_eq!(start(&a, other), secs(1.0), "unselected clips stay");

    a.state.selection = vec![first];
    assert!(!a.is_enabled(Action::NudgeLeft), "not before zero");
    a.execute(&ctx, Action::NudgeLeft);
    assert_eq!(start(&a, first), Time::ZERO);
    // Make the first clip end where the second starts.
    a.doc
        .editor
        .apply("Lengthen", |p| {
            p.timeline.tracks[0].clips[0].duration = secs(3.0);
            Ok::<_, EditError>(())
        })
        .unwrap();
    let revision = a.doc.editor.revision();
    a.execute(&ctx, Action::NudgeRight);
    assert_eq!(start(&a, first), Time::ZERO, "the next clip is in the way");
    assert_eq!(a.doc.editor.revision(), revision);
    assert!(
        a.state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.is_error)
    );

    a.doc
        .editor
        .apply("Lock", |p| {
            p.timeline.tracks[1].locked = true;
            Ok::<_, EditError>(())
        })
        .unwrap();
    a.state.selection = vec![other];
    assert!(!a.is_enabled(Action::NudgeRight), "locked track");
}

#[test]
fn nudging_takes_linked_clips_along() {
    let ctx = Context::default();
    let (mut a, [_, second, other]) = editor(&ctx);
    a.doc
        .editor
        .apply("Link", |p| {
            p.timeline.tracks[1].clips[0].start = secs(5.5);
            p.timeline.link_clips(&[second, other])
        })
        .unwrap();
    let frame = a.frame_rate().frame_duration();
    a.state.selection = vec![second];
    a.execute(&ctx, Action::NudgeRight);
    assert_eq!(start(&a, second), secs(3.0) + frame);
    assert_eq!(start(&a, other), secs(5.5) + frame);
}

#[test]
fn closing_a_gap_is_one_undo_step_on_the_focused_track() {
    use crate::ui::timeline::commands::Command;
    let ctx = Context::default();
    let (mut a, [_, second, other]) = editor(&ctx);
    a.state.focused_track = 0;
    a.state.playhead = secs(2.5);
    assert!(Command::CloseGap.enabled(&a));
    Command::CloseGap.execute(&mut a, &ctx);
    assert_eq!(start(&a, second), secs(2.0));
    assert_eq!(start(&a, other), secs(1.0), "other tracks stay");
    assert!(!Command::CloseGap.enabled(&a), "no gap left there");
    a.execute(&ctx, Action::Undo);
    assert_eq!(start(&a, second), secs(3.0));
    a.state.playhead = secs(1.0);
    assert!(!Command::CloseGap.enabled(&a), "on a clip");
}

#[test]
fn loop_playback_starts_in_the_range_and_wraps_at_its_end() {
    let ctx = Context::default();
    let (mut a, _) = editor(&ctx);
    a.state.timeline.range = Some((secs(1.0), secs(2.0)));
    a.execute(&ctx, Action::LoopPlayback);
    assert!(a.state.timeline.loop_playback);
    a.state.playhead = Time::ZERO;
    a.execute(&ctx, Action::PlayPause);
    assert!(a.player.is_playing());
    assert_eq!(
        a.state.playhead,
        secs(1.0),
        "playback starts at the loop start"
    );

    // The clock runs while playing: allow the time this test takes.
    let near = |time: Time, at: f64| time >= secs(at) && time < secs(at + 0.5);
    a.player.seek(secs(2.0));
    a.wrap_loop(true, secs(1.9));
    assert!(near(a.player.position(), 1.0), "the range end wraps");
    assert!(a.player.is_playing());

    // A jump past the loop end (a marker, Go to time) leaves the loop.
    a.player.seek(secs(4.5));
    a.wrap_loop(true, secs(4.5));
    assert!(near(a.player.position(), 4.5), "the jump stays");
    a.player.seek(secs(1.5));

    // Without a range the whole timeline repeats, also after the player stopped
    // itself at the end.
    a.state.timeline.range = None;
    a.player.seek(secs(5.0));
    a.player.update();
    assert!(!a.player.is_playing(), "the player stops at the end");
    a.wrap_loop(true, secs(4.9));
    assert!(near(a.player.position(), 0.0));
    assert!(a.player.is_playing());

    // A range reaching past the content loops up to where the content ends.
    a.state.timeline.range = Some((secs(3.0), secs(8.0)));
    assert_eq!(a.loop_bounds(), Some((secs(3.0), secs(5.0))));
    a.player.seek(secs(5.0));
    a.player.update();
    a.wrap_loop(true, secs(4.9));
    assert!(near(a.player.position(), 3.0), "the content end wraps");
    assert!(a.player.is_playing());
    a.state.timeline.range = None;

    a.execute(&ctx, Action::LoopPlayback);
    a.player.seek(secs(5.0));
    a.player.update();
    a.wrap_loop(true, secs(4.9));
    assert!(!a.player.is_playing(), "no loop when it is off");
    assert_eq!(a.player.position(), secs(5.0));
}

#[test]
fn snapping_is_remembered_for_the_next_start() {
    let ctx = Context::default();
    let (mut a, _) = editor(&ctx);
    assert!(a.state.timeline.snapping);
    a.execute(&ctx, Action::ToggleSnapping);
    assert!(!a.state.timeline.snapping);
    assert!(!a.settings.snapping);
    let next = EditorApp::new(&ctx, a.settings.clone(), None, None);
    assert!(!next.state.timeline.snapping);
    // A new document and a group tab keep the setting.
    let group = a
        .doc
        .editor
        .apply("Group", |p| {
            p.timeline.insert_clip(
                0,
                Clip::new(
                    secs(6.0),
                    secs(1.0),
                    ClipSource::Group(Box::new(
                        ct_model::Group::new(ct_model::Timeline::default()),
                    )),
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    a.state.selection = vec![group];
    a.execute(&ctx, Action::OpenGroup);
    assert!(!a.doc.editor.path().is_empty(), "the group tab is open");
    assert!(!a.state.timeline.snapping, "in the group tab");
    let mut fresh = EditorApp::new(&ctx, a.settings.clone(), None, None);
    fresh.execute(&ctx, Action::NewProject);
    assert!(!fresh.state.timeline.snapping, "after New");
    let json = serde_json::to_string(&a.settings).unwrap();
    let back: Settings = serde_json::from_str(&json).unwrap();
    assert!(!back.snapping);
    assert!(
        !serde_json::to_string(&Settings::default())
            .unwrap()
            .contains("snapping"),
        "the default is not written"
    );
}

#[test]
fn go_to_time_parses_clamps_and_keeps_invalid_text_open() {
    let ctx = Context::default();
    let (mut a, _) = editor(&ctx);
    a.execute(&ctx, Action::GoToTime);
    assert_eq!(
        a.state.goto_time.as_ref().map(|state| state.text.as_str()),
        Some("0:00;00"),
        "starts with the playhead"
    );
    a.state.goto_time.as_mut().unwrap().text = "2.5".into();
    ui::goto_time::confirm(&mut a);
    assert!(a.state.goto_time.is_none());
    assert_eq!(a.state.playhead, secs(2.5));

    a.execute(&ctx, Action::GoToTime);
    a.state.goto_time.as_mut().unwrap().text = "soon".into();
    ui::goto_time::confirm(&mut a);
    assert!(
        a.state
            .goto_time
            .as_ref()
            .is_some_and(|state| state.invalid)
    );
    assert_eq!(a.state.playhead, secs(2.5));
    a.state.goto_time.as_mut().unwrap().text = "1:00".into();
    ui::goto_time::confirm(&mut a);
    assert_eq!(a.state.playhead, secs(5.0), "clamped to the end");
}

#[test]
fn copying_the_chapter_list_hands_text_to_the_clipboard() {
    use crate::ui::markers::commands::Command;
    let ctx = Context::default();
    let (mut a, _) = editor(&ctx);
    assert!(Command::CopyChapters.enabled(&a));
    Command::CopyChapters.execute(&mut a);
    assert_eq!(
        a.state.clipboard_text.as_deref(),
        Some("0:00 Intro\n0:01 Early\n0:04 Later")
    );
    let notice = a.state.notice.as_ref().unwrap();
    assert!(!notice.is_error);
    assert_eq!(
        notice.text,
        ct_i18n::tr("marker-chapters-short"),
        "chapters under 10 s"
    );
}

/// The default shortcuts reach the new actions; plain arrows still step frames.
#[test]
fn shortcuts_jump_nudge_mark_and_open_go_to_time() {
    let mut h = harness();
    let ids = {
        let a = app(&mut h);
        let ids = a
            .doc
            .editor
            .apply("Setup", |p| {
                let first = p.timeline.insert_clip(0, color(0.0, 2.0))?;
                let second = p.timeline.insert_clip(0, color(3.0, 2.0))?;
                p.timeline.add_marker(secs(4.5), "Later");
                Ok::<_, EditError>([first, second])
            })
            .unwrap();
        a.state.playhead = secs(1.0);
        ids
    };
    h.run();
    h.key_press(Key::ArrowDown);
    h.run();
    assert_eq!(app(&mut h).state.playhead, secs(2.0), "next edit point");
    h.key_press_modifiers(Modifiers::COMMAND, Key::ArrowRight);
    h.run();
    assert_eq!(app(&mut h).state.playhead, secs(4.5), "next marker");
    h.key_press(Key::I);
    h.run();
    assert_eq!(
        app(&mut h).state.timeline.range,
        Some((secs(4.5), secs(5.0)))
    );
    app(&mut h).state.selection = vec![ids[1]];
    let frame = app(&mut h).frame_rate().frame_duration();
    let playhead = app(&mut h).state.playhead;
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowRight);
    h.run();
    let a = app(&mut h);
    assert_eq!(start(a, ids[1]), secs(3.0) + frame, "nudged");
    assert_eq!(
        a.state.playhead, playhead,
        "Alt+Right does not step a frame"
    );
    h.key_press(Key::ArrowRight);
    h.run();
    let a = app(&mut h);
    let stepped = a.frame_rate().offset_frames(playhead, 1);
    assert_eq!(
        a.state.playhead, stepped,
        "a plain arrow still steps one frame"
    );
    h.key_press(Key::N);
    h.run();
    assert!(!app(&mut h).state.timeline.snapping);
    h.key_press_modifiers(Modifiers::COMMAND, Key::T);
    h.run();
    assert!(app(&mut h).state.goto_time.is_some());
    // The dialog owns the keyboard: its field has the focus with the prefilled
    // time selected, so typing replaces it, and Enter confirms.
    h.event(egui::Event::Text("0:01;00".into()));
    h.step();
    h.key_press(Key::Enter);
    h.run();
    let a = app(&mut h);
    assert!(a.state.goto_time.is_none());
    assert_eq!(a.state.playhead, secs(1.0));
}
