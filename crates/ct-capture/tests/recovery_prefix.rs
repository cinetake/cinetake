use ct_model::cursor::CursorTrack;

fn recovered(bytes: &[u8]) -> CursorTrack {
    let mut copied = Vec::new();
    ct_capture::recovery::copy_cursor_prefix(
        bytes,
        &mut copied,
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap();
    CursorTrack::parse(copied.as_slice())
}

#[test]
fn recovery_stops_at_a_damaged_line() {
    let bytes = b"{\"kind\":\"header\",\"version\":1,\"width\":64,\"height\":48}\n\
        {\"kind\":\"key\",\"t\":0,\"keys\":\"A\"}\n\
        damaged\n\
        {\"kind\":\"key\",\"t\":1,\"keys\":\"B\"}\n";
    let track = recovered(bytes);
    assert_eq!(track.keys.len(), 1);
    assert_eq!(track.keys[0].keys, "A");
}

#[test]
fn recovery_ignores_an_unterminated_record_even_when_its_json_is_valid() {
    let bytes = b"{\"kind\":\"header\",\"version\":1,\"width\":64,\"height\":48}\n\
        {\"kind\":\"key\",\"t\":0,\"keys\":\"A\"}";
    assert!(recovered(bytes).keys.is_empty());
}

#[test]
fn recovery_bounds_records_and_rejects_invalid_headers_without_publishing_data() {
    use std::sync::atomic::AtomicBool;
    for bytes in [
        b"".as_slice(),
        b"{\"kind\":\"header\",\"version\":99,\"width\":64,\"height\":48}\n",
        b"{\"kind\":\"key\",\"t\":0,\"keys\":\"A\"}\n",
    ] {
        let mut output = Vec::new();
        assert!(
            ct_capture::recovery::copy_cursor_prefix(bytes, &mut output, &AtomicBool::new(false))
                .is_err()
        );
        assert!(output.is_empty());
    }
    let mut bytes = b"{\"kind\":\"header\",\"version\":1,\"width\":64,\"height\":48}\n".to_vec();
    let prefix = bytes.clone();
    bytes.extend(std::iter::repeat_n(b'x', 16 * 1024 * 1024 + 2));
    let mut output = Vec::new();
    let result = ct_capture::recovery::copy_cursor_prefix(
        bytes.as_slice(),
        &mut output,
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(result.truncated);
    assert_eq!(output, prefix);
}

#[test]
fn cancelling_a_prefix_copy_writes_nothing() {
    let mut output = Vec::new();
    let result = ct_capture::recovery::copy_cursor_prefix(
        b"anything".as_slice(),
        &mut output,
        &std::sync::atomic::AtomicBool::new(true),
    );
    assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::Interrupted);
    assert!(output.is_empty());
}

#[test]
fn corrupt_image_dimensions_cannot_overflow_the_prefix_validator() {
    let header = b"{\"kind\":\"header\",\"version\":1,\"width\":64,\"height\":48}\n";
    let mut bytes = header.to_vec();
    bytes.extend_from_slice(b"{\"kind\":\"image\",\"id\":1,\"width\":4294967295,\"height\":4294967295,\"hotspot\":[0,0],\"rgba\":\"\"}\n");
    let mut output = Vec::new();
    let result = ct_capture::recovery::copy_cursor_prefix(
        bytes.as_slice(),
        &mut output,
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap();
    assert!(result.truncated);
    assert_eq!(output, header);
}
