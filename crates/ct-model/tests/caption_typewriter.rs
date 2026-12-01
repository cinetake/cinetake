use ct_model::captions::{Caption, CaptionFade, CaptionFormat, CaptionTrack};
use ct_model::{
    Animatable, CaptionTypewriter, Clip, ClipSource, Easing, Group, Keyframe, Project,
    ProjectError, Time, Timeline,
};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn project() -> Project {
    let mut project = Project::default();
    project
        .timeline
        .captions
        .add(Time::ZERO, ms(1000), "Full text".into());
    project
}

fn wrap(mut project: Project) -> Project {
    let child = std::mem::replace(&mut project.timeline, Timeline::with_tracks(1));
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    project
}

#[test]
fn preset_reaches_one_at_four_hundred_ms_or_half_duration_and_handles_tiny_ticks() {
    for (duration, edge) in [
        (ms(2000), ms(400)),
        (ms(200), ms(100)),
        (Time(2), Time(1)),
        (Time(7), Time(3)),
    ] {
        let effect = CaptionTypewriter::preset(duration);
        effect.validate().unwrap();
        assert_eq!(effect.progress_at(Time::ZERO), 0.0);
        assert_eq!(effect.progress_at(edge), 1.0);
        assert_eq!(effect.progress_at(duration), 1.0);
        assert_eq!(
            effect
                .reveal
                .opacity
                .keyframes
                .iter()
                .map(|key| (key.time, key.value, key.easing))
                .collect::<Vec<_>>(),
            [
                (Time::ZERO, 0.0, Easing::Linear),
                (edge, 1.0, Easing::Linear)
            ]
        );
    }
    assert_eq!(
        CaptionTypewriter::preset(ms(2000)).progress_at(ms(100)),
        0.25
    );
    for ticks in [i64::MIN, -1, 0, 1] {
        let effect = CaptionTypewriter::preset(Time(ticks));
        effect.validate().unwrap();
        assert!(effect.reveal.opacity.keyframes.is_empty());
        assert_eq!(effect.progress_at(Time::ZERO), 1.0);
    }
}

#[test]
fn old_bytes_are_exact_and_used_only_thirty_one_is_required_on_write_and_load() {
    let golden = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/testdata/untouched_project.json"
    ))
    .replace("\r\n", "\n");
    let old = Project::from_json(&golden, None).unwrap();
    assert!(!old.uses_caption_typewriters());
    assert_eq!(old.to_json(None).unwrap(), golden);
    let old_cue = r#"{"id":7,"start":0,"end":705600000,"text":"Old"}"#;
    let cue: Caption = serde_json::from_str(old_cue).unwrap();
    assert!(cue.typewriter.is_none());
    assert_eq!(serde_json::to_string(&cue).unwrap(), old_cue);
    let mut plain = project();
    let original = plain.to_json(None).unwrap();
    assert_eq!(plain.required_version(), 3);
    plain.timeline.captions.cues[0].typewriter = Some(CaptionTypewriter::preset(ms(1000)));
    assert!(plain.uses_caption_typewriters());
    assert!(!plain.uses_caption_fades());
    assert_eq!(plain.required_version(), 31);
    let json = plain.to_json(None).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&json).unwrap()["version"],
        31
    );
    assert_eq!(Project::from_json(&json, None).unwrap(), plain);
    for nested in [false, true] {
        let source = if nested {
            wrap(wrap(plain.clone()))
        } else {
            plain.clone()
        };
        for version in [1, 3, 13, 30] {
            let mut value = serde_json::to_value(&source).unwrap();
            value["version"] = version.into();
            assert!(matches!(
                Project::from_json(&value.to_string(), None),
                Err(ProjectError::Invalid(_))
            ));
        }
    }
    let mut hidden = wrap(wrap(plain.clone()));
    hidden.timeline.tracks[0].hidden = true;
    hidden.timeline.tracks[0].muted = true;
    assert_eq!(hidden.required_version(), 31);
    assert_eq!(
        Project::from_json(&hidden.to_json(None).unwrap(), None).unwrap(),
        hidden
    );
    plain.timeline.captions.cues[0].typewriter = None;
    assert_eq!(plain.required_version(), 3);
    assert_eq!(plain.to_json(None).unwrap(), original);
}

#[test]
fn invalid_reveal_values_keys_and_absolute_overflow_refuse_recursively() {
    let key = |time, value, easing| Keyframe {
        time: Time(time),
        value,
        easing,
    };
    let curves = [
        Animatable::constant(f32::NAN),
        Animatable::constant(-0.1),
        Animatable::constant(1.1),
        Animatable {
            value: 1.0,
            keyframes: vec![key(0, 0.0, Easing::Linear), key(0, 1.0, Easing::Linear)],
        },
        Animatable {
            value: 1.0,
            keyframes: vec![key(2, 0.0, Easing::Linear), key(1, 1.0, Easing::Linear)],
        },
        Animatable {
            value: 1.0,
            keyframes: vec![key(0, 0.0, Easing::EaseInOut)],
        },
    ];
    for opacity in curves {
        let effect = CaptionTypewriter {
            reveal: CaptionFade { opacity },
        };
        assert!(effect.validate().is_err());
        for nested in [false, true] {
            let mut source = project();
            source.timeline.captions.cues[0].typewriter = Some(effect.clone());
            let source = if nested { wrap(source) } else { source };
            assert!(source.timeline.validate().is_err());
            assert!(matches!(
                source.to_json(None),
                Err(ProjectError::Invalid(_))
            ));
            if effect.reveal.opacity.value.is_finite() {
                let mut value = serde_json::to_value(&source).unwrap();
                value["version"] = 31.into();
                assert!(matches!(
                    Project::from_json(&value.to_string(), None),
                    Err(ProjectError::Invalid(_))
                ));
            }
        }
    }
    for nested in [false, true] {
        let mut source = project();
        let cue = &mut source.timeline.captions.cues[0];
        cue.start = Time(i64::MAX - 10);
        cue.end = Time(i64::MAX);
        cue.typewriter = Some(CaptionTypewriter {
            reveal: CaptionFade {
                opacity: Animatable {
                    value: 1.0,
                    keyframes: vec![key(20, 0.5, Easing::Linear)],
                },
            },
        });
        let source = if nested { wrap(source) } else { source };
        assert!(source.timeline.validate().is_err());
        assert!(matches!(
            source.to_json(None),
            Err(ProjectError::Invalid(_))
        ));
        let mut value = serde_json::to_value(&source).unwrap();
        value["version"] = 31.into();
        assert!(matches!(
            Project::from_json(&value.to_string(), None),
            Err(ProjectError::Invalid(_))
        ));
    }
    let mut valid = project();
    valid.timeline.captions.cues[0].typewriter = Some(CaptionTypewriter {
        reveal: CaptionFade {
            opacity: Animatable {
                value: 1.0,
                keyframes: vec![
                    key(-10, 0.25, Easing::Hold),
                    key(10, 0.75, Easing::Linear),
                    key(20, 1.0, Easing::Linear),
                ],
            },
        },
    });
    let effect = valid.timeline.captions.cues[0].typewriter.as_ref().unwrap();
    assert_eq!(effect.progress_at(Time(9)), 0.25);
    assert_eq!(effect.progress_at(Time(10)), 0.75);
    assert_eq!(effect.progress_at(Time(15)), 0.875);
    assert_eq!(
        Project::from_json(&valid.to_json(None).unwrap(), None).unwrap(),
        valid
    );
}

#[test]
fn visual_reveal_keeps_exact_original_srt_and_vtt_and_complete_annotation_text() {
    for (format, original) in [
        (
            CaptionFormat::Srt,
            "\u{feff}7\r\n00:00:01,250 --> 00:00:03,400\r\nHello <i>world</i>\r\n\r\n",
        ),
        (
            CaptionFormat::WebVtt,
            "\u{feff}WEBVTT Example\r\nLanguage: de\r\n\r\nSTYLE\r\n::cue { color: lime; }\r\n\r\nintro\r\n00:01.000 --> 00:02.500 align:start line:90%\r\n<v Anna>Hallo &amp; привет\r\n",
        ),
    ] {
        let mut track = CaptionTrack::parse(original, format).unwrap();
        let before = track.cues[0].clone();
        track.cues[0].typewriter = Some(CaptionTypewriter::preset(before.end - before.start));
        track.validate().unwrap();
        assert_eq!(track.export(format), original);
        assert_eq!(
            (track.cues[0].start, track.cues[0].end, &track.cues[0].text),
            (before.start, before.end, &before.text)
        );
        assert_eq!(
            track.cues[0].annotation([640, 360]),
            before.annotation([640, 360])
        );
        let roundtrip: CaptionTrack =
            serde_json::from_str(&serde_json::to_string(&track).unwrap()).unwrap();
        assert_eq!(roundtrip.export(format), original);
        assert_eq!(roundtrip.cues[0].typewriter, track.cues[0].typewriter);
    }
}
