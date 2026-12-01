//! Opt-in selected-video/global-audio2 acceptance with fixed mixed stream starts.
//! Never fetches models/audio or reads a user cache. Normal workspace tests skip it.
use super::*;
use crate::failure_artifacts as retained;
use crate::p4_stream_mux as joint;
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
        let directory = retained::FailureArtifacts::new("ct-p4-long-crop-video-public-ui-");
        let speech = directory.path().join("declared-public-de.wav");
        assert_eq!(&original[36..40], b"data");
        let source_frames = (original.len() - 44) / 2;
        assert_eq!(source_frames, 287_040);
        let prefix = 1_120_000usize;
        let total = prefix + source_frames + 32_000;
        let mut padded = vec![0_i16; total];
        for (sample, bytes) in padded[prefix..prefix + source_frames]
            .iter_mut()
            .zip(original[44..].as_chunks::<2>().0)
        {
            *sample = i16::from_le_bytes(*bytes);
        }
        joint::write_wav(&speech, &padded);
        let duration = Time(source_frames as i64 * 44_100);
        let alternate = directory.path().join("alternate-silence.wav");
        joint::write_wav(&alternate, &vec![0; total]);
        let source = joint::mux(directory.path(), &alternate, &speech, "92");
        let muxed_bytes = std::fs::read(&source).unwrap();
        let info = ct_media::probe(&source).unwrap();
        assert_eq!(info.video[0].index, 0);
        assert_eq!(
            info.audio.iter().map(|s| s.index).collect::<Vec<_>>(),
            vec![1, 2]
        );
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
                    Time(duration.ticks() / 2),
                    ClipSource::Media {
                        media: MediaId(1),
                        video_stream: Some(0),
                        audio_stream: Some(2),
                    },
                    Time(prefix as i64 * 44_100 - 1),
                    Some(Time(total as i64 * 44_100)),
                ),
            )
            .unwrap();
        project.timeline.tracks[0].clips[0].speed = ct_model::Speed::from_ppm(2_000_000);
        let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
        h.run_idle();
        {
            let a = app(&mut h);
            let saved = directory.path().join("selected-global2.ctproj");
            std::fs::write(&saved, project.to_json(None).unwrap()).unwrap();
            a.doc = ct_app::document::Document::open(&saved).unwrap();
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
        let prepared = ct_engine::transcription::read_audio(
            &source,
            2,
            Time(prefix as i64 * 44_100 - 1)..Time((prefix + source_frames) as i64 * 44_100 - 1),
            &|| false,
        )
        .unwrap();
        assert_eq!(prepared.origin, Time(prefix as i64 * 44_100));
        assert_eq!(prepared.frames, source_frames as u64);
        assert_eq!(
            prepared.source_frames,
            prefix as u64..(prefix + source_frames) as u64
        );
        assert_eq!(prepared.source_timing.end, Time(total as i64 * 44_100));
        assert_eq!(prepared.source_timing.output_frames, total as u64);
        let decoded: Vec<u8> = prepared
            .pcm16
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect();
        assert_eq!(
            decoded,
            original[44..],
            "global2 speech PCM must be unchanged"
        );

        h.run_idle();
        h.get_by_label(&format!(
            "{}: Declared public read speech · {} 2",
            ct_i18n::tr("prop-source"),
            ct_i18n::tr("cap-generate-audio-stream")
        ));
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
        screenshot(
            &mut h,
            &format!("p4-long-crop-video-review-{}", language.code()),
        );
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
        assert_eq!(cue.start.ticks(), clip_start.ticks() + 1_502_928_001);
        assert_eq!(cue.end.ticks(), clip_start.ticks() + 4_921_560_001);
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
        assert_eq!(std::fs::read(&source).unwrap(), muxed_bytes);
        assert_eq!(
            &std::fs::read(&speech).unwrap()[44 + prefix * 2..44 + (prefix + source_frames) * 2],
            &original[44..]
        );
        assert!(!app(&mut h).player.is_playing());
        screenshot(
            &mut h,
            &format!("p4-long-crop-video-applied-{}", language.code()),
        );
        drop(h);
        directory.close().unwrap();
    }
}
