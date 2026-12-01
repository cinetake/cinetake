//! Actual Properties stream choice after ordinary Files import.
//! Generated media only; no speech model, inference, playback or capture device.
use super::*;
use crate::{failure_artifacts::FailureArtifacts, p4_stream_mux as joint};
use ct_model::{Clip, ClipId, ClipSource, Project, Time};
use egui::accesskit::Role;

const CHOOSER: &str = "Audio stream";
const FIRST: &str = "Stream 1 · 1 ch · 16000 Hz";
const SECOND: &str = "Stream 2 · 1 ch · 16000 Hz";

fn expected_stream(project: &Project, id: ClipId, stream: usize) -> Project {
    let mut expected = project.clone();
    let at = expected.timeline.find(id).unwrap();
    let ClipSource::Media { audio_stream, .. } =
        &mut expected.timeline.tracks[at.track].clips[at.index].source
    else {
        panic!("ordinary imported Media clip must remain Media")
    };
    *audio_stream = Some(stream);
    expected
}

fn select_second(h: &mut Harness<'static, Option<EditorApp>>) {
    h.get_by_role_and_label(Role::ComboBox, CHOOSER)
        .scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, CHOOSER).click();
    h.run_steps(3);
    let option = h.get_by_role_and_label(Role::Button, SECOND);
    assert!(!option.accesskit_node().is_disabled());
    option.click();
    h.run_idle();
}

pub fn flow(require_choice: bool) {
    let input = FailureArtifacts::new("ct-audio-stream-choice-ui-");
    let a_path = input.path().join("a.wav");
    let b_path = input.path().join("b.wav");
    let mut a = vec![0_i16; 64_000];
    a[8_000..12_000].fill(-2_048);
    a[40_000..44_000].fill(2_048);
    let mut b = vec![0_i16; 64_000];
    b[16_000..20_000].fill(4_096);
    b[32_000..36_000].fill(-8_192);
    joint::write_wav(&a_path, &a);
    joint::write_wav(&b_path, &b);
    // This existing generator verifies actual global indices and 250/125/625 ms
    // stream/packet starts before any product-control assertion can run.
    let source = joint::mux(input.path(), &a_path, &b_path, "4");
    let source_bytes = std::fs::read(&source).unwrap();
    let source_modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1440.0, 1200.0));
    h.run_idle();
    app(&mut h).settings.show_tools = false;
    app(&mut h).settings.show_properties = true;
    app(&mut h).import_files(vec![source.clone()]);
    run_until(&mut h, |a| !a.root_project().media.is_empty());
    h.run_idle();
    assert_eq!(app(&mut h).root_project().media.len(), 1);
    let item = app(&mut h).root_project().media[0].clone();
    assert_eq!(item.path, source);
    assert_eq!(
        item.info.video.iter().map(|s| s.index).collect::<Vec<_>>(),
        [0]
    );
    assert_eq!(
        item.info.audio.iter().map(|s| s.index).collect::<Vec<_>>(),
        [1, 2]
    );
    assert!(
        item.info
            .audio
            .iter()
            .all(|s| s.channels == 1 && s.sample_rate == 16_000)
    );
    assert_eq!(
        app(&mut h).media.get(item.id).unwrap().status,
        ct_app::media_library::EntryStatus::Ready
    );
    let id = app(&mut h)
        .add_media_to_timeline(item.id, 0, Time::from_millis(1000))
        .unwrap();
    assert_eq!(
        app(&mut h).project().timeline.clip(id).unwrap().source,
        ClipSource::Media {
            media: item.id,
            video_stream: Some(0),
            audio_stream: Some(1),
        },
        "ordinary import keeps its existing first-global-audio default"
    );
    app(&mut h)
        .edit(
            "Generated stream-choice preservation witnesses",
            |project| {
                project.settings.canvas = [640, 360];
                let at = project.timeline.find(id).unwrap();
                let clip = &mut project.timeline.tracks[at.track].clips[at.index];
                clip.name = Some("Stream choice fixture".into());
                clip.audio.volume.value = 0.75;
                clip.transform.position.value = [7.0, -3.0];
                let cue = project.timeline.captions.add(
                    Time::from_millis(500),
                    Time::from_millis(1500),
                    "Manual Ω\nretained caption".into(),
                );
                let caption = project.timeline.captions.cue_mut(cue).unwrap();
                caption.identifier = Some("manual-cue-identity".into());
                caption.settings = "align:start position:15%".into();
                caption.fade = Some(ct_model::captions::CaptionFade::preset(Time::from_millis(
                    1000,
                )));
                project.timeline.add_track(1);
                project.timeline.insert_clip(
                    1,
                    Clip::new(
                        Time::ZERO,
                        Time::from_millis(6000),
                        ClipSource::Color([20, 40, 80, 255]),
                        Time::ZERO,
                        None,
                    ),
                )?;
                Ok(())
            },
        )
        .unwrap();
    app(&mut h).set_selection(vec![id]);
    let playhead = Time::from_millis(1700);
    let range = Some((Time::from_millis(1200), Time::from_millis(2300)));
    app(&mut h).state.playhead = playhead;
    app(&mut h).state.timeline.range = range;
    h.run_idle();
    assert_eq!(app(&mut h).state.selection, [id]);
    assert!(!app(&mut h).player.is_playing());
    assert!(!app(&mut h).is_dragging_edit());
    // Establish the actual selected clip's existing Properties content. Do not
    // scroll to the much lower Audio section and hide the planned selector.
    h.get_by_role_and_label(Role::Label, "Stream choice fixture");
    h.get_by_role_and_label(Role::Label, "Source");
    let speed = h.get_by_role_and_label(Role::Slider, "Speed");
    assert!(!speed.accesskit_node().is_disabled());
    assert!(speed.rect().center().y > 0.0 && speed.rect().center().y < 1200.0);
    let before = app(&mut h).root_project().clone();
    let before_json = before.to_json(None).unwrap();
    let before_undo = app(&mut h).doc.editor.undo_id();
    let before_revision = app(&mut h).doc.editor.revision();
    assert!(before_undo.is_some());
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    if require_choice {
        assert!(
            h.query_by_role_and_label(Role::ComboBox, CHOOSER).is_some(),
            "AUDIO_STREAM_PROPERTIES_MISSING_CHOOSER: actual imported video global0/audio1/2 needs explicit clip-bound Audio stream selection"
        );
        assert_eq!(
            h.get_by_role_and_label(Role::ComboBox, CHOOSER)
                .value()
                .as_deref(),
            Some(FIRST)
        );
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.revision(), before_revision);
        select_second(&mut h);
        let expected = expected_stream(&before, id, 2);
        assert_eq!(
            app(&mut h).root_project(),
            &expected,
            "only the chosen clip's audio_stream changes"
        );
        assert_eq!(
            app(&mut h).root_project().to_json(None).unwrap(),
            expected.to_json(None).unwrap()
        );
        assert_eq!(app(&mut h).state.selection, [id]);
        assert_eq!(app(&mut h).state.playhead, playhead);
        assert_eq!(app(&mut h).state.timeline.range, range);
        assert_eq!(
            h.get_by_role_and_label(Role::ComboBox, CHOOSER)
                .value()
                .as_deref(),
            Some(SECOND)
        );
        let changed_undo = app(&mut h).doc.editor.undo_id();
        assert_ne!(changed_undo, before_undo);
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(
            app(&mut h).root_project(),
            &before,
            "one stream choice is one Undo"
        );
        assert_eq!(
            app(&mut h).root_project().to_json(None).unwrap(),
            before_json
        );
        assert_eq!(app(&mut h).doc.editor.undo_id(), before_undo);
        app(&mut h).state.run(Action::Redo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &expected);
        assert_eq!(app(&mut h).doc.editor.undo_id(), changed_undo);
        let unchanged_revision = app(&mut h).doc.editor.revision();
        let unchanged_redo = app(&mut h).doc.editor.redo_id();
        select_second(&mut h);
        assert_eq!(app(&mut h).root_project(), &expected);
        assert_eq!(app(&mut h).doc.editor.undo_id(), changed_undo);
        assert_eq!(app(&mut h).doc.editor.redo_id(), unchanged_redo);
        assert_eq!(
            app(&mut h).doc.editor.revision(),
            unchanged_revision,
            "reselecting the current stream is not an edit"
        );
        assert_eq!(app(&mut h).state.selection, [id]);
        assert_eq!(app(&mut h).state.playhead, playhead);
        assert_eq!(app(&mut h).state.timeline.range, range);
        h.remove_cursor();
        h.run_idle();
        screenshot(&mut h, "phase13-audio-stream-choice-properties-en");
    } else {
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), before_undo);
        assert_eq!(app(&mut h).doc.editor.revision(), before_revision);
    }
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        source_modified
    );
    assert!(!app(&mut h).player.is_playing());
    drop(h);
    input.close().unwrap();
}
