//! Ordinary plan and checked clock admission before worker/grant consumption.
use super::super::Services;
use super::*;
use crate::{EditorApp, automation::protocol::*, document::Document};
use ct_engine::export::{ExportKind, PassMode, frame_count};
use ct_media::{Container, RateControl};
use ct_model::{Clip, ClipSource, FrameRate, Timeline, time::TICKS_PER_SECOND};

fn checked_clock(end: Time, rate: FrameRate) -> Result<u64, Failure> {
    video_clock::schedule(end, rate).map(|(count, _)| count)
}

fn project() -> Project {
    let mut project = Project::default();
    project.settings.canvas = [32, 24];
    project.settings.frame_rate = FrameRate::new(10, 1);
    project.timeline = Timeline::with_tracks(1);
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([200, 20, 40, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
        .timeline
        .add_marker(Time::from_millis(250), "Retained MKV chapter");
    project
}
#[test]
fn software_mkv_plan_clock_profile_and_invalid_end_preserve_unused_grant() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let parent = dir.path().canonicalize().unwrap();
    let p = project();
    let prepared = build(&p, parent.join("plan.mkv")).unwrap();
    let job = prepared.render_job();
    assert_eq!(job.range, (Time::ZERO, Time::from_millis(1000)));
    assert_eq!(job.size, p.settings.canvas);
    assert_eq!(job.frame_rate, p.settings.frame_rate);
    assert_eq!(job.mux.container, Container::Matroska);
    assert!(!job.mux.fast_start);
    assert!(job.chapters);
    assert_eq!(job.captions, CaptionExport::BurnIn);
    assert_eq!(frame_count(job), 10);
    let ExportKind::Video {
        encoder,
        rate,
        preset,
        keyframe_interval,
        audio,
        passes,
        software_fallback,
    } = &job.kind
    else {
        panic!("ordinary video plan")
    };
    assert_eq!(encoder, "libx264");
    assert_eq!(*rate, RateControl::Quality(20));
    assert_eq!(preset.as_deref(), Some("medium"));
    assert_eq!(*keyframe_interval, Some(20));
    assert_eq!(*passes, PassMode::Single);
    assert!(software_fallback.is_none());
    let audio = audio.as_ref().unwrap();
    assert_eq!(
        (
            audio.encoder.as_str(),
            audio.sample_rate,
            audio.channels,
            audio.bitrate
        ),
        ("aac", 48_000, 2, Some(192_000))
    );
    assert!(!parent.join("plan.mkv").exists());
    assert_eq!(
        checked_clock(Time::from_millis(1000), FrameRate::new(10, 1)).unwrap(),
        10
    );
    assert_eq!(
        checked_clock(Time::from_millis(1000) + Time(1), FrameRate::new(10, 1)).unwrap(),
        11
    );
    // P fits, but its next-frame audio boundary E would wrap in narrow Time.
    let last_whole = Time(i64::MAX - i64::MAX % TICKS_PER_SECOND);
    assert!(checked_clock(last_whole, FrameRate::new(1, 1)).is_ok());
    for (end, rate) in [
        (last_whole + Time(1), FrameRate::new(1, 1)),
        (Time::MAX, FrameRate::new(10, 1)),
        (
            Time::MAX,
            FrameRate {
                num: u32::MAX,
                den: 1,
            },
        ),
        (Time(1), FrameRate { num: 0, den: 1 }),
        (Time(1), FrameRate { num: 1, den: 0 }),
    ] {
        assert_eq!(
            checked_clock(end, rate).unwrap_err().code,
            Code::InvalidEdit
        );
    }
    assert_eq!(
        serde_json::to_value(ExportGrantProfile::SoftwareMkv).unwrap(),
        serde_json::json!("software_mkv")
    );
    assert_eq!(
        serde_json::from_value::<ExportGrantProfile>(serde_json::json!("software_mkv")).unwrap(),
        ExportGrantProfile::SoftwareMkv
    );
    for invalid in [
        serde_json::json!("mkv"),
        serde_json::json!("SoftwareMkv"),
        serde_json::json!(["software_mkv"]),
        serde_json::json!(null),
    ] {
        assert!(serde_json::from_value::<ExportGrantProfile>(invalid).is_err());
    }
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(p, None);
    let mut services = Services::default();
    let output = parent.join("approved.MKV");
    services.grant_software_mkv(output.clone()).unwrap();
    let grant = services.export.as_ref().unwrap().id;
    assert_eq!(services.export.as_ref().unwrap().path, output);
    assert!(
        services
            .grant_software_mkv(parent.join("wrong.mp4"))
            .is_err()
    );
    assert_eq!(services.export.as_ref().unwrap().id, grant);
    // Real preflight failures retain an unused destination and never launch.
    for reason in 0..5 {
        app.doc.editor.apply_root_untracked(|project| {
            *project = self::project();
            match reason {
                0 => project.timeline.tracks[0].clips[0].duration = Time::MAX,
                1 => {
                    project.timeline.tracks[0].clips[0].start = Time::MAX;
                    project.timeline.tracks[0].clips[0].duration = Time(1);
                }
                2 => project.settings.canvas = [3, 24],
                3 => project.settings.frame_rate = FrameRate { num: 0, den: 1 },
                _ => project.timeline.tracks[0].clips[0].duration = Time::ZERO,
            }
            project.timeline.captions = Default::default();
        });
        let before = app.root_project().clone();
        assert_eq!(
            services
                .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(grant) })
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
        assert!(services.job.is_none());
        assert_eq!(services.export.as_ref().unwrap().id, grant);
        assert_eq!(app.root_project(), &before);
        assert!(!output.exists());
    }
    app.doc.editor.apply_root_untracked(|p| *p = project());
    std::fs::write(&output, b"late MKV occupant").unwrap();
    assert_eq!(
        services
            .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(grant) })
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
    assert_eq!(std::fs::read(output).unwrap(), b"late MKV occupant");
    assert!(services.job.is_none());
    assert_eq!(services.export.as_ref().unwrap().id, grant);
}
