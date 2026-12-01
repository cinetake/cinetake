use crate::automation::protocol::{Command, Edit, Request, U64};
use ct_model::{Clip, ClipSource, Time};
use serde_json::json;

#[test]
fn rename_clip_name_is_required_nullable_without_changing_option_or_project_compatibility() {
    for name in [
        None,
        Some(String::new()),
        Some("  Literal <name>&界\n ".into()),
    ] {
        let edit = Edit::RenameClip {
            clip: U64(u64::MAX),
            name: name.clone(),
        };
        let wire = json!({"edit":"rename_clip","clip":"18446744073709551615","name":name});
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        assert_eq!(serde_json::from_value::<Edit>(wire).unwrap(), edit);
    }
    for malformed in [
        json!({"edit":"rename_clip","clip":"1"}),
        json!({"edit":"rename_clip","clip":"1","name":false}),
        json!({"edit":"rename_clip","clip":"1","name":1}),
        json!({"edit":"rename_clip","clip":"1","name":[]}),
        json!({"edit":"rename_clip","clip":"1","name":{}}),
        json!({"edit":"rename_clip","clip":"1","name":null,"extra":true}),
    ] {
        assert!(serde_json::from_value::<Edit>(malformed).is_err());
    }
    let request: Request = serde_json::from_value(json!({
        "version":1,"sequence":"1","command":{"command":"capabilities"}
    }))
    .unwrap();
    assert_eq!(
        request.document, None,
        "other existing optional fields are unchanged"
    );
    assert_eq!(request.command, Command::Capabilities {});
    let clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([1, 2, 3, 255]),
        Time::ZERO,
        None,
    );
    let mut saved = serde_json::to_value(&clip).unwrap();
    saved.as_object_mut().unwrap().remove("name");
    assert_eq!(
        serde_json::from_value::<Clip>(saved).unwrap(),
        clip,
        "saved model Clip.name remains optional and default-compatible"
    );
}
