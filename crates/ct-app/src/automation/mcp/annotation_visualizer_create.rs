//! Add one closed constructor choice to the existing annotation command.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let variant = json!({"type":"object","required":["kind","visualizer"],"properties":{"kind":{"const":"visualizer"},"visualizer":{"type":"string","enum":["levels","waveform","spectrum"]}},"additionalProperties":false});
    edit["properties"]["annotation"]["oneOf"]
        .as_array_mut()
        .expect("existing closed annotation choices")
        .push(variant.clone());
    let rules = edit["allOf"].as_array_mut().expect("existing edit rules");
    let add = rules
        .iter_mut()
        .find(|rule| rule["if"]["properties"]["edit"]["const"] == "add_annotation")
        .expect("existing annotation insertion");
    add["then"]["properties"]["annotation"]["oneOf"]
        .as_array_mut()
        .expect("existing local annotation choices")
        .push(variant);
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} add_annotation also accepts a CLOSED annotation object with kind visualizer and required visualizer string levels, waveform or spectrum. It uses the existing ordinary constructor and current project theme, initially Composition source and default32 bands. All existing explicit root track, checked start/duration, free-span, nonmagnetic, unique/unlocked destination, allocator, atomic Undo and retry rules remain. It creates no audio, sources, track, file or device permission. Configure existing supported fields separately using the returned clip ID and fresh document reference; no arbitrary serialized Annotation is accepted."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visualizer_creation_adds_only_one_closed_constructor_choice() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::annotation_create::extend(&mut schema);
        let before = schema.clone();
        extend(&mut schema);
        let old_choices = before["properties"]["annotation"]["oneOf"]
            .as_array()
            .unwrap();
        let choices = schema["properties"]["annotation"]["oneOf"]
            .as_array()
            .unwrap();
        assert_eq!(&choices[..old_choices.len()], old_choices.as_slice());
        assert_eq!(choices.len(), old_choices.len() + 1);
        assert_eq!(
            choices.last().unwrap()["properties"]["visualizer"]["enum"],
            json!(["levels", "waveform", "spectrum"])
        );
        assert_eq!(choices.last().unwrap()["additionalProperties"], false);
        let local = &schema["allOf"][0]["then"]["properties"]["annotation"]["oneOf"];
        assert_eq!(local, &schema["properties"]["annotation"]["oneOf"]);
        assert_eq!(
            schema["allOf"][0]["then"]["required"],
            before["allOf"][0]["then"]["required"]
        );
        assert_eq!(
            schema["allOf"][0]["then"]["properties"]["duration"],
            before["allOf"][0]["then"]["properties"]["duration"]
        );
    }
}
