//! Complete existing TextBlock appearance; old caption-local limits stay exact.
use serde_json::{Value, json};

pub(super) fn extend(edit: &mut Value) {
    let size = json!({"type":"string","pattern":"^(?:[6-9][0-9]{3}|[1-9][0-9]{4}|[1-5][0-9]{5}|600000)$","maxLength":6});
    let font =
        json!({"type":"string","maxLength":256,"not":{"pattern":r"[\u0000-\u001F\u007F-\u009F]"}});
    let align = json!({"type":"string","enum":["left","center","right"]});
    let valign = json!({"type":"string","enum":["top","middle","bottom"]});
    // Caption's CLOSED local size remains8..300px; only the global union grows.
    edit["properties"]["size_millipixels"] = size.clone();
    edit["properties"]["align"] = align.clone();
    edit["properties"]["valign"] = valign.clone();
    // Global font, RGB/RGBA color union, bold/italic and their old rules stay.
    edit["allOf"].as_array_mut().expect("existing edit conditions").push(json!({
        "if":{"properties":{"edit":{"const":"set_annotation_text_style"}},"required":["edit"]},
        "then":{"required":["edit","clip","font","size_millipixels","color","bold","italic","align","valign"],"properties":{
            "edit":{"const":"set_annotation_text_style"},"clip":super::unsigned_schema(),"font":font,"size_millipixels":size,"color":super::rgba_schema(),"bold":{"type":"boolean"},"italic":{"type":"boolean"},"align":align,"valign":valign
        },"additionalProperties":false}
    }));
}

pub(super) fn describe(tool: &mut Value) {
    let command = &mut tool["inputSchema"]["properties"]["command"];
    let old = command["description"]
        .as_str()
        .expect("existing command help");
    command["description"] = json!(format!(
        "{old} Inspect clip rows add optional annotation_style: none when no Annotation TextBlock is present, or stored with ALL required font,font_truncated,size,color,bold,italic,align,valign. Font is raw saved UTF8-safe1024byte text with explicit truncation, not font discovery/availability. Required nullable size is a canonical finite-f32 STRING (-0/out-of-UI retained), or null for nonfinite size WITHOUT hiding the other fields; missing size is invalid. RGBA color is exactly4integerbytes; flags are actual Booleans; align left/center/right and valign top/middle/bottom are exact strings. Older missing summary is unavailable. set_annotation_text_style requires clip plus complete font,size_millipixels,color,bold,italic,align,valign. Font is literal<=256UTF8bytes, empty allowed, no char::is_control; same existing caption font checker, no trim/normalization/name lookup/file loading. Size is canonical unsigned STRING6000..600000, ordinary f32(integer)/1000 pixels, no clamp/default/partial update. Only seven TextBlock appearance members change on an existing unique unlocked CURRENT-focused Shape annotation with an already present TextBlock. Text/outline/padding/line_height/shape styling/box size/transform/source/time remain. Equal admitted complete appearance is a true no-op preserving bits/history/async authority; ordinary owner/ref/focus/locks/Busy/live/pending/E22/nonroot fixed-point/atomic rollback/one Undo/retry/changed-notification rules remain. Global size union grows for annotations, while CLOSED Caption8000..300000 and all existing font/color/custom/Chroma/Border schemas stay exact. No font resource, source path, new annotation/text block, renderer/model/schema/settings or file/device/output authority is added."
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annotation_style_schema_widens_only_size_union_and_preserves_caption_local_bounds() {
        let mut schema = json!({"properties":{},"allOf":[]});
        super::super::caption_typography::extend(&mut schema);
        super::super::caption_font::extend(&mut schema);
        super::super::caption_emphasis::extend(&mut schema);
        super::super::clip_color_param::extend(&mut schema);
        super::super::clip_chroma_key::extend(&mut schema);
        super::super::clip_picture_frame::extend(&mut schema);
        let old = schema.clone();
        extend(&mut schema);
        for (key, value) in old["properties"].as_object().unwrap() {
            if key != "size_millipixels" {
                assert_eq!(&schema["properties"][key], value);
            }
        }
        let prior = old["allOf"].as_array().unwrap();
        let conditions = schema["allOf"].as_array().unwrap();
        assert_eq!(&conditions[..prior.len()], prior.as_slice());
        assert_eq!(conditions.len(), prior.len() + 1);
        assert_eq!(
            conditions[0]["then"]["properties"]["size_millipixels"],
            old["properties"]["size_millipixels"]
        );
        assert_eq!(
            conditions[0]["then"]["properties"]["size_millipixels"]["pattern"],
            "^(?:[89][0-9]{3}|[1-9][0-9]{4}|[12][0-9]{5}|300000)$"
        );
        let set = &conditions[prior.len()]["then"];
        assert_eq!(
            set["required"],
            json!([
                "edit",
                "clip",
                "font",
                "size_millipixels",
                "color",
                "bold",
                "italic",
                "align",
                "valign"
            ])
        );
        assert_eq!(set["properties"].as_object().unwrap().len(), 9);
        assert_eq!(set["additionalProperties"], false);
        assert_eq!(
            set["properties"]["size_millipixels"],
            schema["properties"]["size_millipixels"]
        );
        assert_eq!(
            set["properties"]["size_millipixels"]["pattern"],
            "^(?:[6-9][0-9]{3}|[1-9][0-9]{4}|[1-5][0-9]{5}|600000)$"
        );
        assert_eq!(set["properties"]["font"], old["properties"]["font"]);
        assert_eq!(set["properties"]["color"], super::super::rgba_schema());
        assert_eq!(set["properties"]["bold"], json!({"type":"boolean"}));
        assert_eq!(
            set["properties"]["valign"],
            json!({"type":"string","enum":["top","middle","bottom"]})
        );
        assert!(
            set["properties"]["size_millipixels"]
                .get("default")
                .is_none()
        );
        assert_eq!(
            schema["properties"].as_object().unwrap().len(),
            old["properties"].as_object().unwrap().len() + 2
        );
    }
}
