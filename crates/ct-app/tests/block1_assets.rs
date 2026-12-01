//! The new motion/feedback data survives the existing reusable-asset workflows.

use ct_app::asset_library::{AssetKind, AssetLibrary, selection};
use ct_model::cursor_effects::{ClickRings, ClickSound, ClickStyle};
use ct_model::transition::{Transition, TransitionKind};
use ct_model::{Clip, ClipSource, Easing, Project, Time};

fn fixture() -> Project {
    let mut project = Project::default();
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_seconds(3.0),
        ClipSource::Color([90, 140, 220, 255]),
        Time::ZERO,
        None,
    );
    clip.transform.crop.set_at(Time::ZERO, [0.0; 4], true);
    clip.transform
        .crop
        .set_at(Time::from_seconds(2.0), [0.2, 0.1, 0.3, 0.0], true);
    clip.transitions.start = Some(Transition {
        kind: TransitionKind::Iris,
        duration: Time::from_seconds(1.0),
        easing: Some(Easing::EaseOut),
    });
    clip.cursor.clicks = Some(ClickRings {
        style: ClickStyle::Target,
        ..Default::default()
    });
    clip.cursor.click_sound = Some(ClickSound { volume: 0.3 });
    project.timeline.insert_clip(0, clip).unwrap();
    project
}

#[test]
fn templates_and_compositions_preserve_animated_crop_transitions_and_feedback() {
    let project = fixture();
    let original = &project.timeline.tracks[0].clips[0];
    let root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("block1-assets-{}", std::process::id()));
    let library = AssetLibrary::new(root);
    for kind in [AssetKind::Template, AssetKind::Composition] {
        let captured = selection::capture(&project, &[original.id], kind).unwrap();
        let entry = library
            .save(&format!("Motion {kind:?}"), kind, &captured)
            .unwrap();
        let loaded = library.load(&entry.id).unwrap();
        assert_eq!(loaded.required_version(), 10);
        let saved = &loaded.timeline.tracks[0].clips[0];
        assert_eq!(saved.transform, original.transform);
        assert_eq!(saved.transitions, original.transitions);
        assert_eq!(saved.cursor, original.cursor);

        let mut receiving = Project::default();
        selection::insert(
            &mut receiving,
            &loaded,
            "Motion",
            0,
            Time::from_seconds(4.0),
        )
        .unwrap();
        let inserted = receiving.timeline.clips_recursive();
        let child = inserted
            .iter()
            .find(|c| matches!(c.source, ClipSource::Color(_)))
            .unwrap();
        assert_eq!(child.transform, original.transform);
        assert_eq!(child.transitions, original.transitions);
        assert_eq!(child.cursor, original.cursor);
        assert_eq!(receiving.required_version(), 10);
    }
    std::fs::remove_dir_all(library.root()).unwrap();
}

#[test]
fn effect_presets_copy_feedback_but_preserve_the_receiving_crop() {
    let source = fixture();
    let original = &source.timeline.tracks[0].clips[0];
    let effects = selection::capture(&source, &[original.id], AssetKind::Effects).unwrap();
    assert!(
        !effects.timeline.tracks[0].clips[0]
            .transform
            .crop
            .is_animated()
    );
    let mut target = fixture();
    target.timeline.tracks[0].clips[0].transform.crop.value = [0.1, 0.0, 0.0, 0.0];
    let crop = target.timeline.tracks[0].clips[0].transform.crop.clone();
    let id = target.timeline.tracks[0].clips[0].id;
    selection::apply_effects(&mut target, &effects, &[id]).unwrap();
    let changed = &target.timeline.tracks[0].clips[0];
    assert_eq!(changed.transform.crop, crop);
    assert_eq!(changed.cursor, original.cursor);
    assert_eq!(changed.transitions, original.transitions);
}
