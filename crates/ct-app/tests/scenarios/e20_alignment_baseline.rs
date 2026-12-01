//! Unchanged-API E20 palette admission after actual generated Files import.
//! No alignment algorithm, native recording, model, playback device or ASR.
use super::*;
use crate::{failure_artifacts::FailureArtifacts, p4_stream_mux};
use ct_model::{ClipId, ClipSource, MediaId, Project, Time};
use egui::accesskit::Role;
use std::path::PathBuf;

const ALIGN: &str = "Align audio";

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

pub fn flow(require_align: bool) {
    let input = FailureArtifacts::new("ct-e20-palette-baseline-");
    let reference_path = input.path().join("generated-reference.wav");
    let target_path = input.path().join("generated-target.wav");
    // Nonperiodic generated samples and a literal delayed copy are only import
    // fixtures here; this test makes no matcher, lag or quality assertion.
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
    p4_stream_mux::write_wav(&reference_path, &reference);
    p4_stream_mux::write_wav(&target_path, &target);
    let original_bytes = [
        std::fs::read(&reference_path).unwrap(),
        std::fs::read(&target_path).unwrap(),
    ];
    let paths = [reference_path.clone(), target_path.clone()];
    let modified = paths
        .each_ref()
        .map(|path| std::fs::metadata(path).unwrap().modified().unwrap());

    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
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
    assert_eq!(app(&mut h).root_project().media.len(), 2);
    let reference_media = imported(&mut h, &reference_path);
    let target_media = imported(&mut h, &target_path);
    assert_ne!(reference_media, target_media);
    app(&mut h)
        .edit("Generated E20 ordinary track setup", |project| {
            while project.timeline.tracks.len() < 2 {
                project.timeline.add_track(project.timeline.tracks.len());
            }
            for track in &mut project.timeline.tracks[..2] {
                track.magnetic = false;
                track.locked = false;
                track.muted = false;
            }
            Ok(())
        })
        .unwrap();
    let reference_id = app(&mut h)
        .add_media_to_timeline(reference_media, 0, Time::from_millis(1000))
        .unwrap();
    let target_id = app(&mut h)
        .add_media_to_timeline(target_media, 1, Time::from_millis(2000))
        .unwrap();
    app(&mut h).set_selection(vec![reference_id, target_id]);
    app(&mut h).state.timeline.range = None;
    app(&mut h).state.playhead = Time::from_millis(1500);
    app(&mut h).settings.show_tools = false;
    h.run_idle();
    let ids = [reference_id, target_id];
    let media = [reference_media, target_media];
    for (index, id) in ids.into_iter().enumerate() {
        let a = app(&mut h);
        let at = a.project().timeline.find(id).unwrap();
        assert_eq!(at.track, index);
        let track = &a.project().timeline.tracks[at.track];
        assert!(!track.locked && !track.magnetic && !track.muted);
        let clip = &track.clips[at.index];
        assert_eq!(clip.start, Time::from_millis(1000 + 1000 * index as i64));
        assert_eq!(clip.duration, Time::from_millis(6000));
        assert_eq!(clip.source_in, Time::ZERO);
        assert_eq!(clip.source_len, Some(Time::from_millis(6000)));
        assert!(clip.speed.is_normal());
        assert_eq!(
            clip.source,
            ClipSource::Media {
                media: media[index],
                video_stream: None,
                audio_stream: Some(0),
            }
        );
        assert!(clip.edit_link.is_none() && clip.sync_group.is_none());
    }
    assert_eq!(app(&mut h).state.selection, ids);
    assert!(!app(&mut h).player.is_playing());
    let before = Snapshot::of(app(&mut h));
    assert!(
        before.undo.is_some(),
        "actual import/placement provides real history"
    );

    // A real existing command with the same two-clip selection distinguishes an
    // absent feature from a missing palette, lost selection or disabled fixture.
    assert_eq!(Action::Copy.label(), "Copy");
    open_search(&mut h, "Copy");
    let copy = palette_canvas_media::palette_row(&h, "Copy");
    assert!(!copy.accesskit_node().is_disabled());
    copy.click();
    h.run_idle();
    assert!(app(&mut h).state.palette.is_none());
    assert_eq!(Snapshot::of(app(&mut h)), before);
    let copied = app(&mut h).state.clipboard.clone().unwrap();
    assert_eq!(copied.clips.len(), 2);
    assert_eq!(copied.duration, Time::from_millis(7000));
    for (index, (relative_track, clip)) in copied.clips.iter().enumerate() {
        assert_eq!(*relative_track, index);
        assert_eq!(clip.id, ids[index]);
        assert_eq!(clip.start, Time::from_millis(1000 * index as i64));
        assert_eq!(clip.source.media_id(), Some(media[index]));
        assert!(clip.source.has_audio());
    }
    for (index, path) in paths.iter().enumerate() {
        assert_eq!(std::fs::read(path).unwrap(), original_bytes[index]);
        assert_eq!(
            std::fs::metadata(path).unwrap().modified().unwrap(),
            modified[index]
        );
    }

    open_search(&mut h, if require_align { ALIGN } else { "Copy" });
    assert_eq!(Snapshot::of(app(&mut h)), before);
    assert_eq!(app(&mut h).state.clipboard.as_ref(), Some(&copied));
    if require_align {
        assert!(
            h.query_by_role_and_label(Role::Button, ALIGN).is_some(),
            "E20_MISSING_ALIGN_AUDIO_COMMAND: actual palette must expose Align audio for two selected imported ready ordinary audio clips after its Copy control succeeded"
        );
        let row = palette_canvas_media::palette_row(&h, ALIGN);
        assert!(!row.accesskit_node().is_disabled());
        let matches = ct_app::ui::palette::matches(app(&mut h), ALIGN);
        assert!(
            matches
                .iter()
                .any(|entry| entry.label() == ALIGN && entry.enabled(app(&mut h)))
        );
    } else {
        let row = palette_canvas_media::palette_row(&h, "Copy");
        assert!(!row.accesskit_node().is_disabled());
    }
    // Presence/enabling only: opening an alignment flow, analysis and Apply are
    // intentionally not claimed by this unchanged-API missing-command baseline.
    h.key_press(Key::Escape);
    h.run_idle();
    assert!(app(&mut h).state.palette.is_none());
    assert_eq!(Snapshot::of(app(&mut h)), before);
    assert_eq!(app(&mut h).state.clipboard.as_ref(), Some(&copied));
    assert!(!app(&mut h).player.is_playing());
    for (index, path) in paths.iter().enumerate() {
        assert_eq!(std::fs::read(path).unwrap(), original_bytes[index]);
        assert_eq!(
            std::fs::metadata(path).unwrap().modified().unwrap(),
            modified[index]
        );
    }
    drop(h);
    input.close().unwrap();
}
