use super::*;
use crate::{Annotation, Clip, ClipSource, Easing, MediaId, Project};

fn question(id: u64) -> Question {
    Question {
        id,
        time: Time::from_millis(1000),
        prompt: "Pick <one> & keep the exact text".into(),
        choices: vec!["First".into(), "Second".into()],
        correct: 1,
        correct_feedback: "Correct!".into(),
        incorrect_feedback: String::new(),
        kind: QuestionKind::SingleChoice,
        correct_choices: Vec::new(),
        weight: 1,
    }
}

fn hotspot(id: u64) -> Hotspot {
    Hotspot {
        id,
        label: "Return to start".into(),
        start: Time::ZERO,
        end: Time::from_millis(2000),
        target: Time::ZERO,
        rect: [0.25, 0.5, 0.75, 0.5],
    }
}

fn training() -> Training {
    Training {
        pass_percent: 80,
        questions: vec![question(1)],
        hotspots: vec![hotspot(2)],
    }
}

#[test]
fn absent_training_keeps_literal_legacy_bytes_and_nondefault_threshold_is_used() {
    let golden = include_str!("../testdata/untouched_project.json").replace("\r\n", "\n");
    let mut project = Project::from_json(&golden, None).unwrap();
    assert!(project.training.is_default());
    assert_eq!(project.required_version(), 1);
    assert_eq!(project.to_json(None).unwrap(), golden);
    project.training.pass_percent = 0;
    assert_eq!(project.required_version(), 20);
    let saved = project.to_json(None).unwrap();
    assert!(saved.contains("\"version\": 20"));
    assert_eq!(
        Project::from_json(&saved, None)
            .unwrap()
            .training
            .pass_percent,
        0
    );
    project.training = Training::default();
    assert_eq!(project.to_json(None).unwrap(), golden);
}

#[test]
fn training_precedes_used_only_sixteen_through_nineteen_and_removal_restores_bytes() {
    use crate::annotation::SpectrumBandCount;
    use crate::effects::MotionBlur;
    use crate::timed_layout::{Channels, Guard, Options, Preset, Recipe, Role, Segment, Sequence};

    for old_version in 16..=19 {
        let mut project = Project::default();
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Media {
                media: MediaId(73),
                video_stream: Some(0),
                audio_stream: None,
            },
            Time::ZERO,
            Some(Time::from_millis(10_000)),
        );
        match old_version {
            16 => {
                clip.source = ClipSource::Annotation(Box::new(Annotation::freehand(
                    vec![[0.0, 0.0], [1.0, 1.0]],
                    [100.0, 100.0],
                    [255; 4],
                    2.0,
                )));
            }
            17 => clip.effects.motion_blur = Some(MotionBlur::default()),
            18 => {
                let mut spectrum = Annotation::audio_spectrum();
                spectrum.spectrum_bands = SpectrumBandCount::Eight;
                clip.source = ClipSource::Annotation(Box::new(spectrum));
            }
            19 => {
                clip.timed_layout = Some(Recipe {
                    role: Role::Screen,
                    sequence: Sequence {
                        duration: clip.duration,
                        segments: vec![Segment {
                            start: Time::ZERO,
                            preset: Preset::PictureInPicture,
                            transition: Time::ZERO,
                            easing: Easing::Hold,
                        }],
                        options: Options::default(),
                    },
                    local_start: Time::ZERO,
                    baseline: Channels::capture(&clip),
                    expected: Channels::capture(&clip),
                    guard: Guard::capture(&clip, project.settings.canvas, [1280, 720]).unwrap(),
                });
            }
            _ => unreachable!(),
        }
        project.timeline.insert_clip(0, clip).unwrap();
        assert_eq!(project.required_version(), old_version);
        let old = project.to_json(None).unwrap();
        project.training = training();
        assert_eq!(project.required_version(), 20);
        let saved = project.to_json(None).unwrap();
        let loaded = Project::from_json(&saved, None).unwrap();
        assert_eq!(loaded.training, project.training);
        assert_eq!(loaded.timeline, project.timeline);
        assert_eq!(loaded.to_json(None).unwrap(), saved);
        project.training = Training::default();
        assert_eq!(project.required_version(), old_version);
        assert_eq!(project.to_json(None).unwrap(), old);
    }
}

#[test]
fn stale_times_and_max_ticks_roundtrip_but_export_checks_exact_endpoints() {
    let mut project = Project::default();
    project.training = training();
    project.training.questions[0].time = Time::MAX;
    project.training.hotspots[0].start = Time(i64::MAX - 1);
    project.training.hotspots[0].end = Time::MAX;
    project.training.hotspots[0].target = Time::MAX;
    project.training.validate().unwrap();
    assert!(project.training.validate_for_duration(Time::MAX).is_err());
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("training.ctproj");
    project.save(&path).unwrap();
    assert_eq!(Project::load(&path).unwrap().training, project.training);
    let original_bytes = std::fs::read(&path).unwrap();
    project.training.questions[0].correct = 2;
    assert!(project.save(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original_bytes);

    let mut value = training();
    value
        .validate_for_duration(Time::from_millis(2000))
        .unwrap();
    assert!(
        value
            .validate_for_duration(Time::from_millis(1999))
            .is_err()
    );
    value.questions[0].time = Time::from_millis(2000);
    assert!(
        value
            .validate_for_duration(Time::from_millis(2000))
            .is_err()
    );
    value.questions[0].time = Time::from_millis(1999);
    value.hotspots[0].target = Time::from_millis(2000);
    assert!(
        value
            .validate_for_duration(Time::from_millis(2000))
            .is_err()
    );
    value.hotspots[0].target = Time::from_millis(1999);
    value
        .validate_for_duration(Time::from_millis(2000))
        .unwrap();
    Training::default()
        .validate_for_duration(Time::ZERO)
        .unwrap();
    assert!(Training::default().validate_for_duration(Time(-1)).is_err());
}

#[test]
fn local_id_allocator_handles_max_and_reserves_both_kinds_without_editing() {
    assert_eq!(Training::default().next_id().unwrap(), 1);
    let mut value = training();
    assert_eq!(value.next_id().unwrap(), 3);
    value.questions[0].id = u64::MAX - 1;
    assert_eq!(value.next_id().unwrap(), u64::MAX);
    value.questions[0].id = u64::MAX;
    let before = value.clone();
    assert_eq!(value.next_id().unwrap(), 1);
    assert_eq!(value, before);
    value.hotspots.push(hotspot(1));
    assert_eq!(value.next_id().unwrap(), 3);
    value.validate().unwrap();
    value.hotspots[0].id = u64::MAX;
    assert!(value.validate().is_err(), "cross-kind collision");
    value.hotspots[0].id = 0;
    assert!(value.validate().is_err(), "zero is never a saved identity");
}

#[test]
fn decimal_edge_aligned_hotspots_roundtrip_without_changing_the_rectangle() {
    for rect in [
        [0.8, 0.0, 0.2, 0.5],
        [0.0, 0.8, 0.5, 0.2],
        [0.8, 0.8, 0.2, 0.2],
        [0.0, 0.0, 1.0, 1.0],
    ] {
        let mut project = Project::default();
        project.training = training();
        project.training.hotspots[0].rect = rect;
        project.training.validate().unwrap();
        let saved = project.to_json(None).unwrap();
        let loaded = Project::from_json(&saved, None).unwrap();
        assert_eq!(loaded.training, project.training);
        assert_eq!(loaded.training.hotspots[0].rect, rect);
        assert_eq!(loaded.to_json(None).unwrap(), saved);
    }
}

#[test]
fn hotspot_edges_still_refuse_nonempty_origins_at_one_and_real_overhang() {
    let mut value = training();
    for rect in [
        [1.0, 0.0, f64::MIN_POSITIVE, 0.5],
        [0.0, 1.0, 0.5, f64::MIN_POSITIVE],
        [0.8, 0.8, 0.200001, 0.2],
        [0.8, 0.8, 0.2, 0.200001],
        [0.0, 0.0, f64::from_bits(1.0_f64.to_bits() + 1), 0.5],
        [0.0, 0.0, 0.5, f64::from_bits(1.0_f64.to_bits() + 1)],
    ] {
        value.hotspots[0].rect = rect;
        assert!(value.validate().is_err(), "outside rectangle {rect:?}");
    }
}

#[test]
fn content_and_geometry_limits_refuse_invalid_saved_and_loaded_values() {
    let mut value = training();
    for rect in [
        [f64::NAN, 0.0, 0.5, 0.5],
        [0.0, 0.0, f64::INFINITY, 0.5],
        [-0.01, 0.0, 0.5, 0.5],
        [0.0, 0.0, 0.0, 0.5],
        [0.8, 0.0, 0.3, 0.5],
        [0.0, 0.9, 0.5, 0.2],
    ] {
        value.hotspots[0].rect = rect;
        assert!(value.validate().is_err());
    }
    value = training();
    value.hotspots[0].rect = [0.0, 0.0, 1.0, 1.0];
    value.validate().unwrap();
    let mut project = Project::default();
    project.training = value;
    let good = serde_json::to_value(&project).unwrap();
    for (field, bad) in [
        ("correct", serde_json::json!(2)),
        ("choices", serde_json::json!(["only one"])),
        ("prompt", serde_json::json!(" \t\n")),
        ("time", serde_json::json!(-1)),
        ("id", serde_json::json!(0)),
    ] {
        let mut json = good.clone();
        json["training"]["questions"][0][field] = bad;
        assert!(Project::from_json(&json.to_string(), None).is_err());
    }
    project.training.hotspots[0].end = Time::ZERO;
    assert!(project.to_json(None).is_err());
    project.training = training();
    project.training.pass_percent = 101;
    assert!(project.to_json(None).is_err());

    let mut bounds = Training {
        hotspots: (1..=128).map(hotspot).collect(),
        ..Training::default()
    };
    for item in &mut bounds.hotspots {
        item.label = "\u{e9}".repeat(4096);
    }
    bounds.validate().unwrap(); // Exactly 128 * 8192 bytes = 1 MiB.
    bounds.hotspots.push(hotspot(129));
    bounds.hotspots[128].label = "x".into();
    assert!(
        bounds.validate().is_err(),
        "one aggregate byte over the limit"
    );
    bounds.hotspots.truncate(1);
    bounds.hotspots[0].label.push('x');
    assert!(bounds.validate().is_err(), "8193 UTF-8 bytes in one field");
    bounds.hotspots = (1..=256).map(hotspot).collect();
    bounds.validate().unwrap();
    bounds.hotspots.push(hotspot(257));
    assert!(bounds.validate().is_err());
    bounds.hotspots.clear();
    bounds.questions = (1..=256).map(question).collect();
    bounds.validate().unwrap();
    bounds.questions.push(question(257));
    assert!(bounds.validate().is_err());
}
