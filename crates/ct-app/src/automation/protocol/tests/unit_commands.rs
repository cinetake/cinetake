//! Empty request commands keep their exact wire form and reject extra members.
use super::*;

#[test]
fn four_parameterless_commands_keep_exact_wire_and_refuse_unknown_missing_or_noncanonical_data() {
    for (name, value) in [
        ("capabilities", Command::Capabilities {}),
        ("grants", Command::Grants {}),
        ("undo", Command::Undo {}),
        ("redo", Command::Redo {}),
    ] {
        let wire = json!({"command":name});
        assert_eq!(serde_json::to_value(&value).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<Command>(wire.clone()).unwrap(),
            value
        );
        let request = json!({"version":API_VERSION,"sequence":"1","document":null,"command":wire});
        let parsed = decode_request(&serde_json::to_vec(&request).unwrap()).unwrap();
        assert_eq!(parsed.command, value);
        assert_eq!(serde_json::to_value(parsed).unwrap(), request);
        for (field, extra) in [
            ("clip", json!("1")),
            ("path", json!("not-authorized.ctproj")),
            ("force", json!(false)),
            ("extra", json!(null)),
        ] {
            let mut bad = request.clone();
            bad["command"][field] = extra;
            assert!(
                serde_json::from_value::<Command>(bad["command"].clone()).is_err(),
                "{name}/{field}"
            );
            assert_eq!(
                decode_request(&serde_json::to_vec(&bad).unwrap())
                    .unwrap_err()
                    .code,
                Code::InvalidRequest,
                "{name}/{field}"
            );
        }
        for field in ["version", "sequence", "command"] {
            let mut bad = request.clone();
            bad.as_object_mut().unwrap().remove(field);
            assert_eq!(
                decode_request(&serde_json::to_vec(&bad).unwrap())
                    .unwrap_err()
                    .code,
                Code::InvalidRequest,
                "missing {field}"
            );
        }
        for sequence in [json!(1), json!("01"), json!("+1"), json!("-1")] {
            let mut bad = request.clone();
            bad["sequence"] = sequence;
            assert_eq!(
                decode_request(&serde_json::to_vec(&bad).unwrap())
                    .unwrap_err()
                    .code,
                Code::InvalidRequest
            );
        }
    }
    for invalid in [
        json!({}),
        json!({"command":null}),
        json!({"command":"Undo"}),
        json!({"command":"unknown"}),
        json!("undo"),
    ] {
        assert!(serde_json::from_value::<Command>(invalid).is_err());
    }
}
