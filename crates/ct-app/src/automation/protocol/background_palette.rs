//! Literal saved procedural-background colors; no shader or resource authority.
use ct_model::BackgroundKind;
use serde::{Deserialize, Deserializer, Serialize, de};
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipBackgroundPalette {
    None {},
    Saved {
        #[serde(deserialize_with = "saved_kind")]
        kind: BackgroundKind,
        colors: [[u8; 4]; 3],
    },
}

fn saved_kind<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BackgroundKind, D::Error> {
    match String::deserialize(deserializer)?.as_str() {
        "Gradient" => Ok(BackgroundKind::Gradient),
        "Radial" => Ok(BackgroundKind::Radial),
        "Flow" => Ok(BackgroundKind::Flow),
        "Waves" => Ok(BackgroundKind::Waves),
        "Stripes" => Ok(BackgroundKind::Stripes),
        "Bokeh" => Ok(BackgroundKind::Bokeh),
        value => Err(de::Error::unknown_variant(
            value,
            &["Gradient", "Radial", "Flow", "Waves", "Stripes", "Bokeh"],
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::*;
    use serde_json::json;
    #[test]
    fn background_palette_wire_is_literal_three_rgba_arrays_and_old_summary_stays_unknown() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let info: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(info.background_palette, None);
        assert_eq!(serde_json::to_value(info).unwrap(), old);
        let colors = [[9, 8, 7, 0], [6, 5, 4, 128], [3, 2, 1, 255]];
        let wire = json!({"edit":"set_background_colors","clip":"1","colors":colors});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
        for invalid in [
            json!({"edit":"set_background_colors","clip":"1"}),
            json!({"edit":"set_background_colors","clip":1,"colors":colors}),
            json!({"edit":"set_background_colors","clip":"01","colors":colors}),
            json!({"edit":"set_background_colors","clip":"1","colors":[[1,2,3,4],[1,2,3,4]]}),
            json!({"edit":"set_background_colors","clip":"1","colors":[[1,2,3],[1,2,3,4],[1,2,3,4]]}),
            json!({"edit":"set_background_colors","clip":"1","colors":[[1,2,3,256],[1,2,3,4],[1,2,3,4]]}),
            json!({"edit":"set_background_colors","clip":"1","colors":colors,"kind":"flow"}),
        ] {
            assert!(serde_json::from_value::<Edit>(invalid).is_err());
        }
        let mut invalid = wire.clone();
        invalid["colors"][0][0] = json!(1.0);
        assert!(serde_json::from_value::<Edit>(invalid).is_err());
        assert!(serde_json::from_value::<ClipBackgroundPalette>(json!({"state":"saved"})).is_err());
        assert!(
            serde_json::from_value::<ClipBackgroundPalette>(
                json!({"state":"none","colors":colors})
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<ClipBackgroundPalette>(
                json!({"state":"saved","kind":{"Flow":null},"colors":colors})
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<ClipBackgroundPalette>(
                json!({"state":"saved","kind":"flow","colors":colors})
            )
            .is_err()
        );
        let invalid = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![Edit::SetBackgroundColors {
                    clip: U64(0),
                    colors,
                }],
            },
        };
        assert_eq!(invalid.validate().unwrap_err().code, Code::InvalidRequest);
        let mut new = old;
        new["background_palette"] = json!({"state":"saved","kind":"Flow","colors":colors});
        let info: ClipInfo = serde_json::from_value(new).unwrap();
        assert_eq!(
            info.background_palette,
            Some(ClipBackgroundPalette::Saved {
                kind: BackgroundKind::Flow,
                colors
            })
        );
    }
}
