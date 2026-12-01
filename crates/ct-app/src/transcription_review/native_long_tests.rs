//! Actual app-worker acceptance. Explicit owned Stage 1 models only.
//! Run this ignored module serially; there is no device, native window or GPU.
use super::*;
use crate::{actions::Action, document::Document, settings::Settings};
use ct_engine::transcription::Cue;
use ct_model::{
    Clip, ClipSource, MediaId, MediaItem, Project,
    captions::{CaptionFade, CaptionFormat, CaptionTrack},
};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const EN_HASH: &str = "15a3efc101453bca2240a2415c4b3ecf178f335045df826e50ec9896c4b288ce";
const EN_PCM_HASH: &str = "16d38208baf4f5d87e4794ac354072531699b1a7c48e8292844726cade45599d";
const MODEL_HASH: &str = "49c8fb02b65e6049d5fa6c04f81f53b867b5ec9540406812c643f177317f779f";
const VAD_HASH: &str = "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987";
const EN_FRAMES: usize = 168_960;
const PREFIX_FRAMES: usize = 1_120_000; // 70 s on either side, complete source 150.56 s.
const START: Time = Time(1_234_567_891);
const FIRST_TEXT: &str = " However, due to the slow communication channels,";
const SECOND_TEXT: &str = " styles in the West could lag behind by 25 to 30 years.";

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
fn stage() -> PathBuf {
    let path = PathBuf::from(
        std::env::var_os("CT_P4_ACCEPTANCE_ROOT")
            .expect("set CT_P4_ACCEPTANCE_ROOT to the owned frozen Stage 1 directory"),
    );
    assert!(path.is_absolute() && path.is_dir());
    path
}

fn padded_source(stage: &Path, path: &Path) -> Vec<u8> {
    let original = stage.join("public-adapter-run-r2/canonical/en-1003119935936341070.wav");
    assert_eq!(
        hash(&original),
        EN_HASH,
        "only the authorized literal public fixture is admitted"
    );
    let original = fs::read(&original).unwrap();
    assert_eq!(original.len(), 44 + EN_FRAMES * 2);
    assert_eq!(&original[0..4], b"RIFF");
    assert_eq!(&original[8..16], b"WAVEfmt ");
    assert_eq!(&original[20..24], &[1, 0, 1, 0]); // PCM16 mono
    assert_eq!(&original[24..28], &16_000_u32.to_le_bytes());
    assert_eq!(&original[34..36], &16_u16.to_le_bytes());
    assert_eq!(&original[36..40], b"data");
    let padded_frames = EN_FRAMES + 2 * PREFIX_FRAMES;
    let mut output = original[..44].to_vec();
    output[4..8].copy_from_slice(&(36_u32 + padded_frames as u32 * 2).to_le_bytes());
    output[40..44].copy_from_slice(&(padded_frames as u32 * 2).to_le_bytes());
    output.resize(44 + PREFIX_FRAMES * 2, 0);
    output.extend_from_slice(&original[44..]);
    output.resize(44 + padded_frames * 2, 0);
    fs::write(path, &output).unwrap();
    output
}

// Own generated inputs before any admission/proof assertion can unwind.
struct PendingDirectory(Option<tempfile::TempDir>);
impl PendingDirectory {
    fn path(&self) -> &Path {
        self.0.as_ref().unwrap().path()
    }
    fn take(&mut self) -> Option<tempfile::TempDir> {
        self.0.take()
    }
}
impl Drop for PendingDirectory {
    fn drop(&mut self) {
        if std::thread::panicking()
            && let Some(directory) = self.0.take()
        {
            eprintln!(
                "retained early P4 long native fixture: {}",
                directory.keep().display()
            );
        }
    }
}

struct Fixture {
    app: EditorApp,
    ctx: Context,
    directory: Option<tempfile::TempDir>,
    source: PathBuf,
    source_bytes: Vec<u8>,
    saved: PathBuf,
    saved_bytes: Vec<u8>,
}
impl Fixture {
    fn new() -> Self {
        let stage = stage();
        let model = stage.join("native-inputs/models/ggml-small-q8_0.bin");
        let vad = stage.join("native-inputs/models/ggml-silero-v6.2.0.bin");
        assert_eq!(hash(&model), MODEL_HASH);
        assert_eq!(hash(&vad), VAD_HASH);
        let mut directory = PendingDirectory(Some(tempfile::tempdir().unwrap()));
        let source = directory.path().join("owned-long-padded-public-en.wav");
        let source_bytes = padded_source(&stage, &source);
        let info = ct_media::probe(&source).unwrap();
        assert!(info.video.is_empty());
        assert_eq!(info.audio.len(), 1);
        assert_eq!(info.audio[0].index, 0);
        let mut project = Project::default();
        project.timeline = ct_model::Timeline::with_tracks(1);
        project.media.push(MediaItem {
            id: MediaId(1),
            path: source.clone(),
            name: "Owned long padded public EN".into(),
            info,
            cursor: None,
            provenance: None,
        });
        let source_in = Time(PREFIX_FRAMES as i64 * 44_100 - 1);
        let duration = Time(EN_FRAMES as i64 * 44_100 / 2);
        let mut clip = Clip::new(
            START,
            duration,
            ClipSource::Media {
                media: MediaId(1),
                video_stream: None,
                audio_stream: Some(0),
            },
            source_in,
            Some(Time((EN_FRAMES + 2 * PREFIX_FRAMES) as i64 * 44_100)),
        );
        clip.speed = ct_model::Speed::from_ppm(2_000_000);
        let clip_id = project.timeline.new_clip_id();
        clip.id = clip_id;
        project.timeline.tracks[0].clips.push(clip);
        project.timeline.captions = CaptionTrack::parse(
            "\u{feff}WEBVTT\r\n\r\nNOTE manual payload\r\n\r\nmanual-id\r\n00:00:00.010 --> 00:00:00.500 align:start\r\nManual <literal> Б\r\n\r\n",
            CaptionFormat::WebVtt).unwrap();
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
        let until = Instant::now() + Duration::from_secs(15);
        while app.media.is_busy() || app.media.is_settling() {
            app.media.poll(&ctx);
            assert!(
                Instant::now() < until,
                "owned source analysis must finish before Generate"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        app.set_selection(vec![clip_id]);
        app.edit("Existing manual history", |p| {
            p.settings.background = [17, 29, 43, 255];
            Ok(())
        })
        .unwrap();
        assert!(app.doc.editor.can_undo());
        app.state.timeline.range = Some((Time(101), Time(1_000_101)));
        assert!(configure(&mut app, model, vad));
        set_language(&mut app, Language::English);
        assert!(
            can_start(&app),
            "P4_LONG_PUBLIC_EN_SHORT_CROP_GENERATE_ROUTE_MISSING"
        );
        // Establish the complete decoder/crop precondition independently before
        // the real app worker runs it again. This is not a mock Ready payload.
        let clock = ct_engine::transcription::ClipClock::from_clip(
            app.project().timeline.clip(clip_id).unwrap(),
        )
        .unwrap();
        let audio = ct_engine::transcription::read_audio(
            &source,
            0,
            clock.source_range().unwrap(),
            &|| false,
        )
        .unwrap();
        assert_eq!(audio.frames, EN_FRAMES as u64);
        assert_eq!(audio.source_timing.origin, Time::ZERO);
        assert_eq!(audio.source_timing.output_frames, 2_408_960);
        assert_eq!(audio.source_timing.end, Time(106_235_136_000));
        assert_eq!(audio.origin, Time(PREFIX_FRAMES as i64 * 44_100));
        assert_eq!(
            audio.source_frames,
            PREFIX_FRAMES as u64..(PREFIX_FRAMES + EN_FRAMES) as u64
        );
        let pcm: Vec<_> = audio
            .pcm16
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();
        assert_eq!(format!("{:x}", Sha256::digest(pcm)), EN_PCM_HASH);

        let saved = directory.path().join("protected-project.ctproj");
        app.root_project().save(&saved).unwrap();
        let saved_bytes = fs::read(&saved).unwrap();
        Self {
            app,
            ctx,
            directory: directory.take(),
            source,
            source_bytes,
            saved,
            saved_bytes,
        }
    }
    fn wait(&mut self, predicate: impl Fn(&Review) -> bool) {
        let until = Instant::now() + Duration::from_secs(120);
        loop {
            update(&mut self.app, &self.ctx);
            let review = &self.app.transcription_review;
            if predicate(review) {
                return;
            }
            assert!(
                !matches!(review.phase, Phase::Failed | Phase::Stale),
                "unexpected terminal: {:?}, {:?}",
                review.phase,
                review.error
            );
            assert!(
                Instant::now() < until,
                "native app fixture did not reach required state: {:?}",
                review.phase
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn ready(&mut self) {
        assert!(start(&mut self.app, &self.ctx));
        assert!(!can_apply(&self.app));
        self.wait(|review| review.phase == Phase::Ready && !review.is_busy());
        assert!(
            self.app.transcription_review.worker.is_none(),
            "Ready requires real worker retirement"
        );
    }
    fn protected(&self) {
        assert_eq!(fs::read(&self.source).unwrap(), self.source_bytes);
        assert_eq!(fs::read(&self.saved).unwrap(), self.saved_bytes);
        assert!(self.app.window_handle.is_none());
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        cancel(&mut self.app);
        let until = Instant::now() + Duration::from_secs(30);
        while self.app.transcription_review.is_busy() && Instant::now() < until {
            update(&mut self.app, &self.ctx);
            std::thread::sleep(Duration::from_millis(5));
        }
        update(&mut self.app, &self.ctx);
        if (self.app.transcription_review.is_busy() || std::thread::panicking())
            && let Some(directory) = self.directory.take()
        {
            eprintln!(
                "retained owned P4 native fixture: {}",
                directory.keep().display()
            );
        }
    }
}

fn literal_cues() -> Vec<Cue> {
    [(16960, 71360, FIRST_TEXT), (71360, 140800, SECOND_TEXT)]
        .into_iter()
        .map(|(start, end, text)| Cue {
            start: Time(START.ticks() + start * 22_050 + 1),
            end: Time(START.ticks() + end * 22_050 + 1),
            text: text.into(),
        })
        .collect()
}

#[test]
#[ignore = "explicit owned known-hash models/helper and authorized Stage 1 public input; run serially"]
fn actual_native_long_source_trim_speed_review_append_preserves_manual_and_one_undo() {
    let mut f = Fixture::new();
    let before = f.app.root_project().clone();
    let revision = f.app.doc.editor.revision();
    let old_undo = f.app.doc.editor.undo_id();
    let settings = f.app.settings.clone();
    let range = f.app.state.timeline.range;
    f.ready();
    let rows = &f.app.transcription_review.draft.as_ref().unwrap().rows;
    assert_eq!(
        rows.iter().map(|row| row.cue.clone()).collect::<Vec<_>>(),
        literal_cues()
    );
    assert!(rows.iter().all(|row| row.included));
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.revision(), revision);
    assert_eq!(f.app.doc.editor.undo_id(), old_undo);
    assert_eq!(f.app.settings, settings);
    assert_eq!(f.app.state.timeline.range, range);
    f.protected();
    // Shared controller review state; the native GUI test drives TextEdit/buttons.
    // Inclusion is changed programmatically here, with exact nonzero/speed clocks.
    let reviewed = "Reviewed literal EN <tag> & Б\nSecond line.";
    let draft = f.app.transcription_review.draft.as_mut().unwrap();
    draft.rows[0].cue.text = reviewed.into();
    draft.rows[1].included = false;
    assert_eq!(f.app.root_project(), &before);
    assert!(apply(&mut f.app, &f.ctx));
    let mut expected = before.clone();
    let cue = &literal_cues()[0];
    expected
        .timeline
        .captions
        .add(cue.start, cue.end, reviewed.into());
    assert_eq!(f.app.root_project(), &expected);
    for manual in &before.timeline.captions.cues {
        assert_eq!(
            f.app.project().timeline.captions.cue(manual.id),
            Some(manual)
        );
    }
    let applied_undo = f.app.doc.editor.undo_id();
    assert_ne!(applied_undo, old_undo);
    assert!(
        !apply(&mut f.app, &f.ctx),
        "accepted draft is consumed exactly once"
    );
    f.app.execute(&f.ctx, Action::Undo);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), old_undo);
    assert_eq!(f.app.doc.editor.redo_id(), applied_undo);
    f.app.execute(&f.ctx, Action::Redo);
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.doc.editor.undo_id(), applied_undo);
    assert_eq!(f.app.settings, settings);
    assert_eq!(f.app.state.timeline.range, range);
    f.protected();
    let json = f.app.root_project().to_json(None).unwrap();
    assert_eq!(
        Project::from_json(&json, None).unwrap(),
        expected,
        "project JSON retains exact model ticks, style/fade and imported payload"
    );
    for (format, timing) in [
        (CaptionFormat::Srt, "00:00:02,280 --> 00:00:03,980"),
        (CaptionFormat::WebVtt, "00:00:02.280 --> 00:00:03.980"),
    ] {
        let exported = f.app.project().timeline.captions.export(format);
        assert!(
            exported.contains(timing),
            "legacy subtitle interchange rounds to milliseconds"
        );
        assert!(exported.contains(reviewed));
        let imported = CaptionTrack::parse(&exported, format).unwrap();
        assert_eq!(imported.cues.len(), 2);
        let added = imported
            .cues
            .iter()
            .find(|cue| cue.text == reviewed)
            .unwrap();
        assert_eq!(
            (added.start, added.end),
            (Time::from_millis(2280), Time::from_millis(3980))
        );
        assert_eq!(imported.export(format), exported);
    }
    assert_eq!(
        f.app.root_project(),
        &expected,
        "interchange does not rewrite exact project times"
    );
    f.protected();
}

#[test]
#[ignore = "explicit owned known-hash models/helper and authorized Stage 1 public input; run serially"]
fn actual_native_long_source_cancel_retires_before_fresh_generation() {
    let mut f = Fixture::new();
    let before = f.app.root_project().clone();
    let revision = f.app.doc.editor.revision();
    let undo = f.app.doc.editor.undo_id();
    assert!(start(&mut f.app, &f.ctx));
    f.wait(|review| review.phase == Phase::Recognizing && review.is_busy());
    cancel(&mut f.app);
    assert!(matches!(
        f.app.transcription_review.phase,
        Phase::Cancelling | Phase::Cancelled
    ));
    assert!(!can_apply(&f.app));
    f.wait(|review| review.phase == Phase::Cancelled && !review.is_busy());
    assert!(f.app.transcription_review.worker.is_none());
    assert!(f.app.transcription_review.draft.is_none());
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.revision(), revision);
    assert_eq!(f.app.doc.editor.undo_id(), undo);
    f.protected();
    f.ready();
    assert_eq!(
        f.app
            .transcription_review
            .draft
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .map(|row| row.cue.clone())
            .collect::<Vec<_>>(),
        literal_cues()
    );
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), undo);
    f.protected();
    // Worker retirement follows backend cleanup by its contract. Actual OS
    // handle/process-liveness discrimination belongs to the separate Job test.
}
