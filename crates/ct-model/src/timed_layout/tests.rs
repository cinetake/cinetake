use super::*;
use crate::annotation::SpectrumBandCount;
use crate::effects::MotionBlur;
use crate::{Annotation, Group, Project, Timeline};

fn picture() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Media {
            media: MediaId(71),
            video_stream: Some(2),
            audio_stream: Some(4),
        },
        Time::ZERO,
        Some(Time::from_millis(10_000)),
    )
}

fn recipe(clip: &Clip) -> Recipe {
    Recipe {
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
        baseline: Channels::capture(clip),
        expected: Channels::capture(clip),
        guard: Guard::capture(clip, [1920, 1080], [1280, 720]).unwrap(),
    }
}

fn project(clip: Clip) -> Project {
    let mut project = Project::default();
    project.timeline.insert_clip(0, clip).unwrap();
    project
}

#[test]
fn absent_recipe_keeps_legacy_bytes_and_version() {
    let golden = include_str!("../testdata/untouched_project.json").replace("\r\n", "\n");
    let loaded = Project::from_json(&golden, None).unwrap();
    assert_eq!(loaded.required_version(), 1);
    assert_eq!(loaded.to_json(None).unwrap(), golden);
    assert!(!golden.contains("timed_layout"));
    let clip = picture();
    assert!(clip.timed_layout.is_none());
    let stored = serde_json::to_string(&clip).unwrap();
    assert!(!stored.contains("timed_layout"));
    assert_eq!(serde_json::from_str::<Clip>(&stored).unwrap(), clip);
}

#[test]
fn recipe_roundtrips_and_detach_keeps_owned_channels() {
    let mut clip = picture();
    clip.transform.position.set_at(Time::ZERO, [0.0, 0.0], true);
    clip.transform
        .position
        .set_at(Time::from_millis(1000), [23.0, -17.0], true);
    clip.effects.corners = Some(RoundedCorners { radius: 19.0 });
    clip.timed_layout = Some(recipe(&clip));
    let mut project = project(clip);
    let saved = project.to_json(None).unwrap();
    assert_eq!(project.required_version(), 19);
    assert!(saved.contains("\"version\": 19"));
    let loaded = Project::from_json(&saved, None).unwrap();
    assert_eq!(loaded.timeline, project.timeline);
    assert_eq!(loaded.to_json(None).unwrap(), saved);
    let clip = &mut project.timeline.tracks[0].clips[0];
    let channels = Channels::capture(clip);
    clip.timed_layout = None;
    assert_eq!(Channels::capture(clip), channels);
    assert_eq!(project.required_version(), 1);
}

#[test]
fn recursive_recipe_version_precedes_existing_eighteen_seventeen_and_sixteen() {
    for old_version in [16, 17, 18] {
        let mut clip = picture();
        clip.timed_layout = Some(recipe(&clip));
        let mut inner = Timeline::with_tracks(2);
        inner.insert_clip(0, clip).unwrap();
        let mut old = Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([20, 40, 60, 255]),
            Time::ZERO,
            None,
        );
        match old_version {
            16 => {
                old.source = ClipSource::Annotation(Box::new(Annotation::freehand(
                    vec![[0.0, 0.0], [1.0, 1.0]],
                    [100.0, 100.0],
                    [255; 4],
                    2.0,
                )));
            }
            17 => old.effects.motion_blur = Some(MotionBlur::default()),
            18 => {
                let mut spectrum = Annotation::audio_spectrum();
                spectrum.spectrum_bands = SpectrumBandCount::Eight;
                old.source = ClipSource::Annotation(Box::new(spectrum));
            }
            _ => unreachable!(),
        }
        inner.insert_clip(1, old).unwrap();
        let mut project = project(Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Group(Box::new(Group::new(inner))),
            Time::ZERO,
            Some(Time::from_millis(2000)),
        ));
        assert_eq!(project.required_version(), 19);
        let saved = project.to_json(None).unwrap();
        assert_eq!(
            Project::from_json(&saved, None)
                .unwrap()
                .to_json(None)
                .unwrap(),
            saved
        );
        let ClipSource::Group(group) = &mut project.timeline.tracks[0].clips[0].source else {
            panic!("fixture Group");
        };
        group.timeline.tracks[0].clips[0].timed_layout = None;
        assert_eq!(project.required_version(), old_version);
        let saved = project.to_json(None).unwrap();
        assert_eq!(
            Project::from_json(&saved, None).unwrap().required_version(),
            old_version
        );
    }
}

#[test]
fn stale_guard_after_split_retime_or_manual_change_remains_saveable() {
    let mut clip = picture();
    clip.timed_layout = Some(recipe(&clip));
    let mut split = project(clip.clone());
    let id = split.timeline.tracks[0].clips[0].id;
    split
        .timeline
        .split(&[id], Time::from_millis(1000))
        .unwrap();
    assert_eq!(split.timeline.tracks[0].clips.len(), 2);
    for part in &split.timeline.tracks[0].clips {
        let recipe = part.timed_layout.as_ref().unwrap();
        assert!(recipe.validate().is_ok());
        assert!(!recipe.matches(part, [1920, 1080], [1280, 720]));
    }
    let saved = split.to_json(None).unwrap();
    assert_eq!(
        Project::from_json(&saved, None)
            .unwrap()
            .to_json(None)
            .unwrap(),
        saved
    );

    for mutate in [
        (|c: &mut Clip| c.duration = Time::from_millis(1000)) as fn(&mut Clip),
        |c| c.source_in = Time::from_millis(500),
        |c| c.speed = Speed::from_factor(2.0),
        |c| c.transform.position.value = [12.0, 13.0],
        |c| c.transform.crop.value = [0.1, 0.0, 0.1, 0.0],
    ] {
        let mut changed = clip.clone();
        mutate(&mut changed);
        let recipe = changed.timed_layout.as_ref().unwrap();
        assert!(recipe.validate().is_ok());
        assert!(!recipe.matches(&changed, [1920, 1080], [1280, 720]));
        let changed = project(changed);
        let saved = changed.to_json(None).unwrap();
        assert_eq!(
            Project::from_json(&saved, None)
                .unwrap()
                .to_json(None)
                .unwrap(),
            saved
        );
    }
    clip.start = Time::from_millis(1000);
    assert!(
        clip.timed_layout
            .as_ref()
            .unwrap()
            .matches(&clip, [1920, 1080], [1280, 720])
    );
}

#[test]
fn invalid_recipe_shape_is_refused_but_requested_transition_may_exceed_segment() {
    let mut clip = picture();
    let mut r = recipe(&clip);
    r.sequence.segments.push(Segment {
        start: Time::from_millis(1999),
        preset: Preset::CameraOnly,
        transition: Time::MAX,
        easing: Easing::EaseInOut,
    });
    assert!(
        r.validate().is_ok(),
        "the baker visibly caps the requested duration"
    );
    clip.timed_layout = Some(r);
    let valid = project(clip);
    let saved = valid.to_json(None).unwrap();
    let original: serde_json::Value = serde_json::from_str(&saved).unwrap();
    for (field, value) in [
        ("local_start", serde_json::json!(i64::MAX)),
        (
            "sequence",
            serde_json::json!({"duration": 1, "segments": [], "options": Options::default()}),
        ),
    ] {
        let mut invalid = original.clone();
        invalid["timeline"]["tracks"][0]["clips"][0]["timed_layout"][field] = value;
        assert!(Project::from_json(&invalid.to_string(), None).is_err());
    }
    let mut invalid = valid.clone();
    invalid.timeline.tracks[0].clips[0]
        .timed_layout
        .as_mut()
        .unwrap()
        .sequence
        .options
        .padding = f32::NAN;
    assert!(invalid.to_json(None).is_err());
    let mut invalid = valid;
    let recipe = invalid.timeline.tracks[0].clips[0]
        .timed_layout
        .as_mut()
        .unwrap();
    recipe.sequence.segments = vec![recipe.sequence.segments[0].clone(); MAX_SEGMENTS + 1];
    assert!(invalid.to_json(None).is_err());
}
