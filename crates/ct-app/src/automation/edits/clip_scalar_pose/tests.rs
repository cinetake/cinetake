//! Literal range/field witnesses and malformed-wire safety, without source I/O.
use super::*;
use crate::automation::protocol::{
    API_VERSION, Capabilities, Code, Command, Edit, EditResult, I64, Request, U64,
};
use ct_model::{ClipSource, MediaId, Time};
use serde_json::json;

fn picture_clip() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([10, 30, 50, 255]),
        Time::ZERO,
        None,
    )
}
fn scale(id: ClipId, ppm: u64) -> Edit {
    Edit::SetClipScale {
        clip: U64(id.0),
        scale_ppm: U64(ppm),
    }
}
fn rotation(id: ClipId, value: i64) -> Edit {
    Edit::SetClipRotation {
        clip: U64(id.0),
        millidegrees: I64(value),
    }
}

#[test]
fn clip_scalar_pose_wire_requires_canonical_strings_and_bounded_values() {
    for valid in [
        json!({"edit":"set_clip_scale","clip":"18446744073709551615","scale_ppm":"10000"}),
        json!({"edit":"set_clip_scale","clip":"1","scale_ppm":"20000000"}),
        json!({"edit":"set_clip_rotation","clip":"1","millidegrees":"-3600000"}),
        json!({"edit":"set_clip_rotation","clip":"1","millidegrees":"0"}),
        json!({"edit":"set_clip_rotation","clip":"1","millidegrees":"3600000"}),
    ] {
        let edit: Edit = serde_json::from_value(valid.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), valid);
    }
    for (tag, member) in [
        ("set_clip_scale", "scale_ppm"),
        ("set_clip_rotation", "millidegrees"),
    ] {
        let mut missing = json!({"edit":tag,"clip":"1"});
        assert!(serde_json::from_value::<Edit>(missing.clone()).is_err());
        for bad in [
            json!(null),
            json!(1),
            json!(1.5),
            json!("01"),
            json!("+1"),
            json!("-0"),
            json!("1.0"),
        ] {
            missing[member] = bad;
            assert!(serde_json::from_value::<Edit>(missing.clone()).is_err());
        }
        missing[member] = json!("10000");
        missing["extra"] = json!(false);
        assert!(serde_json::from_value::<Edit>(missing).is_err());
    }
    for operation in [
        scale(ClipId(1), 0),
        scale(ClipId(1), 9_999),
        scale(ClipId(1), 20_000_001),
        scale(ClipId(1), u64::MAX),
        rotation(ClipId(1), -3_600_001),
        rotation(ClipId(1), 3_600_001),
        rotation(ClipId(1), i64::MIN),
        rotation(ClipId(1), i64::MAX),
    ] {
        let request = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![operation],
            },
        };
        assert_eq!(request.validate().unwrap_err().code, Code::InvalidEdit);
    }
    let capabilities = Capabilities::default();
    for (tag, result) in [
        (
            "set_clip_scale",
            EditResult::SetClipScale {
                clip: U64(u64::MAX),
            },
        ),
        (
            "set_clip_rotation",
            EditResult::SetClipRotation {
                clip: U64(u64::MAX),
            },
        ),
    ] {
        assert!(capabilities.batch_edits.iter().any(|name| name == tag));
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
    }
}

#[test]
fn clip_scalar_pose_changes_only_its_constant_and_refuses_keys_locks_or_nonpictures() {
    let mut original = Timeline::with_tracks(2);
    let id = original.insert_clip(0, picture_clip()).unwrap();
    let partner = original.insert_clip(1, picture_clip()).unwrap();
    original.link_clips(&[id, partner]).unwrap();
    original.tracks[0].clips[0].name = Some("Saved picture".into());
    original.tracks[0].clips[0]
        .transform
        .position
        .set_at(Time::from_millis(77), [4.0, 8.0], true);
    original.tracks[0].clips[0]
        .transform
        .opacity
        .set_at(Time::from_millis(97), 0.75, true);
    original.tracks[0].clips[0]
        .audio
        .volume
        .set_at(Time::from_millis(101), 0.5, true);
    for (ppm, value) in [(10_000, 0.01), (1_500_000, 1.5), (20_000_000, 20.0)] {
        let mut actual = original.clone();
        set_scale(&mut actual, id, ppm).unwrap();
        let mut expected = original.clone();
        expected.tracks[0].clips[0].transform.scale.value = value;
        assert_eq!(actual, expected, "no partner/channel/source/timing write");
        set_scale(&mut actual, id, ppm).unwrap();
        assert_eq!(actual, expected);
    }
    for (raw, value) in [(-3_600_000, -3600.0), (-12_500, -12.5), (3_600_000, 3600.0)] {
        let mut actual = original.clone();
        set_rotation(&mut actual, id, raw).unwrap();
        let mut expected = original.clone();
        expected.tracks[0].clips[0].transform.rotation.value = value;
        assert_eq!(actual, expected);
        set_rotation(&mut actual, id, raw).unwrap();
        assert_eq!(actual, expected);
    }
    let mut actual = original.clone();
    actual.tracks[0].clips[0].transform.rotation.value = -0.0;
    set_rotation(&mut actual, id, 0).unwrap();
    assert_eq!(
        actual.tracks[0].clips[0].transform.rotation.value.to_bits(),
        (-0.0_f32).to_bits()
    );
    set_scale(&mut actual, id, 16_777_216).unwrap();
    let quantized = actual.clone();
    set_scale(&mut actual, id, 16_777_217).unwrap();
    assert_eq!(
        actual, quantized,
        "integer cast can map nearby PPM to the same saved f32"
    );

    // Only this channel's keys forbid its setter; other channel keys survive.
    let mut scale_keys = original.clone();
    scale_keys.tracks[0].clips[0]
        .transform
        .scale
        .set_at(Time::ZERO, 1.0, true);
    let mut expected = scale_keys.clone();
    expected.tracks[0].clips[0].transform.rotation.value = 90.0;
    set_rotation(&mut scale_keys, id, 90_000).unwrap();
    assert_eq!(scale_keys, expected);
    let before = scale_keys.clone();
    assert!(set_scale(&mut scale_keys, id, 1_000_000).is_err());
    assert_eq!(scale_keys, before);
    let mut rotation_keys = original.clone();
    rotation_keys.tracks[0].clips[0]
        .transform
        .rotation
        .set_at(Time::ZERO, 0.0, true);
    let mut expected = rotation_keys.clone();
    expected.tracks[0].clips[0].transform.scale.value = 2.0;
    set_scale(&mut rotation_keys, id, 2_000_000).unwrap();
    assert_eq!(rotation_keys, expected);
    let before = rotation_keys.clone();
    assert!(set_rotation(&mut rotation_keys, id, 0).is_err());
    assert_eq!(rotation_keys, before);

    for reason in 0..4 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(7),
                    video_stream: None,
                    audio_stream: Some(7),
                }
            }
            2 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(7),
                    video_stream: None,
                    audio_stream: None,
                }
            }
            _ => {
                let duplicate = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(duplicate);
            }
        }
        let before = actual.clone();
        assert!(set_scale(&mut actual, id, 1_000_000).is_err());
        assert!(set_rotation(&mut actual, id, 0).is_err());
        assert_eq!(actual, before, "guard{reason} refuses even equality");
    }
    for raw in [0, 9_999, 20_000_001, u64::MAX] {
        let mut actual = original.clone();
        assert_eq!(set_scale(&mut actual, id, raw), Err(EditError::InvalidTime));
        assert_eq!(actual, original);
    }
    for raw in [i64::MIN, -3_600_001, 3_600_001, i64::MAX] {
        let mut actual = original.clone();
        assert_eq!(
            set_rotation(&mut actual, id, raw),
            Err(EditError::InvalidTime)
        );
        assert_eq!(actual, original);
    }
    let mut actual = original.clone();
    assert_eq!(
        set_scale(&mut actual, ClipId(u64::MAX), 1_000_000),
        Err(EditError::NotFound)
    );
    assert_eq!(
        set_rotation(&mut actual, ClipId(u64::MAX), 0),
        Err(EditError::NotFound)
    );
    assert_eq!(actual, original);
}
