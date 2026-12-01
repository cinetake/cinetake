//! Fixed plans, finite metadata bounds and unused destination preservation.
use super::super::Services;
use super::*;
use crate::{
    EditorApp,
    automation::protocol::{Command, U64},
    document::Document,
};
use ct_engine::export::ExportKind;
use ct_model::{Clip, ClipSource, Timeline};

#[test]
fn compressed_audio_fixed_plans_count_bounds_and_failed_grants_are_inert() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(1);
    project.settings.canvas = [63, 47];
    project.settings.frame_rate = FrameRate {
        num: 30_000,
        den: 1001,
    };
    let end = Time::from_samples(1001, 48_000) + Time(7);
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                end,
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    app.doc = Document::new(project, None);
    let before = app.root_project().clone();
    for (profile, extension, codec, container) in [
        (
            ExportGrantProfile::AudioM4a,
            "m4a",
            "aac",
            ct_media::Container::Mp4,
        ),
        (
            ExportGrantProfile::AudioMp3,
            "mp3",
            "libmp3lame",
            ct_media::Container::Mp3,
        ),
    ] {
        assert_eq!(
            serde_json::to_value(profile).unwrap(),
            format!("audio_{extension}")
        );
        assert_eq!(
            serde_json::from_value::<ExportGrantProfile>(serde_json::json!(format!(
                "audio_{extension}"
            )))
            .unwrap(),
            profile
        );
        for bad in [
            serde_json::json!(extension),
            serde_json::json!(format!("Audio{extension}")),
            serde_json::json!([format!("audio_{extension}")]),
            serde_json::json!(null),
        ] {
            assert!(serde_json::from_value::<ExportGrantProfile>(bad).is_err());
        }
        for bad in [
            Time::ZERO,
            Time(-1),
            Time(1),
            Time::from_samples(1, 48_000) - Time(1),
        ] {
            assert_eq!(
                checked_frames(bad, profile).unwrap_err().code,
                Code::InvalidEdit
            );
        }
        assert_eq!(
            checked_frames(Time::from_samples(1, 48_000), profile).unwrap(),
            1
        );
        assert_eq!(checked_frames(end, profile).unwrap(), 1001);
        assert_eq!(
            checked_frames(Time::from_seconds(3.0 * 3600.0), profile).unwrap(),
            3 * 3600 * 48_000
        );
        assert_eq!(
            checked_frames(Time::MAX, profile).unwrap_err().code,
            Code::ResourceLimit
        );
        let maximum = if profile == ExportGrantProfile::AudioM4a {
            u128::from(u32::MAX) - CODEC_RESERVE
        } else {
            (((i32::MAX as u128 - 1) / MP3_FRAME_BYTES) - 1) * MP3_FRAME - CODEC_RESERVE
        };
        let max_end = Time::from_samples(maximum as i64, 48_000);
        assert_eq!(checked_frames(max_end, profile).unwrap(), maximum as u64);
        assert_eq!(
            checked_frames(max_end + Time(1), profile).unwrap_err().code,
            Code::ResourceLimit
        );
        let prepared = build(
            app.root_project(),
            dir.path().join(format!("plan.{extension}")),
            profile,
        )
        .unwrap();
        let job = prepared.render_job();
        assert_eq!(job.range, (Time::ZERO, end));
        assert_eq!(job.range.1.to_samples(48_000), 1001);
        assert_eq!(job.size, [2, 2]);
        assert_eq!(job.frame_rate, FrameRate::FPS_30);
        assert_eq!(job.mux.container, container);
        assert!(!job.mux.fast_start);
        assert!(!job.chapters);
        assert_eq!(job.captions, CaptionExport::Off);
        let ExportKind::Audio(audio) = &job.kind else {
            panic!("ordinary audio-only plan")
        };
        assert_eq!(
            (
                audio.encoder.as_str(),
                audio.sample_rate,
                audio.channels,
                audio.bitrate
            ),
            (codec, 48_000, 2, Some(256_000))
        );
        let mut files = Services::default();
        files.grant(dir.path().join("previous.mp4"), false).unwrap();
        let old = files.export.as_ref().unwrap().id;
        let approve: fn(&mut Services, PathBuf) -> Result<(), Failure> =
            if profile == ExportGrantProfile::AudioM4a {
                Services::grant_audio_m4a
            } else {
                Services::grant_audio_mp3
            };
        for bad in [
            PathBuf::from(format!("relative.{extension}")),
            dir.path().join("wrong.wav"),
        ] {
            assert!(approve(&mut files, bad).is_err());
            assert_eq!(files.export.as_ref().unwrap().id, old);
        }
        let output = dir.path().join(format!("approved.{extension}"));
        approve(&mut files, output.clone()).unwrap();
        let id = files.export.as_ref().unwrap().id;
        assert_eq!(files.export.as_ref().unwrap().export_profile, profile);
        app.doc
            .editor
            .apply_root_untracked(|p| p.timeline.tracks[0].clips[0].duration = max_end + Time(1));
        assert_eq!(
            files
                .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(id) })
                .unwrap_err()
                .code,
            Code::ResourceLimit
        );
        assert!(files.job.is_none());
        assert_eq!(files.export.as_ref().unwrap().id, id);
        assert!(!output.exists());
        app.doc.editor.apply_root_untracked(|p| {
            p.timeline.tracks[0].clips[0].start = Time::MAX;
            p.timeline.tracks[0].clips[0].duration = Time(1);
        });
        assert_eq!(
            build(app.root_project(), output.clone(), profile)
                .err()
                .unwrap()
                .code,
            Code::InvalidEdit
        );
        app.doc.editor.apply_root_untracked(|p| {
            p.timeline.tracks[0].clips[0].start = Time::ZERO;
            p.timeline.tracks[0].clips[0].duration = end;
        });
        std::fs::write(&output, b"late compressed occupant").unwrap();
        assert_eq!(
            files
                .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(id) })
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
        assert_eq!(std::fs::read(&output).unwrap(), b"late compressed occupant");
        assert!(files.job.is_none());
        assert_eq!(files.export.as_ref().unwrap().id, id);
    }
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo());
}
