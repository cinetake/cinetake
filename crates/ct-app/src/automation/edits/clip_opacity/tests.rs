//! Literal constant mapping and conservative refusal before any field write.
use super::*;
use crate::automation::protocol::{
    API_VERSION, Capabilities, Code, Command, Edit, EditResult, Request, U64,
};
use ct_model::{Animatable, Clip, ClipSource, Group, MediaId, Time};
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
fn clip_opacity_wire_bounds_keys_locks_and_exact_field_mapping_are_preserved() {
    let valid = json!({"edit":"set_clip_opacity","clip":"18446744073709551615","opacity_ppm":"0"});
    let edit: Edit = serde_json::from_value(valid.clone()).unwrap();
    assert_eq!(serde_json::to_value(edit).unwrap(), valid);
    for bad in [
        json!({"edit":"set_clip_opacity","clip":"1"}),
        json!({"edit":"set_clip_opacity","opacity_ppm":"0"}),
        json!({"edit":"set_clip_opacity","clip":1,"opacity_ppm":"0"}),
        json!({"edit":"set_clip_opacity","clip":"01","opacity_ppm":"0"}),
        json!({"edit":"set_clip_opacity","clip":"1","opacity_ppm":0}),
        json!({"edit":"set_clip_opacity","clip":"1","opacity_ppm":null}),
        json!({"edit":"set_clip_opacity","clip":"1","opacity_ppm":"-1"}),
        json!({"edit":"set_clip_opacity","clip":"1","opacity_ppm":"+1"}),
        json!({"edit":"set_clip_opacity","clip":"1","opacity_ppm":"01"}),
        json!({"edit":"set_clip_opacity","clip":"1","opacity_ppm":"0.5"}),
        json!({"edit":"set_clip_opacity","clip":"1","opacity_ppm":"0","time":"0"}),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let result = EditResult::SetClipOpacity {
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
            .any(|edit| edit == "set_clip_opacity")
    );
    let mut timeline = Timeline::with_tracks(2);
    let id = timeline.insert_clip(0, clip()).unwrap();
    let partner = timeline.insert_clip(1, clip()).unwrap();
    timeline.link_clips(&[id, partner]).unwrap();
    timeline.tracks[0].clips[0].name = Some("Retained clip".into());
    timeline.tracks[0].clips[0]
        .transform
        .position
        .set_at(Time::from_millis(71), [4.0, 8.0], true);
    timeline.tracks[0].clips[0]
        .audio
        .volume
        .set_at(Time::from_millis(97), 0.75, true);
    let original = timeline.clone();
    for (ppm, bits) in [
        (0, 0),
        (1, 0x358637bd),
        (125000, 0x3e000000),
        (333333, 0x3eaaaa9f),
        (500000, 0x3f000000),
        (999999, 0x3f7fffef),
        (1000000, 0x3f800000),
    ] {
        let mut actual = original.clone();
        set(&mut actual, id, ppm).unwrap();
        let mut expected = original.clone();
        expected.tracks[0].clips[0].transform.opacity.value = f32::from_bits(bits);
        assert_eq!(
            actual.tracks[0].clips[0].transform.opacity.value.to_bits(),
            bits
        );
        assert_eq!(
            actual, expected,
            "only the addressed constant changes; linked partners are not modified"
        );
        set(&mut actual, id, ppm).unwrap();
        assert_eq!(actual, expected);
    }
    for ppm in [1_000_001, u64::from(u32::MAX) + 1, u64::MAX] {
        let req = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![Edit::SetClipOpacity {
                    clip: U64(id.0),
                    opacity_ppm: U64(ppm),
                }],
            },
        };
        assert_eq!(req.validate().unwrap_err().code, Code::InvalidEdit);
        let mut actual = original.clone();
        assert!(set(&mut actual, id, ppm).is_err());
        assert_eq!(actual, original);
    }
    let mut negative_zero = original.clone();
    negative_zero.tracks[0].clips[0].transform.opacity.value = -0.0;
    set(&mut negative_zero, id, 0).unwrap();
    assert_eq!(
        negative_zero.tracks[0].clips[0]
            .transform
            .opacity
            .value
            .to_bits(),
        (-0.0_f32).to_bits(),
        "equal constant retains its exact bits"
    );
    for reason in 0..5 {
        let mut actual = original.clone();
        match reason {
            0 => actual.tracks[0].locked = true,
            1 => actual.tracks[0].clips[0]
                .transform
                .opacity
                .set_at(Time::ZERO, 1.0, true),
            2 => {
                actual.tracks[0].clips[0].source = ClipSource::Media {
                    media: MediaId(7),
                    video_stream: None,
                    audio_stream: Some(7),
                }
            }
            3 => {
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
        assert!(set(&mut actual, id, 1_000_000).is_err(), "reason{reason}");
        assert_eq!(actual, before);
    }
    let mut actual = original.clone();
    assert_eq!(
        set(&mut actual, ClipId(u64::MAX), 0),
        Err(EditError::NotFound)
    );
    assert_eq!(actual, original);
    // Existing Properties also permits Group pictures; the wrapper constant is
    // independent from every child curve and source-clock field.
    let mut child = Timeline::with_tracks(1);
    child.insert_clip(0, clip()).unwrap();
    actual.tracks[0].clips[0].source = ClipSource::Group(Box::new(Group::new(child)));
    actual.tracks[0].clips[0].source_len = Some(Time::from_millis(2000));
    actual.tracks[0].clips[0].transform.opacity = Animatable::constant(1.0);
    let mut expected = actual.clone();
    expected.tracks[0].clips[0].transform.opacity.value = 0.5;
    set(&mut actual, id, 500_000).unwrap();
    assert_eq!(actual, expected);
}
