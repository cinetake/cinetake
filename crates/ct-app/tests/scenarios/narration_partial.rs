//! Real synthetic source failure, using the same session/finish/import path as UI.
use super::*;
use ct_capture::audio::{AudioBlock, AudioCaptureError, AudioHealth};
use std::time::{Duration, Instant};

pub fn flow() {
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Partial Ä.mka");
        let mut h = harness(language, ThemeChoice::Dark);
        app(&mut h).state.narration = NarrationState::from_devices(Vec::new(), None);
        app(&mut h).state.active_tool = Tool::Narration;
        app(&mut h).settings.show_tools = true;
        h.run_idle();
        let before = app(&mut h).root_project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        assert!(
            !Command::Start.enabled(app(&mut h)),
            "no microphone can open"
        );
        let clock = ct_capture::RecordingClock::start();
        clock.pause();
        let health = AudioHealth::default();
        let (sender, receiver) = crossbeam_channel::bounded(200);
        let recorder = ct_capture::VoiceRecorder::from_blocks_with_health(
            receiver,
            48_000,
            clock,
            path.clone(),
            health.clone(),
        )
        .unwrap();
        let start = Time::from_millis(500);
        app(&mut h).state.playhead = start;
        // This empty timeline ends before the playhead: begin cannot start audio
        // playback. The supplied catalog also prevents idle microphone metering.
        assert!(narration::begin_from_recorder(app(&mut h), recorder).is_ok());
        assert!(!app(&mut h).player.is_playing());
        let first = Instant::now();
        for block in 0..150 {
            let samples = (0..480)
                .flat_map(|sample| {
                    let at = (block * 480 + sample) as f32 / 48_000.0;
                    let value = (at * 220.0 * std::f32::consts::TAU).sin() * 0.5;
                    [value, value]
                })
                .collect();
            sender
                .send(AudioBlock {
                    samples,
                    received: first + Duration::from_millis(10 * (block as u64 + 1)),
                })
                .unwrap();
        }
        let cause = AudioCaptureError::Device("generated source fault".into());
        let expected_notice = ct_i18n::tr!(
            "recorder-failed-partial",
            error = cause.to_string(),
            path = path.display().to_string()
        );
        health.report(cause);
        // Keep the producer connected; the health signal must trigger real finish.
        run_until(&mut h, |a| {
            a.root_project().media.len() == 1
                && !narration::in_progress(a)
                && !a.media.is_busy()
                && a.media
                    .entries()
                    .iter()
                    .all(|entry| entry.waveform.is_some())
        });
        let a = app(&mut h);
        assert!(
            !a.player.is_playing(),
            "generated PCM must never be played aloud"
        );
        assert!(!a.player.is_muted());
        let notice = a
            .state
            .notice
            .as_ref()
            .expect("partial-file notice remains visible");
        assert!(notice.is_error);
        assert_eq!(notice.text, expected_notice);
        let [voice] = a.state.selection[..] else {
            panic!("one partial narration clip")
        };
        let clip = a.project().timeline.clip(voice).unwrap();
        assert_eq!(clip.start, start);
        assert!(clip.source.has_audio() && !clip.source.has_video());
        assert!((clip.duration.as_seconds() - 1.5).abs() < 0.05);
        assert_eq!(a.root_project().media[0].path, path);
        assert!(path.is_file());
        let warning = h.get_by_label(&expected_notice).rect();
        assert!(
            h.ctx.viewport_rect().contains_rect(warning),
            "localized notice is clipped"
        );
        assert!(
            h.get_by_label_contains(&ct_i18n::tr("narration-start"))
                .accesskit_node()
                .is_disabled()
        );
        screenshot(&mut h, &format!("phase12-narration-partial-{suffix}"));
        app(&mut h).state.run(Action::Undo);
        h.run_steps(2);
        assert_eq!(
            app(&mut h).root_project(),
            &before,
            "partial adoption is one undo"
        );
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        assert!(
            path.is_file(),
            "undo never deletes the retained partial source"
        );
        drop(h);
        drop(sender);
        directory.close().unwrap();
    }
}
