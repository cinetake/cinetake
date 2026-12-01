//! Actual fixed-R4 refusal followed by a known-good request; no fake native error.
use super::*;

const FAILURE_SOURCE_SHA256: &str =
    "88e8b546031c07ee473a0258415bbd502b4d4ba5720ee35bc0744d6d6ef64eef";
const FAILURE_PCM_SHA256: &str = "6d5ca03292eea3324abe529eb7e7bbe3e521d9f938c2117e63fe5e63eeb73f81";

#[test]
#[ignore = "explicit owned known-hash models/helper, Stage 1 public input and frozen EN-quiet composition; run serially"]
fn actual_native_refusal_keeps_document_and_recovers_with_fresh_generation() {
    let mut f = Fixture::new();
    let good_clip = f.app.state.selection[0];
    let input = PathBuf::from(
        std::env::var_os("CT_P4_FAILURE_INPUT_ROOT")
            .expect("set CT_P4_FAILURE_INPUT_ROOT to frozen native-inputs-v1/en-quiet"),
    );
    assert!(input.is_absolute() && input.is_dir());
    let original = input.join("source-f32.wav");
    assert_eq!(hash(&original), FAILURE_SOURCE_SHA256);
    let original_bytes = fs::read(&original).unwrap();
    assert_eq!(original_bytes.len(), 6_400_044);
    let source = f
        .directory
        .as_ref()
        .unwrap()
        .path()
        .join("owned-en-quiet-f32.wav");
    fs::write(&source, &original_bytes).unwrap();
    assert_eq!(hash(&source), FAILURE_SOURCE_SHA256);
    let info = ct_media::probe(&source).unwrap();
    assert!(info.video.is_empty());
    assert_eq!(info.audio.len(), 1);
    assert_eq!(info.audio[0].index, 0);
    assert_eq!(info.audio[0].channels, 1);
    assert_eq!(info.duration, Time(70_560_000_000));
    let mut clip = Clip::new(
        Time::from_millis(20_000),
        Time(40_219_200_000), // exactly 57 s; complete source is 100 s.
        ClipSource::Media {
            media: MediaId(2),
            video_stream: None,
            audio_stream: Some(0),
        },
        Time::ZERO,
        Some(Time(70_560_000_000)),
    );
    let clock = ct_engine::transcription::ClipClock::from_clip(&clip).unwrap();
    let audio =
        ct_engine::transcription::read_audio(&source, 0, clock.source_range().unwrap(), &|| false)
            .unwrap();
    assert_eq!(audio.frames, 912_000);
    assert_eq!(audio.origin, Time::ZERO);
    assert_eq!(audio.source_frames, 0..912_000);
    assert_eq!(audio.source_timing.origin, Time::ZERO);
    assert_eq!(audio.source_timing.output_frames, 1_600_000);
    assert_eq!(audio.source_timing.end, Time(70_560_000_000));
    let pcm: Vec<_> = audio.pcm16.iter().flat_map(|x| x.to_le_bytes()).collect();
    assert_eq!(format!("{:x}", Sha256::digest(pcm)), FAILURE_PCM_SHA256);
    drop(audio);
    let failure_clip = f
        .app
        .edit("Owned failure fixture", |project| {
            assert!(project.media(MediaId(2)).is_none());
            project.media.push(MediaItem {
                id: MediaId(2),
                path: source.clone(),
                name: "Owned EN-quiet composition".into(),
                info,
                cursor: None,
                provenance: None,
            });
            clip.id = project.timeline.new_clip_id();
            let id = clip.id;
            project.timeline.tracks[0].clips.push(clip);
            Ok(id)
        })
        .unwrap();
    let project = f.app.root_project().clone();
    f.app.media.reset_for(&project);
    let until = Instant::now() + Duration::from_secs(15);
    while f.app.media.is_busy() || f.app.media.is_settling() {
        f.app.media.poll(&f.ctx);
        assert!(
            Instant::now() < until,
            "owned source analysis did not settle"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    // Leave real entries in both history directions before starting recognition.
    f.app
        .edit("Owned redo witness", |project| {
            project.settings.background = [51, 67, 83, 255];
            Ok(())
        })
        .unwrap();
    f.app.execute(&f.ctx, Action::Undo);
    f.app.set_selection(vec![failure_clip]);
    f.app.doc.path = Some(f.saved.clone());
    let before = f.app.root_project().clone();
    before.save(&f.saved).unwrap();
    f.saved_bytes = fs::read(&f.saved).unwrap();
    let identity = f.app.doc.instance_id();
    let owner = f.app.doc.editor.owner();
    let epoch = f.app.doc.editor.identity_epoch();
    let revision = f.app.doc.editor.revision();
    let undo = f.app.doc.editor.undo_id();
    let redo = f.app.doc.editor.redo_id();
    assert!(undo.is_some() && redo.is_some());
    let dirty = f.app.doc.is_dirty();
    let path = f.app.doc.path.clone();
    let scope = f.app.doc.editor.path().to_vec();
    let selection = f.app.state.selection.clone();
    let playhead = f.app.state.playhead;
    let range = f.app.state.timeline.range;
    let settings = f.app.settings.clone();
    assert!(can_start(&f.app));
    assert!(start(&mut f.app, &f.ctx));
    let serial = f.app.transcription_review.serial;
    let until = Instant::now() + Duration::from_secs(120);
    let mut observed_request_delivery = false;
    loop {
        update(&mut f.app, &f.ctx);
        let review = &f.app.transcription_review;
        observed_request_delivery |= review.phase == Phase::Recognizing;
        assert!(
            review.draft.is_none(),
            "native failure must never publish partial Review"
        );
        assert_ne!(review.phase, Phase::Ready);
        assert!(!can_apply(&f.app));
        // Read Start first: completion is monotonic across these two observations.
        let start_allowed = can_start(&f.app);
        if review.is_busy() {
            assert!(!start_allowed, "a live worker must retain the start slot");
        }
        if review.phase == Phase::Failed && review.worker.is_none() {
            break;
        }
        assert!(!matches!(review.phase, Phase::Stale | Phase::Cancelled));
        assert!(
            Instant::now() < until,
            "expected native failure did not retire: {:?}",
            review.phase
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        observed_request_delivery,
        "Recognizing means input delivery, not instrumented native entry"
    );
    assert_eq!(
        f.app.transcription_review.error.as_deref(),
        Some("cap-generate-failed")
    );
    assert!(f.app.transcription_review.worker.is_none());
    assert!(!f.app.transcription_review.is_busy());
    assert!(f.app.transcription_review.active.is_none());
    assert!(f.app.transcription_review.draft.is_none());
    assert!(!apply(&mut f.app, &f.ctx));
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.instance_id(), identity);
    assert_eq!(f.app.doc.editor.owner(), owner);
    assert_eq!(f.app.doc.editor.identity_epoch(), epoch);
    assert_eq!(f.app.doc.editor.revision(), revision);
    assert_eq!(f.app.doc.editor.undo_id(), undo);
    assert_eq!(f.app.doc.editor.redo_id(), redo);
    assert_eq!(f.app.doc.is_dirty(), dirty);
    assert_eq!(f.app.doc.path, path);
    assert_eq!(f.app.doc.editor.path(), scope.as_slice());
    assert_eq!(f.app.state.selection, selection);
    assert_eq!(f.app.state.playhead, playhead);
    assert_eq!(f.app.state.timeline.range, range);
    assert_eq!(f.app.settings, settings);
    assert_eq!(fs::read(&source).unwrap(), original_bytes);
    assert_eq!(hash(&original), FAILURE_SOURCE_SHA256);
    f.protected();
    // This fresh selection is explicit recovery, not automatic retry of the failed input.
    f.app.set_selection(vec![good_clip]);
    assert!(can_start(&f.app));
    f.ready();
    assert_eq!(f.app.transcription_review.serial, serial + 1);
    assert!(f.app.transcription_review.error.is_none());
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
    assert_eq!(f.app.doc.editor.redo_id(), redo);
    assert!(apply(&mut f.app, &f.ctx));
    let mut expected = before.clone();
    for cue in literal_cues() {
        expected.timeline.captions.add(cue.start, cue.end, cue.text);
    }
    assert_eq!(f.app.root_project(), &expected);
    let applied_undo = f.app.doc.editor.undo_id();
    assert_ne!(applied_undo, undo);
    assert!(!apply(&mut f.app, &f.ctx));
    f.app.execute(&f.ctx, Action::Undo);
    assert_eq!(f.app.root_project(), &before);
    assert_eq!(f.app.doc.editor.undo_id(), undo);
    assert_eq!(f.app.doc.editor.redo_id(), applied_undo);
    f.app.execute(&f.ctx, Action::Redo);
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.doc.editor.undo_id(), applied_undo);
    assert_eq!(f.app.settings, settings);
    assert_eq!(f.app.doc.path, path);
    assert_eq!(fs::read(&source).unwrap(), original_bytes);
    assert_eq!(hash(&original), FAILURE_SOURCE_SHA256);
    f.protected();
    // worker=None proves worker Join/retirement here. The backend's explicit close
    // ordering is source-reviewed; this is not an independent OS-handle/temp-dir audit.
}
