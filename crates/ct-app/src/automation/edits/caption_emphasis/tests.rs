use super::*;
use crate::automation::protocol::{CaptionEmphasis, CaptionInfo, Edit, EditResult, U64};
use ct_model::Time;
use ct_model::captions::{CaptionFade, CaptionFormat, CaptionTypewriter};
use serde_json::json;

#[test]
fn caption_emphasis_required_flags_raw_read_and_exact_field_only_edits() {
    let valid = json!({"edit":"set_caption_emphasis","caption":"1","bold":true,"italic":false});
    let edit: Edit = serde_json::from_value(valid.clone()).unwrap();
    assert_eq!(serde_json::to_value(edit).unwrap(), valid);
    for invalid in [
        json!({"edit":"set_caption_emphasis","caption":"1","bold":true}),
        json!({"edit":"set_caption_emphasis","caption":"1","italic":false}),
        json!({"edit":"set_caption_emphasis","caption":"1","bold":"true","italic":false}),
        json!({"edit":"set_caption_emphasis","caption":"1","bold":true,"italic":false,"size":99}),
    ] {
        assert!(serde_json::from_value::<Edit>(invalid).is_err());
    }
    for invalid in [
        json!({"bold":true}),
        json!({"italic":true}),
        json!({"bold":false,"italic":null}),
        json!({"bold":true,"italic":false,"weight":700}),
    ] {
        assert!(serde_json::from_value::<CaptionEmphasis>(invalid).is_err());
    }
    let legacy = json!({"id":"1","start":"0","end":"705600000","text":"literal","text_truncated":false,"has_fade":false,"has_typewriter":false});
    let old: CaptionInfo = serde_json::from_value(legacy).unwrap();
    assert_eq!(
        old.emphasis, None,
        "old absence does not synthesize false flags"
    );
    assert_eq!(
        serde_json::to_value(EditResult::SetCaptionEmphasis { caption: U64(1) }).unwrap(),
        json!({"edit":"set_caption_emphasis","caption":"1"})
    );
    let mut lane = CaptionTrack::parse(
        "1\n00:00:00,100 --> 00:00:01,000\nLiteral\n\n2\n00:00:01,100 --> 00:00:02,000\nOther\n",
        CaptionFormat::Srt,
    )
    .unwrap();
    let id = lane.cues[0].id;
    lane.cues[0].style.text.font = "Generated font request".into();
    lane.cues[0].style.text.italic = true;
    lane.cues[0].style.text.size = 37.25;
    lane.cues[0].fade = Some(
        CaptionFade::with_durations(
            Time::from_millis(900),
            Time::from_millis(50),
            Time::from_millis(70),
        )
        .unwrap(),
    );
    lane.cues[0].typewriter = Some(
        CaptionTypewriter::with_reveal_duration(Time::from_millis(900), Time::from_millis(300))
            .unwrap(),
    );
    let original = lane.clone();
    let mut expected = original.clone();
    expected.cues[0].style.text.bold = true;
    expected.cues[0].style.text.italic = false;
    set(&mut lane, id, true, false).unwrap();
    assert_eq!(
        lane, expected,
        "all text/style/times/curves/import metadata and other cues preserved"
    );
    set(&mut lane, id, true, false).unwrap();
    assert_eq!(lane, expected);
    assert!(set(&mut lane, CaptionId(u64::MAX), false, false).is_err());
    assert_eq!(lane, expected);
    lane.cues.push(lane.cues[0].clone());
    let duplicate = lane.clone();
    assert!(set(&mut lane, id, false, false).is_err());
    assert_eq!(
        lane, duplicate,
        "ambiguous saved IDs never mutate the first matching cue"
    );
}
