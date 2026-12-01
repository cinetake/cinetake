//! One actual app-worker acceptance; no GUI, GPU, device or word-truth claim.
//! Root must freeze the independent D095 result receipt before this may run.
use super::*;
use crate::{actions::Action, document::Document, settings::Settings};
use ct_engine::transcription::{ClipClock, RequestLimit, read_audio_with_limit};
use ct_model::{
    Clip, ClipSource, MediaId, MediaItem, Project,
    captions::{CaptionFade, CaptionFormat, CaptionTrack},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::Instant,
};

const ORACLE_SHA256: &str = "27404226679b19ffbe6fec4ac4af833866de683ea574627c126e79f8ce053ad9";
const OWNED_ROOT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/phase13-p4-turbo-app-acceptance"
);
const SOURCE_SHA256: &str = "c346f0c343128a6cd347340b125d9e05dc3ff5d825cab6450955b06e51a7433f";
const PCM_SHA256: &str = "4d3b1c58af00f9ae1152412a4ded526e77622571d8bb516dde43f0ac11b461cc";
const MODEL_SHA256: &str = "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1";
const VAD_SHA256: &str = "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987";
const HELPER_SHA256: &str = "d2ec401aa10185ae065558c0d9c405b754d8b4d7705d65c1d2fb432e52534439";
const BUILD_ID: &str = "237320112dfe3ee12e1a188f302ed0b13fb5a36101d01ba6e3cfabebda38bc1a";
const FRAMES: u64 = 1_600_000;
const SOURCE_END: Time = Time(70_560_000_000); // 100 seconds.
const CLIP_DURATION: Time = Time(35_280_000_000); // 2x speed: 50 seconds.
const START: Time = Time(1_234_567_891);
const CASE_LIMIT: Duration = Duration::from_secs(2_100);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Oracle {
    schema: u32,
    case: String,
    language: String,
    frames: u64,
    source_sha256: String,
    pcm16_sha256: String,
    model_sha256: String,
    vad_sha256: String,
    helper_sha256: String,
    build_id: String,
    segments: Vec<OracleSegment>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OracleSegment {
    start_sample: i64,
    end_sample: i64,
    text: String,
}

fn hash(path: &Path) -> String {
    let mut file = fs::File::open(path).unwrap();
    let mut digest = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).unwrap();
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    format!("{:x}", digest.finalize())
}

fn owned_root() -> PathBuf {
    let requested = PathBuf::from(
        std::env::var_os("CT_P4_TURBO_ACCEPTANCE_ROOT")
            .expect("explicit owned turbo acceptance root required"),
    );
    assert!(requested.is_absolute() && requested.is_dir());
    let requested = requested.canonicalize().unwrap();
    assert_eq!(requested, Path::new(OWNED_ROOT).canonicalize().unwrap());
    requested
}

fn oracle(root: &Path) -> Vec<Cue> {
    let path = root.join("expected-de-quiet.json");
    assert!(fs::metadata(&path).unwrap().len() <= 2 * 1024 * 1024);
    let bytes = fs::read(path).unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(&bytes)),
        ORACLE_SHA256,
        "Root must freeze the D095 full-gate PASS receipt before any model/worker work"
    );
    let expected: Oracle = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(expected.schema, 1);
    assert_eq!(expected.case, "DE-quiet");
    assert_eq!(expected.language, "de");
    assert_eq!(expected.frames, FRAMES);
    assert_eq!(expected.source_sha256, SOURCE_SHA256);
    assert_eq!(expected.pcm16_sha256, PCM_SHA256);
    assert_eq!(expected.model_sha256, MODEL_SHA256);
    assert_eq!(expected.vad_sha256, VAD_SHA256);
    assert_eq!(expected.helper_sha256, HELPER_SHA256);
    assert_eq!(expected.build_id, BUILD_ID);
    let profile = backend::ModelProfile::LargeV3TurboQ8;
    assert_eq!(profile.helper_sha256(), Some(HELPER_SHA256));
    assert_eq!(profile.helper_bytes(), Some(1_701_888));
    assert_eq!(profile.build_id(), BUILD_ID);
    assert!(!expected.segments.is_empty() && expected.segments.len() <= 4_096);
    let mut total_text = 0_usize;
    expected
        .segments
        .into_iter()
        .map(|segment| {
            assert!(segment.start_sample >= 0 && segment.end_sample > segment.start_sample);
            assert!(segment.end_sample <= FRAMES as i64);
            assert!(!segment.text.trim().is_empty() && segment.text.len() <= 65_536);
            total_text = total_text.checked_add(segment.text.len()).unwrap();
            assert!(total_text <= 1_048_576);
            // Independent literal mapping: origin=0, crop=all 100s, speed=2.
            // Each original sample is exactly 22,050 timeline ticks.
            let mapped = |sample: i64| {
                let ticks = i128::from(sample)
                    .checked_mul(22_050)
                    .unwrap()
                    .checked_add(i128::from(START.ticks()))
                    .unwrap();
                Time(i64::try_from(ticks).unwrap())
            };
            Cue {
                start: mapped(segment.start_sample),
                end: mapped(segment.end_sample),
                text: segment.text,
            }
        })
        .collect()
}

// Own generated paths before any later assertion can unwind. Only this fresh
// target child may be cleaned; failed fixtures are retained for inspection.
struct OwnedDirectory(Option<tempfile::TempDir>);
impl OwnedDirectory {
    fn path(&self) -> &Path {
        self.0.as_ref().unwrap().path()
    }
    fn retain(&mut self) {
        if let Some(directory) = self.0.take() {
            eprintln!(
                "retained owned turbo app fixture: {}",
                directory.keep().display()
            );
        }
    }
}
impl Drop for OwnedDirectory {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.retain();
        }
    }
}

struct Fixture {
    app: EditorApp,
    ctx: Context,
    directory: OwnedDirectory,
    source: PathBuf,
    source_bytes: Vec<u8>,
    original_source: PathBuf,
    saved: PathBuf,
    saved_bytes: Vec<u8>,
    deadline: Instant,
}

impl Fixture {
    fn new(root: &Path, deadline: Instant) -> Self {
        let target = root.parent().unwrap();
        let original_source =
            target.join("phase13-p4-full-range-live/preflight-native/decoded-r1/de-quiet.wav");
        assert_eq!(hash(&original_source), SOURCE_SHA256);
        let model = target
            .join("phase13-p4-next-model-proposal/acquisition-run-r2/ggml-large-v3-turbo-q8_0.bin");
        let vad = target.join("phase13-p4-stage1/native-inputs/models/ggml-silero-v6.2.0.bin");
        assert_eq!(fs::metadata(&model).unwrap().len(), 874_188_075);
        assert_eq!(fs::metadata(&vad).unwrap().len(), 885_098);
        assert_eq!(hash(&model), MODEL_SHA256);
        assert_eq!(hash(&vad), VAD_SHA256);
        let directory = OwnedDirectory(Some(
            tempfile::Builder::new()
                .prefix("app-native-")
                .tempdir_in(root)
                .unwrap(),
        ));
        let source = directory.path().join("owned-public-de-quiet.wav");
        let source_bytes = fs::read(&original_source).unwrap();
        fs::write(&source, &source_bytes).unwrap();
        assert_eq!(hash(&source), SOURCE_SHA256);
        let info = ct_media::probe(&source).unwrap();
        assert!(info.video.is_empty());
        assert_eq!(info.audio.len(), 1);
        assert_eq!(info.audio[0].index, 0);
        let mut project = Project::default();
        project.timeline = ct_model::Timeline::with_tracks(1);
        project.media.push(MediaItem {
            id: MediaId(1),
            path: source.clone(),
            name: "Owned public DE quiet (100 seconds)".into(),
            info,
            cursor: None,
            provenance: None,
        });
        let mut clip = Clip::new(
            START,
            CLIP_DURATION,
            ClipSource::Media {
                media: MediaId(1),
                video_stream: None,
                audio_stream: Some(0),
            },
            Time::ZERO,
            Some(SOURCE_END),
        );
        clip.speed = ct_model::Speed::from_ppm(2_000_000);
        let clip_id = project.timeline.new_clip_id();
        clip.id = clip_id;
        let clock = ClipClock::from_clip(&clip).unwrap();
        assert_eq!(clock.source_range().unwrap(), Time::ZERO..SOURCE_END);
        let audio = read_audio_with_limit(
            &source,
            0,
            clock.source_range().unwrap(),
            RequestLimit::Extended600,
            &|| false,
        )
        .unwrap();
        assert_eq!(audio.frames, FRAMES);
        assert_eq!(audio.origin, Time::ZERO);
        assert_eq!(audio.source_frames, 0..FRAMES);
        assert_eq!(audio.source_timing.origin, Time::ZERO);
        assert_eq!(audio.source_timing.output_frames, FRAMES);
        assert_eq!(audio.source_timing.end, SOURCE_END);
        let mut pcm_hash = Sha256::new();
        for sample in &audio.pcm16 {
            pcm_hash.update(sample.to_le_bytes());
        }
        assert_eq!(format!("{:x}", pcm_hash.finalize()), PCM_SHA256);
        drop(audio);
        project.timeline.tracks[0].clips.push(clip);
        project.timeline.captions = CaptionTrack::parse(
            "\u{feff}WEBVTT\r\n\r\nNOTE manual payload\r\n\r\nmanual-id\r\n00:00:00.010 --> 00:00:00.500 align:start\r\nManual <literal> Б\r\n\r\n",
            CaptionFormat::WebVtt,
        ).unwrap();
        let manual = &mut project.timeline.captions.cues[0];
        manual.fade = CaptionFade::with_durations(
            manual.end - manual.start,
            Time::from_millis(100),
            Time::from_millis(150),
        );
        let ctx = Context::default();
        let mut app = EditorApp::new_without_playback(
            &ctx,
            Settings {
                language: Some(ct_i18n::Language::English),
                ..Default::default()
            },
            None,
            None,
        );
        app.doc = Document::new(project.clone(), None);
        app.media.reset_for(&project);
        let analysis_deadline = Instant::now() + Duration::from_secs(30);
        while app.media.is_busy() || app.media.is_settling() {
            app.media.poll(&ctx);
            assert!(
                Instant::now() < analysis_deadline.min(deadline),
                "owned media analysis timed out"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        app.set_selection(vec![clip_id]);
        app.edit("Existing manual history", |project| {
            project.settings.background = [17, 29, 43, 255];
            Ok(())
        })
        .unwrap();
        app.state.timeline.range = Some((Time(101), Time(1_000_101)));
        assert_eq!(
            app.transcription_review.profile(),
            backend::ModelProfile::SmallQ8
        );
        assert!(set_profile(&mut app, backend::ModelProfile::LargeV3TurboQ8));
        assert!(configure(&mut app, model, vad));
        set_language(&mut app, Language::German);
        assert!(
            can_start(&app),
            "explicit turbo profile must admit all 100 seconds of source at 2x"
        );
        let saved = directory.path().join("protected-before.ctproj");
        app.root_project().save(&saved).unwrap();
        let saved_bytes = fs::read(&saved).unwrap();
        Self {
            app,
            ctx,
            directory,
            source,
            source_bytes,
            original_source,
            saved,
            saved_bytes,
            deadline,
        }
    }

    fn wait(&mut self, limit: Duration, predicate: impl Fn(&Review) -> bool) {
        let deadline = (Instant::now() + limit).min(self.deadline);
        loop {
            update(&mut self.app, &self.ctx);
            let review = &self.app.transcription_review;
            assert!(
                Instant::now() < deadline,
                "native app phase timed out: {:?}",
                review.phase
            );
            if predicate(review) {
                return;
            }
            assert!(
                !matches!(
                    review.phase,
                    Phase::Failed | Phase::Stale | Phase::Cancelled
                ),
                "unexpected native app state: {:?}: {:?}",
                review.phase,
                review.error
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn protected(&self) {
        assert_eq!(fs::read(&self.source).unwrap(), self.source_bytes);
        assert_eq!(hash(&self.original_source), SOURCE_SHA256);
        assert_eq!(fs::read(&self.saved).unwrap(), self.saved_bytes);
        assert!(self.app.window_handle.is_none());
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        cancel(&mut self.app);
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.app.transcription_review.worker.is_some() && Instant::now() < deadline {
            update(&mut self.app, &self.ctx);
            std::thread::sleep(Duration::from_millis(5));
        }
        if self.app.transcription_review.worker.is_some() || std::thread::panicking() {
            self.directory.retain();
        }
    }
}

#[test]
#[ignore = "Root-frozen D095 PASS oracle and owned turbo model/helper required; serial native app acceptance"]
fn actual_turbo_full_source_cancel_review_edit_apply_undo_redo_and_reopen() {
    let deadline = Instant::now() + CASE_LIMIT;
    let root = owned_root();
    let expected_cues = oracle(&root); // Refuses the placeholder before model/worker work.
    let mut f = Fixture::new(&root, deadline);
    let before = f.app.root_project().clone();
    let revision = f.app.doc.editor.revision();
    let undo = f.app.doc.editor.undo_id();
    let redo = f.app.doc.editor.redo_id();
    let settings = f.app.settings.clone();
    let range = f.app.state.timeline.range;
    assert!(f.app.doc.editor.can_undo());
    assert!(start(&mut f.app, &f.ctx));
    f.wait(Duration::from_secs(120), |review| {
        review.phase == Phase::Recognizing && review.is_busy()
    });
    cancel(&mut f.app);
    assert!(!can_apply(&f.app));
    f.wait(Duration::from_secs(30), |review| {
        review.phase == Phase::Cancelled && review.worker.is_none()
    });
    assert!(f.app.transcription_review.draft.is_none());
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.revision(), revision);
    assert_eq!(f.app.doc.editor.undo_id(), undo);
    assert_eq!(f.app.doc.editor.redo_id(), redo);
    f.protected();

    assert!(start(&mut f.app, &f.ctx));
    // Backend's 1800s job bound is unchanged; allow 30s to observe full retirement.
    f.wait(Duration::from_secs(1_830), |review| {
        review.phase == Phase::Ready && review.worker.is_none()
    });
    let draft = f.app.transcription_review.draft.as_ref().unwrap();
    assert!(draft.rows.iter().all(|row| row.included));
    assert_eq!(
        draft
            .rows
            .iter()
            .map(|row| row.cue.clone())
            .collect::<Vec<_>>(),
        expected_cues
    );
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.revision(), revision);
    assert_eq!(f.app.doc.editor.undo_id(), undo);
    assert_eq!(f.app.doc.editor.redo_id(), redo);
    assert_eq!(f.app.settings, settings);
    assert_eq!(f.app.state.timeline.range, range);
    f.protected();

    // Actual shared review/controller state; no GUI click or word-truth claim.
    let edited = "Reviewed DE <tag> & Б\nSecond line.";
    f.app.transcription_review.draft.as_mut().unwrap().rows[0]
        .cue
        .text = edited.into();
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), undo);
    assert!(can_apply(&f.app));
    assert!(apply(&mut f.app, &f.ctx));
    let mut expected = before.clone();
    for (index, cue) in expected_cues.iter().enumerate() {
        expected.timeline.captions.add(
            cue.start,
            cue.end,
            if index == 0 {
                edited.into()
            } else {
                cue.text.clone()
            },
        );
    }
    assert_eq!(f.app.root_project(), &expected);
    for manual in &before.timeline.captions.cues {
        assert_eq!(
            f.app.project().timeline.captions.cue(manual.id),
            Some(manual)
        );
    }
    let applied_undo = f.app.doc.editor.undo_id();
    assert_ne!(applied_undo, undo);
    assert!(
        !apply(&mut f.app, &f.ctx),
        "the draft is consumed exactly once"
    );
    f.app.execute(&f.ctx, Action::Undo);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), undo);
    assert_eq!(f.app.doc.editor.redo_id(), applied_undo);
    f.app.execute(&f.ctx, Action::Redo);
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.doc.editor.undo_id(), applied_undo);
    assert_eq!(f.app.settings, settings);
    assert_eq!(f.app.state.timeline.range, range);
    f.protected();
    let applied = f.directory.path().join("applied.ctproj");
    f.app.root_project().save(&applied).unwrap();
    let reopened = Document::open(&applied).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert_eq!(
        reopened.root_project().timeline.captions,
        expected.timeline.captions
    );
    assert!(
        !reopened.editor.can_undo(),
        "reopen does not invent command history"
    );
    f.protected();
    assert!(
        Instant::now() < deadline,
        "whole acceptance case exceeded 2100s"
    );
    // Worker retirement is observed through the real backend contract. Separate
    // Job tests establish OS-handle/process-liveness discrimination.
}
