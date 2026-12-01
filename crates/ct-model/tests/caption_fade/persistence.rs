use super::*;
use ct_model::captions::{Caption, CaptionFormat, CaptionTrack};
use ct_model::{Clip, ClipSource, Group, Project, ProjectError, Timeline};

fn project() -> Project {
    let mut project = Project::default();
    project
        .timeline
        .captions
        .add(Time::ZERO, Time::from_seconds(1.0), "Caption".into());
    project
}

fn faded(fade: CaptionFade) -> Project {
    let mut project = project();
    project.timeline.captions.cues[0].fade = Some(fade);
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
                Time::from_seconds(1.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(1.0)),
            ),
        )
        .unwrap();
    project
}

#[test]
fn old_project_and_styled_caption_bytes_are_unchanged_without_fade() {
    let golden = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/testdata/untouched_project.json"
    ))
    .replace("\r\n", "\n");
    let loaded = Project::from_json(&golden, None).unwrap();
    assert!(!loaded.uses_caption_fades());
    assert_eq!(loaded.to_json(None).unwrap(), golden);
    let json = r#"{"id":7,"start":0,"end":705600000,"text":"Old","style":{"text":{"text":"","font":"Sans Serif","size":48.0,"bold":false,"italic":false,"color":[250,240,230,255],"align":"Center","valign":"Middle","outline":null,"padding":12.0,"line_height":1.2},"background":null,"margin":32.0},"identifier":"7","settings":"align:start"}"#;
    let cue: Caption = serde_json::from_str(json).unwrap();
    assert!(cue.fade.is_none());
    assert_eq!(serde_json::to_string(&cue).unwrap(), json);
    let plain = project();
    assert_eq!(plain.required_version(), 3);
    assert!(!plain.to_json(None).unwrap().contains("\"fade\""));
}

#[test]
fn only_used_fades_require_thirteen_and_removal_restores_prior_bytes() {
    let mut plain = project();
    let original = plain.to_json(None).unwrap();
    plain.timeline.captions.cues[0].fade = Some(CaptionFade::preset(Time::from_seconds(1.0)));
    assert!(plain.uses_caption_fades() && plain.timeline.uses_caption_fades());
    assert_eq!(plain.required_version(), 13);
    let json = plain.to_json(None).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&json).unwrap()["version"],
        13
    );
    assert_eq!(Project::from_json(&json, None).unwrap(), plain);
    plain.timeline.captions.cues[0].fade = None;
    assert!(!plain.uses_caption_fades());
    assert_eq!(plain.required_version(), 3);
    assert_eq!(plain.to_json(None).unwrap(), original);
}

#[test]
fn hidden_nested_constant_fade_still_requires_thirteen() {
    let fade = CaptionFade {
        opacity: Animatable::constant(0.75),
    };
    let mut project = wrap(wrap(faded(fade)));
    project.timeline.tracks[0].hidden = true;
    project.timeline.tracks[0].muted = true;
    assert!(project.uses_caption_fades());
    assert_eq!(project.required_version(), 13);
    assert_eq!(
        Project::from_json(&project.to_json(None).unwrap(), None).unwrap(),
        project
    );
}

#[test]
fn invalid_fades_are_rejected_recursively_on_load_and_save() {
    for (index, fade) in invalid_curves().into_iter().enumerate() {
        for nested in [false, true] {
            let project = if nested {
                wrap(wrap(faded(fade.clone())))
            } else {
                faded(fade.clone())
            };
            assert!(
                project.timeline.validate().is_err(),
                "load validation accepted curve {index}, nested={nested}"
            );
            assert!(
                matches!(project.to_json(None), Err(ProjectError::Invalid(_))),
                "save accepted curve {index}, nested={nested}"
            );
            if fade.opacity.value.is_finite()
                && fade
                    .opacity
                    .keyframes
                    .iter()
                    .all(|key| key.value.is_finite())
            {
                let mut value = serde_json::to_value(&project).unwrap();
                value["version"] = 13.into();
                assert!(matches!(
                    Project::from_json(&value.to_string(), None),
                    Err(ProjectError::Invalid(_))
                ));
            }
        }
    }
}

#[test]
fn adding_only_fade_keeps_exact_original_srt_and_vtt_documents() {
    for (format, original) in [
        (
            CaptionFormat::Srt,
            "\u{feff}7\r\n00:00:01,250 --> 00:00:03,400\r\nHello <i>world</i>\r\n\r\n00:00:04.000 --> 00:00:05.010 position:20%\r\nSecond\r\n",
        ),
        (
            CaptionFormat::WebVtt,
            "\u{feff}WEBVTT Example\r\nLanguage: de\r\n\r\nSTYLE\r\n::cue { color: lime; }\r\n\r\nNOTE original\r\ncomment\r\n\r\nintro\r\n00:01.000 --> 00:02.500 align:start line:90%\r\n<v Anna>Hallo &amp; привет\r\n",
        ),
    ] {
        let mut track = CaptionTrack::parse(original, format).unwrap();
        let first = track.cues[0].clone();
        track.cues[0].fade = Some(CaptionFade::preset(first.end - first.start));
        track.cues[0].style.text.bold = true;
        track.validate().unwrap();
        assert_eq!(track.export(format), original);
        assert_eq!(track.cues[0].start, first.start);
        assert_eq!(track.cues[0].end, first.end);
        assert_eq!(track.cues[0].text, first.text);
        let roundtrip: CaptionTrack =
            serde_json::from_str(&serde_json::to_string(&track).unwrap()).unwrap();
        assert_eq!(roundtrip.export(format), original);
        assert_eq!(roundtrip.cues[0].fade, track.cues[0].fade);
    }
}

#[test]
fn absolute_fade_key_overflow_is_rejected_but_negative_absolute_keys_are_valid() {
    for nested in [false, true] {
        let fade = CaptionFade {
            opacity: Animatable {
                value: 1.0,
                keyframes: vec![key(20, 0.5, Easing::Linear)],
            },
        };
        let mut source = faded(fade);
        source.timeline.captions.cues[0].start = Time(i64::MAX - 10);
        source.timeline.captions.cues[0].end = Time(i64::MAX);
        let source = if nested { wrap(source) } else { source };
        assert!(source.timeline.validate().is_err());
        assert!(matches!(
            source.to_json(None),
            Err(ProjectError::Invalid(_))
        ));
        let mut value = serde_json::to_value(&source).unwrap();
        value["version"] = 13.into();
        assert!(matches!(
            Project::from_json(&value.to_string(), None),
            Err(ProjectError::Invalid(_))
        ));
    }
    let negative = faded(CaptionFade {
        opacity: Animatable {
            value: 1.0,
            keyframes: vec![key(-10, 0.25, Easing::Linear), key(20, 1.0, Easing::Linear)],
        },
    });
    negative.timeline.validate().unwrap();
    assert_eq!(
        Project::from_json(&negative.to_json(None).unwrap(), None).unwrap(),
        negative
    );
}
