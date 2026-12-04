//! Generated-only model contract; the renderer/UI exercise these saved settings separately.
use ct_model::background::Background;
use ct_model::effects::MotionBlur;
use ct_model::{
    Annotation, Clip, ClipId, ClipSource, EditError, Editor, Group, MediaId, Project, Speed, Time,
    Timeline, VisualEffects,
};

fn s(value: i64) -> Time {
    Time::from_millis(value * 1000)
}
fn effect(ticks: i64) -> MotionBlur {
    MotionBlur {
        exposure: Time(ticks),
        include_camera: false,
        include_content: false,
    }
}
fn color(start: i64, duration: i64) -> Clip {
    Clip::new(
        s(start),
        s(duration),
        ClipSource::Color([40, 70, 90, 255]),
        Time::ZERO,
        None,
    )
}
fn selected(project: &mut Project, id: ClipId) -> &mut Clip {
    let r = project.timeline.find(id).unwrap();
    &mut project.timeline.tracks[r.track].clips[r.index]
}
fn project_with_blur() -> (Project, ClipId) {
    let mut p = Project::default();
    let mut c = color(2, 4);
    c.effects.motion_blur = Some(effect(14_112_037));
    let id = p.timeline.insert_clip(0, c).unwrap();
    (p, id)
}

#[test]
fn unused_motion_blur_keeps_old_effects_bytes_and_schema() {
    assert_eq!(
        serde_json::to_string(&VisualEffects::default()).unwrap(),
        "{}"
    );
    let p = Project::default();
    assert_eq!(p.required_version(), 1);
    let json = p.to_json(None).unwrap();
    assert!(!json.contains("motion_blur"));
    let restored = Project::from_json(&json, None).unwrap();
    assert_eq!(restored.required_version(), 1);
    assert_eq!(restored.to_json(None).unwrap(), json);
    assert_eq!(MotionBlur::default().exposure, Time::from_millis(20));
}

#[test]
fn effect_roundtrip_keeps_exact_tick_exposure_including_zero_and_maximum() {
    for exposure in [Time::ZERO, Time(14_112_037), MotionBlur::MAX_EXPOSURE] {
        let fx = VisualEffects {
            motion_blur: Some(MotionBlur {
                exposure,
                include_camera: false,
                include_content: false,
            }),
            ..Default::default()
        };
        assert!(!fx.is_empty());
        let value = serde_json::to_value(&fx).unwrap();
        assert_eq!(
            value["motion_blur"]["exposure"],
            serde_json::json!(exposure.ticks())
        );
        assert_eq!(serde_json::from_value::<VisualEffects>(value).unwrap(), fx);
    }
}

#[test]
fn saved_nested_effect_requires_version_seventeen_only_while_present() {
    let (mut p, id) = project_with_blur();
    assert_eq!(p.required_version(), 17);
    let wrapper = p.timeline.group_clips(&[id]).unwrap();
    assert_eq!(p.required_version(), 17);
    let json = p.to_json(None).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&json).unwrap()["version"],
        17
    );
    let loaded = Project::from_json(&json, None).unwrap();
    assert_eq!(
        loaded
            .timeline
            .at_path(&[wrapper])
            .unwrap()
            .clip(id)
            .unwrap()
            .effects
            .motion_blur,
        Some(effect(14_112_037))
    );
    let ClipSource::Group(group) = &mut selected(&mut p, wrapper).source else {
        panic!("group")
    };
    let r = group.timeline.find(id).unwrap();
    group.timeline.tracks[r.track].clips[r.index]
        .effects
        .motion_blur = None;
    assert_eq!(p.required_version(), 4);
    assert!(!p.to_json(None).unwrap().contains("motion_blur"));
}

#[test]
fn invalid_exposure_is_rejected_by_save_load_and_timeline_validation() {
    for exposure in [
        Time(-1),
        Time(MotionBlur::MAX_EXPOSURE.ticks() + 1),
        Time(i64::MAX),
    ] {
        let (mut p, id) = project_with_blur();
        selected(&mut p, id).effects.motion_blur = Some(MotionBlur {
            exposure,
            include_camera: false,
            include_content: false,
        });
        assert!(
            p.to_json(None).is_err(),
            "save accepts invalid exposure {exposure:?}"
        );
        assert!(p.timeline.validate().is_err());
        let incoming = serde_json::to_string(&p).unwrap();
        assert!(
            Project::from_json(&incoming, None).is_err(),
            "load accepts invalid exposure"
        );
    }
}

#[test]
fn unsupported_sources_cannot_persist_even_a_zero_exposure() {
    let sources = [
        ClipSource::Media {
            media: MediaId(0),
            video_stream: None,
            audio_stream: Some(3),
        },
        ClipSource::Media {
            media: MediaId(0),
            video_stream: None,
            audio_stream: None,
        },
        ClipSource::Annotation(Box::new(Annotation::text("not a styled picture"))),
        ClipSource::Background(Background::default()),
    ];
    for source in sources {
        let (mut p, id) = project_with_blur();
        let clip = selected(&mut p, id);
        clip.source = source.clone();
        clip.effects.motion_blur = Some(effect(0));
        assert!(!MotionBlur::supports(&source), "unsupported eligibility");
        assert!(p.to_json(None).is_err(), "unsupported save");
        assert!(p.timeline.validate().is_err(), "unsupported timeline");
        assert!(
            Project::from_json(&serde_json::to_string(&p).unwrap(), None).is_err(),
            "unsupported load"
        );
    }
}

#[test]
fn video_images_colors_and_groups_are_eligible_without_changing_streams_or_clocks() {
    for source in [
        ClipSource::Media {
            media: MediaId(4),
            video_stream: Some(9),
            audio_stream: Some(2),
        },
        ClipSource::Color([0, 0, 0, 0]),
        ClipSource::Group(Box::new(Group::new(Timeline::default()))),
    ] {
        assert!(MotionBlur::supports(&source));
        let mut p = Project::default();
        let mut c = Clip::new(s(2), s(4), source.clone(), s(3), Some(s(20)));
        c.effects.motion_blur = Some(MotionBlur::default());
        let id = p.timeline.insert_clip(0, c).unwrap();
        let json = p.to_json(None).unwrap();
        let restored = Project::from_json(&json, None).unwrap();
        let c = restored.timeline.clip(id).unwrap();
        assert_eq!(c.source, source);
        assert_eq!((c.start, c.duration, c.source_in), (s(2), s(4), s(3)));
        assert_eq!(c.effects.motion_blur, Some(MotionBlur::default()));
    }
}

#[test]
fn midpoint_samples_are_literal_own_timeline_ticks_with_symmetric_rounding() {
    assert_eq!(MotionBlur::SAMPLES, 9);
    assert_eq!(
        effect(18)
            .sample_times(Time(100), Time(0), Time(200))
            .unwrap()
            .map(Time::ticks),
        [92, 94, 96, 98, 100, 102, 104, 106, 108]
    );
    assert_eq!(
        effect(17)
            .sample_times(Time(100), Time(0), Time(200))
            .unwrap()
            .map(Time::ticks),
        [93, 95, 97, 99, 100, 101, 103, 105, 107]
    );
    let shifted = effect(18)
        .sample_times(Time(1100), Time(1000), Time(200))
        .unwrap();
    assert_eq!(
        shifted.map(Time::ticks),
        [1092, 1094, 1096, 1098, 1100, 1102, 1104, 1106, 1108]
    );
}

#[test]
fn edge_clamps_keep_all_nine_weights_and_half_open_center_membership() {
    let blur = effect(18);
    assert_eq!(
        blur.sample_times(Time(10), Time(10), Time(10))
            .unwrap()
            .map(Time::ticks),
        [10, 10, 10, 10, 10, 12, 14, 16, 18]
    );
    assert_eq!(
        blur.sample_times(Time(19), Time(10), Time(10))
            .unwrap()
            .map(Time::ticks),
        [11, 13, 15, 17, 19, 19, 19, 19, 19]
    );
    assert!(blur.sample_times(Time(9), Time(10), Time(10)).is_none());
    assert!(blur.sample_times(Time(20), Time(10), Time(10)).is_none());
}

#[test]
fn zero_exposure_and_one_tick_clip_are_identity_without_rejecting_tiny_samples() {
    assert_eq!(
        effect(0).sample_times(Time(12), Time(10), Time(10)),
        Some([Time(12); 9])
    );
    assert_eq!(
        MotionBlur::default().sample_times(Time(10), Time(10), Time(1)),
        Some([Time(10); 9])
    );
    assert_eq!(
        effect(1).sample_times(Time(50), Time(0), Time(100)),
        Some([Time(50); 9])
    );
}

#[test]
fn sampler_refuses_invalid_settings_spans_and_handles_extreme_representable_times() {
    let blur = effect(18);
    let max = i64::MAX;
    assert_eq!(
        blur.sample_times(Time(max - 1), Time(max - 100), Time(100))
            .unwrap()
            .map(Time::ticks),
        [
            max - 9,
            max - 7,
            max - 5,
            max - 3,
            max - 1,
            max - 1,
            max - 1,
            max - 1,
            max - 1
        ]
    );
    assert!(
        blur.sample_times(Time(max), Time(max - 1), Time(2))
            .is_none()
    );
    assert!(
        blur.sample_times(Time(i64::MIN), Time(0), Time(2))
            .is_none()
    );
    for (start, duration) in [(Time(-1), Time(5)), (Time(0), Time(0)), (Time(0), Time(-1))] {
        assert!(blur.sample_times(Time(0), start, duration).is_none());
    }
    for exposure in [-1, MotionBlur::MAX_EXPOSURE.ticks() + 1] {
        assert!(effect(exposure).validate().is_err());
        assert!(
            effect(exposure)
                .sample_times(Time(5), Time(0), Time(10))
                .is_none()
        );
    }
    assert!(effect(MotionBlur::MAX_EXPOSURE.ticks()).validate().is_ok());
}

#[test]
fn trim_split_copy_paste_and_library_extraction_preserve_exact_absolute_exposure() {
    let (mut p, id) = project_with_blur();
    let expected = p.timeline.clip(id).unwrap().effects.motion_blur;
    p.timeline.trim_start(id, s(3)).unwrap();
    let right = p.timeline.split(&[id], s(4)).unwrap()[0];
    assert_eq!(p.timeline.clip(id).unwrap().effects.motion_blur, expected);
    assert_eq!(
        p.timeline.clip(right).unwrap().effects.motion_blur,
        expected
    );
    let content = p.timeline.copy_clips(&[id, right]);
    let ids = p.timeline.paste(&content, s(10), 0).unwrap();
    assert_eq!(ids.len(), 2);
    for id in ids {
        assert_eq!(p.timeline.clip(id).unwrap().effects.motion_blur, expected);
    }
    let library = p.timeline.extract_composition(&[id, right]).unwrap();
    assert!(
        library
            .timeline
            .clips_recursive()
            .iter()
            .all(|c| c.effects.motion_blur == expected)
    );
    let json = p.to_json(None).unwrap();
    let restored = Project::from_json(&json, None).unwrap();
    assert_eq!(restored.timeline, p.timeline);
}

#[test]
fn intentional_speed_edit_keeps_exposure_and_one_transaction_undo() {
    let (mut p, id) = project_with_blur();
    selected(&mut p, id).source = ClipSource::Media {
        media: MediaId(0),
        video_stream: Some(7),
        audio_stream: None,
    };
    selected(&mut p, id).source_len = Some(s(20));
    let before = p.clone();
    let mut editor = Editor::new(p);
    editor
        .apply("Speed", |p| {
            p.timeline.set_speed(&[id], Speed::from_factor(2.0), None)
        })
        .unwrap();
    assert_eq!(
        editor
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .effects
            .motion_blur,
        Some(effect(14_112_037))
    );
    assert_eq!(
        editor.project().timeline.clip(id).unwrap().speed,
        Speed::from_factor(2.0)
    );
    let after = editor.project().clone();
    assert!(editor.undo());
    assert_eq!(editor.project(), &before);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &after);
}

#[test]
fn normal_group_roundtrip_preserves_effect_and_composite_effect_refusal_is_atomic() {
    let (mut p, id) = project_with_blur();
    let wrapper = p.timeline.group_clips(&[id]).unwrap();
    let ids = p.timeline.ungroup_clip(wrapper).unwrap();
    assert_eq!(ids.len(), 1);
    assert_eq!(
        p.timeline.clip(ids[0]).unwrap().effects.motion_blur,
        Some(effect(14_112_037))
    );
    let wrapper = p.timeline.group_clips(&ids).unwrap();
    selected(&mut p, wrapper).effects.motion_blur = Some(MotionBlur::default());
    let before = p.clone();
    assert!(matches!(
        p.timeline.ungroup_clip(wrapper),
        Err(EditError::UnsupportedGroup(_))
    ));
    assert_eq!(p, before);
}

#[test]
fn retimed_positive_child_blur_retains_its_owner_atomically_but_zero_is_flattenable() {
    for exposure in [Time::ZERO, Time(14_112_037)] {
        let (mut p, id) = project_with_blur();
        selected(&mut p, id).effects.motion_blur = Some(MotionBlur {
            exposure,
            include_camera: false,
            include_content: false,
        });
        let wrapper = p.timeline.group_clips(&[id]).unwrap();
        p.timeline
            .set_speed(&[wrapper], Speed::from_factor(2.0), None)
            .unwrap();
        let before = p.clone();
        let mut editor = Editor::new(p);
        let result = editor.apply("Ungroup", |p| p.timeline.ungroup_clip(wrapper));
        if exposure == Time::ZERO {
            let ids = result.unwrap();
            assert_eq!(
                editor
                    .project()
                    .timeline
                    .clip(ids[0])
                    .unwrap()
                    .effects
                    .motion_blur,
                Some(effect(0))
            );
        } else {
            assert!(
                matches!(result, Err(EditError::UnsupportedGroup(_))),
                "retimed blur silently changes exposure clock"
            );
            assert_eq!(editor.project(), &before);
            assert!(!editor.can_undo());
        }
    }
}

#[test]
fn trimming_a_blurred_child_during_ungroup_retains_its_sampling_boundary() {
    for exposure in [Time::ZERO, Time(14_112_037)] {
        let (mut p, id) = project_with_blur();
        selected(&mut p, id).effects.motion_blur = Some(MotionBlur {
            exposure,
            include_camera: false,
            include_content: false,
        });
        let wrapper = p.timeline.group_clips(&[id]).unwrap();
        p.timeline.trim_start(wrapper, s(3)).unwrap();
        let before = p.clone();
        let result = p.timeline.ungroup_clip(wrapper);
        if exposure == Time::ZERO {
            let ids = result.unwrap();
            assert_eq!(
                p.timeline.clip(ids[0]).unwrap().effects.motion_blur,
                Some(effect(0))
            );
        } else {
            assert!(
                matches!(result, Err(EditError::UnsupportedGroup(_))),
                "clipped exposure clamp silently changes"
            );
            assert_eq!(p, before);
        }
    }
}

#[test]
fn retimed_outer_ungroup_keeps_unmodified_nested_blur_owner() {
    let (mut p, id) = project_with_blur();
    let inner = p.timeline.group_clips(&[id]).unwrap();
    let outer = p.timeline.group_clips(&[inner]).unwrap();
    p.timeline
        .set_speed(&[outer], Speed::from_factor(2.0), None)
        .unwrap();
    let flattened = p.timeline.ungroup_clip(outer).unwrap();
    assert_eq!(flattened.len(), 1);
    let remaining = p.timeline.clip(flattened[0]).unwrap();
    assert_eq!(remaining.speed, Speed::from_factor(2.0));
    let ClipSource::Group(group) = &remaining.source else {
        panic!("inner owner must remain")
    };
    assert_eq!(
        group.timeline.clips_recursive()[0].effects.motion_blur,
        Some(effect(14_112_037))
    );
    p.timeline.validate().unwrap();
}

#[test]
fn detached_audio_drops_only_its_visual_exposure_and_undo_keeps_the_original() {
    let (mut p, id) = project_with_blur();
    let clip = selected(&mut p, id);
    clip.source = ClipSource::Media {
        media: MediaId(0),
        video_stream: Some(7),
        audio_stream: Some(2),
    };
    clip.source_len = Some(s(20));
    clip.audio.volume.value = 0.37;
    clip.effects.border = Some(ct_model::effects::Border::default());
    let before = p.clone();
    let mut editor = Editor::new(p);
    let audio = editor
        .apply("Detach", |p| p.timeline.detach_audio(id))
        .unwrap();
    let picture = editor.project().timeline.clip(id).unwrap();
    let sound = editor.project().timeline.clip(audio).unwrap();
    assert_eq!(picture.effects.motion_blur, Some(effect(14_112_037)));
    assert_eq!(
        sound.effects.motion_blur, None,
        "an audio-only split must not inherit visual exposure"
    );
    assert_eq!(sound.audio.volume.value, 0.37);
    assert_eq!(
        sound.effects.border,
        before.timeline.clip(id).unwrap().effects.border
    );
    assert_eq!(
        (sound.start, sound.duration, sound.source_in),
        (s(2), s(4), Time::ZERO)
    );
    editor.project().timeline.validate().unwrap();
    let json = editor.project().to_json(None).unwrap();
    let restored = Project::from_json(&json, None).unwrap();
    assert_eq!(restored.timeline, editor.project().timeline);
    assert!(editor.undo());
    assert_eq!(editor.project(), &before);
    assert!(!editor.can_undo());
}
