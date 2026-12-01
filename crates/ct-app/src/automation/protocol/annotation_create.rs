//! New annotation kind input only; existing model/theme constructors own defaults.
use super::AnnotationRegionKind;
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationCreateShape {
    Rectangle,
    RoundedRectangle,
    Ellipse,
    Triangle,
    SpeechBubble,
}

impl<'de> Deserialize<'de> for AnnotationCreateShape {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "rectangle" => Ok(Self::Rectangle),
            "rounded_rectangle" => Ok(Self::RoundedRectangle),
            "ellipse" => Ok(Self::Ellipse),
            "triangle" => Ok(Self::Triangle),
            "speech_bubble" => Ok(Self::SpeechBubble),
            other => Err(de::Error::unknown_variant(
                other,
                &[
                    "rectangle",
                    "rounded_rectangle",
                    "ellipse",
                    "triangle",
                    "speech_bubble",
                ],
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationCreateVisualizer {
    Levels,
    Waveform,
    Spectrum,
}

impl<'de> Deserialize<'de> for AnnotationCreateVisualizer {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "levels" => Ok(Self::Levels),
            "waveform" => Ok(Self::Waveform),
            "spectrum" => Ok(Self::Spectrum),
            other => Err(de::Error::unknown_variant(
                other,
                &["levels", "waveform", "spectrum"],
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum AnnotationCreateKind {
    Text {
        text: String,
    },
    Shape {
        shape: AnnotationCreateShape,
    },
    Line {},
    Region {
        effect: AnnotationRegionKind,
    },
    Visualizer {
        visualizer: AnnotationCreateVisualizer,
    },
}

#[cfg(test)]
mod tests {
    use crate::automation::protocol::*;
    use serde_json::json;

    fn request(edit: Edit) -> Request {
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![edit],
            },
        }
    }

    #[test]
    fn annotation_visualizer_creation_requires_one_exact_string_without_extra_configuration() {
        for (name, expected) in [
            ("levels", AnnotationCreateVisualizer::Levels),
            ("waveform", AnnotationCreateVisualizer::Waveform),
            ("spectrum", AnnotationCreateVisualizer::Spectrum),
        ] {
            let wire = json!({"edit":"add_annotation","track":"1","start":"0","duration":"705600","annotation":{"kind":"visualizer","visualizer":name}});
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert!(
                matches!(&edit, Edit::AddAnnotation {kind:AnnotationCreateKind::Visualizer{visualizer},..} if *visualizer == expected)
            );
            assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
            assert!(request(edit).validate().is_ok());
        }
        for annotation in [
            json!({"kind":"visualizer"}),
            json!({"kind":"visualizer","visualizer":"Levels"}),
            json!({"kind":"visualizer","visualizer":" levels"}),
            json!({"kind":"visualizer","visualizer":{"levels":null}}),
            json!({"kind":"visualizer","visualizer":null}),
            json!({"kind":"visualizer","visualizer":0}),
            json!({"kind":"visualizer","visualizer":"spectrum","bands":8}),
            json!({"kind":"visualizer","visualizer":"waveform","source":{"state":"composition"}}),
            json!({"kind":"visualizer","visualizer":"levels","text":"unused"}),
        ] {
            assert!(serde_json::from_value::<Edit>(json!({"edit":"add_annotation","track":"1","start":"0","duration":"705600","annotation":annotation})).is_err());
        }
    }

    #[test]
    fn annotation_creation_wire_is_closed_literal_and_uses_checked_exact_intervals() {
        let wire = json!({"edit":"add_annotation","track":"1","start":"0","duration":"705600","annotation":{"kind":"text","text":""}});
        for annotation in [
            json!({"kind":"text","text":"<b>literal</b>\nÄ 世界"}),
            json!({"kind":"text","text":""}),
            json!({"kind":"shape","shape":"rectangle"}),
            json!({"kind":"shape","shape":"rounded_rectangle"}),
            json!({"kind":"shape","shape":"ellipse"}),
            json!({"kind":"shape","shape":"triangle"}),
            json!({"kind":"shape","shape":"speech_bubble"}),
            json!({"kind":"line"}),
            json!({"kind":"region","effect":"spotlight"}),
        ] {
            let mut good = wire.clone();
            good["annotation"] = annotation;
            let edit: Edit = serde_json::from_value(good.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), good);
            assert!(request(edit).validate().is_ok());
        }
        for (start, duration) in [
            (-1, 705600),
            (0, 705599),
            (0, 0),
            (i64::MAX, 705600),
            (i64::MAX - 705599, 705600),
            (0, i64::MIN),
        ] {
            let mut bad = wire.clone();
            bad["start"] = json!(start.to_string());
            bad["duration"] = json!(duration.to_string());
            assert_eq!(
                request(serde_json::from_value(bad).unwrap())
                    .validate()
                    .unwrap_err()
                    .code,
                Code::InvalidEdit
            );
        }
        assert!(valid_annotation_create_interval(i64::MAX - 705600, 705600));
        assert!(valid_annotation_create_interval(0, i64::MAX));
        for field in ["track", "start", "duration", "annotation"] {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for annotation in [
            json!({"kind":"text"}),
            json!({"kind":"shape"}),
            json!({"kind":"region"}),
            json!({"kind":"line","text":"x"}),
            json!({"kind":"shape","shape":{"rectangle":null}}),
            json!({"kind":"region","effect":"unknown"}),
            json!({"kind":"shape","shape":"Rectangle"}),
        ] {
            let mut bad = wire.clone();
            bad["annotation"] = annotation;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for (field, value) in [
            ("start", json!(0)),
            ("duration", json!("0705600")),
            ("kind", json!({"kind":"line"})),
            ("clip", json!("1")),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for (text, accepted) in [
            ("é".repeat(MAX_TEXT_BYTES / 2), true),
            ("é".repeat(MAX_TEXT_BYTES / 2) + "x", false),
            ("a\0b".into(), false),
        ] {
            let mut value = wire.clone();
            value["annotation"] = json!({"kind":"text","text":text});
            let result = request(serde_json::from_value(value).unwrap()).validate();
            if accepted {
                assert!(result.is_ok());
            } else {
                assert_eq!(result.unwrap_err().code, Code::InvalidRequest);
            }
        }
        let result = EditResult::AddAnnotation { clip: U64(1) };
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
        for tag in ["add_annotation", "add_caption", "add_track"] {
            assert!(
                Capabilities::default()
                    .batch_edits
                    .iter()
                    .any(|edit| edit == tag)
            );
        }
    }
}
