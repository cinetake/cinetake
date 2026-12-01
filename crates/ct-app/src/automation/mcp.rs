//! Serial MCP stdio bridge to the explicitly enabled local automation service.
//! This module owns no editor, files, grants, history or mutation retry policy.
use std::io::{self, BufRead, Write};

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::protocol::{self, Reply, Request};
#[path = "mcp/audio_wav.rs"]
mod audio_wav;

#[path = "mcp/add_track.rs"]
mod add_track;

#[path = "mcp/remove_track.rs"]
mod remove_track;

#[path = "mcp/insert_track.rs"]
mod insert_track;

#[path = "mcp/move_track.rs"]
mod move_track;

#[path = "mcp/clip_scalar_pose.rs"]
mod clip_scalar_pose;

#[path = "mcp/cursor_magnify.rs"]
mod cursor_magnify;

#[path = "mcp/artwork_shapes.rs"]
mod artwork_shapes;
#[path = "mcp/behavior_easing.rs"]
mod behavior_easing;
#[path = "mcp/behavior_pages.rs"]
mod behavior_pages;
#[path = "mcp/behavior_parameters.rs"]
mod behavior_parameters;
#[path = "mcp/clip_behaviors.rs"]
mod clip_behaviors;
#[path = "mcp/cursor_builtin.rs"]
mod cursor_builtin;
#[path = "mcp/cursor_click_feedback.rs"]
mod cursor_click_feedback;
#[path = "mcp/cursor_controls.rs"]
mod cursor_controls;
#[path = "mcp/cursor_decorations.rs"]
mod cursor_decorations;
#[path = "mcp/cursor_hotspot.rs"]
mod cursor_hotspot;
#[path = "mcp/inspection_budget.rs"]
mod inspection_budget;
#[path = "mcp/motion_points_page.rs"]
mod motion_points_page;
#[path = "mcp/opacity_key_easing.rs"]
mod opacity_key_easing;
#[path = "mcp/opacity_keys.rs"]
mod opacity_keys;
#[path = "mcp/position_keys.rs"]
mod position_keys;
#[path = "mcp/progress_keys.rs"]
mod progress_keys;
#[path = "mcp/progress_timing.rs"]
mod progress_timing;
#[path = "mcp/rotation_keys.rs"]
mod rotation_keys;
#[path = "mcp/scale_keys.rs"]
mod scale_keys;
#[path = "mcp/svg_gradient_colors.rs"]
mod svg_gradient_colors;

#[path = "mcp/clip_fades.rs"]
mod clip_fades;

#[path = "mcp/clip_corner_pin.rs"]
mod clip_corner_pin;
#[path = "mcp/clip_crop.rs"]
mod clip_crop;
#[path = "mcp/corner_keys.rs"]
mod corner_keys;
#[path = "mcp/crop_keys.rs"]
mod crop_keys;

#[path = "mcp/clip_gain.rs"]
mod clip_gain;
#[path = "mcp/gain_keys.rs"]
mod gain_keys;

#[path = "mcp/clip_pitch.rs"]
mod clip_pitch;

#[path = "mcp/clip_limiter.rs"]
mod clip_limiter;

#[path = "mcp/clip_compressor.rs"]
mod clip_compressor;

#[path = "mcp/clip_noise_removal.rs"]
mod clip_noise_removal;

#[path = "mcp/clip_levels.rs"]
mod clip_levels;

#[path = "mcp/clip_transitions.rs"]
mod clip_transitions;

#[path = "mcp/clip_keep_pitch.rs"]
mod clip_keep_pitch;

#[path = "mcp/clip_trim.rs"]
mod clip_trim;
#[path = "mcp/delete_range.rs"]
mod delete_range;
#[path = "mcp/frame_holds.rs"]
mod frame_holds;
#[path = "mcp/still_length.rs"]
mod still_length;

#[path = "mcp/range_speed.rs"]
mod range_speed;

#[path = "mcp/copy_range_at.rs"]
mod copy_range_at;
#[path = "mcp/duplicate_at.rs"]
mod duplicate_at;
#[path = "mcp/duplicate_clips.rs"]
mod duplicate_clips;

#[path = "mcp/ripple_delete.rs"]
mod ripple_delete;

#[path = "mcp/clip_links.rs"]
mod clip_links;

#[path = "mcp/detach_audio.rs"]
mod detach_audio;
#[path = "mcp/timed_layout_detach.rs"]
mod timed_layout_detach;

#[path = "mcp/group_edits.rs"]
mod group_edits;

#[path = "mcp/clip_group.rs"]
mod clip_group;

#[path = "mcp/clip_color_param.rs"]
mod clip_color_param;

#[path = "mcp/clip_color_adjust.rs"]
mod clip_color_adjust;

#[path = "mcp/artwork_paint.rs"]
mod artwork_paint;
#[path = "mcp/clip_chroma_key.rs"]
mod clip_chroma_key;
#[path = "mcp/clip_matte.rs"]
mod clip_matte;
#[path = "mcp/clip_picture_frame.rs"]
mod clip_picture_frame;
#[path = "mcp/matte_mode.rs"]
mod matte_mode;

#[path = "mcp/clip_shadow_glow.rs"]
mod clip_shadow_glow;

#[path = "mcp/background_kind.rs"]
mod background_kind;
#[path = "mcp/background_motion.rs"]
mod background_motion;
#[path = "mcp/canvas_background.rs"]
mod canvas_background;
#[path = "mcp/watermark_read.rs"]
mod watermark_read;
#[path = "mcp/watermark_state.rs"]
mod watermark_state;
#[path = "mcp/watermark_style.rs"]
mod watermark_style;

#[path = "mcp/background_palette.rs"]
mod background_palette;

#[path = "mcp/clip_device_frame.rs"]
mod clip_device_frame;

#[path = "mcp/clip_mask.rs"]
mod clip_mask;
#[path = "mcp/clip_matte_read.rs"]
mod clip_matte_read;

#[path = "mcp/clip_motion_blur.rs"]
mod clip_motion_blur;
#[path = "mcp/clip_motion_path.rs"]
mod clip_motion_path;
#[path = "mcp/motion_points.rs"]
mod motion_points;
#[path = "mcp/path_easing.rs"]
mod path_easing;

#[path = "mcp/annotation_text.rs"]
mod annotation_text;
#[path = "mcp/clip_freeze_region.rs"]
mod clip_freeze_region;

#[path = "mcp/annotation_paint.rs"]
mod annotation_paint;

#[path = "mcp/annotation_geometry.rs"]
mod annotation_geometry;

#[path = "mcp/annotation_create.rs"]
mod annotation_create;
#[path = "mcp/background_create.rs"]
mod background_create;

#[path = "mcp/annotation_audio.rs"]
mod annotation_audio;

#[path = "mcp/annotation_visualizer_create.rs"]
mod annotation_visualizer_create;

#[path = "mcp/annotation_sketch.rs"]
mod annotation_sketch;

#[path = "mcp/annotation_text_outline.rs"]
mod annotation_text_outline;

#[path = "mcp/annotation_line_ends.rs"]
mod annotation_line_ends;

#[path = "mcp/annotation_shadow.rs"]
mod annotation_shadow;

#[path = "mcp/annotation_region.rs"]
mod annotation_region;
#[path = "mcp/annotation_style.rs"]
mod annotation_style;
#[path = "mcp/clip_lut.rs"]
mod clip_lut;

#[path = "mcp/html_grant.rs"]
mod html_grant;

#[path = "mcp/clip_color_lifecycle.rs"]
mod clip_color_lifecycle;

#[path = "mcp/scorm_grant.rs"]
mod scorm_grant;

#[path = "mcp/transcript_draft.rs"]
mod transcript_draft;

#[path = "mcp/track_ducking.rs"]
mod track_ducking;
#[path = "mcp/track_height.rs"]
mod track_height;
#[path = "mcp/track_magnetic.rs"]
mod track_magnetic;

#[path = "mcp/clip_keys.rs"]
mod clip_keys;
#[path = "mcp/clip_markers.rs"]
mod clip_markers;
#[path = "mcp/corner_keys_page.rs"]
mod corner_keys_page;
#[path = "mcp/media_catalogue.rs"]
mod media_catalogue;
#[path = "mcp/media_streams.rs"]
mod media_streams;
#[path = "mcp/project_format.rs"]
mod project_format;
#[path = "mcp/training_pass.rs"]
mod training_pass;

#[path = "mcp/training_hotspots.rs"]
mod training_hotspots;
#[path = "mcp/training_questions.rs"]
mod training_questions;

#[path = "mcp/training_order.rs"]
mod training_order;
#[path = "mcp/workflow_read.rs"]
mod workflow_read;

#[path = "mcp/focus_group.rs"]
mod focus_group;

#[path = "mcp/focus_root.rs"]
mod focus_root;

#[path = "mcp/color_effect_review.rs"]
mod color_effect_review;
#[path = "mcp/cursor_image_media.rs"]
mod cursor_image_media;
#[path = "mcp/lut_from_grant.rs"]
mod lut_from_grant;
#[path = "mcp/media_matte.rs"]
mod media_matte;
#[path = "mcp/media_place.rs"]
mod media_place;
#[path = "mcp/select_clips.rs"]
mod select_clips;
#[path = "mcp/watermark_media.rs"]
mod watermark_media;

#[path = "mcp/select_caption.rs"]
mod select_caption;

#[path = "mcp/seek.rs"]
mod seek;
#[path = "mcp/set_range.rs"]
mod set_range;

pub const MCP_VERSION: &str = "2025-11-25";
pub const TOOL_NAME: &str = "automation_command";
#[path = "mcp/caption_emphasis.rs"]
mod caption_emphasis;

#[path = "mcp/caption_font.rs"]
mod caption_font;

#[path = "mcp/caption_typography.rs"]
mod caption_typography;
const MAX_LINE_BYTES: usize = protocol::MAX_MESSAGE_BYTES + 16 * 1024;
// A bounded reply appears once structurally and once as JSON inside a text
// string. The latter can at most double the already-serialized reply bytes.
const MAX_OUTPUT_BYTES: usize = 3 * protocol::MAX_REPLY_BYTES + 64 * 1024;
const MAX_RPC_ID_BYTES: usize = 1024;

#[derive(Default)]
enum Id {
    #[default]
    Missing,
    Present(Value),
}

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let valid = match &value {
            Value::String(text) => text.len() <= MAX_RPC_ID_BYTES,
            Value::Number(number) => number.is_i64() || number.is_u64(),
            _ => false,
        };
        if valid {
            Ok(Self::Present(value))
        } else {
            Err(serde::de::Error::custom("invalid JSON-RPC request id"))
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Message {
    jsonrpc: String,
    #[serde(default)]
    id: Id,
    method: String,
    #[serde(default)]
    params: Map<String, Value>,
}

// Parse tool arguments directly from the original line, not from a Value that
// has already collapsed duplicate object keys. The service DTO remains the
// single admission authority for actual commands and canonical integer strings.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CallMessage {
    #[serde(rename = "jsonrpc")]
    _jsonrpc: String,
    #[serde(rename = "id")]
    _id: Id,
    #[serde(rename = "method")]
    _method: String,
    params: CallParams,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CallParams {
    name: String,
    arguments: Request,
    #[serde(rename = "_meta")]
    _meta: Option<Map<String, Value>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Initial,
    AwaitInitialized,
    Ready,
}

enum Line {
    Eof,
    Message(Vec<u8>),
    TooLarge,
    Unterminated,
}

fn read_line(reader: &mut impl BufRead) -> io::Result<Line> {
    let mut message = Vec::new();
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(if message.is_empty() {
                Line::Eof
            } else {
                Line::Unterminated
            });
        }
        let newline = available.iter().position(|byte| *byte == b'\n');
        let count = newline.map_or(available.len(), |at| at + 1);
        if message.len().saturating_add(count) > MAX_LINE_BYTES + 1 {
            return Ok(Line::TooLarge);
        }
        message.extend_from_slice(&available[..count]);
        reader.consume(count);
        if newline.is_some() {
            message.pop();
            if message.last() == Some(&b'\r') {
                message.pop();
            }
            if message.len() > MAX_LINE_BYTES {
                return Ok(Line::TooLarge);
            }
            return Ok(Line::Message(message));
        }
    }
}

fn error(id: Value, code: i32, message: &'static str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn result(id: Value, value: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":value})
}

fn write_message(writer: &mut impl Write, message: &Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(message).map_err(io::Error::other)?;
    if bytes.len() > MAX_OUTPUT_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "MCP output bound",
        ));
    }
    writer.write_all(&bytes)?;
    writer.write_all(b"\n")?;
    writer.flush()
}

fn empty_params(params: &Map<String, Value>) -> bool {
    params.keys().all(|key| key == "_meta") && params.get("_meta").is_none_or(Value::is_object)
}

fn valid_initialize(params: &Map<String, Value>) -> bool {
    let text = |value: Option<&Value>| {
        value
            .and_then(Value::as_str)
            .is_some_and(|text| !text.is_empty() && text.len() <= 1024)
    };
    text(params.get("protocolVersion"))
        && params.get("capabilities").is_some_and(Value::is_object)
        && params
            .get("clientInfo")
            .and_then(Value::as_object)
            .is_some_and(|info| text(info.get("name")) && text(info.get("version")))
        && params.get("_meta").is_none_or(Value::is_object)
}

fn unsigned_schema() -> Value {
    json!({"type":"string","pattern":"^(0|[1-9][0-9]*)$","maxLength":20,
        "description":"Canonical unsigned 64-bit decimal string; never a floating-point JSON number."})
}

fn signed_schema() -> Value {
    json!({"type":"string","pattern":"^(0|[1-9][0-9]*|-[1-9][0-9]*)$","maxLength":20,
        "description":"Canonical signed 64-bit local timeline tick string; never a floating-point JSON number."})
}

fn duration_schema() -> Value {
    let mut schema = signed_schema();
    schema["description"] = Value::String("Canonical signed 64-bit decimal string for a nonnegative cue-local effect duration in ticks, not an absolute timeline/source time; the service refuses negative or oversized edges.".into());
    schema
}

fn rgba_schema() -> Value {
    json!({"type":"array","minItems":4,"maxItems":4,"items":{"type":"integer","minimum":0,"maximum":255}})
}

fn millipixels_schema() -> Value {
    json!({"type":"string","pattern":"^(?:0|[1-9][0-9]{0,7}|100000000|-[1-9][0-9]{0,7}|-100000000)$","maxLength":10,
        "description":"Canonical signed millipixels, -100000000..100000000 (Properties +/-100000 pixels), not time ticks. Stored through ordinary f32(millipixels)/1000 quantization."})
}

#[path = "mcp/audio_flac.rs"]
mod audio_flac;

#[path = "mcp/animated_gif.rs"]
mod animated_gif;
#[path = "mcp/software_webm.rs"]
mod software_webm;

#[path = "mcp/compressed_audio.rs"]
mod compressed_audio;

#[path = "mcp/software_mkv.rs"]
mod software_mkv;

#[path = "mcp/fixed_video.rs"]
mod fixed_video;

fn tool() -> Value {
    let capabilities = protocol::Capabilities::default();
    // Keep the operation schema outside the outer json! recursion.
    let mut edit_schema = json!({"type":"object","required":["edit"],"properties":{"edit":{"type":"string","enum":capabilities.batch_edits},"caption":unsigned_schema(),"track":unsigned_schema(),"name":{"type":["string","null"],"maxLength":protocol::MAX_TEXT_BYTES,"description":"Required for rename_track: null restores the default; every string, including empty or whitespace, is literal. At most 4096 UTF-8 bytes; NUL is refused. Targets one unique saved track ID in the focused timeline; locked tracks refuse even unchanged names."},"marker":unsigned_schema(),"time":signed_schema(),"label":{"type":"string","maxLength":protocol::MAX_TEXT_BYTES,"description":"Literal manual marker label: at most 4096 UTF-8 bytes; NUL is refused by the service."},"start":signed_schema(),"end":signed_schema(),"entry":duration_schema(),"exit":duration_schema(),"duration":duration_schema(),"alignment":{"type":"string","enum":["left","center","right"],"description":"Required for set_caption_alignment; exact stored horizontal alignment only."},"foreground":rgba_schema(),"background":{"anyOf":[{"type":"null"},rgba_schema()],"description":"Required for set_caption_colors: explicit null removes background; even transparent RGBA remains present."},"text":{"type":"string","maxLength":protocol::MAX_TEXT_BYTES,"description":"Literal caption text: at most 4096 UTF-8 bytes; NUL is refused by the service."}},"additionalProperties":true});
    edit_schema["properties"]["track"] = unsigned_schema();
    edit_schema["properties"]["muted"] = json!({"type":"boolean"});
    edit_schema["properties"]["hidden"] = json!({"type":"boolean"});
    edit_schema["allOf"] = json!([
        {"if":{"properties":{"edit":{"const":"set_track_muted"}},"required":["edit"]},
         "then":{"required":["track","muted"],"properties":{"edit":{"const":"set_track_muted"},"track":unsigned_schema(),"muted":{"type":"boolean"}},"additionalProperties":false}},
        {"if":{"properties":{"edit":{"const":"set_track_hidden"}},"required":["edit"]},
         "then":{"required":["track","hidden"],"properties":{"edit":{"const":"set_track_hidden"},"track":unsigned_schema(),"hidden":{"type":"boolean"}},"additionalProperties":false}}
    ]);
    // Close only the new rename variant; established operation schemas stay open.
    edit_schema["allOf"]
        .as_array_mut()
        .expect("track flag conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"rename_track"}},"required":["edit"]},
            "then":{"required":["track","name"],"properties":{
                "edit":{"const":"rename_track"},"track":unsigned_schema(),
                "name":{"type":["string","null"],"maxLength":protocol::MAX_TEXT_BYTES}
            },"additionalProperties":false}
        }));
    edit_schema["properties"]["clip"] = unsigned_schema();
    edit_schema["properties"]["speed_ppm"] = json!({
        "type":"string","pattern":"^(?:[1-9][0-9]{5,6}|10000000)$",
        "description":"Required for set_clip_speed: canonical integer PPM100000..10000000; 1000000 is normal. No still/floating factor."
    });
    // Close only this new speed variant; preserve every established edit condition.
    edit_schema["allOf"]
        .as_array_mut()
        .expect("existing track edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_clip_speed"}},"required":["edit"]},
            "then":{"required":["clip","speed_ppm"],"properties":{
                "edit":{"const":"set_clip_speed"},"clip":unsigned_schema(),
                "speed_ppm":{"type":"string","pattern":"^(?:[1-9][0-9]{5,6}|10000000)$"}
            },"additionalProperties":false}
        }));
    edit_schema["properties"]["gain_millidb"] = json!({
        "type":"string","pattern":"^(?:0|[1-9][0-9]{0,3}|1[01][0-9]{3}|12000|-[1-9][0-9]{0,3}|-[1-5][0-9]{4}|-60000)$",
        "description":"Required for set_track_gain: canonical signed milli-decibels -60000..12000; -60000 sets zero linear gain, separately from muted."
    });
    // Close only the new gain variant; all established operation schemas stay intact.
    edit_schema["allOf"]
        .as_array_mut()
        .expect("existing track edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_track_gain"}},"required":["edit"]},
            "then":{"required":["track","gain_millidb"],"properties":{
                "edit":{"const":"set_track_gain"},"track":unsigned_schema(),
                "gain_millidb":{"type":"string","pattern":"^(?:0|[1-9][0-9]{0,3}|1[01][0-9]{3}|12000|-[1-9][0-9]{0,3}|-[1-5][0-9]{4}|-60000)$"}
            },"additionalProperties":false}
        }));
    edit_schema["properties"]["camera_exempt"] = json!({"type":"boolean"});
    // Close only this new saved-flag edit; established edit conditions stay intact.
    edit_schema["allOf"]
        .as_array_mut()
        .expect("existing track edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_track_camera_exempt"}},"required":["edit"]},
            "then":{"required":["track","camera_exempt"],"properties":{
                "edit":{"const":"set_track_camera_exempt"},"track":unsigned_schema(),
                "camera_exempt":{"type":"boolean"}
            },"additionalProperties":false}
        }));
    // A missing name must never silently become an explicit clear operation.
    edit_schema["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"rename_clip"}},"required":["edit"]},
            "then":{"required":["edit","clip","name"],"properties":{
                "edit":{"const":"rename_clip"},"clip":unsigned_schema(),
                "name":{"type":["string","null"],"maxLength":protocol::MAX_TEXT_BYTES,
                    "description":"Required for rename_clip: explicit null clears; strings retain ordinary clip-naming behavior. At most 4096 UTF-8 bytes; NUL is refused by the service."}
            },"additionalProperties":false}
        }));
    edit_schema["properties"]["opacity_ppm"] = json!({
        "type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1000000)$","maxLength":7,
        "description":"Required for set_clip_opacity: canonical integer PPM0..1000000; only constant picture opacity, never an authored-key replacement."
    });
    // Close only the new constant-opacity variant, not established edit schemas.
    edit_schema["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_clip_opacity"}},"required":["edit"]},
            "then":{"required":["clip","opacity_ppm"],"properties":{
                "edit":{"const":"set_clip_opacity"},"clip":unsigned_schema(),
                "opacity_ppm":{"type":"string","pattern":"^(?:0|[1-9][0-9]{0,5}|1000000)$","maxLength":7}
            },"additionalProperties":false}
        }));
    edit_schema["properties"]["x_millipixels"] = millipixels_schema();
    edit_schema["properties"]["y_millipixels"] = millipixels_schema();
    edit_schema["allOf"]
        .as_array_mut()
        .expect("existing edit conditions")
        .push(json!({
            "if":{"properties":{"edit":{"const":"set_clip_position"}},"required":["edit"]},
            "then":{"required":["clip","x_millipixels","y_millipixels"],"properties":{
                "edit":{"const":"set_clip_position"},"clip":unsigned_schema(),
                "x_millipixels":millipixels_schema(),"y_millipixels":millipixels_schema()
            },"additionalProperties":false}
        }));
    add_track::extend(&mut edit_schema);
    remove_track::extend(&mut edit_schema);
    insert_track::extend(&mut edit_schema);
    move_track::extend(&mut edit_schema);
    track_height::extend(&mut edit_schema);
    track_magnetic::extend(&mut edit_schema);
    clip_scalar_pose::extend(&mut edit_schema);
    cursor_controls::extend(&mut edit_schema);
    cursor_builtin::extend(&mut edit_schema);
    cursor_hotspot::extend(&mut edit_schema);
    cursor_decorations::extend(&mut edit_schema);
    cursor_magnify::extend(&mut edit_schema);
    cursor_click_feedback::extend(&mut edit_schema);
    clip_crop::extend(&mut edit_schema);
    crop_keys::extend(&mut edit_schema);
    clip_corner_pin::extend(&mut edit_schema);
    corner_keys::extend(&mut edit_schema);
    clip_gain::extend(&mut edit_schema);
    gain_keys::extend(&mut edit_schema);
    clip_fades::extend(&mut edit_schema);
    position_keys::extend(&mut edit_schema);
    opacity_keys::extend(&mut edit_schema);
    scale_keys::extend(&mut edit_schema);
    rotation_keys::extend(&mut edit_schema);
    opacity_key_easing::extend(&mut edit_schema);
    clip_pitch::extend(&mut edit_schema);
    clip_keep_pitch::extend(&mut edit_schema);
    clip_trim::extend(&mut edit_schema);
    frame_holds::extend(&mut edit_schema);
    still_length::extend(&mut edit_schema);
    range_speed::extend(&mut edit_schema);
    delete_range::extend(&mut edit_schema);
    duplicate_clips::extend(&mut edit_schema);
    duplicate_at::extend(&mut edit_schema);
    ripple_delete::extend(&mut edit_schema);
    copy_range_at::extend(&mut edit_schema);
    timed_layout_detach::extend(&mut edit_schema);
    detach_audio::extend(&mut edit_schema);
    group_edits::extend(&mut edit_schema);
    clip_links::extend(&mut edit_schema);
    caption_emphasis::extend(&mut edit_schema);
    caption_typography::extend(&mut edit_schema);
    caption_font::extend(&mut edit_schema);
    clip_color_param::extend(&mut edit_schema);
    clip_color_adjust::extend(&mut edit_schema);
    clip_chroma_key::extend(&mut edit_schema);
    clip_matte::extend(&mut edit_schema);
    matte_mode::extend(&mut edit_schema);
    clip_picture_frame::extend(&mut edit_schema);
    artwork_paint::extend(&mut edit_schema);
    clip_shadow_glow::extend(&mut edit_schema);
    clip_device_frame::extend(&mut edit_schema);
    background_palette::extend(&mut edit_schema);
    background_motion::extend(&mut edit_schema);
    background_kind::extend(&mut edit_schema);
    canvas_background::extend(&mut edit_schema);
    watermark_style::extend(&mut edit_schema);
    watermark_state::extend(&mut edit_schema);
    clip_mask::extend(&mut edit_schema);
    clip_motion_blur::extend(&mut edit_schema);
    clip_motion_path::extend(&mut edit_schema);
    path_easing::extend(&mut edit_schema);
    motion_points::extend(&mut edit_schema);
    clip_lut::extend(&mut edit_schema);
    clip_freeze_region::extend(&mut edit_schema);
    annotation_paint::extend(&mut edit_schema);
    annotation_text::extend(&mut edit_schema);
    annotation_style::extend(&mut edit_schema);
    annotation_geometry::extend(&mut edit_schema);
    annotation_create::extend(&mut edit_schema);
    background_create::extend(&mut edit_schema);
    clip_behaviors::extend(&mut edit_schema);
    behavior_parameters::extend(&mut edit_schema);
    svg_gradient_colors::extend_edits(&mut edit_schema);
    behavior_easing::extend(&mut edit_schema);
    progress_timing::extend(&mut edit_schema);
    annotation_audio::extend(&mut edit_schema);
    annotation_visualizer_create::extend(&mut edit_schema);
    annotation_sketch::extend(&mut edit_schema);
    annotation_text_outline::extend(&mut edit_schema);
    annotation_line_ends::extend(&mut edit_schema);

    annotation_shadow::extend(&mut edit_schema);

    annotation_region::extend(&mut edit_schema);
    clip_color_lifecycle::extend(&mut edit_schema);
    track_ducking::extend(&mut edit_schema);
    clip_limiter::extend(&mut edit_schema);
    clip_compressor::extend(&mut edit_schema);
    clip_noise_removal::extend(&mut edit_schema);
    clip_levels::extend(&mut edit_schema);
    clip_transitions::extend(&mut edit_schema);
    training_pass::extend(&mut edit_schema);
    project_format::extend(&mut edit_schema);
    training_questions::extend(&mut edit_schema);
    training_hotspots::extend(&mut edit_schema);
    training_order::extend(&mut edit_schema);
    clip_markers::extend_edits(&mut edit_schema);
    let mut tool = json!({
        "name": TOOL_NAME,
        "title": format!("{} local automation",ct_brand::APP_NAME),
        "description": "Send one typed command to the app session explicitly enabled by its user. Begin with capabilities and inspect. The caller supplies the exact sequence starting at 1; advance by one for each new accepted command. Retrying requires the same full request and sequence. This adapter never retries or reconnects. Use the latest returned document token/instance/epoch/revision/focus for a new edit, undo or redo. App locks, live edits, user grants and source ownership remain authoritative. Unknown commands or fields are refused by the service. Tool annotations do not grant permission.",
        "inputSchema": {
            "type":"object","additionalProperties":false,
            "required":["version","sequence","command"],
            "properties":{
                "version":{"type":"integer","const":protocol::API_VERSION},
                "sequence":unsigned_schema(),
                "document":{"anyOf":[{"type":"null"},{
                    "type":"object","additionalProperties":false,
                    "required":["token","instance","epoch","revision","focus"],
                    "properties":{
                        "token":{"type":"string","maxLength":128},
                        "instance":unsigned_schema(),"epoch":unsigned_schema(),"revision":unsigned_schema(),
                        "focus":{"type":"array","maxItems":ct_model::timeline::MAX_GROUP_DEPTH,"items":unsigned_schema()}
                    }
                }]},
                "command":{
                    "type":"object","required":["command"],
                    "description":"Typed tagged service command. capabilities, grants, undo and redo have no other fields. inspect takes clip_offset and marker_offset (decimal strings), limit (1..64). inspect_tracks requires the current document reference from inspect and takes offset (canonical unsigned decimal string) and limit (1..64). It reads only the raw focused track Vec in saved order, including busy or locked scopes, without finishing live edits or validating data. Each row reports the saved TrackId as id (not its row index), the raw focused track_index, stored nullable name with UTF-8-safe 1024-byte bound and name_truncated, locked/hidden/muted flags and direct clip_count. Explicit null names remain null, not localized display names; duplicate saved IDs are reported separately without a validity promise. It returns kind tracks_info with inspection containing document, track_count, tracks and next_offset. It expands no clips, nested timelines, sources or files and changes no history, selection, playback, range or jobs. inspect_captions requires the current document reference from inspect and takes offset (canonical unsigned decimal string) and limit (1..64). It returns only the focused accepted caption lane with exact local tick strings, bounded UTF-8 text (1024 bytes) and explicit truncation; no source transcripts or unapplied drafts. Existing has_fade/has_typewriter remain. Optional fade/typewriter summaries use a state tag: none means absent, canonical returns exact nonnegative cue-local duration tick strings (fade entry/exit; Typewriter duration), custom means the authored/phase-preserved curve is not exactly canonical and returns no guessed durations or raw keys. New service responses always include both summaries; a missing older response field is unavailable, never inferred none from the booleans. Canonical zero fade edges and instant Typewriter zero remain present effects, distinct from absence. Optional colors returns actual foreground RGBA and required background null-or-RGBA, each array exactly four integer bytes 0..255. New service replies include colors for each requested cue; a missing older colors field is unavailable, not inferred defaults. Explicit null means absent background, whereas an alpha-zero array remains present with its stored RGB bytes. Color readback does not expose fonts, layout or other styles and adds no writes or source access. Keep an unedited other color from the same fresh read and use its current DocumentRef for set_caption_colors; stale references refuse. Only the requested at-most64 accepted cues are recognized without normalizing/writing curves, reading sources or inferring word/speech times. edit_batch takes operations (rename_clip: clip/name; add_marker: time/label; update_marker: marker/time/label; remove_marker: marker; move_clips: clips/delta; split_clip: clip/time; delete_clips: clips; update_caption_text: caption/text; update_caption_timing: caption/start/end; set_caption_fade: caption/entry/exit; clear_caption_fade: caption; set_caption_typewriter: caption/duration; clear_caption_typewriter: caption; set_caption_colors: caption/foreground/background; add_caption: start/end/text; remove_caption: caption), each with an edit tag. add_caption uses exact local signed tick strings with start>=0 and duration>=1ms; point, negative, sub-ms and unrepresentable intervals refuse before ordinary model insertion can clamp them. It creates one ordinary default manual cue and returns its ID. remove_caption addresses an existing cue only; a missing cue rolls back the entire mixed batch. Removed and newly returned caption IDs stay reserved for that batch, not across later requests/history. update_caption_text replaces literal text of an existing focused-lane cue only, with a canonical caption ID and at most 4096 UTF-8 bytes, without NUL. It does not change caption identity, timing, styles, fade/typewriter or import metadata; equal text is a true no-op. update_caption_timing replaces only start/end of an existing accepted focused-lane cue and applies the ordinary stable start ordering. It requires exact nonnegative local signed tick strings and at least one millisecond, without clamping, widening, trimming or inferring times. Text, identity, styles, import metadata and the stored fade/typewriter curve values are unchanged; overlaps remain allowed, equal admitted times are a true no-op. set_caption_fade explicitly replaces the complete existing authored/phase-preserved opacity curve with the ordinary canonical CaptionFade duration curve. entry/exit are canonical nonnegative signed-64 tick strings denoting cue-local edge durations, with wide checked entry+exit<=cue duration; invalid inputs refuse, never clamp. Zero/zero stores Some(constant opacity 1), distinct from clear_caption_fade which removes only fade. Equal complete curves and clearing None are true admitted no-ops. These operations preserve caption ID/text/timing/order/styles/import metadata and Typewriter; existing absolute-key-time validation, atomic rollback, one Undo and ordinary recognition-revocation hooks apply. No generic key/curve API, source transcript editing or word/speech timing is offered. set_caption_typewriter explicitly replaces the complete authored/trim-preserved visual reveal curve using the ordinary canonical duration API. duration is a canonical nonnegative signed-64 cue-local duration tick string that must fit the complete cue span under wide checked arithmetic; invalid values refuse, never clamp. Zero stores Some(instant full text), distinct from clear_caption_typewriter which removes only visual reveal. Equal complete effects and clearing None are true admitted no-ops. Fade, caption ID/text/timing/order/styles/import data and all source clocks remain unchanged, with the same guards, absolute-key validation, atomic Undo/retry and ordinary notification path. This is visual character reveal only, without word/speech alignment, recognition, source identity or accuracy claims. Times and deltas are signed decimal tick strings; clip ID arrays are nonempty, unique and bounded at 64. Moves stay on their current tracks, splits use the focused timeline clock and return new IDs, and deletion is ordinary non-ripple deletion. Linked recording partners share the edit; locks and unrepresentable clocks refuse the whole batch. update_marker changes only time and literal label of an existing manual focused-timeline marker, with canonical ID/local ticks, nonnegative exact time and at most 4096 UTF-8 label bytes without NUL. It uses normal stable time ordering; identical admitted time/label is a true no-op. It never addresses clip/media/recorded-source markers or converts source clocks. Batches containing update_marker refuse any reuse of a marker identity removed earlier in that batch; this is not a durable reservation or a change to old add/remove-only batches. project_open, media_import, save_as and export_start take an opaque grant supplied by the app user, never a path. job_status and job_cancel take an opaque job. Project Open requires a clean current document and ends this connection after its terminal receipt; share the replacement explicitly. Media import is an owned job with one Undo per successful file and no implicit sidecars. Save is a new project file; export is the app's fixed MP4 mode. On Windows, record_start consumes an opaque recording grant explicitly issued by the app user. record_set_paused takes recording and the desired paused boolean, never a toggle. record_stop requests asynchronous retirement; record_status observes the typed recording state. No recording command accepts a region, device or path. set_caption_colors changes only accepted caption text foreground RGBA and background fill. foreground requires exactly four integer bytes 0..255; background is required and must be null or the same RGBA array. Null removes it; an alpha-zero array stays present. Missing background refuses. Equal colors are a true admitted no-op; fonts, size, paragraph layout, all other style fields, text, timing, identity/import data, fade and Typewriter remain. Inspect clip rows include media_binding: explicit not_media, or media with the saved media ID and both required nullable decimal-string video_stream/audio_stream GLOBAL file indices. These are saved bindings, never filtered ordinals or a stream-availability/metadata check. An older missing media_binding is unavailable, not evidence of no media. This read does not inspect paths, nested content or files. choose_audio_stream is a separate top-level command taking clip and audio_stream as canonical unsigned decimal strings. audio_stream is the saved GLOBAL file index, never a filtered ordinal. The clip must equal the single actual selected ordinary Media clip with an existing Some audio binding; selection/focus never changes implicitly. It reuses the app's Properties choice and existing ready-library/file/unique-stream/lock checks; None attach/detach, stills and Groups refuse. A newly chosen target must be valid mono/stereo. A stable admitted current value is unchanged success even for an unsupported current layout, without history or cancellation. Changed success alters only that saved index with one Undo and ordinary immediate recognition/preview revocation. Human live edits and other busy guards refuse even no-ops. The result returns the fresh document, clip, global audio_stream and changed boolean; exact retries reuse the original receipt. No speech duration cap, decode, path or source override is introduced. Optional alignment in inspect_captions is the actual stored horizontal alignment: left, center or right. New replies always include it for each requested cue; an older missing field is unavailable, never guessed center. set_caption_alignment takes caption/alignment inside edit_batch and changes only accepted cue.style.text.align. Equal alignment is a true admitted no-op. All other paragraph/font/style/color/vertical fields, caption text/timing/identity/import data, fade and Typewriter remain unchanged under the existing current-document/locks/live-edit/pending-capture/atomic rollback/one Undo/retry rules. Inspect clip rows also include source_clock with the containing clip's exact saved source_in and required nullable source_len signed decimal tick strings, plus integer speed_ppm as a decimal U64 string. Null source_len means unknown; \"0\" is explicit zero. Speed PPM0 is still,1000000 normal,2000000 double; no float factor or derived clock is returned. Older missing source_clock is unavailable, not zero or default speed. Group/still clips report their own saved fields without child/source inspection, normalization, metadata/file access or a timeline-mapping claim. rename_track is an edit_batch operation with track (canonical unsigned decimal saved TrackId) and required name (literal string or explicit null). It resolves exactly one track in the currently focused timeline; missing or duplicate IDs refuse. Null restores the default name; even empty strings and whitespace remain literal. Names are bounded to4096 UTF-8 bytes with NUL refused. Locked targets refuse even equal names. Equal fresh admitted values are true no-ops. Only track.name changes; all explicit links/sync fields, clips/captions/source IDs and UI selection/playhead/range remain unchanged. Existing current-document/owner/focus/live-edit/pending-capture/atomic rollback/one Undo/retry guards apply. As in ordinary naming, later recording track-kind heuristics naturally read the saved name; no extra unlink/reclassification operation occurs. set_track_muted and set_track_hidden are edit_batch operations taking track as a canonical unsigned decimal-string saved TrackId plus the required muted or hidden boolean. They address one unique track in the CURRENT focused timeline, including empty tracks, never a row index, child track or global search. Only that named flag changes; clips, other track fields, source/caption/sync data, selection and clocks remain unchanged. Locked targets refuse even equal values; duplicate local IDs refuse as ambiguous. An admitted equal value is a true no-op without new history or cancellation. Existing fresh-document, live-edit, pending-capture, owned-job, atomic rollback, one Undo and sequence-retry rules apply. set_clip_speed is an edit_batch operation taking clip and speed_ppm as canonical unsigned decimal strings. PPM must be100000..10000000;1000000 is normal and2000000 double. Still/zero, floating factors and clamping refuse. The exact unique saved ordinary moving Media clip and every complete edit/saved-sync partner must be qualified, source-bounded and unlocked, at most64 targets; Groups, annotations, Lottie and range/freeze edits refuse. The current focused UI frame rate is captured once for the normal with_partners/set_speed path, after conservative checked admission. Extreme or unrepresentable clock cases may refuse; support for every near-limit clock is not promised. An admitted all-member equality is a true no-op, but locked members refuse equality too. Existing normal duration/animation/transition/magnetic packing may move neighbors; speed_clips reports only the speed-target closure, not the complete diff. No source I/O, source override, speech-duration cap or selection/playhead/range change is introduced. All current document/owner/focus/busy/live-edit/pending-capture/atomic rollback/one Undo/retry/ordinary changed-notification guards remain. set_track_gain is an edit_batch operation taking track as a canonical unsigned saved TrackId and gain_millidb as a required canonical signed decimal string in -60000..12000 inclusive. Bounds are checked before conversion. -60000 stores exactly zero linear gain; other values use the ordinary db_to_gain(millidb/1000.0) conversion. This changes only Track.volume, not the distinct saved muted flag, ducking or clip audio envelopes/source clocks. The track ID must be unique in the currently focused timeline, never a row index or child/global lookup. Missing/duplicate/locked targets refuse; locks refuse even equality. Equal resulting f32 gain is a true admitted no-op without history or cancellation. Current document/owner/focus/busy/live-edit/pending-capture, atomic rollback, one Undo, retry and ordinary changed-notification rules remain. This edit performs no source I/O; inspect_tracks reports the saved gain. Each new inspect_tracks row includes gain: {state:\"finite\", linear_gain:\"<canonical finite f32>\"} or {state:\"invalid\"}. linear_gain is the exact saved linear track volume formatted with f32::to_string, including distinct \"-0\" and finite negative/unusual values; it is not dB, milliDB, PPM, a normalized/clamped value or permission/lock/validity inference. The finite value field is required and string-only; its spelling must exactly match finite f32 canonical text. Invalid means only that the raw saved value is nonfinite; NaN/inf numeric JSON is never returned. Missing gain in an older response is unavailable, never default unity/zero. Read the fresh gain before a separate gain edit; retrying the same old sequence intentionally returns its original page. Existing requested-row bounds, current focus/reference, busy/locked read and history policy remain unchanged, without sources, paths, child traversal, workers or hidden writes. set_track_camera_exempt is an edit_batch operation taking track as a canonical unsigned saved TrackId and the required camera_exempt boolean. It changes only the existing saved Track camera-follow exemption: true keeps that track in the output frame when the composition camera moves; false follows the composition camera. It addresses exactly one unique track in the CURRENT focused timeline, never a row index, selection fallback or child/global lookup. Missing, duplicate, local locked and ancestor-locked targets refuse even equal values. Equal admitted values are true no-ops without history, live-edit finish or cancellation. Existing current document/owner/focus/busy/pending/atomic rollback/one Undo/retry and changed-notification rules remain. No camera creation, renderer policy, clip movement or source access is introduced. InspectTracks includes optional camera_exempt for each returned focused track. New replies always include the exact saved Track.camera_exempt boolean; an older missing field is unavailable, never inferred follow/fixed or a default. This observes existing TrackFollow/TrackFixed data only, without effective inherited camera/layout/permission or render inference. It reads only requested rows under the existing bounded current-document policy, including busy/locked observations, with no normalization, child/source/file access, history action or live-edit completion. Inspection additionally includes optional frame_rate with exact current editor num/den canonical unsigned strings; no rounded or source-media FPS. Optional view contains the actual focused UI playhead and required nullable range start/end as canonical signed local ticks. These are raw UI state, not shown_time, source clocks or audible player position; no normalization or ownership inference. Optional timeline_end is known with exact signed time or invalid if an evaluated last-clip addition cannot be represented. It matches focused Timeline::end: each track LAST clip end or zero, maximum or zero for no tracks, then max of existing caption end; no marker, view/range, child/source or max-all-clip policy. New replies include all three; older missing summaries are unavailable, never default FPS/zero/no range. Raw zero rates or invalid/reversed UI state do not promise usability. View moves need not change model revision; identical retries retain their old snapshot, while a new sequence reads current state. Existing bootstrap/reference/busy/locked/page/UTF8/history/source-I/O rules stay. set_clip_opacity is an edit_batch operation taking clip as a canonical unsigned saved ClipId and required opacity_ppm as a canonical unsigned integer string from0 through1000000. It targets one unique existing picture clip in the CURRENT focused timeline using the existing Properties has_video eligibility, including annotation region effects. Audio-only/streamless Media, any authored opacity keys (even a single equal key), missing/duplicate IDs and local/ancestor locks refuse, including equality. It writes only the constant transform.opacity.value using ordinary f32(ppm)/1000000, without a float argument, hidden clamp, key replacement, partner expansion/retiming, source lookup or clip/selection change. Admitted equal f32 values are true no-ops with no history/live-edit finish/cancellation. Current document/owner/focus/busy/pending/atomic rollback/one Undo/retry and changed notifications remain. Returned SetClipOpacity identifies the addressed clip; this is not a source alpha conversion, renderer policy or generic curve API. Inspect clip rows include optional opacity describing only each containing clip's saved transform.opacity. New rows always include it; an older missing field is unavailable, never guessed opaque. A constant state has required value as the exact canonical finite f32 string, including -0 and finite raw out-of-range values; invalid marks a nonfinite constant. Custom means authored keys are present and returns no keys, sampled value, or curve-validity assertion: even malformed authored curves remain deliberately opaque. This O(1) observation does not scan or normalize curves, evaluate a playhead/center-time opacity, infer render/permission/setter admission, inspect child/source content or change the existing bounded page/history/selection/retry rules. Each new Inspect clip row includes sync_identity:{sync_group:null|\"<canonical unsigned ID>\"}. It copies only that containing clip's current saved sync_group, including explicit zero or unusual IDs; Group rows do not inspect children. The nested sync_group member is required, and null means this field is absent. Missing outer sync_identity in older replies is unavailable, not proof of no group. This raw field is not an edit/speed partner closure, durable external identity, source-media equality, validity, lock or permission claim. Edit links, automatic/source-link rules, locks and command context can change partner behavior; None does not prove no partners. Existing bounded requested-row/current-focus/ref/busy/locked/retry policy stays unchanged. No files, sources, child traversal, jobs, history, selection, playback/range or live-edit changes occur. SetCaptionEmphasis explicitly writes only the existing accepted cue bold/italic booleans, not its family, size, alignment, text, times or curves. Both booleans and saved caption ID are required; normal current-reference/idle/lock/atomic-Undo/no-op/retry rules remain. InspectCaptions includes optional emphasis with required bold/italic; new rows always include raw flags, older absence is unavailable, not false. These font requests do not guarantee availability of a native font face. Inspect clip rows include optional pose describing only each containing clip's raw saved transform channels. New rows always include required position/scale/rotation states, even for audio metadata; an older missing pose is unavailable. With no authored keys, position reports an exact two-entry canonical finite f32 string pair (stored canvas-center pixel offset), scale the stored uniform factor, rotation clockwise degrees without normalization. Each constant has required value; nonfinite base members yield invalid. Each channel with any keys reports custom, without keys, curve-validity or time-sample assertions. Raw -0 and finite out-of-range constants are preserved. This O(1) per-channel observation ignores other render modifiers and is not a world/camera/render position, effective transform or setter permission. Existing bounded paging, current references, retry/history/UI guards remain; no sampling, child/source/file access or normalization occurs. set_clip_position is an edit_batch operation taking clip as a canonical saved ClipId and both required x_millipixels/y_millipixels as canonical signed64 decimal strings. Both integers must be within -100000000..100000000, exactly the existing Properties +/-100000 pixel range, before conversion; no float argument, hidden clamp or omitted axis is accepted. The stored pair is ordinary f32(millipixels)/1000, so requested millipixels can quantize (for example99999999 and100000000 both store100000px); this is not guaranteed millipixel precision. It addresses one unique CURRENT focused picture clip using existing has_video eligibility, with local/ancestor locks and any authored POSITION keys refusing even equality. Other channel keys remain unchanged. Only position.value changes; no wholeClip/key replacement, partner expansion, retiming, source access or selection change. Equal resulting pairs are true no-ops preserving existing zero signs, history, human live edits and async authority; current strong-reference/busy/pending/atomic rollback/one Undo/retry/changed notifications remain. This is saved base position, not a sampled motion/behavior/camera/source position. `set_clip_scale` and `set_clip_rotation` are EditBatch operations on one unique saved picture ClipId in the current focus. Use canonical decimal-string `clip`, and required `scale_ppm`10000..20000000 or signed `millidegrees`-3600000..3600000. Scale1000000 is1; rotation90000 is90degrees. Numeric JSON, extra fields, missing values and out-of-domain integers refuse. The saved f32 is integer cast divided by1000000 for scale or1000 for rotation, without clamping or floating arguments; nearby large scale integers can map to the same f32.  Only the requested channel's constant `.value` changes. Any authored keys on that channel refuse even an equal request; other animated channels remain. Audio-only or streamless sources, missing/ambiguous IDs and local/ancestor locks refuse, including equality. Picture eligibility matches existing Properties `has_video`, including eligible Group/annotation pictures. This does not edit partners, curves, source/time fields, selection or view state. Equal admitted f32 values are true no-ops, retaining saved negative-zero rotation. Existing fresh refs, busy/live-edit, pending capture, atomic rollback, one Undo, exact retry and change notifications remain authoritative. No child/global fallback, source I/O or render-policy change. Use capabilities for the service's current command list. The shared Rust DTO validates every field; this open command schema permits additive service commands without a second dispatcher.",
                    "properties":{"command":{"type":"string","enum":capabilities.commands},"clip":unsigned_schema(),"audio_stream":unsigned_schema(),"grant":unsigned_schema(),"job":unsigned_schema(),"recording":unsigned_schema(),"paused":{"type":"boolean"},"offset":unsigned_schema(),"limit":{"type":"integer","minimum":1,"maximum":protocol::MAX_PAGE},"operations":{"type":"array","minItems":1,"maxItems":protocol::MAX_BATCH,"items":edit_schema}},
                    "additionalProperties":true
                }
            }
        },
        "annotations":{"readOnlyHint":false,"destructiveHint":true,"idempotentHint":false,"openWorldHint":false},
        "execution":{"taskSupport":"forbidden"}
    });
    media_catalogue::extend(&mut tool);
    media_streams::extend(&mut tool);
    media_place::extend(&mut tool);
    cursor_image_media::extend(&mut tool);
    lut_from_grant::extend(&mut tool);
    color_effect_review::extend(&mut tool);
    watermark_media::extend(&mut tool);
    media_matte::extend(&mut tool);
    select_clips::extend(&mut tool);
    select_caption::extend(&mut tool);
    seek::extend(&mut tool);
    set_range::extend(&mut tool);
    focus_root::extend(&mut tool);
    focus_group::extend(&mut tool);
    clip_group::extend(&mut tool);
    clip_crop::describe(&mut tool);
    crop_keys::describe(&mut tool);
    clip_corner_pin::describe(&mut tool);
    corner_keys::describe(&mut tool);
    clip_gain::describe(&mut tool);
    gain_keys::describe(&mut tool);
    clip_fades::describe(&mut tool);
    position_keys::describe(&mut tool);
    opacity_keys::describe(&mut tool);
    clip_behaviors::describe(&mut tool);
    behavior_parameters::describe(&mut tool);
    behavior_easing::describe(&mut tool);
    progress_timing::describe(&mut tool);
    scale_keys::describe(&mut tool);
    rotation_keys::describe(&mut tool);
    opacity_key_easing::describe(&mut tool);
    inspection_budget::describe(&mut tool);
    clip_pitch::describe(&mut tool);
    clip_limiter::describe(&mut tool);
    clip_compressor::describe(&mut tool);
    clip_noise_removal::describe(&mut tool);
    clip_levels::describe(&mut tool);
    clip_transitions::describe(&mut tool);
    clip_keep_pitch::describe(&mut tool);
    clip_trim::describe(&mut tool);
    frame_holds::describe(&mut tool);
    still_length::describe(&mut tool);
    range_speed::describe(&mut tool);
    delete_range::describe(&mut tool);
    duplicate_clips::describe(&mut tool);
    cursor_controls::describe(&mut tool);
    cursor_builtin::describe(&mut tool);
    cursor_hotspot::describe(&mut tool);
    cursor_decorations::describe(&mut tool);
    cursor_magnify::describe(&mut tool);
    cursor_click_feedback::describe(&mut tool);
    duplicate_at::describe(&mut tool);
    ripple_delete::describe(&mut tool);
    copy_range_at::describe(&mut tool);
    timed_layout_detach::describe(&mut tool);
    detach_audio::describe(&mut tool);
    group_edits::describe(&mut tool);
    clip_links::describe(&mut tool);
    workflow_read::extend(&mut tool);
    clip_markers::extend(&mut tool);
    clip_keys::extend(&mut tool);
    clip_keys::describe(&mut tool);
    corner_keys_page::extend(&mut tool);
    corner_keys_page::describe(&mut tool);
    behavior_pages::extend(&mut tool);
    behavior_pages::describe(&mut tool);
    progress_keys::extend(&mut tool);
    progress_keys::describe(&mut tool);
    motion_points_page::extend(&mut tool);
    motion_points_page::describe(&mut tool);
    artwork_shapes::extend(&mut tool);
    artwork_shapes::describe(&mut tool);
    svg_gradient_colors::extend(&mut tool);
    svg_gradient_colors::describe(&mut tool);
    training_pass::describe(&mut tool);
    project_format::describe(&mut tool);
    training_questions::describe(&mut tool);
    training_hotspots::describe(&mut tool);
    training_order::describe(&mut tool);
    track_ducking::describe(&mut tool);
    track_height::describe(&mut tool);
    track_magnetic::describe(&mut tool);
    clip_color_param::describe(&mut tool);
    clip_color_adjust::describe(&mut tool);
    clip_chroma_key::describe(&mut tool);
    clip_matte::describe(&mut tool);
    matte_mode::describe(&mut tool);
    clip_picture_frame::describe(&mut tool);
    artwork_paint::describe(&mut tool);
    clip_shadow_glow::describe(&mut tool);
    clip_device_frame::describe(&mut tool);
    background_palette::describe(&mut tool);
    background_motion::describe(&mut tool);
    background_kind::describe(&mut tool);
    canvas_background::describe(&mut tool);
    watermark_style::describe(&mut tool);
    watermark_state::describe(&mut tool);
    watermark_read::describe(&mut tool);
    clip_mask::describe(&mut tool);
    clip_matte_read::describe(&mut tool);
    clip_motion_blur::describe(&mut tool);
    clip_motion_path::describe(&mut tool);
    path_easing::describe(&mut tool);
    motion_points::describe(&mut tool);
    clip_lut::describe(&mut tool);
    clip_freeze_region::describe(&mut tool);
    annotation_paint::describe(&mut tool);
    annotation_text::describe(&mut tool);
    annotation_style::describe(&mut tool);
    annotation_geometry::describe(&mut tool);
    annotation_create::describe(&mut tool);
    background_create::describe(&mut tool);
    annotation_audio::describe(&mut tool);
    annotation_visualizer_create::describe(&mut tool);
    annotation_sketch::describe(&mut tool);
    annotation_text_outline::describe(&mut tool);
    annotation_line_ends::describe(&mut tool);

    annotation_shadow::describe(&mut tool);

    annotation_region::describe(&mut tool);
    audio_flac::describe(&mut tool);
    animated_gif::describe(&mut tool);
    software_webm::describe(&mut tool);
    compressed_audio::describe(&mut tool);
    software_mkv::describe(&mut tool);
    fixed_video::describe(&mut tool);
    html_grant::describe(&mut tool);
    audio_wav::describe(&mut tool);
    clip_color_lifecycle::describe(&mut tool);
    scorm_grant::describe(&mut tool);
    transcript_draft::describe(&mut tool);
    caption_typography::describe(&mut tool);
    caption_font::describe(&mut tool);
    tool
}

fn unavailable(id: Value) -> Value {
    result(
        id,
        json!({
            "content":[{"type":"text","text":"The local automation connection failed or returned an invalid reply. The execution outcome may be unknown. This adapter will disconnect and will not retry the command."}],
            "isError":true
        }),
    )
}

/// One serial stdio connection. EOF drops the caller-owned authenticated client.
/// Unknown notifications are ignored; notifications never execute service work.
fn serve(
    mut reader: impl BufRead,
    mut writer: impl Write,
    mut exchange: impl FnMut(&[u8]) -> io::Result<Vec<u8>>,
) -> io::Result<()> {
    let mut phase = Phase::Initial;
    loop {
        let bytes = match read_line(&mut reader)? {
            Line::Eof => return Ok(()),
            Line::TooLarge => {
                write_message(
                    &mut writer,
                    &error(Value::Null, -32600, "Message exceeds the stdio bound"),
                )?;
                return Ok(());
            }
            Line::Unterminated => {
                write_message(
                    &mut writer,
                    &error(Value::Null, -32700, "Unterminated stdio message"),
                )?;
                return Ok(());
            }
            Line::Message(bytes) => bytes,
        };
        let message: Message = match serde_json::from_slice(&bytes) {
            Ok(message) => message,
            Err(parse) => {
                let (code, text) = if parse.is_syntax() || parse.is_eof() {
                    (-32700, "Invalid JSON")
                } else {
                    (-32600, "Invalid JSON-RPC request")
                };
                write_message(&mut writer, &error(Value::Null, code, text))?;
                continue;
            }
        };
        if message.jsonrpc != "2.0" {
            write_message(
                &mut writer,
                &error(Value::Null, -32600, "Invalid JSON-RPC version"),
            )?;
            continue;
        }
        let Id::Present(id) = message.id else {
            if message.method == "notifications/initialized"
                && phase == Phase::AwaitInitialized
                && empty_params(&message.params)
            {
                phase = Phase::Ready;
            }
            continue;
        };
        let reply = match message.method.as_str() {
            "ping" if empty_params(&message.params) => result(id, json!({})),
            "ping" => error(id, -32602, "Invalid ping parameters"),
            "initialize" if phase != Phase::Initial => error(id, -32600, "Already initialized"),
            "initialize" if !valid_initialize(&message.params) => {
                error(id, -32602, "Invalid initialization parameters")
            }
            "initialize" => {
                phase = Phase::AwaitInitialized;
                result(
                    id,
                    json!({
                        "protocolVersion":MCP_VERSION,
                        "capabilities":{"tools":{"listChanged":false}},
                        "serverInfo":{"name":ct_brand::APP_ID,"title":ct_brand::APP_NAME,"version":ct_brand::APP_VERSION},
                        "instructions":"This adapter uses only the explicitly enabled local app session. Keep the caller's command sequence and complete request unchanged for an exact retry. No automatic mutation retry, reconnect, external URLs or shell execution is provided."
                    }),
                )
            }
            _ if phase != Phase::Ready => error(
                id,
                -32002,
                "Initialize and send notifications/initialized first",
            ),
            "tools/list" if empty_params(&message.params) => result(id, json!({"tools":[tool()]})),
            "tools/list" => error(id, -32602, "This fixed tool list has no cursor"),
            "tools/call" => {
                let parsed: CallMessage = match serde_json::from_slice(&bytes) {
                    Ok(call) => call,
                    Err(_) => {
                        write_message(
                            &mut writer,
                            &error(id, -32602, "Invalid typed tool arguments"),
                        )?;
                        continue;
                    }
                };
                if parsed.params.name != TOOL_NAME {
                    write_message(&mut writer, &error(id, -32602, "Unknown tool"))?;
                    continue;
                }
                let request = parsed.params.arguments;
                let encoded = serde_json::to_vec(&request).map_err(io::Error::other)?;
                if encoded.len() > protocol::MAX_MESSAGE_BYTES {
                    write_message(
                        &mut writer,
                        &error(id, -32602, "Automation request exceeds its bound"),
                    )?;
                    continue;
                }
                // Semantic failures are accepted by the service's retry ledger;
                // locally calling Request::validate would silently bypass it.
                let reply = exchange(&encoded)
                    .ok()
                    .filter(|bytes| bytes.len() <= protocol::MAX_REPLY_BYTES)
                    .and_then(|bytes| serde_json::from_slice::<Reply>(&bytes).ok())
                    .filter(|reply| reply.sequence == request.sequence);
                let Some(reply) = reply else {
                    write_message(&mut writer, &unavailable(id))?;
                    return Ok(());
                };
                let text = serde_json::to_string(&reply).map_err(io::Error::other)?;
                let is_error = reply.result.is_err();
                result(
                    id,
                    json!({"content":[{"type":"text","text":text}],"structuredContent":reply,"isError":is_error}),
                )
            }
            _ => error(id, -32601, "Method not found"),
        };
        write_message(&mut writer, &reply)?;
    }
}

/// Entry point for the console binary's explicit `--mcp` mode. Secrets are read
/// only from the environment and never included in stdout/stderr diagnostics.
pub fn run_stdio() -> i32 {
    let (Ok(pipe), Ok(token)) = (
        std::env::var("CT_AUTOMATION_PIPE"),
        std::env::var("CT_AUTOMATION_TOKEN"),
    ) else {
        eprintln!("Local automation credentials are required in the environment.");
        return 2;
    };
    let mut client = match super::transport::Client::connect(&pipe, &token) {
        Ok(client) => client,
        Err(_) => {
            eprintln!("Could not connect to the explicitly enabled local automation session.");
            return 2;
        }
    };
    let stdin = io::stdin();
    let stdout = io::stdout();
    match serve(stdin.lock(), stdout.lock(), |request| {
        client.exchange(request)
    }) {
        Ok(()) => 0,
        Err(_) => {
            eprintln!("Local automation stdio transport ended with an I/O error.");
            1
        }
    }
}

#[cfg(test)]
mod tests;
