//! Saved visualizer metadata, with no source lookup or runtime analysis payload.
use super::U64;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnnotationAudioSource {
    Composition {},
    Unbound {},
    Track { track: U64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum RawAnnotationAudio {
    None {},
    Stored {
        source: AnnotationAudioSource,
        bands: u8,
    },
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
    fn annotation_audio_wire_requires_closed_source_and_exact_band_integers() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let parsed: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(parsed.annotation_audio, None);
        assert_eq!(serde_json::to_value(parsed).unwrap(), old);
        for source in [
            json!({"state":"composition"}),
            json!({"state":"unbound"}),
            json!({"state":"track","track":"18446744073709551615"}),
        ] {
            let raw = json!({"state":"stored","source":source,"bands":8});
            assert_eq!(
                serde_json::to_value(
                    serde_json::from_value::<RawAnnotationAudio>(raw.clone()).unwrap()
                )
                .unwrap(),
                raw
            );
            let wire = json!({"edit":"set_annotation_audio_source","clip":"1","source":source});
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
            assert!(request(edit).validate().is_ok());
        }
        assert_eq!(
            serde_json::to_value(RawAnnotationAudio::None {}).unwrap(),
            json!({"state":"none"})
        );
        for source in [
            json!("composition"),
            json!({"state":"Composition"}),
            json!({"state":"track"}),
            json!({"state":"track","track":1}),
            json!({"state":"track","track":"01"}),
            json!({"state":"composition","track":"1"}),
            json!({"state":"unbound","path":"unused"}),
        ] {
            assert!(serde_json::from_value::<AnnotationAudioSource>(source).is_err());
        }
        for raw in [
            json!({"state":"stored","source":{"state":"composition"}}),
            json!({"state":"stored","bands":32}),
            json!({"state":"stored","source":{"state":"composition"},"bands":"32"}),
        ] {
            assert!(serde_json::from_value::<RawAnnotationAudio>(raw).is_err());
        }
        for bands in [8, 16, 32] {
            let edit: Edit = serde_json::from_value(
                json!({"edit":"set_annotation_spectrum_bands","clip":"1","bands":bands}),
            )
            .unwrap();
            assert!(request(edit).validate().is_ok());
        }
        for bands in [0, 7, 9, 15, 17, 31, 33, 255] {
            let edit: Edit = serde_json::from_value(
                json!({"edit":"set_annotation_spectrum_bands","clip":"1","bands":bands}),
            )
            .unwrap();
            assert_eq!(
                request(edit).validate().unwrap_err().code,
                Code::InvalidEdit
            );
        }
        for bad in [
            json!({"edit":"set_annotation_audio_source","clip":"1"}),
            json!({"edit":"set_annotation_audio_source","clip":"1","source":{"state":"composition"},"bands":32}),
            json!({"edit":"set_annotation_spectrum_bands","clip":"1"}),
            json!({"edit":"set_annotation_spectrum_bands","clip":"1","bands":"8"}),
            json!({"edit":"set_annotation_spectrum_bands","clip":"1","bands":8.0}),
            json!({"edit":"set_annotation_spectrum_bands","clip":"1","bands":256}),
            json!({"edit":"set_annotation_spectrum_bands","clip":"01","bands":8}),
        ] {
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for result in [
            EditResult::SetAnnotationAudioSource { clip: U64(1) },
            EditResult::SetAnnotationSpectrumBands { clip: U64(1) },
        ] {
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in [
            "set_annotation_audio_source",
            "set_annotation_spectrum_bands",
            "set_annotation_sketch",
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
