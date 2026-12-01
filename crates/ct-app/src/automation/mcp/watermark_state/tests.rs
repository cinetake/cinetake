use super::*;
use crate::automation::protocol::*;
use ct_model::project::Anchor;

#[test]
fn watermark_state_wire_is_strict_closed_and_keeps_numeric_anchor_rules() {
    for (tag, model) in [
        ("top_left", Anchor::TopLeft),
        ("top_right", Anchor::TopRight),
        ("bottom_left", Anchor::BottomLeft),
        ("bottom_right", Anchor::BottomRight),
        ("center", Anchor::Center),
    ] {
        let anchor: WatermarkAnchor = serde_json::from_value(json!(tag)).unwrap();
        assert_eq!(Anchor::from(anchor), model);
        assert_eq!(WatermarkAnchor::from(model), anchor);
        let wire = json!({"edit":"set_watermark_anchor","watermark_anchor":tag});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    }
    for enabled in [true, false] {
        let wire = json!({"edit":"set_watermark_enabled","enabled":enabled});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    }
    for bad in [
        json!({"edit":"set_watermark_enabled"}),
        json!({"edit":"set_watermark_enabled","enabled":"false"}),
        json!({"edit":"set_watermark_enabled","enabled":0}),
        json!({"edit":"set_watermark_enabled","enabled":null}),
        json!({"edit":"set_watermark_anchor"}),
        json!({"edit":"set_watermark_anchor","anchor":"top_left"}),
        json!({"edit":"set_watermark_anchor","watermark_anchor":"TopLeft"}),
        json!({"edit":"set_watermark_anchor","watermark_anchor":{"top_left":null}}),
        json!({"edit":"set_watermark_anchor","watermark_anchor":null}),
        json!({"edit":"clear_watermark","enabled":false}),
        json!({"edit":"clear_watermark","path":"watermark.bmp"}),
        json!({"edit":"set_watermark_enabled","enabled":true,"path":"watermark.bmp"}),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let clear: Edit = serde_json::from_value(json!({"edit":"clear_watermark"})).unwrap();
    assert_eq!(clear, Edit::ClearWatermark {});
    for result in [
        EditResult::SetWatermarkEnabled {},
        EditResult::SetWatermarkAnchor {},
        EditResult::ClearWatermark {},
    ] {
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
    }
    let mut schema = json!({"properties":{"anchor":{"type":"string","pattern":"^(0|[1-9][0-9]*)$"},"enabled":{"old":true}},"allOf":[{"old":true}]});
    let before = schema.clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], before["properties"]);
    assert_eq!(schema["allOf"][0], before["allOf"][0]);
    for (index, (tag, required)) in [
        ("set_watermark_enabled", json!(["edit", "enabled"])),
        ("set_watermark_anchor", json!(["edit", "watermark_anchor"])),
        ("clear_watermark", json!(["edit"])),
    ]
    .into_iter()
    .enumerate()
    {
        let rule = &schema["allOf"][index + 1]["then"];
        assert_eq!(rule["required"], required);
        assert_eq!(rule["additionalProperties"], false);
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&tag.to_owned())
        );
    }
    assert_eq!(
        schema["allOf"][2]["then"]["properties"]["watermark_anchor"]["enum"],
        json!([
            "top_left",
            "top_right",
            "bottom_left",
            "bottom_right",
            "center"
        ])
    );
}
