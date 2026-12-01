//! The channel mode and the voice equalizer in the audio properties: each change is
//! one undo step, locked tracks keep their settings, and saved projects keep them.

use super::commands::{Command, Effect};
use super::{AudioPreset, apply_to_selection};
use crate::app::tests::{TestHarness, app, harness, media_clip, secs};
use crate::document::Document;
use ct_model::audio::{ChannelMode, Equalizer};
use ct_model::{ClipId, EditError};
use egui::accesskit::Role;
use egui::{Pos2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};

fn channels(h: &mut TestHarness, id: ClipId) -> ChannelMode {
    app(h).project().timeline.clip(id).unwrap().audio.channels
}

fn equalizer(h: &mut TestHarness, id: ClipId) -> Option<Equalizer> {
    app(h)
        .project()
        .timeline
        .clip(id)
        .unwrap()
        .audio
        .effects
        .equalizer
}

/// Presses at `from`, drags to `to` over a few frames and releases there.
fn drag(h: &mut TestHarness, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.step();
    h.drag_at(from);
    h.step();
    for i in 1..=4 {
        h.hover_at(from + (to - from) * (i as f32 / 4.0));
        h.step();
    }
    h.drop_at(to);
    h.step();
    h.step();
    h.run();
}

/// Saves the project and opens the file again as a new document.
fn saved_and_reopened(h: &mut TestHarness, name: &str) -> (tempfile::TempDir, Document) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    assert!(app(h).save_to(&path));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"version\": 46,"), "{text}");
    let document = Document::open(&path).unwrap();
    (dir, document)
}

#[test]
fn choosing_a_channel_mode_is_one_undo_step_and_is_saved() {
    let mut h = harness();
    let id = media_clip(&mut h, secs(6.0), true);
    let before = app(&mut h).doc.editor.undo_id();
    h.get_by_role_and_label(Role::ComboBox, "Channels")
        .scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::ComboBox, "Channels").click();
    h.run();
    h.get_by_label("Left to both").click();
    h.run();
    assert_eq!(channels(&mut h, id), ChannelMode::LeftToBoth);
    let a = app(&mut h);
    a.finish_live_edit();
    assert_eq!(
        a.doc.editor.undo_label(),
        Some("Audio channels: Left to both")
    );
    assert!(a.doc.editor.undo());
    assert_eq!(a.doc.editor.undo_id(), before, "one step");
    assert_eq!(channels(&mut h, id), ChannelMode::Stereo);
    assert!(app(&mut h).doc.editor.redo());

    // The palette's command path does the same, and choosing the current mode again
    // records nothing.
    Command::Channels(ChannelMode::MonoSum).execute(app(&mut h));
    assert_eq!(channels(&mut h, id), ChannelMode::MonoSum);
    let step = app(&mut h).doc.editor.undo_id();
    assert!(!Command::Channels(ChannelMode::MonoSum).enabled(app(&mut h)));
    Command::Channels(ChannelMode::MonoSum).execute(app(&mut h));
    assert_eq!(app(&mut h).doc.editor.undo_id(), step);

    let (_dir, reopened) = saved_and_reopened(&mut h, "channels.ctproj");
    let clip = reopened.root_project().timeline.clip(id).unwrap();
    assert_eq!(clip.audio.channels, ChannelMode::MonoSum);
}

#[test]
fn equalizer_switch_and_slider_drags_are_one_undo_step_each_and_are_saved() {
    let mut h = harness();
    let id = media_clip(&mut h, secs(6.0), true);
    apply_to_selection(app(&mut h), AudioPreset::Equalizer);
    h.run();
    assert_eq!(equalizer(&mut h, id), Some(Equalizer::default()));
    let added = app(&mut h).doc.editor.undo_id();

    // Dragging the mid gain to the right: a boost, one undo step.
    h.get_by_role_and_label(Role::Slider, "Mid").scroll_to_me();
    h.run();
    let rail = h.get_by_role_and_label(Role::Slider, "Mid").rect();
    drag(
        &mut h,
        rail.center(),
        rail.center() + vec2(rail.width() * 0.25, 0.0),
    );
    let boosted = equalizer(&mut h, id).unwrap();
    assert!(
        boosted.mid_db > 3.0 && boosted.mid_db <= Equalizer::MAX_GAIN_DB,
        "{boosted:?}"
    );
    let a = app(&mut h);
    a.finish_live_edit();
    assert!(a.doc.editor.undo());
    assert_eq!(a.doc.editor.undo_id(), added, "the drag is one step");
    assert_eq!(equalizer(&mut h, id), Some(Equalizer::default()));
    assert!(app(&mut h).doc.editor.redo());
    let dragged = app(&mut h).doc.editor.undo_id();

    // Switching the rumble filter off: one step, the band settings stay.
    h.get_by_label("Rumble filter").click();
    h.run();
    let switched = equalizer(&mut h, id).unwrap();
    assert!(!switched.high_pass);
    assert_eq!(switched.mid_db, boosted.mid_db);
    assert!(
        h.get_by_role_and_label(Role::Slider, "Cutoff")
            .accesskit_node()
            .is_disabled(),
        "no cutoff without the filter"
    );
    let a = app(&mut h);
    assert!(a.doc.editor.undo());
    assert_eq!(a.doc.editor.undo_id(), dragged, "the switch is one step");
    assert!(app(&mut h).doc.editor.redo());

    let (_dir, reopened) = saved_and_reopened(&mut h, "equalizer.ctproj");
    let clip = reopened.root_project().timeline.clip(id).unwrap();
    assert_eq!(clip.audio.effects.equalizer, Some(switched));

    // Removing it is one step too and writes the older format again.
    Command::Remove(Effect::Equalizer).execute(app(&mut h));
    assert_eq!(equalizer(&mut h, id), None);
    assert!(app(&mut h).project().required_version() < 46);
}

#[test]
fn locked_tracks_keep_their_channel_mode_and_equalizer() {
    let mut h = harness();
    let id = media_clip(&mut h, secs(6.0), true);
    app(&mut h)
        .edit("Lock", |p| {
            p.timeline.tracks[0].locked = true;
            Ok::<_, EditError>(())
        })
        .unwrap();
    h.run();
    let before = app(&mut h).project().clone();
    let step = app(&mut h).doc.editor.undo_id();
    for command in [
        Command::Channels(ChannelMode::LeftToBoth),
        Command::Channels(ChannelMode::MonoSum),
    ] {
        assert!(!command.enabled(app(&mut h)));
        command.execute(app(&mut h));
    }
    apply_to_selection(app(&mut h), AudioPreset::Equalizer);
    h.run();
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), step);
    // The properties show the setting but do not offer to change it.
    h.get_by_role_and_label(Role::ComboBox, "Channels")
        .scroll_to_me();
    h.run();
    assert!(
        h.get_by_role_and_label(Role::ComboBox, "Channels")
            .accesskit_node()
            .is_disabled()
    );
    assert_eq!(channels(&mut h, id), ChannelMode::Stereo);
}
