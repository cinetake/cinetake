//! Strict paused-seek DTO, independent of runtime range/player/owner admission.
use crate::automation::protocol::*;
use serde_json::json;

#[test]
fn seek_wire_uses_exact_tick_strings_and_requires_complete_typed_outcome() {
    let doc = DocumentRef {
        token: "owned".into(),
        instance: U64(1),
        epoch: U64(2),
        revision: U64(3),
        focus: vec![U64(4)],
    };
    for time in [0, 1, i64::MAX] {
        let wire = json!({"version":API_VERSION,"sequence":"1","document":doc,"command":{"command":"seek","time":time.to_string()}});
        let request: Request = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&request).unwrap(), wire);
        assert!(request.validate().is_ok());
    }
    for time in [-1, i64::MIN] {
        let request:Request=serde_json::from_value(json!({"version":API_VERSION,"sequence":"1","document":doc,"command":{"command":"seek","time":time.to_string()}})).unwrap();
        assert_eq!(request.validate().unwrap_err().code, Code::InvalidRequest);
    }
    for command in [
        json!({"command":"seek"}),
        json!({"command":"seek","time":0}),
        json!({"command":"seek","time":"-0"}),
        json!({"command":"seek","time":"+1"}),
        json!({"command":"seek","time":"01"}),
        json!({"command":"seek","time":"1.0"}),
        json!({"command":"seek","time":"9223372036854775808"}),
        json!({"command":"seek","time":"0","play":true}),
    ] {
        assert!(serde_json::from_value::<Command>(command).is_err());
    }
    for changed in [false, true] {
        let outcome = Outcome::Seeked {
            document: doc.clone(),
            time: I64(1),
            changed,
        };
        let wire = json!({"kind":"seeked","document":doc,"time":"1","changed":changed});
        assert_eq!(serde_json::to_value(&outcome).unwrap(), wire);
        assert_eq!(serde_json::from_value::<Outcome>(wire).unwrap(), outcome);
    }
    for outcome in [
        json!({"kind":"seeked","time":"1","changed":true}),
        json!({"kind":"seeked","document":doc,"changed":true}),
        json!({"kind":"seeked","document":doc,"time":"1"}),
        json!({"kind":"seeked","document":doc,"time":1,"changed":true}),
    ] {
        assert!(serde_json::from_value::<Outcome>(outcome).is_err());
    }
    for tag in ["seek", "select_clips", "edit_batch", "inspect"] {
        assert!(
            Capabilities::default()
                .commands
                .iter()
                .any(|command| command == tag)
        );
    }
    assert!(
        serde_json::from_value::<Command>(json!({"command":"select_clips","clips":[]})).is_ok()
    );
}
