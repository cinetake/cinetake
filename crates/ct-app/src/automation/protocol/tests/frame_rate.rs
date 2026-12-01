use super::*;

#[test]
fn inspection_frame_rate_legacy_omission_and_required_rational_strings_are_exact() {
    let legacy = json!({
        "document":{"token":"legacy-inspection-rate","instance":"1","epoch":"0","revision":"0","focus":[]},
        "name":"Legacy project","dirty":false,"canvas":[1920,1080],
        "clip_count":"0","marker_count":"0","clips":[],"markers":[],
        "next_clip_offset":null,"next_marker_offset":null,"selected_clips":[],
        "selection_truncated":false,"scope_locked":false,"busy":false,
        "can_undo":false,"can_redo":false
    });
    let old: Inspection = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(
        old.frame_rate, None,
        "older missing rate is unavailable, never default30 or a media rate"
    );
    assert_eq!(
        serde_json::to_value(&old).unwrap(),
        legacy,
        "all old fields remain and missing new state stays omitted"
    );
    for (num, den) in [
        (30_000u64, 1001),
        (60_000, 2002),
        (0, 0),
        (u64::from(u32::MAX), u64::from(u32::MAX)),
    ] {
        let value = json!({"num":num.to_string(),"den":den.to_string()});
        let rate: FrameRateInfo = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(
            rate,
            FrameRateInfo {
                num: U64(num),
                den: U64(den)
            }
        );
        assert_eq!(serde_json::to_value(rate).unwrap(), value);
        let mut wire = legacy.clone();
        wire["frame_rate"] = value;
        let parsed: Inspection = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(parsed.frame_rate, Some(rate));
        assert_eq!(parsed.canvas, [1920, 1080]);
        assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
    }
    for malformed in [
        json!({}),
        json!({"num":"30000"}),
        json!({"den":"1001"}),
        json!({"num":30000,"den":"1001"}),
        json!({"num":"30000","den":1001.0}),
        json!({"num":"030000","den":"1001"}),
        json!({"num":"30000","den":"01001"}),
        json!({"num":"3e4","den":"1001"}),
        json!({"num":"30000","den":"-1"}),
        json!({"num":"30000","den":null}),
        json!({"num":"18446744073709551616","den":"1001"}),
        json!({"num":"30000","den":"1001","fps":"29.97"}),
    ] {
        assert!(serde_json::from_value::<FrameRateInfo>(malformed).is_err());
    }
    let mut unavailable = legacy;
    unavailable["frame_rate"] = json!(null);
    assert_eq!(
        serde_json::from_value::<Inspection>(unavailable)
            .unwrap()
            .frame_rate,
        None
    );
}
