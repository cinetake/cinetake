//! Reusable assets insert independent instances and presets retain their targets.

use ct_app::asset_library::{AssetKind, selection};
use ct_model::behavior::{Behavior, BehaviorKind, BehaviorPhase};
use ct_model::matte::{Matte, MatteMode, MatteSource};
use ct_model::{Clip, ClipId, ClipSource, Editor, MediaInfo, MediaItem, Project, Time};

fn seconds(value: f64) -> Time {
    Time::from_seconds(value)
}

fn solid(project: &mut Project, track: usize, start: f64) -> ClipId {
    project
        .timeline
        .insert_clip(
            track,
            Clip::new(
                seconds(start),
                seconds(2.0),
                ClipSource::Color([160, 30, 90, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap()
}

fn source(project: &mut Project, name: &str) -> ct_model::MediaId {
    let id = project.new_media_id();
    project.media.push(MediaItem {
        id,
        path: format!("{name}.png").into(),
        cursor: None,
        name: name.into(),
        info: MediaInfo {
            duration: seconds(2.0),
            container: "fixture".into(),
            video: vec![],
            audio: vec![],
            file_size: 0,
            is_still_image: true,
        },
        provenance: None,
    });
    id
}

#[test]
fn saved_selection_excludes_other_clips_and_copies_nested_media_references() {
    let mut project = Project::default();
    let media = source(&mut project, "mask");
    let a = solid(&mut project, 0, 3.0);
    let b = solid(&mut project, 1, 3.0);
    let excluded = solid(&mut project, 0, 8.0);
    project.timeline.tracks[1].clips[0].effects.matte = Some(Matte {
        source: MatteSource::Media(media),
        mode: MatteMode::Luma,
    });
    let group = project.timeline.group_clips(&[a, b]).unwrap();
    let asset = selection::capture(&project, &[group], AssetKind::Composition).unwrap();
    assert!(asset.timeline.clip(excluded).is_none());
    assert_eq!(asset.timeline.end(), seconds(2.0));
    assert_eq!(asset.media.len(), 1);
    assert!(
        asset
            .timeline
            .clips_recursive()
            .iter()
            .any(|clip| clip.effects.matte.is_some())
    );

    let mut target = Project::default();
    source(&mut target, "existing");
    let first = selection::insert(&mut target, &asset, "First", 0, Time::ZERO).unwrap();
    let second = selection::insert(&mut target, &asset, "Second", 0, seconds(4.0)).unwrap();
    assert_ne!(first, second);
    assert_eq!(target.media.len(), 3);
    let first_timeline = target.timeline.at_path(&[first]).unwrap();
    let first_media = first_timeline
        .clips_recursive()
        .into_iter()
        .find_map(|clip| clip.effects.matte.map(|m| m.source))
        .unwrap();
    let second_media = target
        .timeline
        .at_path(&[second])
        .unwrap()
        .clips_recursive()
        .into_iter()
        .find_map(|clip| clip.effects.matte.map(|m| m.source))
        .unwrap();
    assert_ne!(first_media, second_media);
    target
        .timeline
        .at_path_mut(&[first])
        .unwrap()
        .for_each_clip_mut(|clip| clip.name = Some("Changed instance".into()));
    assert!(
        target
            .timeline
            .at_path(&[second])
            .unwrap()
            .clips_recursive()
            .iter()
            .all(|clip| clip.name.as_deref() != Some("Changed instance"))
    );
    assert!(
        asset
            .timeline
            .clips_recursive()
            .iter()
            .all(|clip| clip.name.as_deref() != Some("Changed instance"))
    );
}

#[test]
fn insertion_is_one_undo_and_overlap_failure_changes_nothing() {
    let mut project = Project::default();
    let a = solid(&mut project, 0, 0.0);
    let asset = selection::capture(&project, &[a], AssetKind::Composition).unwrap();
    let mut editor = Editor::new(project.clone());
    editor
        .apply("Insert asset", |project| {
            selection::insert(project, &asset, "Intro", 1, Time::ZERO)
        })
        .unwrap();
    assert_eq!(editor.project().required_version(), 4);
    assert!(editor.undo());
    assert_eq!(editor.project(), &project);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    let before = editor.project().clone();
    assert!(
        editor
            .apply("Overlapping insert", |project| selection::insert(
                project,
                &asset,
                "Bad",
                0,
                Time::ZERO
            ))
            .is_err()
    );
    assert_eq!(editor.project(), &before);
}

#[test]
fn library_compositions_retain_their_canvas_when_inserted_elsewhere() {
    let mut source = Project::default();
    source.settings.canvas = [480, 480];
    let id = solid(&mut source, 0, 0.0);
    let asset = selection::capture(&source, &[id], AssetKind::Composition).unwrap();
    let mut target = Project::default();
    let id = selection::insert(&mut target, &asset, "Square", 0, Time::ZERO).unwrap();
    assert_eq!(
        target
            .timeline
            .canvas_at_path(&[id], target.settings.canvas),
        Some([480, 480])
    );
    let mut same = Project::default();
    same.settings.canvas = [480, 480];
    let id = selection::insert(&mut same, &asset, "Square", 0, Time::ZERO).unwrap();
    assert!(
        same.timeline.ungroup_clip(id).is_ok(),
        "matching canvases need no override"
    );
}

#[test]
fn effect_presets_remap_matte_media_and_preserve_target_timing_and_placement() {
    let mut project = Project::default();
    let media = source(&mut project, "mask");
    let source_id = solid(&mut project, 0, 3.0);
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.effects.matte = Some(Matte {
        source: MatteSource::Media(media),
        mode: MatteMode::AlphaInverted,
    });
    clip.audio.volume = ct_model::Animatable::constant(0.5);
    clip.transform.behaviors.push(Behavior::new(
        BehaviorKind::Fade,
        BehaviorPhase::Entry,
        clip.duration,
    ));
    let preset = selection::capture(&project, &[source_id], AssetKind::Effects).unwrap();
    let mut target = Project::default();
    source(&mut target, "preexisting");
    let target_id = solid(&mut target, 0, 7.0);
    let original = target.timeline.clip(target_id).unwrap().clone();
    selection::apply_effects(&mut target, &preset, &[target_id]).unwrap();
    let result = target.timeline.clip(target_id).unwrap();
    assert_eq!(result.source, original.source);
    assert_eq!(result.start, original.start);
    assert_eq!(result.duration, original.duration);
    assert_eq!(result.transform.position, original.transform.position);
    assert_eq!(result.audio.volume.at(Time::ZERO), 0.5);
    assert_eq!(result.transform.behaviors.len(), 1);
    assert_eq!(
        result.effects.matte.unwrap().source,
        MatteSource::Media(target.media[1].id)
    );
    assert_ne!(target.media[1].id, media);
    let before = target.clone();
    target.timeline.tracks[0].locked = true;
    let locked = target.clone();
    assert!(selection::apply_effects(&mut target, &preset, &[target_id]).is_err());
    assert_eq!(target, locked);
    target.timeline.tracks[0].locked = false;
    assert_eq!(target, before);
}

#[test]
fn video_only_preset_on_a_group_is_rejected_without_partial_changes() {
    let mut source = Project::default();
    let id = solid(&mut source, 0, 0.0);
    source.timeline.tracks[0].clips[0].effects.freeze = Some(Default::default());
    let preset = selection::capture(&source, &[id], AssetKind::Effects).unwrap();
    let mut target = Project::default();
    let id = solid(&mut target, 0, 0.0);
    let group = target.timeline.group_clips(&[id]).unwrap();
    let before = target.clone();
    assert!(selection::apply_effects(&mut target, &preset, &[group]).is_err());
    assert_eq!(target, before);
}

#[test]
fn effect_presets_carry_the_channel_mode_and_equalizer_through_the_library() {
    use ct_app::asset_library::AssetLibrary;
    use ct_model::audio::{ChannelMode, Equalizer};
    let mut project = Project::default();
    let source_id = solid(&mut project, 0, 3.0);
    let equalizer = Equalizer {
        high_pass_hz: 110.0,
        mid_db: 4.0,
        high_db: -2.0,
        ..Default::default()
    };
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.audio.channels = ChannelMode::LeftToBoth;
    clip.audio.effects.equalizer = Some(equalizer);
    let preset = selection::capture(&project, &[source_id], AssetKind::Effects).unwrap();
    assert_eq!(preset.required_version(), 46);
    let directory = tempfile::tempdir().unwrap();
    let library = AssetLibrary::new(directory.path().join("library"));
    let entry = library
        .save("Voice cleanup", AssetKind::Effects, &preset)
        .unwrap();
    let loaded = library.load(&entry.id).unwrap();
    let mut target = Project::default();
    let target_id = solid(&mut target, 0, 7.0);
    selection::apply_effects(&mut target, &loaded, &[target_id]).unwrap();
    let audio = &target.timeline.clip(target_id).unwrap().audio;
    assert_eq!(audio.channels, ChannelMode::LeftToBoth);
    assert_eq!(audio.effects.equalizer, Some(equalizer));
    assert_eq!(target.required_version(), 46);
}
