//! Explicit opt-in GPU/native acceptance using the frozen declared public input.
//! Never fetches models/audio or reads a user cache. Normal workspace tests skip it.
use super::*;
use ct_app::transcription_review::{self as review, Phase};
use ct_model::{Clip, ClipSource, MediaId, MediaItem, Project, Time};
use egui::accesskit::Role;
use sha2::{Digest, Sha256};

const ORIGINAL: &str = " Für die besten Aussichten auf Hongkong sollten sie die Insel verlassen und zum gegenüberliegenden Ufer von Kowloon fahren.";
const REVIEWED: &str = "Reviewed Ω\nGeprüfte Untertitel";

fn button(h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
    let label = ct_i18n::tr(key);
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    h.run_idle();
    let node = h.get_by_role_and_label(Role::Button, &label);
    assert!(
        !node.accesskit_node().is_disabled(),
        "{key} must be enabled"
    );
    node.click();
    h.step();
}

fn wait_for(h: &mut Harness<'static, Option<EditorApp>>, wanted: Phase) {
    let began = std::time::Instant::now();
    loop {
        h.step();
        let phase = app(h).transcription_review.phase();
        if phase == wanted {
            break;
        }
        assert!(
            !matches!(phase, Phase::Failed | Phase::Stale | Phase::Cancelled),
            "unexpected native phase {phase:?}"
        );
        assert!(
            began.elapsed() < std::time::Duration::from_secs(120),
            "bounded native acceptance exceeded: {phase:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    // Do not wait for all repaints while deliberately observing a live recognizer.
    if wanted != Phase::Recognizing {
        h.run_idle();
    }
}

fn preview_white(h: &mut Harness<'static, Option<EditorApp>>, at: Time) -> usize {
    app(h).state.playhead = at;
    h.run_idle();
    let canvas = app(h).state.canvas.last_view;
    assert!(canvas.width() > 500.0 && canvas.height() > 300.0);
    let image = h.render().unwrap();
    let left = canvas.left().ceil() as u32 + 8;
    let right = canvas.right().floor() as u32 - 8;
    let bottom = canvas.bottom().floor() as u32 - 8;
    // Lower visible canvas strip, below the separate setup/review window.
    (bottom - 65..bottom)
        .flat_map(|y| (left..right).map(move |x| (x, y)))
        .filter(|&(x, y)| image.get_pixel(x, y).0[..3].iter().all(|v| *v > 180))
        .count()
}

pub fn flow() {
    let stage = std::path::PathBuf::from(
        std::env::var_os("CT_P4_ACCEPTANCE_ROOT")
            .expect("explicit owned Stage1 evidence directory required"),
    );
    assert!(stage.is_absolute());
    let original =
        std::fs::read(stage.join("public-adapter-run-r2/canonical/de-10004059102127011984.wav"))
            .unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(&original)),
        "076755d0ff1954dd52192880a01f531852bdd05016f96a19e26dbf9efbb3c235"
    );
    for language in [Language::English, Language::German, Language::Russian] {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("declared-public-de.wav");
        std::fs::write(&source, &original).unwrap();
        let info = ct_media::probe(&source).unwrap();
        assert!(info.video.is_empty());
        assert_eq!(info.audio.len(), 1);
        assert_eq!(info.audio[0].index, 0);
        let duration = info.duration;
        let mut project = Project::default();
        project.media.push(MediaItem {
            id: MediaId(1),
            name: "Declared public read speech".into(),
            path: source.clone(),
            info,
            cursor: None,
            provenance: None,
        });
        let clip_start = Time::from_millis(3000);
        let id = project
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    clip_start,
                    duration,
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: None,
                        audio_stream: Some(0),
                    },
                    Time::ZERO,
                    Some(duration),
                ),
            )
            .unwrap();
        let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
        h.run_idle();
        {
            let a = app(&mut h);
            a.doc = ct_app::document::Document::new(project, None);
            a.media.reset_for(a.doc.root_project());
            a.set_selection(vec![id]);
            a.edit("Prior manual cue", |project| {
                project.timeline.captions.add(
                    Time::ZERO,
                    Time::from_millis(1000),
                    "Keep manual text".into(),
                );
                Ok(())
            })
            .unwrap();
            a.state.active_tool = ct_app::ui::tools::Tool::Captions;
            a.settings.show_tools = true;
            assert!(review::configure(
                a,
                stage.join("native-inputs/models/ggml-small-q8_0.bin"),
                stage.join("native-inputs/models/ggml-silero-v6.2.0.bin")
            ));
            review::set_language(a, review::Language::German);
        }
        run_until(&mut h, |a| {
            a.media
                .get(MediaId(1))
                .is_some_and(|entry| entry.waveform.is_some())
        });
        h.run_idle();
        let before = app(&mut h).root_project().clone();
        let history = app(&mut h).doc.editor.undo_id();
        assert!(history.is_some());
        button(&mut h, "cap-generate");
        h.run_idle();
        button(&mut h, "cap-generate-start");
        if language == Language::English {
            wait_for(&mut h, Phase::Recognizing);
            assert!(app(&mut h).transcription_review.is_busy());
            let cancel = ct_i18n::tr("cap-generate-cancel");
            h.get_by_role_and_label(Role::Button, &cancel)
                .scroll_to_me();
            h.step();
            h.get_by_role_and_label(Role::Button, &cancel).click();
            h.step();
            assert!(matches!(
                app(&mut h).transcription_review.phase(),
                Phase::Cancelling | Phase::Cancelled
            ));
            wait_for(&mut h, Phase::Cancelled);
            assert!(!app(&mut h).transcription_review.is_busy());
            assert_eq!(app(&mut h).root_project(), &before);
            assert_eq!(app(&mut h).doc.editor.undo_id(), history);
            button(&mut h, "cap-generate-start");
        }
        wait_for(&mut h, Phase::Ready);
        let field_label = ct_i18n::tr("cap-generate-edit-text");
        h.get_by_label(&field_label).scroll_to_me();
        h.run_idle();
        assert_eq!(
            h.get_by_label(&field_label).value().as_deref(),
            Some(ORIGINAL)
        );
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), history);
        screenshot(&mut h, &format!("p4-review-{}", language.code()));
        h.get_by_label(&field_label).click();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.get_by_label(&field_label).type_text(REVIEWED);
        h.run_idle();
        assert_eq!(
            h.get_by_label(&field_label).value().as_deref(),
            Some(REVIEWED)
        );
        assert_eq!(
            app(&mut h).root_project(),
            &before,
            "draft edits do not touch the model"
        );
        button(&mut h, "cap-generate-apply");
        h.run_idle();
        assert_eq!(app(&mut h).transcription_review.phase(), Phase::Applied);
        let after = app(&mut h).root_project().clone();
        assert_eq!(after.timeline.captions.cues.len(), 2);
        assert_eq!(
            after.timeline.captions.cues[0],
            before.timeline.captions.cues[0]
        );
        let cue = &after.timeline.captions.cues[1];
        assert_eq!(cue.text, REVIEWED);
        // Literal native sample endpoints, not the production mapping helper.
        assert_eq!(cue.start.ticks(), clip_start.ticks() + 3_005_856_000);
        assert_eq!(cue.end.ticks(), clip_start.ticks() + 9_843_120_000);
        let at = cue.start + Time::from_millis(500);
        assert!(
            preview_white(&mut h, at) > 20,
            "reviewed cue must actually paint on the canvas"
        );
        let frame = ct_engine::export::render_frame(&after, at, [640, 360], None).unwrap();
        let old_frame = ct_engine::export::render_frame(&before, at, [640, 360], None).unwrap();
        assert_ne!(
            frame, old_frame,
            "actual frame export must contain the applied reviewed text"
        );
        assert!(
            frame
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| pixel[..3].iter().all(|v| *v > 180))
                .count()
                > 20
        );
        assert!(app(&mut h).doc.editor.undo());
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(
            preview_white(&mut h, at),
            0,
            "one Undo removes the generated canvas text"
        );
        assert!(app(&mut h).doc.editor.redo());
        assert_eq!(app(&mut h).root_project(), &after);
        assert!(preview_white(&mut h, at) > 20);
        assert_eq!(std::fs::read(&source).unwrap(), original);
        assert!(!app(&mut h).player.is_playing());
        screenshot(&mut h, &format!("p4-applied-{}", language.code()));
    }
}
