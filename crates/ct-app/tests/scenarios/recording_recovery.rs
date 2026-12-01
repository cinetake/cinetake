//! R9 recovery through the real service, editor adoption and durable project handoff.
use super::*;
use ct_capture::recovery::Registry;
use ct_model::{
    ClipSource, Time,
    cursor::{CursorRecord, CursorWriter},
    media::stream_title,
};

#[path = "recording_recovery/dismissal.rs"]
mod dismissal;

pub fn flow() {
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        scenario(language, suffix);
        dismissal::scenario(language, suffix);
    }
}

fn scenario(language: Language, suffix: &str) {
    let directory = tempfile::tempdir().unwrap();
    let registry = Registry::new(directory.path().join("registry"));
    let session = registry
        .begin(&directory.path().join("Lesson.mkv"))
        .unwrap();
    generate(session.paths());
    let original_path = session.paths().media.clone();
    let original_log_path = session.paths().cursor.clone();
    let original_media = std::fs::read(&original_path).unwrap();
    let original_log = std::fs::read(&original_log_path).unwrap();
    drop(session); // A closed process leaves the same discoverable lease state.

    let mut h = harness(language, ThemeChoice::Dark);
    h.run_idle();
    let blank = app(&mut h).root_project().clone();
    let before_undo = app(&mut h).doc.editor.undo_id();
    let checkpoints = directory.path().join("autosave");
    app(&mut h).recording_recovery = Some(ct_app::recording_recovery::State::new(registry.clone()));
    app(&mut h).recording_checkpoint_dir = Some(checkpoints.clone());
    let ctx = h.ctx.clone();
    app(&mut h).state.run(Action::CommandPalette);
    h.run_idle();
    app(&mut h).state.palette.as_mut().unwrap().query = ct_i18n::tr("recording-recovery-action");
    h.run_idle();
    h.key_press(Key::Enter);
    run_until(&mut h, |app| {
        app.recording_recovery
            .as_ref()
            .is_some_and(|state| state.is_open() && !state.is_busy())
    });
    h.run_idle();
    assert_eq!(
        h.get_all_by_label(&ct_i18n::tr("recording-recovery-title"))
            .count(),
        1
    );
    screenshot(&mut h, &format!("block2-recovery-offer-{suffix}"));
    h.get_by_label(&ct_i18n::tr("recording-recovery-later"))
        .click();
    h.run_idle();
    assert!(!app(&mut h).recording_recovery_open());
    assert_eq!(app(&mut h).root_project(), &blank);
    assert_eq!(app(&mut h).doc.editor.undo_id(), before_undo);
    assert_eq!(std::fs::read(&original_path).unwrap(), original_media);
    assert_eq!(std::fs::read(&original_log_path).unwrap(), original_log);
    assert_eq!(
        registry.discover().unwrap().len(),
        1,
        "Later does not acknowledge or remove a recording"
    );

    app(&mut h).discover_recordings(&ctx);
    run_until(&mut h, |app| {
        app.recording_recovery
            .as_ref()
            .is_some_and(|state| state.is_open() && !state.is_busy())
    });
    h.run_idle();
    h.get_by_label(&ct_i18n::tr("recording-recovery-recover"))
        .click();
    run_until(&mut h, |app| {
        app.root_project().media.len() == 1
            && app.root_project().timeline.all_clip_ids().len() == 4
            && app.state.quick_layout.is_some()
            && !app.media.is_busy()
            && app.player.frames_ready()
    });
    h.run_idle();
    assert!(
        registry.discover().unwrap().is_empty(),
        "the editor acknowledged its durable handoff"
    );
    assert!(!app(&mut h).recording_recovery_open());
    h.run_steps(2);
    h.get_by_label(&ct_i18n::tr("quick-layout-skip")).click();
    h.run_idle();
    assert!(app(&mut h).state.quick_layout.is_none());
    let placed = app(&mut h).root_project().clone();
    assert_eq!(placed.media.len(), 1);
    assert_eq!(placed.media[0].info.video.len(), 2);
    assert_eq!(placed.media[0].info.audio.len(), 2);
    assert_eq!(placed.timeline.all_clip_ids().len(), 4);
    let clips = placed.timeline.clips_recursive();
    let link = clips[0].link;
    let sync = clips[0].sync_group;
    assert!(link.is_some() && sync.is_some());
    assert!(clips.iter().all(|clip| clip.start == Time::ZERO
        && clip.source_in == Time::ZERO
        && clip.link == link
        && clip.sync_group == sync));
    let video: Vec<_> = clips
        .iter()
        .filter_map(|clip| match &clip.source {
            ClipSource::Media {
                video_stream: Some(stream),
                audio_stream,
                ..
            } => {
                assert!(audio_stream.is_none());
                Some(*stream)
            }
            _ => None,
        })
        .collect();
    let audio: Vec<_> = clips
        .iter()
        .filter_map(|clip| match &clip.source {
            ClipSource::Media {
                video_stream: None,
                audio_stream: Some(stream),
                ..
            } => Some(*stream),
            _ => None,
        })
        .collect();
    assert_eq!(video, vec![0, 1]);
    assert_eq!(audio, vec![2, 3]);
    assert_eq!(placed.timeline.resolved_markers().len(), 1);
    assert_eq!(
        placed.timeline.resolved_markers()[0].time,
        Time::from_millis(700)
    );
    let cursor = placed.media[0].cursor.as_ref().unwrap();
    assert_eq!(std::fs::read(cursor).unwrap(), original_log);
    assert!(std::fs::read_to_string(cursor).unwrap().contains("Ctrl+K"));
    let ownership = checkpoints.join(".ct-autosave-owners");
    assert!(ownership.is_dir());
    let checkpoint_files: Vec<_> = std::fs::read_dir(&checkpoints)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path != &ownership)
        .collect();
    assert_eq!(checkpoint_files.len(), 1);
    let checkpoint = ct_app::document::recover(&checkpoint_files[0]).unwrap();
    assert_eq!(checkpoint.timeline, placed.timeline);
    assert_eq!(checkpoint.media, placed.media);
    assert!(
        app(&mut h).doc.is_dirty(),
        "automatic recovery does not claim a user save"
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &blank,
        "media and all four parts are one undo step"
    );
    assert_eq!(app(&mut h).doc.editor.undo_id(), before_undo);
    app(&mut h).state.run(Action::Redo);
    run_until(&mut h, |app| {
        app.player.frames_ready() && !app.media.is_busy()
    });
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &placed);
    let panel =
        egui::containers::panel::PanelState::load(&h.ctx, egui::Id::new("timeline")).unwrap();
    let splitter = egui::pos2(panel.outer_rect.center().x, panel.outer_rect.top() + 1.0);
    drag_between(&mut h, splitter, splitter - egui::vec2(0.0, 150.0));
    app(&mut h).state.playhead = Time::from_millis(700);
    run_until(&mut h, |app| app.player.frames_ready());
    h.run_idle();
    for key in [
        "recording-part-screen",
        "recording-part-microphone",
        "recording-part-system-audio",
        "recording-part-camera",
    ] {
        assert!(
            h.get_all_by_label(&ct_i18n::tr(key)).count() > 0,
            "localized track header {key}"
        );
    }
    screenshot(&mut h, &format!("block2-recovery-tracks-{suffix}"));
    assert_eq!(std::fs::read(&original_path).unwrap(), original_media);
    assert_eq!(std::fs::read(&original_log_path).unwrap(), original_log);
    app(&mut h).perform(ct_app::app::Pending::NewProject);
    run_until(&mut h, |app| {
        !app.filmstrips.is_busy() && !app.media.is_busy() && app.player.frames_ready()
    });
    h.run_idle();
    drop(h);
    directory.close().unwrap();
}

fn generate(paths: &ct_capture::recovery::SessionPaths) {
    use ct_media::{
        AudioSettings, AudioStream, InputFormat, MediaWriter, RateControl, VideoSettings,
        VideoStream,
    };
    let rate = ct_model::FrameRate::new(10, 1);
    let video = |title: &str, width, height| VideoStream {
        settings: VideoSettings {
            encoder: "ffv1".into(),
            width,
            height,
            frame_rate: rate,
            rate: RateControl::Quality(0),
            keyframe_interval: Some(5),
            preset: None,
        },
        title: Some(title.into()),
        input: InputFormat::Rgba,
    };
    let audio = |title: &str| AudioStream {
        settings: AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: 48_000,
            channels: 2,
            bitrate: None,
        },
        title: Some(title.into()),
    };
    let mut writer = MediaWriter::create_recording(
        &paths.media,
        &[
            video(stream_title::SCREEN, 320, 180),
            video(stream_title::WEBCAM, 160, 90),
        ],
        &[
            audio(stream_title::MICROPHONE),
            audio(stream_title::SYSTEM_AUDIO),
        ],
    )
    .unwrap();
    for frame in 0..20 {
        writer
            .write_video_to(
                0,
                &[180, 45 + frame * 3, 35, 255].repeat(320 * 180),
                320,
                180,
            )
            .unwrap();
        writer
            .write_video_to(1, &[25, 65, 210, 255].repeat(160 * 90), 160, 90)
            .unwrap();
        for (stream, frequency) in [(0, 440.0), (1, 880.0)] {
            let samples: Vec<_> = (0..4800)
                .flat_map(|sample| {
                    let value = (((u32::from(frame) * 4800 + sample) as f32
                        * frequency
                        * std::f32::consts::TAU)
                        / 48_000.0)
                        .sin()
                        * 0.1;
                    [value, value]
                })
                .collect();
            writer.write_audio_to(stream, &samples).unwrap();
        }
    }
    writer.finish().unwrap();
    let mut cursor =
        CursorWriter::new(std::fs::File::create(&paths.cursor).unwrap(), 320, 180).unwrap();
    cursor
        .write(&CursorRecord::Key {
            t: Time::from_millis(300),
            keys: "Ctrl+K".into(),
        })
        .unwrap();
    cursor
        .write(&CursorRecord::Marker {
            t: Time::from_millis(700),
            label: "Chapter α Б".into(),
        })
        .unwrap();
    cursor.flush().unwrap();
}
