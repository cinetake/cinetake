//! Closed address-only SVG gradient stop pages and opaque RGB override edits.
use super::protocol;
use serde_json::{Value, json};

fn positive() -> Value {
    let mut value = super::unsigned_schema();
    value["pattern"] = json!("^[1-9][0-9]*$");
    value
}
fn opaque() -> Value {
    let byte = json!({"type":"integer","minimum":0,"maximum":255});
    json!({"type":"array","minItems":4,"maxItems":4,"prefixItems":[byte,byte,byte,{"type":"integer","const":255}],"items":false})
}
fn address() -> Value {
    json!({"clip":positive(),"shape_index":super::unsigned_schema(),"stroke":{"type":"boolean"},"stop_index":super::unsigned_schema()})
}

pub(super) fn extend_edits(edit: &mut Value) {
    let properties = edit["properties"].as_object_mut().expect("edit properties");
    for field in ["clip", "shape_index", "stop_index"] {
        properties
            .entry(field)
            .or_insert_with(super::unsigned_schema);
    }
    properties
        .entry("stroke")
        .or_insert_with(|| json!({"type":"boolean"}));
    properties.entry("color").or_insert_with(super::rgba_schema);
    for tag in [
        "set_svg_gradient_stop_color",
        "reset_svg_gradient_stop_color",
    ] {
        let mut fields = address();
        fields["edit"] = json!({"const":tag});
        let mut required = vec!["edit", "clip", "shape_index", "stroke", "stop_index"];
        if tag == "set_svg_gradient_stop_color" {
            fields["color"] = opaque();
            required.push("color");
        }
        edit["allOf"]
            .as_array_mut()
            .expect("edit conditions")
            .push(json!({
                "if":{"properties":{"edit":{"const":tag}},"required":["edit"]},
                "then":{"required":required,"properties":fields,"additionalProperties":false}
            }));
    }
}

pub(super) fn extend(tool: &mut Value) {
    let document = tool["inputSchema"]["properties"]["document"]["anyOf"][1].clone();
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let properties = command["properties"]
        .as_object_mut()
        .expect("command properties");
    for field in ["clip", "shape_index", "offset"] {
        properties
            .entry(field)
            .or_insert_with(super::unsigned_schema);
    }
    properties
        .entry("stroke")
        .or_insert_with(|| json!({"type":"boolean"}));
    properties
        .entry("limit")
        .or_insert_with(|| json!({"type":"integer","minimum":1,"maximum":protocol::MAX_PAGE}));
    command.as_object_mut().expect("command schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("command conditions").push(json!({
        "if":{"properties":{"command":{"const":"inspect_svg_gradient_stops"}},"required":["command"]},
        "then":{"required":["command","clip","shape_index","stroke","offset","limit"],"additionalProperties":false,
            "properties":{"command":{"const":"inspect_svg_gradient_stops"},"clip":positive(),"shape_index":super::unsigned_schema(),"stroke":{"type":"boolean"},"offset":super::unsigned_schema(),"limit":{"type":"integer","minimum":1,"maximum":protocol::MAX_PAGE}}}
    }));
    tool["inputSchema"].as_object_mut().expect("input schema").entry("allOf").or_insert_with(||json!([])).as_array_mut().expect("input conditions").push(json!({
        "if":{"properties":{"command":{"properties":{"command":{"const":"inspect_svg_gradient_stops"}},"required":["command"]}},"required":["command"]},
        "then":{"required":["document"],"properties":{"document":document}}
    }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"].as_str().expect("command help");
    command["description"] = json!(format!(
        "{old} SVG gradient colors address ONLY a unique positive CURRENT-focus saved clip, canonical U64 shape_index STRING and required actual stroke Boolean (false fill/true stroke). SVG ONLY: resolve that existing paint.gradient and saved gradient table entry, never create/parse/load artwork. Missing clip/nonSVG/shape/paint/gradient/stop is NotFound; duplicate focused clip IDs InvalidEdit. inspect_svg_gradient_stops also requires the latest nonnull DocumentRef, canonical unsigned offset STRING and integer limit1..64. svg_gradient_stops_info wraps strict inspection{{document,clip,shape_index,stroke,total_count,stops,next_offset}}; next_offset is REQUIRED nullable. At most64 requested raw rows retain absolute stop_index, original RGBA4 bytes and REQUIRED nullable override_color RGBA4. Empty vectors/huge offsets return empty rows and null next; checked index/offset arithmetic, no whole stop vector/geometry/source traversal or float positions/opacity sampling/validity/readiness/edit-authority claim. Read allows Busy/locked/live/pending state without changes. Set/reset edits require clip,shape_index,stroke,stop_index, plus ONLY Set requires color EXACT4integerRGBA bytes with alpha255. Original-color Set normalizes to no override; Reset clears only override. All guards precede equality. Existing stop offsets/authored opacity, gradient kind/spread/axes/focus, other stops and all unrelated model/source fields remain. Multiple paint references to the SAME saved gradient table slot stay coupled exactly like UI; no clone-per-use. Arc copy-on-write retains ordinary per-clip source isolation. Ordered pure set/reset-family batches simulate addressed override slots and source identity only, after current owner/ref/local+ancestor locks/Busy/live/pending/Root-wrapper fixed-point guards, so equal/net no-ops avoid unrelated NaN geometry equality/history/async invalidation. Atomic rollback, one Undo, changed notifications and exact retry receipts remain. Results echo clip,shape_index,stroke,stop_index. No files/paths/native/source grants, opacity/gradient-position edits, parser/renderer/model/schema changes or new readiness validation."
    ));
}

#[cfg(test)]
#[path = "svg_gradient_colors/tests.rs"]
mod tests;
