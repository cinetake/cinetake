//! Generic drawn device frames only; no device, browser or source authority.
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipDeviceKind {
    Laptop,
    Monitor,
    Phone,
    Tablet,
    Browser,
}

impl<'de> Deserialize<'de> for ClipDeviceKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "laptop" => Ok(Self::Laptop),
            "monitor" => Ok(Self::Monitor),
            "phone" => Ok(Self::Phone),
            "tablet" => Ok(Self::Tablet),
            "browser" => Ok(Self::Browser),
            other => Err(de::Error::unknown_variant(
                other,
                &["laptop", "monitor", "phone", "tablet", "browser"],
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipDeviceFrame {
    None {},
    Saved { kind: ClipDeviceKind, light: bool },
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
    fn device_frame_requires_exact_kind_string_and_explicit_bool_preserving_old_replies() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.device_frame, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        for (kind, name) in [
            (ClipDeviceKind::Laptop, "laptop"),
            (ClipDeviceKind::Monitor, "monitor"),
            (ClipDeviceKind::Phone, "phone"),
            (ClipDeviceKind::Tablet, "tablet"),
            (ClipDeviceKind::Browser, "browser"),
        ] {
            assert_eq!(serde_json::to_value(kind).unwrap(), json!(name));
            assert_eq!(
                serde_json::from_value::<ClipDeviceKind>(json!(name)).unwrap(),
                kind
            );
            for light in [false, true] {
                let wire = json!({"edit":"set_clip_device_frame","clip":"18446744073709551615","kind":name,"light":light});
                let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
                assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
                assert!(request(edit).validate().is_ok());
                let raw = json!({"state":"saved","kind":name,"light":light});
                assert_eq!(
                    serde_json::to_value(
                        serde_json::from_value::<ClipDeviceFrame>(raw.clone()).unwrap()
                    )
                    .unwrap(),
                    raw
                );
            }
        }
        for bad in [
            json!("Laptop"),
            json!(" laptop"),
            json!("phone "),
            json!("desktop"),
            json!({"laptop":null}),
            json!(null),
            json!(0),
            json!(true),
        ] {
            assert!(serde_json::from_value::<ClipDeviceKind>(bad).is_err());
        }
        let base = json!({"edit":"set_clip_device_frame","clip":"1","kind":"phone","light":false});
        for field in ["clip", "kind", "light"] {
            let mut missing = base.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for value in [json!("false"), json!(0), json!(null)] {
            let mut bad = base.clone();
            bad["light"] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let mut extra = base.clone();
        extra["path"] = json!("unused");
        assert!(serde_json::from_value::<Edit>(extra).is_err());
        let clear: Edit =
            serde_json::from_value(json!({"edit":"clear_clip_device_frame","clip":"1"})).unwrap();
        assert!(request(clear).validate().is_ok());
        assert!(
            serde_json::from_value::<Edit>(
                json!({"edit":"clear_clip_device_frame","clip":"1","kind":"phone"})
            )
            .is_err()
        );
        assert_eq!(
            serde_json::from_value::<ClipDeviceFrame>(json!({"state":"none"})).unwrap(),
            ClipDeviceFrame::None {}
        );
        for bad in [
            json!({"state":"none","light":false}),
            json!({"state":"saved","kind":"laptop"}),
            json!({"state":"saved","light":false}),
            json!({"state":"saved","kind":"phone","light":"true"}),
            json!({"state":"invalid"}),
        ] {
            assert!(serde_json::from_value::<ClipDeviceFrame>(bad).is_err());
        }
        for result in [
            EditResult::SetClipDeviceFrame { clip: U64(1) },
            EditResult::ClearClipDeviceFrame { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_clip_device_frame",
            "clear_clip_device_frame",
            "set_clip_transition",
            "set_clip_corners",
        ] {
            assert!(
                Capabilities::default()
                    .batch_edits
                    .iter()
                    .any(|edit| edit == tag)
            );
        }
    }
}
