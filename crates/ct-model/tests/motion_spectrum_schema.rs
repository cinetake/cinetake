//! Cross-feature used-only versions; requires the integrated V6/U7 model APIs.
//! These cases deliberately use separate eligible clips for the two features.
use ct_model::annotation::{AnnotationKind, SpectrumBandCount};
use ct_model::effects::MotionBlur;
use ct_model::{Annotation, Clip, ClipId, ClipSource, Editor, Group, Project, Time, Timeline};

const LEGACY_SPECTRUM: &str = r#"{"kind":"AudioSpectrum","size":[640.0,240.0],"style":{"fill":[255,255,255,255],"stroke":null,"corner_radius":0.0,"shadow":null},"text":null}"#;

fn length() -> Time {
    Time::from_millis(2000)
}

fn insert(timeline: &mut Timeline, track: usize, source: ClipSource) -> ClipId {
    let source_len = matches!(&source, ClipSource::Group(_)).then_some(length());
    timeline
        .insert_clip(
            track,
            Clip::new(Time::ZERO, length(), source, Time::ZERO, source_len),
        )
        .unwrap()
}

fn color(timeline: &mut Timeline, track: usize) -> ClipId {
    insert(timeline, track, ClipSource::Color([13, 37, 71, 255]))
}

fn annotation(timeline: &mut Timeline, track: usize, bands: SpectrumBandCount) -> ClipId {
    let mut spectrum = Annotation::audio_spectrum();
    spectrum.spectrum_bands = bands;
    insert(timeline, track, ClipSource::Annotation(Box::new(spectrum)))
}

fn clip_mut(timeline: &mut Timeline, id: ClipId) -> &mut Clip {
    let location = timeline.find(id).unwrap();
    &mut timeline.tracks[location.track].clips[location.index]
}

fn set_bands(timeline: &mut Timeline, id: ClipId, value: SpectrumBandCount) {
    let ClipSource::Annotation(annotation) = &mut clip_mut(timeline, id).source else {
        panic!("fixture spectrum");
    };
    annotation.spectrum_bands = value;
}

fn assert_schema(project: &Project, expected: u32) -> String {
    let before = project.clone();
    assert_eq!(project.required_version(), expected);
    let saved = project.to_json(None).unwrap();
    let value: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(value["version"], expected);
    let loaded = Project::from_json(&saved, None).unwrap();
    assert_eq!(loaded.required_version(), expected);
    assert_eq!(loaded.timeline, project.timeline);
    assert_eq!(loaded.settings, project.settings);
    assert_eq!(loaded.to_json(None).unwrap(), saved);
    assert_eq!(
        project, &before,
        "version selection must not mutate its input"
    );
    saved
}

fn both(bands: SpectrumBandCount) -> (Project, ClipId, ClipId) {
    let mut project = Project::default();
    let picture = color(&mut project.timeline, 0);
    clip_mut(&mut project.timeline, picture).effects.motion_blur = Some(MotionBlur {
        exposure: Time(14_112_037),
        include_camera: false,
        include_content: false,
    });
    let spectrum = annotation(&mut project.timeline, 1, bands);
    (project, picture, spectrum)
}

#[test]
fn default_thirty_two_keeps_literal_legacy_annotation_bytes_and_untouched_project() {
    let mut spectrum = Annotation::audio_spectrum();
    assert_eq!(spectrum.spectrum_bands, SpectrumBandCount::ThirtyTwo);
    assert_eq!(serde_json::to_string(&spectrum).unwrap(), LEGACY_SPECTRUM);
    let old: Annotation = serde_json::from_str(LEGACY_SPECTRUM).unwrap();
    assert_eq!(old, spectrum);
    for bands in [SpectrumBandCount::Eight, SpectrumBandCount::Sixteen] {
        spectrum.spectrum_bands = bands;
        assert!(
            serde_json::to_string(&spectrum)
                .unwrap()
                .contains("spectrum_bands")
        );
        spectrum.spectrum_bands = SpectrumBandCount::ThirtyTwo;
        assert_eq!(serde_json::to_string(&spectrum).unwrap(), LEGACY_SPECTRUM);
    }
    let golden = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/testdata/untouched_project.json"
    ))
    .replace("\r\n", "\n");
    let project = Project::from_json(&golden, None).unwrap();
    assert_eq!(assert_schema(&project, 1), golden);
}

#[test]
fn motion_only_remains_seventeen_for_zero_exact_ticks_and_maximum_then_returns_to_one() {
    let mut project = Project::default();
    let picture = color(&mut project.timeline, 0);
    let original = assert_schema(&project, 1);
    for exposure in [Time::ZERO, Time(14_112_037), MotionBlur::MAX_EXPOSURE] {
        clip_mut(&mut project.timeline, picture).effects.motion_blur = Some(MotionBlur {
            exposure,
            include_camera: false,
            include_content: false,
        });
        let saved = assert_schema(&project, 17);
        assert!(!saved.contains("spectrum_bands"));
        let loaded = Project::from_json(&saved, None).unwrap();
        assert_eq!(
            loaded.timeline.clip(picture).unwrap().effects.motion_blur,
            Some(MotionBlur {
                exposure,
                include_camera: false,
                include_content: false,
            })
        );
        clip_mut(&mut project.timeline, picture).effects.motion_blur = None;
        assert_eq!(assert_schema(&project, 1), original);
    }
}

#[test]
fn custom_bands_alone_require_eighteen_and_reset_restores_exact_fourteen_bytes() {
    let mut project = Project::default();
    let spectrum = annotation(&mut project.timeline, 0, SpectrumBandCount::ThirtyTwo);
    let old = assert_schema(&project, 14);
    assert!(!old.contains("spectrum_bands") && !old.contains("motion_blur"));
    for bands in [SpectrumBandCount::Eight, SpectrumBandCount::Sixteen] {
        set_bands(&mut project.timeline, spectrum, bands);
        let saved = assert_schema(&project, 18);
        assert!(saved.contains(&format!("\"spectrum_bands\": {}", bands.count())));
        assert!(!saved.contains("motion_blur"));
        set_bands(
            &mut project.timeline,
            spectrum,
            SpectrumBandCount::ThirtyTwo,
        );
        assert_eq!(assert_schema(&project, 14), old);
    }
}

#[test]
fn combined_features_use_eighteen_and_drop_only_the_requirement_actually_removed() {
    for bands in [SpectrumBandCount::Eight, SpectrumBandCount::Sixteen] {
        let (mut project, picture, spectrum) = both(bands);
        let combined = assert_schema(&project, 18);
        let effect = clip_mut(&mut project.timeline, picture)
            .effects
            .motion_blur
            .take();
        assert_schema(&project, 18);
        clip_mut(&mut project.timeline, picture).effects.motion_blur = effect;
        assert_eq!(assert_schema(&project, 18), combined);
        set_bands(
            &mut project.timeline,
            spectrum,
            SpectrumBandCount::ThirtyTwo,
        );
        let motion = assert_schema(&project, 17);
        assert!(!motion.contains("spectrum_bands") && motion.contains("motion_blur"));
        clip_mut(&mut project.timeline, picture).effects.motion_blur = None;
        let legacy = assert_schema(&project, 14);
        assert!(!legacy.contains("spectrum_bands") && !legacy.contains("motion_blur"));
        project.timeline.tracks[1].clips.clear();
        assert_schema(&project, 1);
    }
}

#[test]
fn hidden_nested_branches_with_reused_local_ids_keep_both_requirements() {
    for bands in [SpectrumBandCount::Eight, SpectrumBandCount::Sixteen] {
        let mut picture_child = Timeline::with_tracks(1);
        let picture = color(&mut picture_child, 0);
        clip_mut(&mut picture_child, picture).effects.motion_blur = Some(MotionBlur::default());
        let mut spectrum_child = Timeline::with_tracks(1);
        let spectrum = annotation(&mut spectrum_child, 0, bands);
        assert_eq!(
            picture, spectrum,
            "deliberate equal local IDs in separate groups"
        );
        let mut project = Project::default();
        let left = insert(
            &mut project.timeline,
            0,
            ClipSource::Group(Box::new(Group::new(picture_child))),
        );
        let right = insert(
            &mut project.timeline,
            1,
            ClipSource::Group(Box::new(Group::new(spectrum_child))),
        );
        project.timeline.tracks[0].hidden = true;
        project.timeline.tracks[1].muted = true;
        project.timeline.tracks[1].locked = true;
        let children = std::mem::replace(&mut project.timeline, Timeline::with_tracks(1));
        let outer = insert(
            &mut project.timeline,
            0,
            ClipSource::Group(Box::new(Group::new(children))),
        );
        project.timeline.tracks[0].hidden = true;
        let combined = assert_schema(&project, 18);
        assert!(combined.contains("motion_blur") && combined.contains("spectrum_bands"));
        set_bands(
            project.timeline.at_path_mut(&[outer, right]).unwrap(),
            spectrum,
            SpectrumBandCount::ThirtyTwo,
        );
        assert_schema(&project, 17);
        clip_mut(
            project.timeline.at_path_mut(&[outer, left]).unwrap(),
            picture,
        )
        .effects
        .motion_blur = None;
        assert_schema(&project, 14);
        let ClipSource::Annotation(a) = &mut clip_mut(
            project.timeline.at_path_mut(&[outer, right]).unwrap(),
            spectrum,
        )
        .source
        else {
            panic!("nested spectrum");
        };
        a.kind = AnnotationKind::AudioWaveform;
        assert_schema(&project, 12);
    }
}

#[test]
fn undo_redo_crosses_eighteen_seventeen_and_fourteen_without_reserializing_hidden_choices() {
    let (project, picture, spectrum) = both(SpectrumBandCount::Eight);
    let mut editor = Editor::new(project);
    let combined = assert_schema(editor.project(), 18);
    editor
        .apply("Reset bands", |project| {
            set_bands(
                &mut project.timeline,
                spectrum,
                SpectrumBandCount::ThirtyTwo,
            );
            Ok::<_, ()>(())
        })
        .unwrap();
    let motion = assert_schema(editor.project(), 17);
    editor
        .apply("Remove transform exposure", |project| {
            clip_mut(&mut project.timeline, picture).effects.motion_blur = None;
            Ok::<_, ()>(())
        })
        .unwrap();
    assert_schema(editor.project(), 14);
    assert!(editor.undo());
    assert_eq!(assert_schema(editor.project(), 17), motion);
    assert!(editor.undo());
    assert_eq!(assert_schema(editor.project(), 18), combined);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(assert_schema(editor.project(), 17), motion);
    assert!(editor.redo());
    assert_schema(editor.project(), 14);
}

#[test]
fn removing_newer_requirements_keeps_the_existing_freehand_sixteen_requirement() {
    let (mut project, picture, spectrum) = both(SpectrumBandCount::Sixteen);
    let drawing = Annotation::freehand(
        vec![[0.0, 0.0], [1.0, 1.0]],
        [100.0, 100.0],
        [255, 31, 47, 255],
        8.0,
    );
    let drawing = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(3000),
                length(),
                ClipSource::Annotation(Box::new(drawing)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    assert_schema(&project, 18);
    set_bands(
        &mut project.timeline,
        spectrum,
        SpectrumBandCount::ThirtyTwo,
    );
    assert_schema(&project, 17);
    clip_mut(&mut project.timeline, picture).effects.motion_blur = None;
    assert_schema(&project, 16);
    clip_mut(&mut project.timeline, drawing).source = ClipSource::Color([0, 0, 0, 0]);
    assert_schema(&project, 14);
}
