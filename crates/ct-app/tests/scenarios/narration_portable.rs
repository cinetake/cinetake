//! Portable narration acceptance with supplied catalogs and generated PCM only.
use super::*;
use ct_app::ui::narration::{self, NarrationState, commands::Command};
use ct_app::ui::tools::Tool;
use ct_model::{Clip, ClipSource, Time};
use egui::accesskit::Role;

#[path = "narration_partial.rs"]
mod partial;

pub fn partial_source_fault_flow() {
    partial::flow();
}

pub fn missing_device_flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    // Select the unavailable device before the first drawer frame: neither catalog
    // enumeration nor the idle level meter can touch a physical microphone.
    let mut state = NarrationState::from_devices(
        vec!["Fixture replacement microphone".into()],
        Some("Fixture replacement microphone".into()),
    );
    state.select_microphone(Some("Fixture selected microphone".into()));
    app(&mut h).state.narration = state;
    app(&mut h).state.active_tool = Tool::Narration;
    app(&mut h).settings.show_tools = true;
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    assert!(!Command::Start.enabled(app(&mut h)));
    Command::Start.execute(app(&mut h));
    assert!(!narration::in_progress(app(&mut h)));
    let muted = app(&mut h).state.narration.mute_timeline;
    h.get_by_role_and_label(Role::CheckBox, &Command::ToggleMute.label())
        .click();
    h.run_idle();
    assert_eq!(app(&mut h).state.narration.mute_timeline, !muted);
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        let warning = ct_i18n::tr!(
            "prefs-device-unavailable",
            device = "Fixture selected microphone"
        );
        let rect = h.get_by_label(&warning).rect();
        assert!(h.ctx.viewport_rect().contains_rect(rect));
        assert!(
            h.get_by_label_contains(&ct_i18n::tr("narration-start"))
                .accesskit_node()
                .is_disabled()
        );
        screenshot(&mut h, &format!("phase12-narration-missing-{suffix}"));
    }
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
}

pub fn synthetic_take_flow() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("Narration.mka");
    let mut h = harness(Language::English, ThemeChoice::Dark);
    app(&mut h).state.narration = NarrationState::from_devices(Vec::new(), None);
    app(&mut h).state.active_tool = Tool::Narration;
    app(&mut h).settings.show_tools = true;
    app(&mut h)
        .edit("Occupied picture tracks", |project| {
            for track in 0..2 {
                project.timeline.insert_clip(
                    track,
                    Clip::new(
                        Time::ZERO,
                        Time::from_seconds(3.0),
                        ClipSource::Color([40 + track as u8 * 20, 70, 90, 255]),
                        Time::ZERO,
                        None,
                    ),
                )?;
            }
            Ok(())
        })
        .unwrap();
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    assert!(!Command::Start.enabled(app(&mut h)));
    let (sender, receiver) = crossbeam_channel::unbounded();
    let started = std::time::Instant::now();
    let recorder = ct_capture::VoiceRecorder::from_blocks(
        receiver,
        48_000,
        ct_capture::RecordingClock::start(),
        path.clone(),
    )
    .unwrap();
    for block in 0..150 {
        let samples = (0..480)
            .flat_map(|sample| {
                let at = (block * 480 + sample) as f32 / 48_000.0;
                let amplitude = (at * 220.0 * std::f32::consts::TAU).sin() * 0.5;
                [amplitude, amplitude]
            })
            .collect();
        sender
            .send(ct_capture::audio::AudioBlock {
                samples,
                received: started + std::time::Duration::from_millis(10 * (block as u64 + 1)),
            })
            .unwrap();
    }
    let recording = recorder.stop().unwrap();
    let start = Time::from_millis(500);
    narration::import(app(&mut h), recording.path, start);
    run_until(&mut h, |app| {
        app.project().media.len() == 1
            && !app.media.is_busy()
            && app
                .media
                .entries()
                .iter()
                .all(|entry| entry.waveform.is_some())
    });
    let voice = {
        let app = app(&mut h);
        let [voice] = app.state.selection[..] else {
            panic!("one narration clip")
        };
        let timeline = &app.project().timeline;
        let clip = timeline.clip(voice).unwrap();
        assert_eq!(timeline.find(voice).unwrap().track, 2);
        assert_eq!(clip.start, start);
        assert!(clip.source.has_audio() && !clip.source.has_video());
        assert!(
            (clip.duration.as_seconds() - 1.5).abs() < 0.05,
            "{:?}",
            clip.duration
        );
        voice
    };
    // No playback is started: the generated PCM is only imported and visualized.
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        assert!(
            h.get_by_label_contains(&ct_i18n::tr("narration-start"))
                .accesskit_node()
                .is_disabled()
        );
        h.get_by_label_contains(&ct_i18n::tr("narration-refresh"));
        screenshot(&mut h, &format!("phase12-narration-placed-{suffix}"));
    }
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "import and placement are one undo"
    );
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert!(app(&mut h).project().timeline.clip(voice).is_none());
    drop(h);
    drop(sender);
    directory.close().unwrap();
}
