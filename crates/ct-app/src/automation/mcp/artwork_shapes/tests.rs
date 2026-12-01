use super::*;
use crate::automation::protocol::*;

#[test]
fn artwork_shapes_wire_requires_raw_nullable_slots_and_closed_page_schema_without_widening_old_fields()
 {
    let wire = json!({"command":"inspect_artwork_shapes","clip":"18446744073709551615","layer_index":"18446744073709551615","offset":"18446744073709551615","limit":64});
    let valid: Command = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&valid).unwrap(), wire);
    let request = |command| Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command,
    };
    assert!(request(valid).validate().is_ok());
    for field in ["clip", "layer_index", "offset", "limit"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Command>(missing).is_err());
    }
    for (field, value) in [
        ("clip", json!(1)),
        ("clip", json!("01")),
        ("layer_index", json!(0)),
        ("layer_index", json!("-1")),
        ("layer_index", json!("00")),
        ("offset", json!("18446744073709551616")),
        ("limit", json!(1.0)),
        ("limit", json!("1")),
        ("shape_index", json!("0")),
        ("stroke", json!(false)),
    ] {
        let mut invalid = wire.clone();
        invalid[field] = value;
        assert!(serde_json::from_value::<Command>(invalid).is_err());
    }
    for (field, value) in [
        ("clip", json!("0")),
        ("limit", json!(0)),
        ("limit", json!(65)),
    ] {
        let mut invalid = wire.clone();
        invalid[field] = value;
        assert_eq!(
            request(serde_json::from_value(invalid).unwrap())
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    let paint = json!({"original":[0,1,254,255],"override_color":null,"has_gradient":true});
    let row = json!({"shape_index":"64","fill":paint,"stroke":null});
    let inspection = json!({"document":{"token":"owned-artwork-shapes-fixture","instance":"1","epoch":"2","revision":"3","focus":[]},"clip":"4","layer_count":"2","layer_index":"1","shape_count":"137","shapes":[row],"next_offset":null});
    let decoded: ArtworkShapesInspection = serde_json::from_value(inspection.clone()).unwrap();
    let outcome = Outcome::ArtworkShapesInfo {
        inspection: decoded,
    };
    let encoded = serde_json::to_value(&outcome).unwrap();
    assert_eq!(
        encoded,
        json!({"kind":"artwork_shapes_info","inspection":inspection})
    );
    assert_eq!(serde_json::from_value::<Outcome>(encoded).unwrap(), outcome);
    for field in inspection.as_object().unwrap().keys() {
        let mut missing = inspection.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ArtworkShapesInspection>(missing).is_err());
    }
    for field in ["shape_index", "fill", "stroke"] {
        let mut missing = row.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ArtworkShapeInfo>(missing).is_err());
    }
    for field in ["original", "override_color", "has_gradient"] {
        let mut missing = paint.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ArtworkPaintInfo>(missing).is_err());
    }
    for color in [
        json!([]),
        json!([1, 2, 3]),
        json!([1, 2, 3, 4, 5]),
        json!([256, 0, 0, 0]),
        json!([-1, 0, 0, 0]),
        json!([1.0, 2, 3, 4]),
        json!("#00000000"),
    ] {
        for field in ["original", "override_color"] {
            let mut invalid = paint.clone();
            invalid[field] = color.clone();
            assert!(serde_json::from_value::<ArtworkPaintInfo>(invalid).is_err());
        }
    }
    let mut extra = paint.clone();
    extra["opacity"] = json!(1);
    assert!(serde_json::from_value::<ArtworkPaintInfo>(extra).is_err());
    let mut extra = row;
    extra["path"] = json!([]);
    assert!(serde_json::from_value::<ArtworkShapeInfo>(extra).is_err());
    let mut extra = inspection;
    extra["sampled"] = json!(false);
    assert!(serde_json::from_value::<ArtworkShapesInspection>(extra).is_err());
    let mut override_paint = paint;
    override_paint["override_color"] = json!([1, 2, 3, 4]);
    assert_eq!(
        serde_json::to_value(
            serde_json::from_value::<ArtworkPaintInfo>(override_paint.clone()).unwrap()
        )
        .unwrap(),
        override_paint
    );
    assert!(
        serde_json::from_value::<ArtworkShapeInfo>(
            json!({"shape_index":"0","fill":null,"stroke":null})
        )
        .is_ok()
    );

    let mut tool = json!({"inputSchema":{"properties":{
        "document":{"anyOf":[{"type":"null"},{"type":"object","old":true}]},
        "command":{"description":"old help","properties":{"clip":super::super::unsigned_schema(),"layer_index":{"old":"layer"},"offset":super::super::unsigned_schema(),"limit":{"type":"integer","minimum":1,"maximum":64},"operations":{"items":{"properties":{"stroke":{"old":true},"color":{"old":true}}}}},"allOf":[{"old":true}]}
    },"allOf":[{"old":"root"}]}});
    let previous = tool.clone();
    extend(&mut tool);
    describe(&mut tool);
    let command = &tool["inputSchema"]["properties"]["command"];
    let old = &previous["inputSchema"]["properties"]["command"];
    for (field, value) in old["properties"].as_object().unwrap() {
        assert_eq!(&command["properties"][field], value);
    }
    assert_eq!(command["allOf"][0], old["allOf"][0]);
    let branch = &command["allOf"][1]["then"];
    assert_eq!(
        branch["required"],
        json!(["command", "clip", "layer_index", "offset", "limit"])
    );
    assert_eq!(branch["additionalProperties"], false);
    assert_eq!(branch["properties"].as_object().unwrap().len(), 5);
    assert_eq!(branch["properties"]["clip"]["pattern"], "^[1-9][0-9]*$");
    for field in ["layer_index", "offset"] {
        assert_eq!(branch["properties"][field], super::super::unsigned_schema());
    }
    assert_eq!(
        branch["properties"]["limit"],
        json!({"type":"integer","minimum":1,"maximum":64})
    );
    assert_eq!(
        tool["inputSchema"]["allOf"][0],
        previous["inputSchema"]["allOf"][0]
    );
    assert_eq!(
        tool["inputSchema"]["allOf"][1]["then"]["required"],
        json!(["document"])
    );
    assert_eq!(
        tool["inputSchema"]["allOf"][1]["then"]["properties"]["document"],
        previous["inputSchema"]["properties"]["document"]["anyOf"][1]
    );
    assert!(
        command["description"]
            .as_str()
            .unwrap()
            .starts_with("old help ")
    );
    let real = super::super::tool();
    let command = &real["inputSchema"]["properties"]["command"];
    assert!(
        command["properties"]["command"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("inspect_artwork_shapes"))
    );
    assert!(
        command["allOf"]
            .as_array()
            .unwrap()
            .iter()
            .any(|rule| rule["if"]["properties"]["command"]["const"] == "inspect_artwork_shapes")
    );
    assert!(
        Capabilities::default()
            .commands
            .iter()
            .any(|tag| tag == "inspect_artwork_shapes")
    );
}
