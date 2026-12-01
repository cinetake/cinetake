//! Actual localized E20 palette/window, analysis, audition and Apply acceptance.
//! Generated inputs and injected manual output only; no physical output/capture.
use super::*;
use crate::{failure_artifacts::FailureArtifacts, p4_stream_mux};
use ct_app::alignment_review::{self as review, Phase};
use ct_model::captions::{CaptionFade, CaptionFormat, CaptionTrack};
use ct_model::{ClipId, MediaId, Project, Time};
use egui::accesskit::Role;
use std::path::PathBuf;

#[derive(Debug, PartialEq)]
struct Snapshot {
    project: Project,
    json: String,
    document: u64,
    path: Option<PathBuf>,
    undo: Option<u64>,
    redo: Option<u64>,
    revision: u64,
    epoch: u64,
    dirty: bool,
    selection: Vec<ClipId>,
    playhead: Time,
    range: Option<(Time, Time)>,
    settings: Settings,
}

impl Snapshot {
    fn of(a: &EditorApp) -> Self {
        Self {
            project: a.root_project().clone(),
            json: a.root_project().to_json(None).unwrap(),
            document: a.doc.instance_id(),
            path: a.doc.path.clone(),
            undo: a.doc.editor.undo_id(),
            redo: a.doc.editor.redo_id(),
            revision: a.doc.editor.revision(),
            epoch: a.doc.editor.identity_epoch(),
            dirty: a.doc.is_dirty(),
            selection: a.state.selection.clone(),
            playhead: a.state.playhead,
            range: a.state.timeline.range,
            settings: a.settings.clone(),
        }
    }
}

fn open_search(h: &mut Harness<'static, Option<EditorApp>>, query: &str) {
    assert!(app(h).state.palette.is_none());
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    assert!(
        app(h).state.palette.is_some(),
        "Ctrl+K must open the real palette"
    );
    let placeholder = ct_i18n::tr("palette-placeholder");
    assert_eq!(
        h.get_all_by_role(Role::TextInput)
            .filter(|node| node.accesskit_node().label().as_deref() == Some(placeholder.as_str()))
            .count(),
        1,
        "exactly one real palette query field"
    );
    h.get_by_role_and_label(Role::TextInput, &placeholder)
        .type_text(query);
    h.run_idle();
    assert_eq!(app(h).state.palette.as_ref().unwrap().query, query);
}

fn imported(h: &mut Harness<'static, Option<EditorApp>>, path: &std::path::Path) -> MediaId {
    let a = app(h);
    let item = a
        .root_project()
        .media
        .iter()
        .find(|item| item.path == path)
        .unwrap();
    assert!(item.info.video.is_empty());
    assert_eq!(item.info.audio.len(), 1);
    assert_eq!(item.info.audio[0].index, 0);
    assert_eq!(item.info.audio[0].channels, 1);
    assert_eq!(item.info.audio[0].sample_rate, 16_000);
    assert_eq!(item.info.duration, Time::from_millis(6000));
    let entry = a.media.get(item.id).unwrap();
    assert_eq!(entry.status, ct_app::media_library::EntryStatus::Ready);
    assert_eq!(entry.path, item.path);
    assert_eq!(entry.info.as_ref(), Some(&item.info));
    assert!(
        entry.waveform.is_some(),
        "ordinary analysis must have completed"
    );
    item.id
}

fn click(h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
    let label = ct_i18n::tr(key);
    let node = h.get_by_role_and_label(Role::Button, &label);
    assert!(
        !node.accesskit_node().is_disabled(),
        "visible action must be enabled: {key}"
    );
    node.click();
}

fn role_label(a: &EditorApp, id: ClipId, key: &str) -> String {
    let at = a.project().timeline.find(id).unwrap();
    let clip = &a.project().timeline.tracks[at.track].clips[at.index];
    let media = a.project().media(clip.source.media_id().unwrap()).unwrap();
    let track = ct_i18n::tr!("timeline-track", index = (at.track + 1) as i64);
    format!(
        "{}: {} · {track} · {}",
        ct_i18n::tr(key),
        clip.name.as_deref().unwrap_or(&media.name),
        clip.start.clock()
    )
}

fn decoded_stereo(path: &std::path::Path) -> Vec<f32> {
    let mut decoder = ct_media::AudioDecoder::open_with_policy(
        path,
        Some(0),
        16_000,
        2,
        ct_media::AudioDecodePolicy::RequireContinuousTiming,
    )
    .unwrap();
    let mut samples = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        assert_eq!(
            chunk.pts,
            Time::from_samples((samples.len() / 2) as i64, 16_000)
        );
        assert!(chunk.samples.iter().all(|sample| sample.is_finite()));
        samples.extend(chunk.samples);
    }
    assert!(decoder.next_chunk().unwrap().is_none());
    assert_eq!(samples.len(), 192_000);
    samples
}

pub fn flow() {
    let input = FailureArtifacts::new("ct-e20-ui-");
    let paths = [
        input.path().join("generated-reference.wav"),
        input.path().join("generated-target.wav"),
    ];
    let mut state = 0x6d2b_79f5_u32;
    let reference: Vec<i16> = (0..96_000)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            ((state & 8191) as i16) - 4096
        })
        .collect();
    let mut target = vec![0_i16; 96_000];
    target[4800..].copy_from_slice(&reference[..91_200]);
    p4_stream_mux::write_wav(&paths[0], &reference);
    p4_stream_mux::write_wav(&paths[1], &target);
    let bytes = paths.each_ref().map(|path| std::fs::read(path).unwrap());
    let modified = paths
        .each_ref()
        .map(|path| std::fs::metadata(path).unwrap().modified().unwrap());
    // Independently decoded source stereo is the PCM oracle. This does not assert
    // a hard-coded FFmpeg mono->stereo matrix or copy the production mixer.
    let stereo = decoded_stereo(&paths[0]);
    let delayed = decoded_stereo(&paths[1]);
    assert!(delayed[..9600].iter().all(|sample| *sample == 0.0));
    assert_eq!(delayed[9600..], stereo[..182_400]);

    for language in [Language::English, Language::German, Language::Russian] {
        let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
        h.set_size(egui::vec2(1000.0, 900.0));
        h.run_idle();
        app(&mut h).import_files(paths.to_vec());
        run_until(&mut h, |a| {
            a.root_project().media.len() == 2
                && a.root_project().media.iter().all(|item| {
                    a.media.get(item.id).is_some_and(|entry| {
                        entry.status == ct_app::media_library::EntryStatus::Ready
                            && entry.waveform.is_some()
                    })
                })
        });
        h.run_idle();
        let media = [imported(&mut h, &paths[0]), imported(&mut h, &paths[1])];
        app(&mut h)
            .edit("Generated E20 UI setup", |project| {
                while project.timeline.tracks.len() < 2 {
                    project.timeline.add_track(project.timeline.tracks.len());
                }
                for track in &mut project.timeline.tracks[..2] {
                    track.magnetic = false;
                    track.locked = false;
                    track.muted = false;
                }
                project.timeline.captions = CaptionTrack::parse(
                    "1\r\n00:00:00,100 --> 00:00:00,400\r\nRetained manual text\r\n",
                    CaptionFormat::Srt,
                )
                .unwrap();
                let cue = &mut project.timeline.captions.cues[0];
                cue.identifier = Some("manual identity".into());
                cue.settings = "align:start".into();
                cue.fade = Some(CaptionFade::preset(Time::from_millis(300)));
                Ok(())
            })
            .unwrap();
        let reference_id = app(&mut h)
            .add_media_to_timeline(media[0], 0, Time::from_millis(1000))
            .unwrap();
        let target_id = app(&mut h)
            .add_media_to_timeline(media[1], 1, Time::from_millis(2000))
            .unwrap();
        app(&mut h).set_selection(vec![reference_id, target_id]);
        app(&mut h).state.timeline.range = None;
        app(&mut h).state.playhead = Time::from_millis(1500);
        app(&mut h).settings.show_tools = false;
        h.run_idle();
        let before = Snapshot::of(app(&mut h));
        let align = ct_i18n::tr("align-audio");
        open_search(&mut h, &align);
        let command = palette_canvas_media::palette_row(&h, &align);
        assert!(!command.accesskit_node().is_disabled());
        command.click();
        h.run_idle();
        assert!(app(&mut h).state.palette.is_none());
        assert!(
            !review::can_start(app(&mut h)),
            "opening does not silently assign roles"
        );
        let r = role_label(app(&mut h), reference_id, "align-audio-reference");
        let t = role_label(app(&mut h), target_id, "align-audio-target");
        h.get_by_label(&r).click();
        h.run_idle();
        h.get_by_label(&t).click();
        h.run_idle();
        assert!(
            !review::can_start(app(&mut h)),
            "roles alone do not confirm global stream bindings"
        );
        let confirm = ct_i18n::tr("align-audio-confirm-streams");
        h.get_by_label(&confirm).click();
        h.run_idle();
        assert!(review::can_start(app(&mut h)));
        assert_eq!(Snapshot::of(app(&mut h)), before);
        click(&mut h, "align-audio-analyze");
        run_until(&mut h, |a| !a.alignment_review.is_busy());
        assert_eq!(app(&mut h).alignment_review.phase(), Phase::Ready);
        assert!(review::can_apply(app(&mut h)));
        assert_eq!(Snapshot::of(app(&mut h)), before);
        let offset = format!("{}: -1.300000 s", ct_i18n::tr("align-audio-offset"));
        h.get_by_label(&offset);
        let code = match language {
            Language::English => "en",
            Language::German => "de",
            _ => "ru",
        };
        screenshot(&mut h, &format!("e20-alignment-review-{code}"));

        if language == Language::English {
            // Actual Cancel followed by actual Analyze proves window ownership
            // remains useful without committing the first draft.
            click(&mut h, "align-audio-cancel");
            run_until(&mut h, |a| !a.alignment_review.is_busy());
            assert_eq!(app(&mut h).alignment_review.phase(), Phase::Cancelled);
            assert!(!review::can_apply(app(&mut h)));
            assert_eq!(Snapshot::of(app(&mut h)), before);
            click(&mut h, "align-audio-analyze");
            run_until(&mut h, |a| !a.alignment_review.is_busy());
            assert_eq!(app(&mut h).alignment_review.phase(), Phase::Ready);

            let (output, sink, mut device) = ct_audio::manual_output(16_000);
            assert!(
                app(&mut h)
                    .alignment_review
                    .set_audition_output(output, sink)
            );
            // Review details put this row below the window's initial scroll clip.
            h.get_by_role_and_label(Role::Button, &ct_i18n::tr("align-audio-original"))
                .scroll_to_me();
            h.run_idle();
            click(&mut h, "align-audio-original");
            run_until(&mut h, |a| !a.alignment_review.is_busy());
            assert!(
                device.ready_frames() >= 4096,
                "complete rendered pair feeds the owned manual sink"
            );
            let mut original_pcm = vec![0.0; 8192];
            device.pull(&mut original_pcm);
            assert_eq!(
                original_pcm,
                stereo[..8192],
                "first4096 original frames precede the delayed target's audible onset"
            );
            assert_eq!(Snapshot::of(app(&mut h)), before);
            click(&mut h, "align-audio-aligned");
            h.step();
            // The callback discards old queued frames without consuming new audio;
            // then the sole UI feeder refills. This is not a hardware timing claim.
            device.pull(&mut []);
            h.step();
            let mut heard = Vec::new();
            while heard.len() < 182_400 {
                let frames = 4096.min((182_400 - heard.len()) / 2);
                assert!(device.ready_frames() >= frames);
                let mut block = vec![0.0; frames * 2];
                device.pull(&mut block);
                heard.extend(block);
                h.step();
            }
            let expected: Vec<f32> = stereo[..182_400]
                .iter()
                .map(|value| *value + *value)
                .collect();
            assert_eq!(
                heard, expected,
                "aligned matched5.7s is the exact sum of both source observations"
            );
            assert_eq!(device.ready_frames(), 0);
            assert_eq!(Snapshot::of(app(&mut h)), before);
            click(&mut h, "align-audio-stop");
            h.run_idle();
            let mut after_stop = [1.0; 64];
            device.pull(&mut after_stop);
            assert_eq!(after_stop, [0.0; 64]);
            assert_eq!(Snapshot::of(app(&mut h)), before);

            click(&mut h, "align-audio-apply");
            h.run_idle();
            let mut expected = before.project.clone();
            let at = expected.timeline.find(target_id).unwrap();
            expected.timeline.tracks[at.track].clips[at.index].start = Time::from_millis(700);
            assert_eq!(app(&mut h).root_project(), &expected);
            assert_eq!(app(&mut h).doc.editor.revision(), before.revision + 1);
            assert_eq!(app(&mut h).state.playhead, before.playhead);
            assert_eq!(app(&mut h).state.selection, before.selection);
            assert_eq!(app(&mut h).settings, before.settings);
            screenshot(&mut h, "e20-alignment-applied-en");
            h.get_by_role_and_label(Role::Button, "Close window")
                .click();
            h.run_idle();
            h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
            h.run_idle();
            assert_eq!(app(&mut h).root_project(), &before.project);
            assert_eq!(app(&mut h).doc.editor.undo_id(), before.undo);
            h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
            h.run_idle();
            assert_eq!(app(&mut h).root_project(), &expected);
            assert_eq!(
                app(&mut h).root_project().timeline.captions,
                before.project.timeline.captions
            );
        } else {
            h.get_by_role_and_label(Role::Button, "Close window")
                .click();
            h.run_idle();
            assert_eq!(app(&mut h).alignment_review.phase(), Phase::Cancelled);
            assert!(!review::can_apply(app(&mut h)));
            assert_eq!(Snapshot::of(app(&mut h)), before);
        }
        assert!(!app(&mut h).player.is_playing());
        for (i, path) in paths.iter().enumerate() {
            assert_eq!(std::fs::read(path).unwrap(), bytes[i]);
            assert_eq!(
                std::fs::metadata(path).unwrap().modified().unwrap(),
                modified[i]
            );
        }
        drop(h);
    }
    input.close().unwrap();
}

/// Actual English batch review: one reference, two independent targets, one edit.
#[test]
fn e20_batch_review_apply_undo_reopen_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    fn choose(h: &mut Harness<'static, Option<EditorApp>>, label: &str) {
        h.get_by_label(label).scroll_to_me();
        h.run_idle();
        // Resolve the pointer position after scrolling, not from the old tree.
        h.get_by_label(label).click();
        h.run_idle();
    }

    fn action(h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr(key))
            .scroll_to_me();
        h.run_idle();
        click(h, key);
    }

    let input = FailureArtifacts::new("ct-e20-batch-ui-");
    let paths = [
        input.path().join("generated-batch-reference.wav"),
        input.path().join("generated-batch-delayed.wav"),
        input.path().join("generated-batch-advanced.wav"),
    ];
    let mut state = 0x6d2b_79f5_u32;
    let reference: Vec<i16> = (0..96_000)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            ((state & 8191) as i16) - 4096
        })
        .collect();
    let mut delayed = vec![0_i16; 96_000];
    delayed[4800..].copy_from_slice(&reference[..91_200]);
    let mut advanced = vec![0_i16; 96_000];
    advanced[..92_800].copy_from_slice(&reference[3200..]);
    for (path, samples) in paths.iter().zip([&reference, &delayed, &advanced]) {
        p4_stream_mux::write_wav(path, samples);
    }
    let bytes = paths.each_ref().map(|path| std::fs::read(path).unwrap());
    let modified = paths
        .each_ref()
        .map(|path| std::fs::metadata(path).unwrap().modified().unwrap());
    let stereo = decoded_stereo(&paths[0]);
    let delayed = decoded_stereo(&paths[1]);
    let advanced = decoded_stereo(&paths[2]);
    assert!(delayed[..9600].iter().all(|sample| *sample == 0.0));
    assert_eq!(delayed[9600..], stereo[..182_400]);
    assert_eq!(advanced[..185_600], stereo[6400..]);
    assert!(advanced[185_600..].iter().all(|sample| *sample == 0.0));

    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1100.0, 1000.0));
    h.run_idle();
    app(&mut h).import_files(paths.to_vec());
    run_until(&mut h, |a| {
        a.root_project().media.len() == 3
            && a.root_project().media.iter().all(|item| {
                a.media.get(item.id).is_some_and(|entry| {
                    entry.status == ct_app::media_library::EntryStatus::Ready
                        && entry.waveform.is_some()
                })
            })
    });
    h.run_idle();
    let media = paths.each_ref().map(|path| imported(&mut h, path));
    app(&mut h)
        .edit("Generated E20 batch UI setup", |project| {
            while project.timeline.tracks.len() < 3 {
                project.timeline.add_track(project.timeline.tracks.len());
            }
            for track in &mut project.timeline.tracks[..3] {
                track.magnetic = false;
                track.locked = false;
                track.muted = false;
            }
            project.timeline.captions = CaptionTrack::parse(
                "1\r\n00:00:09,100 --> 00:00:09,400\r\nRetained batch manual text\r\n",
                CaptionFormat::Srt,
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
    let reference_id = app(&mut h)
        .add_media_to_timeline(media[0], 0, Time::from_millis(1000))
        .unwrap();
    let delayed_id = app(&mut h)
        .add_media_to_timeline(media[1], 1, Time::from_millis(2000))
        .unwrap();
    let advanced_id = app(&mut h)
        .add_media_to_timeline(media[2], 2, Time::ZERO)
        .unwrap();
    app(&mut h).set_selection(vec![reference_id, delayed_id, advanced_id]);
    app(&mut h).state.timeline.range = None;
    app(&mut h).state.playhead = Time::from_millis(1500);
    app(&mut h).settings.show_tools = false;
    h.run_idle();
    let before = Snapshot::of(app(&mut h));

    let align = ct_i18n::tr("align-audio");
    open_search(&mut h, &align);
    let command = palette_canvas_media::palette_row(&h, &align);
    assert!(!command.accesskit_node().is_disabled());
    command.click();
    h.run_idle();
    assert!(app(&mut h).state.palette.is_none());
    assert!(!review::can_start(app(&mut h)));
    let reference_role = role_label(app(&mut h), reference_id, "align-audio-reference");
    let delayed_role = role_label(app(&mut h), delayed_id, "align-audio-target");
    let advanced_role = role_label(app(&mut h), advanced_id, "align-audio-target");
    choose(&mut h, &reference_role);
    choose(&mut h, &delayed_role);
    choose(&mut h, &advanced_role);
    assert_eq!(
        h.get_by_label(&advanced_role).accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    choose(&mut h, &advanced_role);
    assert_eq!(
        h.get_by_label(&advanced_role).accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::False)
    );
    choose(&mut h, &advanced_role);
    assert_eq!(
        h.get_by_label(&delayed_role).accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True),
        "choosing a second target retains the first target"
    );
    assert!(!review::can_start(app(&mut h)));
    choose(&mut h, &ct_i18n::tr("align-audio-confirm-streams"));
    assert!(review::can_start(app(&mut h)));
    assert_eq!(Snapshot::of(app(&mut h)), before);
    action(&mut h, "align-audio-analyze");
    run_until(&mut h, |a| !a.alignment_review.is_busy());
    h.run_idle();
    assert_eq!(app(&mut h).alignment_review.phase(), Phase::Ready);
    assert!(review::can_apply(app(&mut h)));
    assert_eq!(Snapshot::of(app(&mut h)), before);
    for delta in ["-1.300000", "+1.200000"] {
        h.get_by_label(&format!("{}: {delta} s", ct_i18n::tr("align-audio-offset")));
    }
    screenshot(&mut h, "e20-alignment-batch-review-en");

    let window_label = ct_i18n::tr!(
        "align-audio-audition-target",
        index = 2,
        name = advanced_role.split_once(": ").unwrap().1.to_owned()
    );
    choose(&mut h, &window_label);
    assert_eq!(
        h.get_by_label(&window_label).accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    let (output, sink, mut device) = ct_audio::manual_output(16_000);
    assert!(
        app(&mut h)
            .alignment_review
            .set_audition_output(output, sink)
    );
    action(&mut h, "align-audio-aligned");
    run_until(&mut h, |a| !a.alignment_review.is_busy());
    assert_eq!(
        app(&mut h).alignment_review.audition_window(),
        Some(Time::from_millis(1200)..Time::from_millis(7000))
    );
    assert!(device.ready_frames() >= 4096);
    let mut heard = vec![0.0; 8192];
    device.pull(&mut heard);
    let expected_mix: Vec<_> = stereo[6400..14_592]
        .iter()
        .map(|sample| sample + sample + sample)
        .collect();
    assert_eq!(
        heard, expected_mix,
        "both targets align in the second window"
    );
    click(&mut h, "align-audio-stop");
    h.run_idle();
    assert_eq!(Snapshot::of(app(&mut h)), before);

    action(&mut h, "align-audio-apply");
    h.run_idle();
    assert_eq!(app(&mut h).alignment_review.phase(), Phase::Applied);
    let mut expected = before.project.clone();
    for (id, start) in [(delayed_id, 700), (advanced_id, 1200)] {
        let at = expected.timeline.find(id).unwrap();
        expected.timeline.tracks[at.track].clips[at.index].start = Time::from_millis(start);
    }
    assert_eq!(app(&mut h).root_project(), &expected);
    assert_eq!(app(&mut h).doc.editor.revision(), before.revision + 1);
    assert_eq!(app(&mut h).state.selection, before.selection);
    assert_eq!(app(&mut h).state.playhead, before.playhead);
    assert_eq!(app(&mut h).settings, before.settings);
    let applied_undo = app(&mut h).doc.editor.undo_id();
    assert_ne!(applied_undo, before.undo);
    h.get_by_role_and_label(Role::Button, "Close window")
        .click();
    h.run_idle();
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before.project);
    assert_eq!(app(&mut h).doc.editor.undo_id(), before.undo);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &expected);
    assert_eq!(app(&mut h).doc.editor.undo_id(), applied_undo);
    let saved = input.path().join("generated-batch-alignment.ctproj");
    assert!(app(&mut h).save_to(&saved));
    let reopened = ct_app::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert!(!reopened.is_dirty());
    assert!(!app(&mut h).player.is_playing());
    drop(reopened);
    drop(h);
    for (index, path) in paths.iter().enumerate() {
        assert_eq!(std::fs::read(path).unwrap(), bytes[index]);
        assert_eq!(
            std::fs::metadata(path).unwrap().modified().unwrap(),
            modified[index]
        );
    }
    input.close().unwrap();
}
