use super::*;

#[test]
fn old_input_logs_have_no_markers_and_new_records_recover_after_truncation() {
    let old = b"{\"kind\":\"header\",\"version\":1,\"width\":640,\"height\":480}\n";
    assert!(CursorTrack::parse(old.as_slice()).markers.is_empty());
    let mut bytes = Vec::new();
    {
        let mut writer = CursorWriter::new(&mut bytes, 640, 480).unwrap();
        for (seconds, label) in [(3.0, "Grüße"), (1.0, "Привет"), (1.0, "")] {
            writer
                .write(&CursorRecord::Marker {
                    t: Time::from_seconds(seconds),
                    label: label.into(),
                })
                .unwrap();
        }
        writer
            .write(&CursorRecord::Marker {
                t: Time(-1),
                label: "Invalid source time".into(),
            })
            .unwrap();
    }
    bytes.extend_from_slice(b"{\"kind\":\"marker\",\"t\":");
    let parsed = CursorTrack::parse(bytes.as_slice());
    assert_eq!(parsed.markers.len(), 3);
    assert_eq!(parsed.markers[0].t, Time::from_seconds(1.0));
    assert_eq!(parsed.markers[0].label, "Привет");
    assert_eq!(parsed.markers[1].label, "");
    assert_eq!(parsed.markers[2].label, "Grüße");
    assert_eq!(CursorTrack::parse_markers(bytes.as_slice()), parsed.markers);
}

#[test]
fn lightweight_recovery_skips_image_payloads_and_unknown_records() {
    let mut bytes = Vec::new();
    {
        let mut writer = CursorWriter::new(&mut bytes, 640, 480).unwrap();
        writer
            .write(&CursorRecord::Marker {
                t: Time::from_seconds(2.0),
                label: "Kept".into(),
            })
            .unwrap();
    }
    bytes.extend_from_slice(
        b"{\"kind\":\"image\",\"rgba\":\"invalid base64, deliberately ignored\"}\n\
          {\"kind\":\"future_extension\",\"t\":3,\"label\":\"Ignored\"}\n",
    );
    let markers = CursorTrack::parse_markers(bytes.as_slice());
    assert_eq!(markers.len(), 1);
    assert_eq!(markers[0].label, "Kept");
}
