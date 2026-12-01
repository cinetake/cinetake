use super::*;
use crate::automation::protocol::*;

#[test]
fn svg_gradient_color_wire_required_nulls_opaque_exact_addresses_and_closed_mcp_preserve_old_schemas()
 {
    let read = json!({"command":"inspect_svg_gradient_stops","clip":"18446744073709551615","shape_index":"18446744073709551615","stroke":false,"offset":"18446744073709551615","limit":64});
    let set = json!({"edit":"set_svg_gradient_stop_color","clip":"1","shape_index":"0","stroke":true,"stop_index":"18446744073709551615","color":[0,1,254,255]});
    let reset = json!({"edit":"reset_svg_gradient_stop_color","clip":"1","shape_index":"0","stroke":false,"stop_index":"0"});
    let request = |command| Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command,
    };
    let decoded: Command = serde_json::from_value(read.clone()).unwrap();
    assert_eq!(serde_json::to_value(&decoded).unwrap(), read);
    assert!(request(decoded).validate().is_ok());
    for field in ["clip", "shape_index", "stroke", "offset", "limit"] {
        let mut missing = read.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Command>(missing).is_err());
    }
    for (field, value) in [
        ("clip", json!(1)),
        ("shape_index", json!("01")),
        ("stroke", json!(0)),
        ("offset", json!("18446744073709551616")),
        ("limit", json!(1.0)),
        ("stop_index", json!("0")),
    ] {
        let mut invalid = read.clone();
        invalid[field] = value;
        assert!(serde_json::from_value::<Command>(invalid).is_err());
    }
    for (field, value) in [
        ("clip", json!("0")),
        ("limit", json!(0)),
        ("limit", json!(65)),
    ] {
        let mut invalid = read.clone();
        invalid[field] = value;
        assert_eq!(
            request(serde_json::from_value(invalid).unwrap())
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    for wire in [&set, &reset] {
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), *wire);
        assert!(
            request(Command::EditBatch {
                operations: vec![edit]
            })
            .validate()
            .is_ok()
        );
        for field in wire.as_object().unwrap().keys() {
            let mut missing = wire.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        for (field, value) in [
            ("clip", json!(1)),
            ("shape_index", json!("-1")),
            ("stop_index", json!("00")),
            ("stop_index", json!("18446744073709551616")),
            ("stroke", json!("false")),
            ("layer_index", json!("0")),
        ] {
            let mut invalid = wire.clone();
            invalid[field] = value;
            assert!(serde_json::from_value::<Edit>(invalid).is_err());
        }
        let mut zero = wire.clone();
        zero["clip"] = json!("0");
        assert_eq!(
            request(Command::EditBatch {
                operations: vec![serde_json::from_value(zero).unwrap()]
            })
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
    }
    for color in [
        json!(null),
        json!([]),
        json!([1, 2, 3]),
        json!([1, 2, 3, 4, 5]),
        json!([256, 0, 0, 255]),
        json!([-1, 0, 0, 255]),
        json!([1.0, 2, 3, 255]),
        json!("#000000"),
    ] {
        let mut invalid = set.clone();
        invalid["color"] = color;
        assert!(serde_json::from_value::<Edit>(invalid).is_err());
    }
    let mut alpha = set.clone();
    alpha["color"] = json!([1, 2, 3, 254]);
    assert_eq!(
        request(Command::EditBatch {
            operations: vec![serde_json::from_value(alpha).unwrap()]
        })
        .validate()
        .unwrap_err()
        .code,
        Code::InvalidEdit
    );
    let mut extra = reset.clone();
    extra["color"] = json!([1, 2, 3, 255]);
    assert!(serde_json::from_value::<Edit>(extra).is_err());
    let row = json!({"stop_index":"64","original":[0,1,2,3],"override_color":null});
    let inspection = json!({"document":{"token":"owned-svg-gradient-fixture","instance":"1","epoch":"2","revision":"3","focus":[]},"clip":"4","shape_index":"5","stroke":true,"total_count":"137","stops":[row],"next_offset":null});
    let outcome = Outcome::SvgGradientStopsInfo {
        inspection: serde_json::from_value(inspection.clone()).unwrap(),
    };
    let encoded = serde_json::to_value(&outcome).unwrap();
    assert_eq!(
        encoded,
        json!({"kind":"svg_gradient_stops_info","inspection":inspection})
    );
    assert_eq!(serde_json::from_value::<Outcome>(encoded).unwrap(), outcome);
    for field in inspection.as_object().unwrap().keys() {
        let mut missing = inspection.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<SvgGradientStopsInspection>(missing).is_err());
    }
    for field in ["stop_index", "original", "override_color"] {
        let mut missing = row.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<SvgGradientStopInfo>(missing).is_err());
    }
    let mut extra = row;
    extra["offset"] = json!(0);
    assert!(serde_json::from_value::<SvgGradientStopInfo>(extra).is_err());
    let mut extra = inspection;
    extra["opacity"] = json!(1);
    assert!(serde_json::from_value::<SvgGradientStopsInspection>(extra).is_err());

    let mut edit = json!({"properties":{"color":{"old":"rgb-rgba"},"shape_index":{"old":"shape"},"stroke":{"old":"stroke"}},"allOf":[{"old":"edit"}]});
    let old_edit = edit.clone();
    extend_edits(&mut edit);
    for (field, value) in old_edit["properties"].as_object().unwrap() {
        assert_eq!(&edit["properties"][field], value);
    }
    assert_eq!(edit["allOf"][0], old_edit["allOf"][0]);
    let set = &edit["allOf"][1]["then"];
    assert_eq!(
        set["required"],
        json!([
            "edit",
            "clip",
            "shape_index",
            "stroke",
            "stop_index",
            "color"
        ])
    );
    assert_eq!(set["additionalProperties"], false);
    assert_eq!(set["properties"]["color"], opaque());
    assert_eq!(set["properties"]["color"]["prefixItems"][3]["const"], 255);
    let reset = &edit["allOf"][2]["then"];
    assert_eq!(
        reset["required"],
        json!(["edit", "clip", "shape_index", "stroke", "stop_index"])
    );
    assert_eq!(reset["additionalProperties"], false);
    assert!(reset["properties"].get("color").is_none());
    let mut tool = json!({"inputSchema":{"properties":{"document":{"anyOf":[{"type":"null"},{"type":"object","old":true}]},"command":{"description":"old help","properties":{"clip":{"old":"clip"},"offset":{"old":"offset"},"limit":{"old":"limit"},"stroke":{"old":"stroke"}},"allOf":[{"old":"command"}]}},"allOf":[{"old":"root"}]}});
    let previous = tool.clone();
    extend(&mut tool);
    describe(&mut tool);
    let command = &tool["inputSchema"]["properties"]["command"];
    for (field, value) in previous["inputSchema"]["properties"]["command"]["properties"]
        .as_object()
        .unwrap()
    {
        assert_eq!(&command["properties"][field], value);
    }
    assert_eq!(
        command["allOf"][0],
        previous["inputSchema"]["properties"]["command"]["allOf"][0]
    );
    let page = &command["allOf"][1]["then"];
    assert_eq!(
        page["required"],
        json!([
            "command",
            "clip",
            "shape_index",
            "stroke",
            "offset",
            "limit"
        ])
    );
    assert_eq!(page["additionalProperties"], false);
    assert_eq!(page["properties"]["clip"], positive());
    assert_eq!(
        page["properties"]["limit"],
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
    assert!(
        real["inputSchema"]["properties"]["command"]["properties"]["command"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("inspect_svg_gradient_stops"))
    );
    let capabilities = Capabilities::default();
    assert!(
        capabilities
            .commands
            .iter()
            .any(|tag| tag == "inspect_svg_gradient_stops")
    );
    for tag in [
        "set_svg_gradient_stop_color",
        "reset_svg_gradient_stop_color",
    ] {
        assert!(capabilities.batch_edits.iter().any(|name| name == tag));
    }
}
