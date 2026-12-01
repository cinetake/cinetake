//! Library and package paths preserve editable visualizers, not runtime analysis.

use std::sync::atomic::AtomicBool;

use ct_app::asset_library::{AssetKind, AssetLibrary, selection};
use ct_model::{Annotation, Clip, ClipSource, Project, Time};

fn fixture(mut annotation: Annotation) -> Project {
    annotation.size = [180.0, 320.0];
    annotation.style.fill = Some([30, 160, 220, 190]);
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
}

#[test]
fn library_templates_and_compositions_reopen_as_independent_editable_visualizers() {
    for (annotation, version) in [
        (Annotation::audio_level_bars(), 11),
        (Annotation::audio_waveform(), 12),
        (Annotation::audio_spectrum(), 14),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let library = AssetLibrary::new(directory.path().join("library"));
        let project = fixture(annotation);
        let id = project.timeline.tracks[0].clips[0].id;
        for kind in [AssetKind::Template, AssetKind::Composition] {
            let captured = selection::capture(&project, &[id], kind).unwrap();
            let entry = library
                .save(&format!("Stereo bars {kind:?}"), kind, &captured)
                .unwrap();
            let loaded = library.load(&entry.id).unwrap();
            assert_eq!(loaded.required_version(), version);
            assert_eq!(loaded.uses_audio_waveform(), version == 12);
            assert_eq!(loaded.uses_audio_spectrum(), version == 14);
            assert_eq!(loaded.timeline, captured.timeline);
            let mut destination = Project::default();
            let first =
                selection::insert(&mut destination, &loaded, "First", 0, Time::ZERO).unwrap();
            let second = selection::insert(
                &mut destination,
                &loaded,
                "Second",
                0,
                Time::from_seconds(3.0),
            )
            .unwrap();
            let first_at = destination.timeline.find(first).unwrap();
            let ClipSource::Group(first_group) =
                &mut destination.timeline.tracks[first_at.track].clips[first_at.index].source
            else {
                panic!("library insertion must retain its group");
            };
            let ClipSource::Annotation(first_bar) =
                &mut first_group.timeline.tracks[0].clips[0].source
            else {
                panic!("group must contain an editable annotation");
            };
            first_bar.style.fill = Some([255, 80, 40, 255]);
            let ClipSource::Group(second_group) =
                &destination.timeline.clip(second).unwrap().source
            else {
                panic!("second instance must retain its own group");
            };
            assert_eq!(
                second_group.timeline.tracks[0].clips[0].source,
                captured.timeline.tracks[0].clips[0].source
            );
            assert_eq!(destination.required_version(), version);
            destination.timeline.validate().unwrap();
        }
    }
}

#[test]
fn packaged_visualizers_round_trip_the_model_without_runtime_payload() {
    for (annotation, version) in [
        (Annotation::audio_level_bars(), 11),
        (Annotation::audio_waveform(), 12),
        (Annotation::audio_spectrum(), 14),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let project = fixture(annotation);
        let archive = directory.path().join("bars.ctpack");
        let cancel = AtomicBool::new(false);
        ct_app::project_package::pack(&project, &archive, &cancel, |_| {}).unwrap();
        let extracted = ct_app::project_package::unpack(
            &archive,
            &directory.path().join("extracted"),
            &cancel,
            |_| {},
        )
        .unwrap();
        let json = std::fs::read_to_string(extracted).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["version"], version);
        assert!(!json.contains("peak") && !json.contains("cache") && !json.contains("worker"));
        let loaded = Project::from_json(&json, None).unwrap();
        assert_eq!(loaded, project);
        assert!(loaded.uses_audio_levels());
        assert_eq!(loaded.uses_audio_waveform(), version == 12);
        assert_eq!(loaded.uses_audio_spectrum(), version == 14);
    }
}
