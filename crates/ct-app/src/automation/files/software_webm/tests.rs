use super::super::Services;
use super::video_clock::check as checked_clock;
use super::*;
use crate::{EditorApp, automation::protocol::*, document::Document, settings::Settings};
use ct_engine::export::{ExportKind, PassMode};
use ct_media::{Container, RateControl};
use ct_model::{Clip, ClipSource, FrameRate, Timeline};
use std::fs;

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
                ClipSource::Color([255, 0, 0, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
}

#[test]
fn software_webm_fixed_preset_literal_clocks_final_edge_and_unused_grant_refusals() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let parent = fs::canonicalize(dir.path()).unwrap();
    let path = parent.join("planned.webm");
    let mut p = project();
    let prepared = build(&p, path.clone()).unwrap();
    let job = prepared.render_job();
    assert_eq!(job.path, path);
    assert_eq!(job.range, (Time::ZERO, Time::from_millis(1000)));
    assert_eq!(job.size, [32, 24]);
    assert_eq!(job.frame_rate, FrameRate::new(10, 1));
    assert_eq!(job.captions, CaptionExport::BurnIn);
    assert!(!job.chapters);
    assert_eq!(job.mux.container, Container::WebM);
    assert!(!job.mux.fast_start);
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
        panic!("ordinary video preset")
    };
    assert_eq!(encoder, "libvpx-vp9");
    assert_eq!(*rate, RateControl::Quality(26));
    assert_eq!(*preset, None);
    assert_eq!(*keyframe_interval, Some(20));
    assert_eq!(*passes, PassMode::Single);
    assert!(software_fallback.is_none());
    let audio = audio.as_ref().unwrap();
    assert_eq!(audio.encoder, "libopus");
    assert_eq!(
        (audio.sample_rate, audio.channels, audio.bitrate),
        (48000, 2, Some(160000))
    );
    assert_eq!(checked_clock(job).unwrap(), (10, Time(705600000)));
    assert!(!path.exists());
    for (rate, ticks, frames, edge) in [
        (FrameRate::new(10, 1), 705600000, 10, 705600000),
        (FrameRate::new(10, 1), 70560001, 2, 141120000),
        (FrameRate::new(11, 3), 192436364, 1, 192436364),
        (FrameRate::new(11, 3), 192436365, 2, 384872727),
    ] {
        p.settings.frame_rate = rate;
        p.timeline.tracks[0].clips[0].duration = Time(ticks);
        let prepared = build(&p, path.clone()).unwrap();
        assert_eq!(
            checked_clock(prepared.render_job()).unwrap(),
            (frames, Time(edge))
        );
        assert_eq!(
            ct_engine::export::frame_count(prepared.render_job()),
            frames
        );
    }
    p.settings.frame_rate = FrameRate::new(240, 1);
    p.timeline.tracks[0].clips[0].duration = Time::from_millis(1000);
    let prepared = build(&p, path.clone()).unwrap();
    assert_eq!(prepared.render_job().frame_rate, FrameRate::new(240, 1));
    assert_eq!(
        checked_clock(prepared.render_job()).unwrap(),
        (240, Time(705600000))
    );
    p.settings.frame_rate = FrameRate::new(10, 1);
    p.timeline.tracks[0].clips[0].duration = Time::from_seconds(10000.0);
    let prepared = build(&p, path.clone()).unwrap();
    assert_eq!(
        checked_clock(prepared.render_job()).unwrap().0,
        100000,
        "no GIF/speech duration or buffered-image cap"
    );
    let period = 70560000_i64;
    let largest_edge = (i64::MAX / period) * period;
    p.timeline.tracks[0].clips[0].duration = Time(largest_edge);
    let prepared = build(&p, path.clone()).unwrap();
    assert_eq!(
        checked_clock(prepared.render_job()).unwrap(),
        ((largest_edge / period) as u64, Time(largest_edge))
    );
    p.timeline.tracks[0].clips[0].duration = Time(largest_edge + 1);
    assert_eq!(
        build(&p, path.clone()).err().unwrap().code,
        Code::InvalidEdit,
        "count fits, but audio final nominal edge exceeds signed ticks"
    );
    for reason in 0..5 {
        let mut p = project();
        match reason {
            0 => p.timeline.tracks[0].clips[0].duration = Time::ZERO,
            1 => {
                p.timeline.tracks[0].clips[0].start = Time::MAX;
                p.timeline.tracks[0].clips[0].duration = Time(1);
            }
            2 => p.settings.canvas = [3, 24],
            3 => p.settings.frame_rate = FrameRate { num: 0, den: 1 },
            _ => {
                p.settings.frame_rate = FrameRate {
                    num: u32::MAX,
                    den: 1,
                }
            }
        };
        assert_eq!(
            build(&p, path.clone()).err().unwrap().code,
            Code::InvalidEdit
        );
    }
    assert_eq!(
        serde_json::to_value(ExportGrantProfile::SoftwareWebm).unwrap(),
        serde_json::json!("software_webm")
    );
    assert_eq!(
        serde_json::from_value::<ExportGrantProfile>(serde_json::json!("software_webm")).unwrap(),
        ExportGrantProfile::SoftwareWebm
    );
    for bad in [
        serde_json::json!("webm"),
        serde_json::json!("SoftwareWebm"),
        serde_json::json!(["software_webm"]),
        serde_json::json!(null),
    ] {
        assert!(serde_json::from_value::<ExportGrantProfile>(bad).is_err());
    }
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    app.doc = Document::new(project(), None);
    let mut services = Services::default();
    let output = parent.join("approved.webm");
    services.grant_software_webm(output.clone()).unwrap();
    let grant = services.export.as_ref().unwrap().id;
    assert_eq!(services.export.as_ref().unwrap().path, output);
    assert!(
        matches!(services.grants(),Outcome::Grants{export:Some(U64(id)),export_profile:Some(ExportGrantProfile::SoftwareWebm),..}if id==grant)
    );
    assert!(
        services
            .grant_software_webm(parent.join("wrong.mp4"))
            .is_err()
    );
    let occupied = parent.join("occupied.webm");
    fs::write(&occupied, b"old WebM remains").unwrap();
    assert!(services.grant_software_webm(occupied.clone()).is_err());
    assert_eq!(services.export.as_ref().unwrap().id, grant);
    assert_eq!(fs::read(occupied).unwrap(), b"old WebM remains");
    fs::write(&output, b"late occupant remains").unwrap();
    let before = app.root_project().clone();
    assert!(
        services
            .execute(&mut app, &ctx, &Command::ExportStart { grant: U64(grant) })
            .is_err()
    );
    assert!(services.job.is_none());
    assert_eq!(services.export.as_ref().unwrap().id, grant);
    assert_eq!(fs::read(output).unwrap(), b"late occupant remains");
    assert_eq!(app.root_project(), &before);
    let refused = parent.join("bad-clock.webm");
    services.grant_software_webm(refused.clone()).unwrap();
    let grant = services.export.as_ref().unwrap().id;
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].clips[0].duration = Time(largest_edge + 1));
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
    assert!(!refused.exists());
    assert_eq!(app.root_project(), &before);
}
