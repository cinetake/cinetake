//! Unexecuted parser witnesses; these do not replace actual child lifecycle tests.
use super::*;
use std::cell::Cell;

const NONCE: [u8; 16] = [0x6b; 16];
fn ready_body() -> Vec<u8> {
    let mut result = b"CTP4RDY1".to_vec();
    result.extend_from_slice(&NONCE);
    for hash in [release_identity::BUILD_ID, MODEL_SHA, VAD_SHA] {
        result.extend_from_slice(&hash32(hash).unwrap());
    }
    for n in [16000_u32, 4, 1] {
        result.extend_from_slice(&n.to_le_bytes());
    }
    result.extend_from_slice(b"de");
    result
}
fn wire(kind: u32, body: &[u8]) -> Vec<u8> {
    let mut result = kind.to_le_bytes().to_vec();
    result.extend_from_slice(&(body.len() as u32).to_le_bytes());
    result.extend_from_slice(body);
    result
}
fn result_body(segments: &[(i64, i64, &[u8])]) -> Vec<u8> {
    let mut result = b"CTP4RES1".to_vec();
    result.extend_from_slice(&NONCE);
    result.extend_from_slice(&(segments.len() as u32).to_le_bytes());
    for (start, end, text) in segments {
        result.extend_from_slice(&start.to_le_bytes());
        result.extend_from_slice(&end.to_le_bytes());
        result.extend_from_slice(&(text.len() as u32).to_le_bytes());
        result.extend_from_slice(text);
    }
    result
}
fn reply(body: &[u8]) -> Vec<u8> {
    let mut result = wire(1, &ready_body());
    result.extend_from_slice(&wire(2, body));
    result
}
#[test]
fn wire_preserves_exact_sample_endpoints_unicode_order_and_raw_invalidity_for_mapper() {
    let bytes = reply(&result_body(&[
        (1, 161, " 日本語\nß ".as_bytes()),
        (-1, 0, b"bad"),
        (30, 30, b"point"),
    ]));
    let ready = Cell::new(false);
    let got = read_output(Cursor::new(bytes), NONCE, Language::German, || {
        ready.set(true)
    })
    .unwrap();
    assert!(ready.get());
    assert_eq!(got.len(), 3);
    assert_eq!((got[0].start_sample, got[0].end_sample), (1, 161));
    assert_eq!(got[0].text, " 日本語\nß ");
    assert_eq!((got[1].start_sample, got[1].end_sample), (-1, 0));
    assert_eq!((got[2].start_sample, got[2].end_sample), (30, 30));
}
#[test]
fn wire_requires_matching_nonce_build_models_clock_mode_and_language_before_ready() {
    for index in [0, 8, 24, 56, 88, 120, 124, 128, 132] {
        let mut body = ready_body();
        body[index] ^= 1;
        let mut bytes = wire(1, &body);
        bytes.extend_from_slice(&wire(2, &result_body(&[])));
        let called = Cell::new(false);
        assert!(
            read_output(Cursor::new(bytes), NONCE, Language::German, || called
                .set(true))
            .is_err()
        );
        assert!(!called.get(), "index {index}");
    }
}
#[test]
fn wire_accepts_empty_silence_but_refuses_trailing_bytes_or_second_reply() {
    let clean = reply(&result_body(&[]));
    assert!(
        read_output(Cursor::new(&clean), NONCE, Language::German, || {})
            .unwrap()
            .is_empty()
    );
    for suffix in [vec![0], wire(2, &result_body(&[]))] {
        let mut bytes = clean.clone();
        bytes.extend(suffix);
        assert!(read_output(Cursor::new(bytes), NONCE, Language::German, || {}).is_err());
    }
    let mut body = result_body(&[]);
    body.push(0);
    assert!(read_output(Cursor::new(reply(&body)), NONCE, Language::German, || {}).is_err());
}
#[test]
fn wire_refuses_truncated_frames_and_oversized_headers_before_body() {
    let bytes = reply(&result_body(&[(0, 160, b"text")]));
    for length in 0..bytes.len() {
        assert!(
            read_output(
                Cursor::new(&bytes[..length]),
                NONCE,
                Language::German,
                || {}
            )
            .is_err(),
            "length {length}"
        );
    }
    for (kind, size) in [
        (1_u32, 135_u32),
        (2, MAX_RESULT as u32 + 1),
        (4, 513),
        (999, 0),
    ] {
        let mut header = kind.to_le_bytes().to_vec();
        header.extend_from_slice(&size.to_le_bytes());
        assert!(frame(&mut Cursor::new(header)).is_err());
    }
}
#[test]
fn wire_refuses_result_nonce_invalid_utf8_and_metadata_budgets() {
    let mut wrong = result_body(&[]);
    wrong[8] ^= 1;
    assert!(parse_result(&wrong, NONCE).is_err());
    assert!(parse_result(&result_body(&[(0, 1, &[0xff])]), NONCE).is_err());
    let mut count = result_body(&[]);
    count[24..28].copy_from_slice(&4097_u32.to_le_bytes());
    assert!(parse_result(&count, NONCE).is_err());
    let long = vec![b'x'; MAX_ONE_TEXT + 1];
    assert!(parse_result(&result_body(&[(0, 1, &long)]), NONCE).is_err());
    let text = vec![b'x'; MAX_ONE_TEXT];
    let mut rows = vec![(0, 1, text.as_slice()); 16];
    assert_eq!(parse_result(&result_body(&rows), NONCE).unwrap().len(), 16);
    rows.push((0, 1, b"x"));
    assert!(parse_result(&result_body(&rows), NONCE).is_err());
}
#[test]
fn request_is_exact_little_endian_pcm16_with_explicit_nonce_count_and_no_wav_file() {
    let mut output = Vec::new();
    write_input(&mut output, NONCE, &[i16::MIN, -1, 0, 1, i16::MAX]).unwrap();
    assert_eq!(&output[..8], &[3, 0, 0, 0, 38, 0, 0, 0]);
    assert_eq!(&output[8..16], b"CTP4REQ1");
    assert_eq!(&output[16..32], &NONCE);
    assert_eq!(&output[32..36], &[5, 0, 0, 0]);
    assert_eq!(&output[36..], &[0, 128, 255, 255, 0, 0, 1, 0, 255, 127]);
    assert!(write_input(Vec::new(), NONCE, &[]).is_err());
    assert!(write_input(Vec::new(), NONCE, &vec![0; MAX_FRAMES + 1]).is_err());
}
