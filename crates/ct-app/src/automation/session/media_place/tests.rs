//! The new command is string-only, closed and nonnegative before placement work.
use super::*;
use serde_json::json;

#[test]
fn place_media_wire_requires_all_ids_and_exact_nonnegative_root_ticks() {
    let valid = json!({"command":"place_media", "media":"18446744073709551615",
        "track":"9007199254740993", "at":"9223372036854775807"});
    let command: Command = serde_json::from_value(valid.clone()).unwrap();
    assert_eq!(serde_json::to_value(&command).unwrap(), valid);
    let mut request = Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command,
    };
    request.validate().unwrap(); // A checked end/free span still belongs to model admission.
    for field in ["media", "track", "at"] {
        let mut missing = valid.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Command>(missing).is_err());
        for bad in [
            json!(null),
            json!(1),
            json!(1.5),
            json!("01"),
            json!("+1"),
            json!("1.0"),
        ] {
            let mut malformed = valid.clone();
            malformed[field] = bad;
            assert!(serde_json::from_value::<Command>(malformed).is_err());
        }
    }
    for value in ["-0", "9223372036854775808"] {
        let mut malformed = valid.clone();
        malformed["at"] = json!(value);
        assert!(serde_json::from_value::<Command>(malformed).is_err());
    }
    let mut unknown = valid;
    unknown["path"] = json!("unavailable.bmp");
    assert!(serde_json::from_value::<Command>(unknown).is_err());
    request.command = Command::PlaceMedia {
        media: U64(1),
        track: U64(1),
        at: I64(-1),
    };
    assert_eq!(request.validate().unwrap_err().code, Code::InvalidEdit);
    assert!(
        Capabilities::default()
            .commands
            .iter()
            .any(|s| s == "place_media")
    );
    let result = Outcome::MediaPlaced {
        document: DocumentRef {
            token: "bounded-document-token".into(),
            instance: U64(1),
            epoch: U64(2),
            revision: U64(3),
            focus: Vec::new(),
        },
        media: U64(u64::MAX),
        track: U64(7),
        clip: U64(9),
        start: I64(1),
        duration: I64(5_000),
    };
    let wire = serde_json::to_value(&result).unwrap();
    assert_eq!(wire["kind"], "media_placed");
    assert_eq!(wire["start"], "1");
    assert_eq!(wire["duration"], "5000");
    assert_eq!(serde_json::from_value::<Outcome>(wire).unwrap(), result);
}
