use super::*;

const NONCE: [u8; 16] = [7; 16];
fn body() -> Vec<u8> {
    let mut out = b"CTP4WRD1".to_vec();
    out.extend(NONCE);
    out.extend(1_u32.to_le_bytes());
    out.extend(100_i64.to_le_bytes());
    out.extend(900_i64.to_le_bytes());
    out.extend(2_u32.to_le_bytes());
    out.extend("ü".as_bytes());
    out.extend(2_u32.to_le_bytes());
    for (id, point, bytes) in [(12_u32, 0_i64, &[0xc3][..]), (13, -1, &[0xbc][..])] {
        out.extend(0_u32.to_le_bytes());
        out.extend(100_i64.to_le_bytes());
        out.extend(1000_i64.to_le_bytes());
        out.extend(id.to_le_bytes());
        out.extend(point.to_le_bytes());
        out.extend(1_u32.to_le_bytes());
        out.extend(bytes);
    }
    out
}

#[test]
fn separate_word_frame_keeps_fragment_bytes_and_sentinel_without_utf8_decoding() {
    let result = parse(&body(), NONCE, 1000).unwrap();
    assert_eq!(result.segments[0].text, "ü");
    let tokens = result.tokens.unwrap();
    assert_eq!(tokens.len(), 2);
    assert_eq!(tokens[0].bytes, [0xc3]);
    assert_eq!(tokens[1].bytes, [0xbc]);
    assert_eq!(tokens[1].native_point_cs, -1);
    assert!(
        parse_result(&body(), NONCE).is_err(),
        "old result parser stays strict"
    );
    assert!(parse(&body(), [0; 16], 1000).is_err());
}

#[test]
fn word_result_refuses_truncation_trailing_bytes_bad_support_and_wrong_profile_ready() {
    let good = body();
    for cut in [0, 7, 24, 27, 49, good.len() - 1] {
        assert!(parse(&good[..cut], NONCE, 1000).is_err());
    }
    let mut trailing = good.clone();
    trailing.push(0);
    assert!(parse(&trailing, NONCE, 1000).is_err());
    assert!(parse(&good, NONCE, 999).is_err());
    assert!(parse(&good, NONCE, 320_001).is_err());
    let mut bad = good;
    // First token starts at54; raw point follows segment4+island16+id4.
    bad[78..86].copy_from_slice(&6_i64.to_le_bytes());
    assert!(
        parse(&bad, NONCE, 1000).is_err(),
        "960 samples exceeds900-sample island"
    );
    let mut ready = b"CTP4RDY1".to_vec();
    ready.extend(NONCE);
    ready.extend(hash32(ModelProfile::LargeV3TurboQ8.build_id()).unwrap());
    ready.extend(hash32(ModelProfile::LargeV3TurboQ8.model_sha()).unwrap());
    ready.extend(hash32(VAD_SHA).unwrap());
    for n in [16000_u32, 4, 1] {
        ready.extend(n.to_le_bytes());
    }
    ready.extend(b"en");
    let mut framed = 1_u32.to_le_bytes().to_vec();
    framed.extend((ready.len() as u32).to_le_bytes());
    framed.extend(ready);
    let mut observed = false;
    assert!(
        read_word_output(framed.as_slice(), NONCE, Language::English, 1000, || {
            observed = true
        })
        .is_err()
    );
    assert!(!observed, "wrong helper cannot authorize writing PCM");
}

#[test]
fn word_request_has_its_own_exact_twenty_second_limit() {
    let mut out = Vec::new();
    write_input_for_profile(
        &mut out,
        NONCE,
        &vec![0; 320_000],
        ModelProfile::TurboWordPoints,
    )
    .unwrap();
    assert_eq!(out.len(), 8 + 28 + 640_000);
    let mut refused = Vec::new();
    assert!(
        write_input_for_profile(
            &mut refused,
            NONCE,
            &vec![0; 320_001],
            ModelProfile::TurboWordPoints
        )
        .is_err()
    );
    assert!(refused.is_empty());
    assert_eq!(
        ModelProfile::TurboWordPoints.max_source_span_millis(),
        20_000
    );
    assert_ne!(
        ModelProfile::TurboWordPoints.helper_filename(),
        ModelProfile::LargeV3TurboQ8.helper_filename()
    );
    assert_eq!(
        ModelProfile::TurboWordPoints.model_sha(),
        ModelProfile::LargeV3TurboQ8.model_sha()
    );
}
