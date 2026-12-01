//! Format 48: radial and line spectrum styles are written only when used, and older
//! files load and save unchanged.

use super::*;
use crate::annotation::{AnnotationKind, SpectrumBandCount, SpectrumInnerRadius, SpectrumStyle};
use crate::{Annotation, Clip, ClipSource, Group, Time, Timeline};
use serde_json::json;

fn spectrum(style: SpectrumStyle) -> Annotation {
    let mut annotation = Annotation::audio_spectrum();
    annotation.style.fill = Some([255, 80, 40, 255]);
    annotation.spectrum_style = style;
    annotation
}

fn project(annotation: Annotation) -> Project {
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

fn styles() -> Vec<SpectrumStyle> {
    let mut styles = vec![
        SpectrumStyle::Line { fill: false },
        SpectrumStyle::Line { fill: true },
    ];
    styles.extend(
        SpectrumInnerRadius::ALL.map(|inner_radius| SpectrumStyle::Radial { inner_radius }),
    );
    styles
}

#[test]
fn bars_keep_the_old_bytes_and_version_while_new_styles_need_48() {
    let plain = project(spectrum(SpectrumStyle::Bars));
    assert_eq!(plain.required_version(), 14);
    let json = plain.to_json(None).unwrap();
    assert!(json.contains("\"version\": 14,"), "{json}");
    assert!(!json.contains("spectrum_style"), "{json}");

    for style in styles() {
        let project = project(spectrum(style));
        assert_eq!(project.required_version(), 48, "{style:?}");
        let json = project.to_json(None).unwrap();
        assert!(json.contains("\"version\": 48,"), "{json}");
        assert!(json.contains("spectrum_style"), "{json}");
        let restored = Project::from_json(&json, None).unwrap();
        assert_eq!(restored.timeline, project.timeline, "{style:?}");
        assert_eq!(restored.required_version(), 48);
        // Saving the reopened project writes the same bytes.
        assert_eq!(restored.to_json(None).unwrap(), json);
    }

    // Band count (18) and a style combine; the style decides the version.
    let mut combined = spectrum(SpectrumStyle::RADIAL);
    combined.spectrum_bands = SpectrumBandCount::Eight;
    let combined = project(combined);
    assert_eq!(combined.required_version(), 48);
    let restored = Project::from_json(&combined.to_json(None).unwrap(), None).unwrap();
    assert_eq!(restored.timeline, combined.timeline);
}

#[test]
fn styles_have_a_closed_serialized_form() {
    let value = |style: SpectrumStyle| serde_json::to_value(spectrum(style)).unwrap();
    assert_eq!(
        value(SpectrumStyle::Radial {
            inner_radius: SpectrumInnerRadius::Quarter
        })["spectrum_style"],
        json!({"Radial": {"inner_radius": 25}})
    );
    assert_eq!(
        value(SpectrumStyle::Line { fill: false })["spectrum_style"],
        json!({"Line": {"fill": false}})
    );
    assert!(value(SpectrumStyle::Bars).get("spectrum_style").is_none());

    let parse = |style: serde_json::Value| {
        let mut annotation = serde_json::to_value(Annotation::audio_spectrum()).unwrap();
        annotation["spectrum_style"] = style;
        serde_json::from_value::<Annotation>(annotation)
    };
    assert_eq!(
        parse(json!("Bars")).unwrap().spectrum_style,
        SpectrumStyle::Bars
    );
    // Options that are missing take their defaults.
    assert_eq!(
        parse(json!({"Radial": {}})).unwrap().spectrum_style,
        SpectrumStyle::Radial {
            inner_radius: SpectrumInnerRadius::Half
        }
    );
    assert_eq!(
        parse(json!({"Line": {}})).unwrap().spectrum_style,
        SpectrumStyle::Line { fill: false }
    );
    for invalid in [
        json!({"Radial": {"inner_radius": 30}}),
        json!({"Radial": {"inner_radius": -25}}),
        json!({"Radial": {"inner_radius": "50"}}),
        json!({"Line": {"fill": 1}}),
        json!("Spiral"),
        json!(3),
        json!(null),
    ] {
        assert!(parse(invalid.clone()).is_err(), "{invalid}");
    }
}

#[test]
fn files_older_than_48_cannot_smuggle_a_style_and_old_files_stay_unchanged() {
    let saved = project(spectrum(SpectrumStyle::LINE))
        .to_json(None)
        .unwrap();
    for older in [47, 46, 18, 14] {
        let downgraded = saved.replace("\"version\": 48,", &format!("\"version\": {older},"));
        assert!(
            matches!(
                Project::from_json(&downgraded, None),
                Err(ProjectError::Invalid(_))
            ),
            "format {older} must refuse a spectrum style"
        );
    }
    let newer = saved.replace(
        "\"version\": 48,",
        &format!("\"version\": {},", PROJECT_VERSION + 1),
    );
    assert!(matches!(
        Project::from_json(&newer, None),
        Err(ProjectError::TooNew(_))
    ));

    // A project from before format 48 (here: 8 bands, format 18) loads without the
    // field and is saved again with its old version and bytes.
    let mut eight = spectrum(SpectrumStyle::Bars);
    eight.spectrum_bands = SpectrumBandCount::Eight;
    let old = project(eight).to_json(None).unwrap();
    assert!(old.contains("\"version\": 18,"), "{old}");
    let reopened = Project::from_json(&old, None).unwrap();
    assert_eq!(reopened.required_version(), 18);
    assert_eq!(reopened.to_json(None).unwrap(), old);
}

#[test]
fn nested_hidden_and_pasted_styles_count_and_reset_lowers_the_version() {
    let mut inner = Timeline::with_tracks(1);
    inner
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(spectrum(SpectrumStyle::RADIAL))),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut nested = Project::default();
    nested
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Group(Box::new(Group::new(inner))),
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
    nested.timeline.tracks[0].hidden = true;
    assert_eq!(nested.required_version(), 48);
    let restored = Project::from_json(&nested.to_json(None).unwrap(), None).unwrap();
    assert_eq!(restored.timeline, nested.timeline);

    let mut source = project(spectrum(SpectrumStyle::LINE));
    let id = source.timeline.tracks[0].clips[0].id;
    let copied = source.timeline.copy_clips(&[id]);
    let mut pasted = Project::default();
    pasted
        .timeline
        .paste(&copied, Time::from_seconds(3.0), 0)
        .unwrap();
    assert_eq!(pasted.required_version(), 48);
    let ClipSource::Annotation(annotation) = &mut source.timeline.tracks[0].clips[0].source else {
        panic!("spectrum");
    };
    annotation.spectrum_style = SpectrumStyle::Bars;
    assert_eq!(source.required_version(), 14);
    assert!(!source.to_json(None).unwrap().contains("spectrum_style"));
}

#[test]
fn only_spectrum_annotations_can_keep_a_style() {
    for kind in [
        AnnotationKind::AudioWaveform,
        AnnotationKind::AudioLevelBars,
        AnnotationKind::Shape(crate::annotation::ShapeKind::Rectangle),
    ] {
        let mut annotation = spectrum(SpectrumStyle::RADIAL);
        annotation.kind = kind;
        let project = project(annotation);
        assert!(project.to_json(None).is_err(), "{kind:?}");
        assert!(project.timeline.validate().is_err(), "{kind:?}");
    }
}
