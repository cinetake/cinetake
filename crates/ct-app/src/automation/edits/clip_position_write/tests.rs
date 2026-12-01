//! Literal constant-channel admission; no sampling or authored curve replacement.
use super::*;
use crate::automation::protocol::{
    API_VERSION, Capabilities, Code, Command, Edit, EditResult, I64, Request, U64,
};
use ct_model::{Clip, ClipSource, MediaId, Time};
use serde_json::json;
fn clip() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([10, 30, 50, 255]),
        Time::ZERO,
        None,
    )
}
#[test]
fn clip_position_write_strict_signed_bounds_quantization_keys_locks_and_metadata() {
    let valid = json!({"edit":"set_clip_position","clip":"18446744073709551615","x_millipixels":"-100000000","y_millipixels":"100000000"});
    let parsed: Edit = serde_json::from_value(valid.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), valid);
    for bad in [
        json!({"edit":"set_clip_position","clip":"1","x_millipixels":"0"}),
        json!({"edit":"set_clip_position","clip":"1","y_millipixels":"0"}),
        json!({"edit":"set_clip_position","clip":1,"x_millipixels":"0","y_millipixels":"0"}),
        json!({"edit":"set_clip_position","clip":"01","x_millipixels":"0","y_millipixels":"0"}),
        json!({"edit":"set_clip_position","clip":"1","x_millipixels":0,"y_millipixels":"0"}),
        json!({"edit":"set_clip_position","clip":"1","x_millipixels":"0","y_millipixels":null}),
        json!({"edit":"set_clip_position","clip":"1","x_millipixels":"-0","y_millipixels":"0"}),
        json!({"edit":"set_clip_position","clip":"1","x_millipixels":"+1","y_millipixels":"0"}),
        json!({"edit":"set_clip_position","clip":"1","x_millipixels":"1.5","y_millipixels":"0"}),
        json!({"edit":"set_clip_position","clip":"1","x_millipixels":"0","y_millipixels":"0","time":"0"}),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let result = EditResult::SetClipPosition {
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
            .any(|edit| edit == "set_clip_position")
    );
    let mut timeline = Timeline::with_tracks(2);
    let id = timeline.insert_clip(0, clip()).unwrap();
    let partner = timeline.insert_clip(1, clip()).unwrap();
    timeline.link_clips(&[id, partner]).unwrap();
    let picture = &mut timeline.tracks[0].clips[0];
    picture.name = Some("Retained position fixture".into());
    picture
        .transform
        .scale
        .set_at(Time::from_millis(77), 1.25, true);
    picture
        .transform
        .rotation
        .set_at(Time::from_millis(91), 7.0, true);
    picture
        .transform
        .opacity
        .set_at(Time::from_millis(101), 0.75, true);
    let original = timeline.clone();
    for (x, y, bits) in [
        (0, 0, [0, 0]),
        (1, -1, [0x3a83126f, 0xba83126f]),
        (333333, -125625, [0x43a6aaa0, 0xc2fb4000]),
        (100000000, -100000000, [0x47c35000, 0xc7c35000]),
        (99999999, -100000000, [0x47c35000, 0xc7c35000]),
    ] {
        let mut actual = original.clone();
        set(&mut actual, id, x, y).unwrap();
        let mut expected = original.clone();
        expected.tracks[0].clips[0].transform.position.value = bits.map(f32::from_bits);
        assert_eq!(
            actual.tracks[0].clips[0]
                .transform
                .position
                .value
                .map(f32::to_bits),
            bits
        );
        assert_eq!(
            actual, expected,
            "all other authored curves, source clocks and linked members stay exact"
        );
        set(&mut actual, id, x, y).unwrap();
        assert_eq!(actual, expected);
    }
    let mut quantized = original.clone();
    set(&mut quantized, id, 100_000_000, -100_000_000).unwrap();
    let unchanged = quantized.clone();
    set(&mut quantized, id, 99_999_999, -100_000_000).unwrap();
    assert_eq!(
        quantized, unchanged,
        "different millipixel requests may be the same admitted f32 pair"
    );
    let mut zeros = original.clone();
    zeros.tracks[0].clips[0].transform.position.value = [-0.0, 0.0];
    set(&mut zeros, id, 0, 0).unwrap();
    assert_eq!(
        zeros.tracks[0].clips[0]
            .transform
            .position
            .value
            .map(f32::to_bits),
        [(-0.0_f32).to_bits(), 0]
    );
    for (x, y) in [
        (i64::MIN, 0),
        (0, i64::MAX),
        (-100000001, 0),
        (0, 100000001),
    ] {
        let req = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![Edit::SetClipPosition {
                    clip: U64(id.0),
                    x_millipixels: I64(x),
                    y_millipixels: I64(y),
                }],
            },
        };
        assert_eq!(req.validate().unwrap_err().code, Code::InvalidEdit);
        let mut actual = original.clone();
        assert!(set(&mut actual, id, x, y).is_err());
        assert_eq!(actual, original);
    }
    for reason in 0..4 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => actual.tracks[0].clips[0]
                .transform
                .position
                .set_at(Time::ZERO, [0.0; 2], true),
            2 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(7),
                    video_stream: None,
                    audio_stream: Some(7),
                }
            }
            _ => {
                let duplicate = actual.tracks[0].clips[0].clone();
                actual.tracks[1].clips.push(duplicate);
            }
        }
        let before = actual.clone();
        assert!(
            set(&mut actual, id, 0, 0).is_err(),
            "reason{reason} equality must not bypass admission"
        );
        assert_eq!(actual, before);
    }
    let mut actual = original.clone();
    assert_eq!(
        set(&mut actual, ClipId(u64::MAX), 0, 0),
        Err(EditError::NotFound)
    );
    assert_eq!(actual, original);
}
