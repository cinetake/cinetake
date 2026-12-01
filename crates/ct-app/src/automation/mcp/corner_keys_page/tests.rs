use super::*;
#[test]
fn corner_page_mcp_is_closed_requires_nonnull_document_and_keeps_shared_schema() {
    let mut tool = json!({"inputSchema":{"properties":{
        "document":{"anyOf":[{"type":"null"},{"type":"object","retained":true}]},
        "command":{"description":"retained help","properties":{
            "clip":{"old":true},"offset":{"old":true},"limit":{"old":true},
            "animation_channel":{"six_channels":"unchanged"},"channel":{"old":true},"time":{"old":true}
        },"allOf":[{"old":true}]}
    },"allOf":[{"old":true}]}});
    let before = tool.clone();
    extend(&mut tool);
    describe(&mut tool);
    let command = &tool["inputSchema"]["properties"]["command"];
    for (key, value) in before["inputSchema"]["properties"]["command"]["properties"]
        .as_object()
        .unwrap()
    {
        assert_eq!(&command["properties"][key], value);
    }
    assert_eq!(command["allOf"][0], json!({"old":true}));
    let rule = &command["allOf"][1]["then"];
    assert_eq!(
        rule["required"],
        json!(["command", "clip", "corner_index", "offset", "limit"])
    );
    assert_eq!(rule["additionalProperties"], false);
    assert_eq!(
        rule["properties"]["corner_index"]["enum"],
        json!(["0", "1", "2", "3"])
    );
    assert_eq!(rule["properties"]["limit"]["maximum"], 64);
    assert_eq!(tool["inputSchema"]["allOf"][0], json!({"old":true}));
    assert_eq!(
        tool["inputSchema"]["allOf"][1]["then"]["required"],
        json!(["document"])
    );
    assert_eq!(
        tool["inputSchema"]["allOf"][1]["then"]["properties"]["document"],
        json!({"type":"object","retained":true})
    );
}
