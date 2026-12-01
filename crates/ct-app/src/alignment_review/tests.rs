//! Generated actual worker/controller acceptance; no output device is opened.
use super::*;
use ct_model::captions::{CaptionFade, CaptionFormat, CaptionTrack};
use ct_model::{ClipId, Project};
use std::path::PathBuf;
use std::time::Instant;

use crate::test_failure_artifacts::FailureArtifacts;

mod core;

struct Fixture {
    directory: FailureArtifacts,
    paths: [PathBuf; 2],
    bytes: [Vec<u8>; 2],
}

fn wav(samples: &[i16], float: bool) -> Vec<u8> {
    let width = if float { 4u32 } else { 2u32 };
    let payload = samples.len() as u32 * width;
    let mut bytes = Vec::with_capacity(44 + payload as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + payload).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&(if float { 3u16 } else { 1u16 }).to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&16_000u32.to_le_bytes());
    bytes.extend_from_slice(&(16_000 * width).to_le_bytes());
    bytes.extend_from_slice(&(width as u16).to_le_bytes());
    bytes.extend_from_slice(&(width as u16 * 8).to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&payload.to_le_bytes());
    for sample in samples {
        if float {
            bytes.extend_from_slice(&(f32::from(*sample) / 32_768.0).to_le_bytes());
        } else {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
    }
    bytes
}

impl Fixture {
    fn new(delay: usize) -> Self {
        let directory = FailureArtifacts::new("ct-e20-controller-");
        let paths = [
            directory.path().join("reference-pcm.wav"),
            directory.path().join("target-float.wav"),
        ];
        let mut state = 0x6d2b_79f5u32;
        let reference: Vec<i16> = (0..96_000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                ((state & 8191) as i16) - 4096
            })
            .collect();
        let mut target = vec![0; 96_000];
        target[delay..].copy_from_slice(&reference[..96_000 - delay]);
        let bytes = [wav(&reference, false), wav(&target, true)];
        for (path, data) in paths.iter().zip(&bytes) {
            std::fs::write(path, data).unwrap();
        }
        Self {
            directory,
            paths,
            bytes,
        }
    }

    fn app(&self, starts: [i64; 2]) -> (Context, EditorApp, identity::Roles) {
        let ctx = Context::default();
        let mut app =
            EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
        app.import_files(self.paths.to_vec());
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            paint(&mut app, &ctx);
            if app.root_project().media.len() == 2
                && app.root_project().media.iter().all(|item| {
                    app.media.get(item.id).is_some_and(|entry| {
                        entry.status == crate::media_library::EntryStatus::Ready
                            && entry.waveform.is_some()
                    })
                })
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "generated ordinary import must reach actual Ready adoption"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        let media = self.paths.each_ref().map(|path| {
            let item = app
                .root_project()
                .media
                .iter()
                .find(|item| &item.path == path)
                .unwrap();
            assert_eq!(item.info.audio.len(), 1);
            assert_eq!(item.info.audio[0].index, 0);
            assert_eq!(item.info.audio[0].sample_rate, 16_000);
            assert_eq!(item.info.audio[0].channels, 1);
            assert_eq!(item.info.duration, Time::from_millis(6000));
            item.id
        });
        app.edit("Generated independent tracks", |project| {
            while project.timeline.tracks.len() < 2 {
                project.timeline.add_track(project.timeline.tracks.len());
            }
            for track in &mut project.timeline.tracks {
                track.magnetic = false;
            }
            project.timeline.captions = CaptionTrack::parse(
                "1\r\n00:00:00,100 --> 00:00:00,400\r\nRetained manual text\r\n",
                CaptionFormat::Srt,
            )
            .unwrap();
            let cue = &mut project.timeline.captions.cues[0];
            cue.identifier = Some("original manual identity".into());
            cue.settings = "align:start".into();
            cue.fade = Some(CaptionFade::preset(Time::from_millis(300)));
            Ok(())
        })
        .unwrap();
        let reference = app
            .add_media_to_timeline(media[0], 0, Time::from_millis(starts[0]))
            .unwrap();
        let target = app
            .add_media_to_timeline(media[1], 1, Time::from_millis(starts[1]))
            .unwrap();
        app.set_selection(vec![reference, target]);
        app.state.playhead = Time::from_millis(1500);
        app.state.timeline.range = None;
        let roles = identity::Roles { reference, target };
        assign(&mut app, roles);
        (ctx, app, roles)
    }

    fn unchanged(&self) {
        for (path, bytes) in self.paths.iter().zip(&self.bytes) {
            assert_eq!(std::fs::read(path).unwrap(), *bytes);
        }
    }
}

fn paint(app: &mut EditorApp, ctx: &Context) {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    output.textures_delta.clear();
}

fn assign(app: &mut EditorApp, roles: identity::Roles) {
    let review = &mut app.alignment_review;
    review.reference_choice = Some(roles.reference);
    review.target_choices = vec![roles.target];
    review.confirmed = true;
}

#[derive(Debug, PartialEq)]
struct Snapshot {
    project: Project,
    undo: Option<u64>,
    redo: Option<u64>,
    revision: u64,
    epoch: u64,
    document: u64,
    path: Option<PathBuf>,
    dirty: bool,
    selection: Vec<ClipId>,
    playhead: Time,
    settings: crate::settings::Settings,
}
impl Snapshot {
    fn of(app: &EditorApp) -> Self {
        Self {
            project: app.root_project().clone(),
            undo: app.doc.editor.undo_id(),
            redo: app.doc.editor.redo_id(),
            revision: app.doc.editor.revision(),
            epoch: app.doc.editor.identity_epoch(),
            document: app.doc.instance_id(),
            path: app.doc.path.clone(),
            dirty: app.doc.is_dirty(),
            selection: app.state.selection.clone(),
            playhead: app.state.playhead,
            settings: app.settings.clone(),
        }
    }
}

fn retire(app: &mut EditorApp, ctx: &Context) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        update(app, ctx);
        if app.alignment_review.worker.is_none() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "actual alignment worker must retire"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!app.alignment_review.is_busy());
}

#[test]
fn actual_generated_worker_review_apply_undo_redo_and_saved_reopen_are_exact() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(4800);
    let (ctx, mut app, roles) = fixture.app([1000, 2000]);
    let before = Snapshot::of(&app);
    assert!(can_start(&app));
    assert!(start(&mut app, &ctx));
    assert_eq!(Snapshot::of(&app), before);
    retire(&mut app, &ctx);
    assert_eq!(
        app.alignment_review.phase,
        Phase::Ready,
        "{:?}",
        app.alignment_review.error
    );
    let draft = app.alignment_review.draft.as_ref().unwrap();
    assert_eq!(draft.reports[0].estimate.lag_samples, 4800);
    assert_eq!(draft.reports[0].reference_origin, Time::ZERO);
    assert_eq!(draft.reports[0].target_origin, Time::ZERO);
    assert_eq!(draft.plan.deltas[0], Time::from_millis(-1300));
    let mut expected = before.project.clone();
    let at = expected.timeline.find(roles.target).unwrap();
    expected.timeline.tracks[at.track].clips[at.index].start = Time::from_millis(700);
    assert_eq!(draft.plan.root_after.as_ref(), &expected);
    assert_eq!(
        Snapshot::of(&app),
        before,
        "review cannot move live clips or replace manual captions"
    );
    assert!(can_apply(&app));
    assert!(apply(&mut app, &ctx));
    assert_eq!(app.root_project(), &expected);
    assert_eq!(app.state.selection, before.selection);
    assert_eq!(app.state.playhead, before.playhead);
    assert_eq!(app.settings, before.settings);
    assert_eq!(app.doc.editor.revision(), before.revision + 1);
    assert!(!apply(&mut app, &ctx));
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.project);
    assert_eq!(
        app.doc.editor.undo_id(),
        before.undo,
        "one Undo restores the previous history head"
    );
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    let save = fixture.directory.path().join("accepted.ctproj");
    assert!(app.save_to(&save));
    let loaded = Project::load(&save).unwrap();
    assert_eq!(loaded, expected);
    fixture.unchanged();
}

#[test]
fn actual_zero_lag_review_apply_has_no_edit_or_transcription_invalidation() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(0);
    let (ctx, mut app, _) = fixture.app([1000, 1000]);
    let before = Snapshot::of(&app);
    let p4 = app.transcription_review.phase();
    assert!(start(&mut app, &ctx));
    retire(&mut app, &ctx);
    assert_eq!(
        app.alignment_review.phase,
        Phase::Ready,
        "{:?}",
        app.alignment_review.error
    );
    assert_eq!(
        app.alignment_review.draft.as_ref().unwrap().reports[0]
            .estimate
            .lag_samples,
        0
    );
    assert_eq!(
        app.alignment_review.draft.as_ref().unwrap().plan.deltas[0],
        Time::ZERO
    );
    assert!(apply(&mut app, &ctx));
    assert_eq!(Snapshot::of(&app), before);
    assert_eq!(app.transcription_review.phase(), p4);
    fixture.unchanged();
}

#[test]
fn cancel_retains_worker_until_join_then_a_fresh_analysis_can_complete() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(4800);
    let (ctx, mut app, _) = fixture.app([1000, 2000]);
    let before = Snapshot::of(&app);
    assert!(start(&mut app, &ctx));
    cancel(&mut app);
    assert!(
        app.alignment_review.worker.is_some(),
        "cancellation does not detach even a finished-but-unjoined worker"
    );
    assert!(!can_start(&app));
    assert!(!can_apply(&app));
    retire(&mut app, &ctx);
    assert_eq!(app.alignment_review.phase, Phase::Cancelled);
    assert!(app.alignment_review.draft.is_none());
    assert_eq!(Snapshot::of(&app), before);
    assert!(start(&mut app, &ctx));
    retire(&mut app, &ctx);
    assert_eq!(
        app.alignment_review.phase,
        Phase::Ready,
        "{:?}",
        app.alignment_review.error
    );
    assert_eq!(Snapshot::of(&app), before);
    fixture.unchanged();
}

#[test]
fn actual_ready_away_and_back_or_equal_numbered_editor_cannot_revive_apply() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(4800);
    let (ctx, mut app, roles) = fixture.app([1000, 2000]);
    let before = Snapshot::of(&app);
    assert!(start(&mut app, &ctx));
    retire(&mut app, &ctx);
    assert!(can_apply(&app));
    app.set_selection(vec![roles.reference]);
    app.set_selection(vec![roles.reference, roles.target]);
    assign(&mut app, roles);
    assert_eq!(Snapshot::of(&app), before);
    assert!(!can_apply(&app));
    assert!(!apply(&mut app, &ctx));
    assert!(start(&mut app, &ctx));
    retire(&mut app, &ctx);
    assert!(can_apply(&app));
    app.doc.editor = app.doc.editor.clone();
    assert_eq!(
        Snapshot::of(&app),
        before,
        "replacement deliberately repeats content, numeric counters and history"
    );
    assert!(!can_apply(&app));
    assert!(!apply(&mut app, &ctx));
    assert_eq!(Snapshot::of(&app), before);
    fixture.unchanged();
}

pub(crate) mod p4_hold;

mod delivery;

mod constraints;

mod multistream;
