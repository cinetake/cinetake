//! Explicit E12 frame holds; source/clock/packing admission belongs to the Actor.
use super::{MAX_EDIT_CLIPS, U64};

pub(super) fn valid_length(length: i64) -> bool {
    length >= ct_model::timeline::MIN_CLIP_DURATION.ticks()
}

pub(super) fn valid_clips(clips: &[U64]) -> bool {
    (1..=MAX_EDIT_CLIPS).contains(&clips.len())
        && clips
            .iter()
            .enumerate()
            .all(|(index, id)| id.0 != 0 && !clips[..index].contains(id))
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
    fn frame_hold_wire_requires_explicit_ticks_edges_and_bounded_positive_clip_ids() {
        let minimum = ct_model::timeline::MIN_CLIP_DURATION.ticks();
        assert_eq!(minimum, 705600);
        for length in [minimum, i64::MAX] {
            for time in [0, i64::MAX] {
                let wire = json!({"edit":"freeze_frame","time":time.to_string(),"length":length.to_string()});
                let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
                assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
                assert!(
                    request(edit).validate().is_ok(),
                    "representable input is not runtime source admission"
                );
            }
            for edge in ["start", "end"] {
                for clips in [vec![U64(u64::MAX)], (1..=64).map(U64).collect()] {
                    let wire = json!({"edit":"hold_frames","clips":clips,"edge":edge,"length":length.to_string()});
                    let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
                    assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
                    assert!(request(edit).validate().is_ok());
                }
            }
        }
        assert_eq!(
            request(Edit::FreezeFrame {
                time: I64(-1),
                length: I64(minimum)
            })
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
        for length in [i64::MIN, -1, 0, minimum - 1] {
            for edit in [
                Edit::FreezeFrame {
                    time: I64(0),
                    length: I64(length),
                },
                Edit::HoldFrames {
                    clips: vec![U64(1)],
                    edge: ClipTrimEdge::Start,
                    length: I64(length),
                },
            ] {
                assert_eq!(
                    request(edit).validate().unwrap_err().code,
                    Code::InvalidEdit
                );
            }
        }
        for clips in [
            vec![],
            vec![U64(0)],
            vec![U64(1), U64(1)],
            (1..=65).map(U64).collect(),
        ] {
            assert_eq!(
                request(Edit::HoldFrames {
                    clips,
                    edge: ClipTrimEdge::End,
                    length: I64(minimum)
                })
                .validate()
                .unwrap_err()
                .code,
                Code::InvalidRequest
            );
        }
        for (base, fields) in [
            (
                json!({"edit":"freeze_frame","time":"0","length":"705600"}),
                vec!["time", "length"],
            ),
            (
                json!({"edit":"hold_frames","clips":["1"],"edge":"start","length":"705600"}),
                vec!["clips", "edge", "length"],
            ),
        ] {
            for field in fields {
                let mut missing = base.clone();
                missing.as_object_mut().unwrap().remove(field);
                assert!(serde_json::from_value::<Edit>(missing).is_err());
            }
            for field in ["fps", "frame", "path"] {
                let mut extra = base.clone();
                extra[field] = json!("1");
                assert!(serde_json::from_value::<Edit>(extra).is_err());
            }
            for value in [
                json!(705600),
                json!(705600.0),
                json!(null),
                json!("0705600"),
                json!("+705600"),
                json!("-0"),
                json!("9223372036854775808"),
            ] {
                let mut bad = base.clone();
                bad["length"] = value;
                assert!(serde_json::from_value::<Edit>(bad).is_err());
            }
        }
        for malformed in [
            json!({"edit":"freeze_frame","time":0,"length":"705600"}),
            json!({"edit":"freeze_frame","time":"00","length":"705600"}),
            json!({"edit":"freeze_frame","time":"-0","length":"705600"}),
            json!({"edit":"hold_frames","clips":null,"edge":"start","length":"705600"}),
            json!({"edit":"hold_frames","clips":[1],"edge":"start","length":"705600"}),
            json!({"edit":"hold_frames","clips":["01"],"edge":"start","length":"705600"}),
            json!({"edit":"hold_frames","clips":["1"],"edge":{"start":null},"length":"705600"}),
            json!({"edit":"hold_frames","clips":["1"],"edge":"first","length":"705600"}),
        ] {
            assert!(serde_json::from_value::<Edit>(malformed).is_err());
        }
        for (result, tag) in [
            (
                EditResult::FreezeFrame {
                    created: vec![U64(u64::MAX), U64(1)],
                },
                "freeze_frame",
            ),
            (
                EditResult::HoldFrames {
                    created: vec![U64(7), U64(2)],
                },
                "hold_frames",
            ),
        ] {
            let wire = serde_json::to_value(&result).unwrap();
            assert_eq!(wire["edit"], tag);
            assert_eq!(serde_json::from_value::<EditResult>(wire).unwrap(), result);
            assert!(
                Capabilities::default()
                    .batch_edits
                    .iter()
                    .any(|edit| edit == tag)
            );
        }
        assert!(
            Capabilities::default()
                .batch_edits
                .iter()
                .any(|edit| edit == "set_clip_freeze_region")
        );
    }
}
