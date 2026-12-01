//! Generated real local mixes and edit custody. No mock analyzer or device.
use super::*;
use ct_model::{
    Clip, ClipSource, Group, MediaId, MediaItem, Project,
    captions::{CaptionFade, CaptionTypewriter},
};
use std::{io::Write, path::PathBuf, time::Instant};

mod click_feedback;
mod group_normalized;
mod gui;
mod normalized;

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}
struct Fixture {
    directory: tempfile::TempDir,
    paths: [PathBuf; 2],
    bytes: [Vec<u8>; 2],
}
impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let paths = [
            directory.path().join("mix-a.wav"),
            directory.path().join("mix-b.wav"),
        ];
        let bytes = std::array::from_fn(|which| {
            let data = 4 * 48_000_u32 * 4;
            let mut bytes = b"RIFF".to_vec();
            bytes.extend_from_slice(&(36 + data).to_le_bytes());
            bytes.extend_from_slice(b"WAVEfmt ");
            for value in [16_u32, 0x0001_0003, 48_000, 192_000, 0x0020_0004] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            bytes.extend_from_slice(b"data");
            bytes.extend_from_slice(&data.to_le_bytes());
            for frame in 0..192_000 {
                let active = if which == 0 {
                    !(48_000..144_000).contains(&frame)
                } else {
                    (48_000..96_000).contains(&frame)
                };
                let sample: f32 = if active {
                    if frame % 48 < 24 { 0.25 } else { -0.25 }
                } else {
                    0.0
                };
                bytes.extend_from_slice(&sample.to_le_bytes());
            }
            std::fs::write(&paths[which], &bytes).unwrap();
            bytes
        });
        Self {
            directory,
            paths,
            bytes,
        }
    }
    fn app(&self, ctx: &Context) -> EditorApp {
        let mut project = Project::default();
        while project.timeline.tracks.len() < 3 {
            project.timeline.add_track(project.timeline.tracks.len());
        }
        for track in &mut project.timeline.tracks {
            track.magnetic = false;
        }
        let mut selected = None;
        for (index, path) in self.paths.iter().enumerate() {
            let id = MediaId(index as u64 + 1);
            let info = ct_media::probe(path).unwrap();
            assert_eq!(info.duration, ms(4000));
            let stream = info.audio[0].index;
            project.media.push(MediaItem {
                id,
                path: path.clone(),
                name: format!("Generated mix {}", index + 1),
                info,
                cursor: None,
                provenance: None,
            });
            let clip = project
                .timeline
                .insert_clip(
                    index,
                    Clip::new(
                        Time::ZERO,
                        ms(4000),
                        ClipSource::Media {
                            media: id,
                            video_stream: None,
                            audio_stream: Some(stream),
                        },
                        Time::ZERO,
                        Some(ms(4000)),
                    ),
                )
                .unwrap();
            selected.get_or_insert(clip);
        }
        project
            .timeline
            .insert_clip(
                2,
                Clip::new(
                    Time::ZERO,
                    ms(4000),
                    ClipSource::Color([40, 80, 120, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let id = project.timeline.captions.add(
            ms(500),
            ms(3800),
            "Manual caption with both visual curves".into(),
        );
        let cue = project.timeline.captions.cue_mut(id).unwrap();
        cue.fade = Some(CaptionFade::preset(ms(3300)));
        cue.typewriter = Some(CaptionTypewriter::preset(ms(3300)));
        cue.identifier = Some("manual-id".into());
        cue.settings = "align:start".into();
        let mut app =
            EditorApp::new_without_playback(ctx, crate::app::tests::settings(), None, None);
        app.doc = crate::document::Document::new(project, None);
        app.media.reset_for(app.doc.root_project());
        app.set_selection(vec![selected.unwrap()]);
        app.silence_review.composition.settings = Settings {
            threshold_db: -40.0,
            minimum_ms: 200,
            padding_ms: 100,
        };
        app
    }
    fn unchanged(&self) {
        for (path, bytes) in self.paths.iter().zip(&self.bytes) {
            assert_eq!(&std::fs::read(path).unwrap(), bytes);
        }
    }
}
fn ready(app: &mut EditorApp, ctx: &Context) {
    assert!(start(app, ctx));
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.silence_review.composition.phase == Phase::Pending {
        super::super::runtime::update(app, ctx);
        assert!(Instant::now() < deadline, "real bounded mix must finish");
        std::thread::yield_now();
    }
    assert_eq!(
        app.silence_review.composition.phase,
        Phase::Ready,
        "{:?}",
        app.silence_review.composition.error
    );
    assert_eq!(
        ranges(app),
        [ms(2100)..ms(2900)],
        "second source makes1..2s audible; only2..3s is jointly quiet"
    );
    assert_eq!(
        app.silence_review
            .composition
            .report
            .as_ref()
            .unwrap()
            .rendered_frames,
        192_000
    );
}
fn history(app: &EditorApp) -> (Project, u64, Option<u64>, Option<u64>, bool) {
    (
        app.root_project().clone(),
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}

#[test]
fn real_mix_analysis_single_inward_cut_preserves_sources_curves_and_one_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    let before = history(&app);
    ready(&mut app, &ctx);
    assert_eq!(history(&app), before);
    assert_eq!(target(&app, false), None);
    assert_eq!(target(&app, true), Some(0));
    assert!(select(&mut app, 0));
    assert!(!select(&mut app, 0));
    assert_eq!(target(&app, true), None);
    assert_eq!(target(&app, false), None);
    assert!(!adjust(&mut app, true, ms(2099)));
    assert!(!adjust(&mut app, false, ms(2901)));
    assert!(adjust(&mut app, true, ms(2150)));
    assert!(!adjust(&mut app, true, ms(2150)));
    assert!(adjust(&mut app, false, ms(2850)));
    assert_eq!(current_cut(&app), Ok(ms(2150)..ms(2850)));
    assert_eq!(
        history(&app),
        before,
        "analysis/selection/bounds create no history"
    );
    let mut expected = before.0.clone();
    expected
        .timeline
        .delete_range(ms(2150), ms(2850), None, true)
        .unwrap();
    assert!(apply(&mut app));
    assert_eq!(app.root_project(), &expected);
    assert_eq!(app.root_project().media, before.0.media);
    assert_eq!(app.state.timeline.range, None);
    assert!(!apply(&mut app));
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.0);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    fixture.unchanged();
}

#[test]
fn real_mix_cancel_stale_owner_selection_files_and_source_worker_keep_custody() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    for reason in 0..6 {
        let fixture = Fixture::new();
        let mut app = fixture.app(&ctx);
        ready(&mut app, &ctx);
        assert!(select(&mut app, 0));
        match reason {
            0 => app.doc.editor = app.doc.editor.clone(),
            1 => {
                let selection = app.state.selection.clone();
                app.set_selection(vec![]);
                app.set_selection(selection);
            }
            2 => {
                app.media
                    .reload_path(app.doc.root_project(), &fixture.paths[1]);
            }
            3 => app.edit_project_live("Foreign unfinished gesture", |_| Ok(())),
            4 => {
                app.edit("Lock visible content", |p| {
                    p.timeline.tracks[2].locked = true;
                    Ok(())
                })
                .unwrap();
            }
            _ => {
                std::fs::OpenOptions::new()
                    .append(true)
                    .open(&fixture.paths[1])
                    .unwrap()
                    .write_all(&[0])
                    .unwrap();
            }
        }
        let before = history(&app);
        let range = app.state.timeline.range;
        assert!(!apply(&mut app), "reason{reason}");
        assert_eq!(history(&app), before);
        assert_eq!(app.state.timeline.range, range);
        if reason == 3 {
            assert!(app.has_open_live_edit());
        }
        if reason != 5 {
            fixture.unchanged();
        }
    }
    let fixture = Fixture::new();
    let mut app = fixture.app(&ctx);
    let before = history(&app);
    assert!(start(&mut app, &ctx));
    assert!(app.silence_review.composition.task.is_some());
    let source_enabled = super::super::commands::Command::Analyze.enabled(&app);
    if app.silence_review.composition.is_busy() {
        assert!(!source_enabled);
    }
    assert!(cancel(&mut app));
    assert!(
        app.silence_review.composition.task.is_some(),
        "cancel retains the actual Task"
    );
    close(&mut app);
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.silence_review.composition.task.is_some() {
        super::super::runtime::update(&mut app, &ctx);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert_eq!(history(&app), before);
    assert!(can_start(&app));
    super::super::runtime::start(&mut app, &ctx);
    let composition_enabled = can_start(&app);
    if app.silence_review.worker.as_ref().unwrap().is_busy() {
        assert!(!composition_enabled);
    }
    super::super::runtime::cancel(&mut app);
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.silence_review.worker.as_ref().unwrap().is_busy() {
        super::super::runtime::update(&mut app, &ctx);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(can_start(&app));
    assert_eq!(history(&app), before);
    fixture.unchanged();
}

#[test]
fn focused_mix_scope_roundtrip_and_locked_ancestor_never_reuse_old_review() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    let mut root = app.root_project().clone();
    let child = root.timeline.clone();
    root.timeline = Default::default();
    root.timeline.add_track(0);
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
    app.doc = crate::document::Document::new(root, None);
    app.media.reset_for(app.doc.root_project());
    crate::ui::groups::open(&mut app, group);
    ready(&mut app, &ctx);
    assert!(select(&mut app, 0));
    crate::ui::groups::navigate(&mut app, vec![]);
    crate::ui::groups::navigate(&mut app, vec![group]);
    let before = history(&app);
    assert!(!apply(&mut app));
    assert_eq!(history(&app), before);
    app.doc
        .editor
        .apply_root_edit("Locked ancestor", |p| {
            p.timeline.tracks[0].locked = true;
            Ok(())
        })
        .unwrap();
    assert!(!can_start(&app));
    fixture.unchanged();
}
