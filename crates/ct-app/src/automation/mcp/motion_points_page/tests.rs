use super::*;

#[test]
fn motion_point_page_schema_is_connected_closed_and_preserves_old_properties_and_conditions() {
    let mut tool = json!({"inputSchema":{"properties":{
        "document":{"anyOf":[{"type":"null"},{"type":"object","old":true}]},
        "command":{"description":"old help","properties":{"clip":super::super::unsigned_schema(),"offset":super::super::unsigned_schema(),"limit":{"type":"integer","minimum":1,"maximum":64},"target":{"old":"progress"},"operations":{"items":{"properties":{"points":{"old":"setter"},"index":{"old":"setter"}}}}},"allOf":[{"old":true}]}
    },"allOf":[{"old":"root"}]}});
    let previous = tool.clone();
    extend(&mut tool);
    describe(&mut tool);
    let command = &tool["inputSchema"]["properties"]["command"];
    let old = &previous["inputSchema"]["properties"]["command"];
    assert_eq!(command["properties"], old["properties"]);
    assert_eq!(command["allOf"][0], old["allOf"][0]);
    assert_eq!(command["allOf"].as_array().unwrap().len(), 2);
    let branch = &command["allOf"][1]["then"];
    assert_eq!(
        branch["required"],
        json!(["command", "clip", "offset", "limit"])
    );
    assert_eq!(branch["additionalProperties"], false);
    assert_eq!(branch["properties"].as_object().unwrap().len(), 4);
    assert_eq!(branch["properties"]["clip"]["pattern"], "^[1-9][0-9]*$");
    assert_eq!(
        branch["properties"]["offset"],
        super::super::unsigned_schema()
    );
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
    let connected = super::super::tool();
    let command = &connected["inputSchema"]["properties"]["command"];
    assert!(
        command["properties"]["command"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("inspect_clip_motion_points"))
    );
    assert!(
        command["allOf"]
            .as_array()
            .unwrap()
            .iter()
            .any(
                |rule| rule["if"]["properties"]["command"]["const"] == "inspect_clip_motion_points"
            )
    );
    assert!(
        protocol::Capabilities::default()
            .commands
            .iter()
            .any(|name| name == "inspect_clip_motion_points")
    );
}
