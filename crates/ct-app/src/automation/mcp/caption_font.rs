//! One existing caption font text field; no font catalog or file authority.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let font = json!({
        "type":"string", "maxLength":256,
        "not":{"pattern":r"[\u0000-\u001F\u007F-\u009F]"}
    });
    edit["properties"]["font"] = font.clone();
    edit["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_caption_font"}},"required":["edit"]},
            "then":{"required":["edit","caption","font"],"properties":{
                "edit":{"const":"set_caption_font"},
                "caption":super::unsigned_schema(),"font":font
            },"additionalProperties":false}
        }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Separately from the unchanged typography summary, InspectCaptions rows add optional font with BOTH required name and name_truncated fields. New replies always include this saved-name summary; older missing is unavailable, not a default or unavailable-font diagnosis. The name is the raw UTF8-safe prefix of at most1024bytes; empty stays empty, controls are JSON-escaped, and truncation is explicit. This bounded observation performs no normalization, font catalog/name lookup, source/file access or rendering. Existing caption paging, reference, Busy and lock arbitration remain. set_caption_font is an edit_batch operation requiring the saved caption ID and an explicit literal font string of at most256UTF8bytes; empty is valid and char::is_control characters refuse. Schema maxLength256 counts characters only: the typed Rust byte/control checks are authoritative. No trim/casefold/normalization or lookup occurs. Only the saved font string changes; all other caption style/text/timing/import/effect fields remain. Exact literal equality is a true no-op, even though distinct empty/default names may render alike. Normal owner/ref/locks/live/pending/E22 correction-Busy/atomic rollback/one Undo/retry rules remain. A font-family name is metadata, not an arbitrary file/path, shell or external-URL resolver; no new font supply, resource permission or rendering-availability promise is added."
    ));
}
