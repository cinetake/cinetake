//! Generated native analysis plus explicit batch/history/rollback custody.
use super::*;
use crate::{
    document::Document,
    silence_review::{Phase, Settings},
};
use ct_model::{
    Clip, ClipSource, MediaId, MediaItem, Project, Time,
    captions::{CaptionFade, CaptionTypewriter},
};
use egui::Context;
use std::{
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};

mod gui;

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}
struct Fixture {
    directory: tempfile::TempDir,
    path: PathBuf,
    bytes: Vec<u8>,
}
impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("three-mix-quiet-sections.wav");
        let data = 6 * 48_000_u32 * 4;
        let mut bytes = b"RIFF".to_vec();
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        for value in [16_u32, 0x0001_0003, 48_000, 192_000, 0x0020_0004] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        for frame in 0..288_000_u32 {
            let sample: f32 = if (frame / 48_000).is_multiple_of(2) {
                0.0
            } else if frame % 48 < 24 {
                0.25
            } else {
                -0.25
            };
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        std::fs::write(&path, &bytes).unwrap();
        Self {
            directory,
            path,
            bytes,
        }
    }
    fn app(&self, ctx: &Context) -> EditorApp {
        let mut project = Project::default();
        let info = ct_media::probe(&self.path).unwrap();
        assert_eq!(info.duration, ms(6000));
        let stream = info.audio[0].index;
        project.media.push(MediaItem {
            id: MediaId(1),
            path: self.path.clone(),
            name: "Generated batch mix".into(),
            info,
            cursor: None,
            provenance: None,
        });
        for track in &mut project.timeline.tracks {
            track.magnetic = false;
        }
        let selected = project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    ms(6000),
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: None,
                        audio_stream: Some(stream),
                    },
                    Time::ZERO,
                    Some(ms(6000)),
                ),
            )
            .unwrap();
        project
            .timeline
            .insert_clip(
                1,
                Clip::new(
                    Time::ZERO,
                    ms(6000),
                    ClipSource::Color([40, 80, 120, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        let id = project.timeline.captions.add(
            ms(500),
            ms(5500),
            "Keep both visual caption curves".into(),
        );
        let cue = project.timeline.captions.cue_mut(id).unwrap();
        cue.fade = Some(CaptionFade::preset(ms(5000)));
        cue.typewriter = Some(CaptionTypewriter::preset(ms(5000)));
        cue.identifier = Some("manual-id".into());
        cue.settings = "align:start".into();
        let mut app =
            EditorApp::new_without_playback(ctx, crate::app::tests::settings(), None, None);
        app.doc = Document::new(project, None);
        app.media.reset_for(app.doc.root_project());
        app.set_selection(vec![selected]);
        app.silence_review.composition.settings = Settings {
            threshold_db: -40.0,
            minimum_ms: 200,
            padding_ms: 100,
        };
        app
    }
    fn unchanged(&self) {
        assert_eq!(std::fs::read(&self.path).unwrap(), self.bytes);
    }
}
fn ready(app: &mut EditorApp, ctx: &Context) {
    assert!(super::super::start(app, ctx));
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.silence_review.composition.phase() == Phase::Pending {
        crate::silence_review::update(app, ctx);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert_eq!(app.silence_review.composition.phase(), Phase::Ready);
    assert_eq!(
        super::super::ranges(app),
        [ms(100)..ms(900), ms(2100)..ms(2900), ms(4100)..ms(4900)]
    );
}
fn marks(app: &EditorApp) -> Vec<(usize, Range<Time>)> {
    marked_ranges(app)
        .map(|(index, range)| (index, range.clone()))
        .collect()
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
fn mark(app: &mut EditorApp, index: usize, range: Range<Time>) {
    assert!(super::super::select(app, index));
    super::super::adjust(app, true, range.start);
    super::super::adjust(app, false, range.end);
    assert_eq!(super::super::current_cut(app), Ok(range));
    assert_eq!(mark_current(app), Ok(true));
}
fn two_marks(app: &mut EditorApp) {
    mark(app, 0, (ms(150) + Time(7))..(ms(850) - Time(11)));
    mark(app, 2, ms(4150)..ms(4850));
}

#[test]
fn explicit_mix_marks_update_remove_clear_and_apply_once_with_one_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let ctx = Context::default();
    let mut app = fixture.app(&ctx);
    let before = history(&app);
    ready(&mut app, &ctx);
    assert_eq!(marked_count(&app), 0);
    two_marks(&mut app);
    assert_eq!(marked_count(&app), 2);
    assert_eq!(mark_current(&mut app), Ok(false));
    assert!(super::super::adjust(&mut app, true, ms(4200)));
    assert_eq!(mark_current(&mut app), Ok(true));
    assert_eq!(marked_count(&app), 2);
    assert_eq!(remove_current(&mut app), Ok(true));
    assert_eq!(remove_current(&mut app), Ok(false));
    assert_eq!(marked_count(&app), 1);
    assert!(clear(&mut app));
    assert!(!clear(&mut app));
    assert_eq!(history(&app), before, "drafts never edit history");
    two_marks(&mut app);
    let included = marks(&app);
    assert_eq!(included.len(), 2);
    assert_eq!(included[0], (0, (ms(150) + Time(7))..(ms(850) - Time(11))));
    assert_eq!(included[1], (2, ms(4150)..ms(4850)));
    let mut expected = before.0.clone();
    for (_, range) in included.iter().rev() {
        expected
            .timeline
            .delete_range(range.start, range.end, None, true)
            .unwrap();
    }
    apply_marked(&mut app).unwrap();
    assert_eq!(app.root_project(), &expected);
    assert_eq!(marked_count(&app), 0);
    assert_eq!(app.state.timeline.range, None);
    assert_eq!(app.state.playhead, included[0].1.start);
    let edited = history(&app);
    assert!(apply_marked(&mut app).is_err());
    assert_eq!(history(&app), edited);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.0);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    fixture.unchanged();
}

#[test]
fn evolving_short_island_rolls_back_all_marks_but_exact_minimum_survives() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for below in [true, false] {
        let fixture = Fixture::new();
        let ctx = Context::default();
        let mut app = fixture.app(&ctx);
        ready(&mut app, &ctx);
        // Defensive controller input within a genuinely measured quiet span.
        // The native 10 ms detector does not claim to emit this sub-window split.
        let later = ms(301) - Time(i64::from(below));
        let report = Arc::get_mut(app.silence_review.composition.report.as_mut().unwrap())
            .expect("finished task leaves unique accepted report");
        report.candidates = vec![
            ct_engine::silence_analysis::Candidate {
                quiet: Time::ZERO..ms(1000),
                cut: ms(120)..ms(300),
            },
            ct_engine::silence_analysis::Candidate {
                quiet: Time::ZERO..ms(1000),
                cut: later..ms(500),
            },
        ];
        mark(&mut app, 0, ms(120)..ms(300));
        mark(&mut app, 1, later..ms(500));
        let before = history(&app);
        let included = marks(&app);
        let range = app.state.timeline.range;
        assert_eq!(can_apply(&app), Ok(()));
        let mut witness = before.0.clone();
        witness
            .timeline
            .delete_range(later, ms(500), None, true)
            .unwrap();
        assert_ne!(
            witness, before.0,
            "later tentative delete really changes content"
        );
        if below {
            assert_eq!(
                apply_marked(&mut app),
                Err(BatchError::Cut(CutError::Fragment))
            );
            assert_eq!(history(&app), before);
            assert_eq!(marks(&app), included);
            assert_eq!(app.state.timeline.range, range);
            assert_eq!(app.silence_review.composition.phase(), Phase::Ready);
        } else {
            apply_marked(&mut app).unwrap();
            assert!(
                app.project().timeline.tracks[0]
                    .clips
                    .iter()
                    .any(|clip| clip.duration == ms(1))
            );
            assert!(app.doc.editor.undo());
            assert_eq!(app.root_project(), &before.0);
        }
        fixture.unchanged();
    }
}

#[test]
fn rejected_mix_batch_retains_marks_then_normal_invalidation_discards_authority() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for reason in 0..4 {
        let fixture = Fixture::new();
        let ctx = Context::default();
        let mut app = fixture.app(&ctx);
        ready(&mut app, &ctx);
        two_marks(&mut app);
        match reason {
            0 => app.doc.editor = app.doc.editor.clone(),
            1 => app.edit_project_live("Foreign uncommitted typing", |p| {
                p.timeline.tracks[0].name = Some("Typed".into());
                Ok(())
            }),
            2 => {
                std::fs::OpenOptions::new()
                    .append(true)
                    .open(&fixture.path)
                    .unwrap()
                    .write_all(&[0])
                    .unwrap();
            }
            _ => {
                app.media.reload_path(app.doc.root_project(), &fixture.path);
            }
        }
        let before = history(&app);
        let included = marks(&app);
        let range = app.state.timeline.range;
        let expected = if reason == 2 {
            BatchError::Source
        } else {
            BatchError::Cut(CutError::Stale)
        };
        assert_eq!(apply_marked(&mut app), Err(expected));
        assert_eq!(history(&app), before);
        assert_eq!(marks(&app), included);
        assert_eq!(app.state.timeline.range, range);
        assert_eq!(app.silence_review.composition.phase(), Phase::Ready);
        if reason == 1 {
            assert!(app.has_open_live_edit());
        }
        if reason == 2 {
            super::super::close(&mut app);
        } else {
            crate::silence_review::update(&mut app, &ctx);
        }
        assert_eq!(marked_count(&app), 0);
        assert_eq!(history(&app), before);
    }
}
