//! Closed procedural-background creation input; model defaults remain authoritative.
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundCreateKind {
    Gradient,
    Radial,
    Flow,
    Waves,
    Stripes,
    Bokeh,
}
impl<'de> Deserialize<'de> for BackgroundCreateKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "gradient" => Ok(Self::Gradient),
            "radial" => Ok(Self::Radial),
            "flow" => Ok(Self::Flow),
            "waves" => Ok(Self::Waves),
            "stripes" => Ok(Self::Stripes),
            "bokeh" => Ok(Self::Bokeh),
            value => Err(de::Error::unknown_variant(
                value,
                &["gradient", "radial", "flow", "waves", "stripes", "bokeh"],
            )),
        }
    }
}
impl From<BackgroundCreateKind> for ct_model::BackgroundKind {
    fn from(value: BackgroundCreateKind) -> Self {
        match value {
            BackgroundCreateKind::Gradient => Self::Gradient,
            BackgroundCreateKind::Radial => Self::Radial,
            BackgroundCreateKind::Flow => Self::Flow,
            BackgroundCreateKind::Waves => Self::Waves,
            BackgroundCreateKind::Stripes => Self::Stripes,
            BackgroundCreateKind::Bokeh => Self::Bokeh,
        }
    }
}
pub(in crate::automation) fn valid_background_create_interval(start: i64, duration: i64) -> bool {
    super::valid_annotation_create_interval(start, duration)
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn background_creation_requires_closed_kind_exact_interval_and_no_theme_or_paths() {
        for kind in ["gradient", "radial", "flow", "waves", "stripes", "bokeh"] {
            let wire = json!({"edit":"add_background","track":"1","start":"0","duration":"705600","kind":kind});
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
            assert!(request(edit).validate().is_ok());
            for field in ["track", "start", "duration", "kind"] {
                let mut missing = wire.clone();
                missing.as_object_mut().unwrap().remove(field);
                assert!(serde_json::from_value::<Edit>(missing).is_err());
            }
        }
        let wire = json!({"edit":"add_background","track":"1","start":"0","duration":"705600","kind":"gradient"});
        for (field, value) in [
            ("kind", json!("Gradient")),
            ("kind", json!({"gradient":null})),
            ("kind", json!(null)),
            ("kind", json!("laptop")),
            ("track", json!(1)),
            ("start", json!(0)),
            ("duration", json!("0705600")),
            ("duration", json!(705600)),
            ("path", json!("unused")),
            ("colors", json!([[1, 2, 3, 4], [1, 2, 3, 4], [1, 2, 3, 4]])),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for (start, duration) in [(-1, 705600), (0, 0), (0, 705599), (i64::MAX, 705600)] {
            assert_eq!(
                request(Edit::AddBackground {
                    track: U64(1),
                    start: I64(start),
                    duration: I64(duration),
                    kind: BackgroundCreateKind::Gradient
                })
                .validate()
                .unwrap_err()
                .code,
                Code::InvalidEdit
            );
        }
        assert_eq!(
            request(Edit::AddBackground {
                track: U64(0),
                start: I64(0),
                duration: I64(705600),
                kind: BackgroundCreateKind::Flow
            })
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidRequest
        );
        assert!(valid_background_create_interval(i64::MAX - 705600, 705600));
        let result = EditResult::AddBackground {
            clip: U64(u64::MAX),
        };
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
        assert!(
            Capabilities::default()
                .batch_edits
                .iter()
                .any(|name| name == "add_background")
        );
    }
}
