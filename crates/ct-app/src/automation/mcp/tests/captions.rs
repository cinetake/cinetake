//! One actual MCP loop over the authenticated pipe, with a reference from Inspect.
use super::*;
use crate::automation::{app_tests::Fixture, protocol::CaptionInspection, transport::Client};
use ct_model::{
    Time,
    captions::{CaptionFade, CaptionTypewriter},
};
use std::{
    io::{self, BufRead, Read, Write},
    sync::mpsc,
    thread,
};

struct Input {
    lines: mpsc::Receiver<Vec<u8>>,
    current: Cursor<Vec<u8>>,
}
impl BufRead for Input {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.current.position() as usize == self.current.get_ref().len() {
            self.current = Cursor::new(self.lines.recv().unwrap_or_default());
        }
        self.current.fill_buf()
    }
    fn consume(&mut self, count: usize) {
        self.current.consume(count);
    }
}
impl Read for Input {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let available = self.fill_buf()?;
        let count = available.len().min(out.len());
        out[..count].copy_from_slice(&available[..count]);
        self.consume(count);
        Ok(count)
    }
}
struct Output {
    line: Vec<u8>,
    replies: mpsc::Sender<Vec<u8>>,
}
impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.line.len().saturating_add(bytes.len()) > MAX_OUTPUT_BYTES + 1 {
            return Err(io::Error::other("fixture output line exceeded its bound"));
        }
        self.line.extend_from_slice(bytes);
        if self.line.last() == Some(&b'\n') {
            self.replies
                .send(std::mem::take(&mut self.line))
                .map_err(io::Error::other)?;
        }
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn answer(fixture: &mut Fixture, replies: &mpsc::Receiver<Vec<u8>>) -> Value {
    let line = fixture.pump(|| replies.try_recv().ok());
    serde_json::from_slice(&line).unwrap()
}
fn typed(value: &Value) -> Reply {
    let structured: Reply =
        serde_json::from_value(value["result"]["structuredContent"].clone()).unwrap();
    let text: Reply =
        serde_json::from_str(value["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(structured, text);
    structured
}

#[test]
fn actual_mcp_caption_pages_require_inspect_reference_and_preserve_ui_history() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut fixture = Fixture::new();
    fixture.app.doc.editor.apply_untracked(|project| {
        let start = Time::from_millis(100) + Time(7);
        let end = Time::from_millis(500) + Time(11);
        let id = project.timeline.captions.add(
            start,
            end,
            "Literal <caption> & ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢".into(),
        );
        let cue = project.timeline.captions.cue_mut(id).unwrap();
        cue.fade = Some(CaptionFade::preset(end - start));
        cue.typewriter = Some(CaptionTypewriter::preset(end - start));
        project.timeline.captions.add(
            Time::from_millis(1000),
            Time::from_millis(1500),
            "Second accepted cue".into(),
        );
    });
    let before = fixture.app.root_project().clone();
    let undo = fixture.app.doc.editor.undo_id();
    let redo = fixture.app.doc.editor.redo_id();
    let revision = fixture.app.doc.editor.revision();
    let dirty = fixture.app.doc.is_dirty();
    let selection = fixture.app.state.selection.clone();
    let playhead = fixture.app.state.playhead;
    let range = fixture.app.state.timeline.range;
    let (pipe, token) = fixture.credentials();
    let (send, input) = mpsc::sync_channel(1);
    let (output, replies) = mpsc::channel();
    let (done, completion) = mpsc::channel();
    let worker = thread::spawn(move || {
        let result = (|| -> io::Result<()> {
            let mut client = Client::connect(&pipe, &token)?;
            serve(
                Input {
                    lines: input,
                    current: Cursor::new(Vec::new()),
                },
                Output {
                    line: Vec::new(),
                    replies: output,
                },
                |request| client.exchange(request),
            )
        })();
        let _ = done.send(result);
    });
    fixture.own_worker(worker);
    send.send(lines(&ready())).unwrap();
    assert_eq!(
        answer(&mut fixture, &replies)["result"]["protocolVersion"],
        MCP_VERSION
    );
    send.send(lines(&[
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    ]))
    .unwrap();
    let schema = answer(&mut fixture, &replies);
    let command_schema =
        &schema["result"]["tools"][0]["inputSchema"]["properties"]["command"]["properties"];
    assert!(
        command_schema["command"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("inspect_captions"))
    );
    assert_eq!(command_schema["offset"]["type"], "string");
    assert_eq!(command_schema["limit"]["minimum"], 1);
    assert_eq!(command_schema["limit"]["maximum"], 64);
    let mut inspect = request(1);
    inspect.command = Command::Inspect {
        clip_offset: U64(0),
        marker_offset: U64(0),
        limit: 1,
    };
    send.send(lines(&[call(2, &inspect)])).unwrap();
    let Outcome::Inspection(info) = typed(&answer(&mut fixture, &replies)).result.unwrap() else {
        panic!("existing Inspect must supply authority");
    };
    let mut captions = request(2);
    captions.document = Some(info.document.clone());
    captions.command = Command::InspectCaptions {
        offset: U64(0),
        limit: 1,
    };
    send.send(lines(&[call(3, &captions)])).unwrap();
    let first = typed(&answer(&mut fixture, &replies));
    let Outcome::CaptionInspection(CaptionInspection {
        count,
        document,
        scope_locked,
        captions: page,
        next_offset,
    }) = first.result.as_ref().unwrap()
    else {
        panic!("real MCP must return a typed caption page");
    };
    assert_eq!(*count, U64(2));
    assert_eq!(document, &info.document);
    assert!(!*scope_locked);
    assert_eq!(*next_offset, Some(U64(1)));
    assert_eq!(
        page[0].text,
        "Literal <caption> & ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢"
    );
    assert_eq!(
        page[0].start,
        protocol::I64((Time::from_millis(100) + Time(7)).ticks())
    );
    assert!(page[0].has_fade && page[0].has_typewriter && !page[0].text_truncated);
    let mut tail = captions.clone();
    tail.sequence = U64(3);
    tail.command = Command::InspectCaptions {
        offset: U64(1),
        limit: 64,
    };
    send.send(lines(&[call(4, &tail)])).unwrap();
    let Outcome::CaptionInspection(tail) = typed(&answer(&mut fixture, &replies)).result.unwrap()
    else {
        panic!("next page expected");
    };
    assert_eq!(tail.captions.len(), 1);
    assert_eq!(tail.captions[0].text, "Second accepted cue");
    assert_eq!(tail.next_offset, None);
    send.send(lines(&[call(5, &captions)])).unwrap();
    assert_eq!(
        typed(&answer(&mut fixture, &replies)),
        first,
        "explicit exact retry reuses receipt"
    );
    let mut missing = request(4);
    missing.command = Command::InspectCaptions {
        offset: U64(0),
        limit: 1,
    };
    send.send(lines(&[call(6, &missing)])).unwrap();
    let refused = answer(&mut fixture, &replies);
    assert_eq!(refused["result"]["isError"], true);
    assert_eq!(
        typed(&refused).result.unwrap_err().code,
        Code::StaleDocument
    );
    drop(send);
    fixture.pump(|| completion.try_recv().ok()).unwrap();
    fixture.join_worker();
    assert_eq!(fixture.app.root_project(), &before);
    assert_eq!(fixture.app.doc.editor.undo_id(), undo);
    assert_eq!(fixture.app.doc.editor.redo_id(), redo);
    assert_eq!(fixture.app.doc.editor.revision(), revision);
    assert_eq!(fixture.app.doc.is_dirty(), dirty);
    assert_eq!(fixture.app.state.selection, selection);
    assert_eq!(fixture.app.state.playhead, playhead);
    assert_eq!(fixture.app.state.timeline.range, range);
    assert!(!fixture.app.transcription_review.is_busy());
    fixture.close();
}

#[path = "captions/caption_text.rs"]
mod caption_text;

#[path = "captions/marker_update.rs"]
mod marker_update;

#[path = "captions/effects.rs"]
mod effects;

#[path = "captions/media_binding.rs"]
mod media_binding;

#[path = "captions/audio_choice.rs"]
mod audio_choice;

#[path = "captions/source_clock.rs"]
mod source_clock;

#[path = "captions/track_flags.rs"]
mod track_flags;
#[path = "captions/tracks.rs"]
mod tracks;

#[path = "captions/clip_name_required.rs"]
mod clip_name_required;
#[path = "captions/track_camera.rs"]
mod track_camera;

#[path = "captions/timeline_end.rs"]
mod timeline_end;
#[path = "captions/view.rs"]
mod view;

#[path = "captions/clip_opacity.rs"]
mod clip_opacity;

#[path = "captions/clip_opacity_read.rs"]
mod clip_opacity_read;

#[path = "captions/sync_identity.rs"]
mod sync_identity;

#[path = "captions/clip_pose_read.rs"]
mod clip_pose_read;

#[path = "captions/clip_position_write.rs"]
mod clip_position_write;

#[path = "captions/clip_scalar_pose_write.rs"]
mod clip_scalar_pose_write;

#[path = "captions/caption_emphasis.rs"]
mod caption_emphasis;

#[path = "captions/media_matte.rs"]
mod media_matte;
#[path = "captions/media_place.rs"]
mod media_place;
#[path = "captions/watermark_media.rs"]
mod watermark_media;

#[path = "captions/selection_read.rs"]
mod selection_read;

#[path = "captions/select_clips.rs"]
mod select_clips;

#[path = "captions/focus_root.rs"]
mod focus_root;

#[path = "captions/add_track.rs"]
mod add_track;

#[path = "captions/focus_group.rs"]
mod focus_group;

#[path = "captions/media_audio.rs"]
mod media_audio;

#[path = "captions/focused_placement.rs"]
mod focused_placement;

#[path = "captions/remove_track.rs"]
mod remove_track;

#[path = "captions/insert_track.rs"]
mod insert_track;

#[path = "captions/clip_crop.rs"]
mod clip_crop;

#[path = "captions/clip_gain.rs"]
mod clip_gain;
#[path = "captions/gain_keys.rs"]
mod gain_keys;

#[path = "captions/clip_fades.rs"]
mod clip_fades;

#[path = "captions/clip_pitch.rs"]
mod clip_pitch;

#[path = "captions/clip_keep_pitch.rs"]
mod clip_keep_pitch;

#[path = "captions/workflow_read.rs"]
mod workflow_read;

#[path = "captions/project_format.rs"]
mod project_format;
#[path = "captions/training_pass.rs"]
mod training_pass;

#[path = "captions/track_ducking.rs"]
mod track_ducking;

#[path = "captions/clip_color_param.rs"]
mod clip_color_param;

#[path = "captions/html_grant.rs"]
mod html_grant;

#[path = "captions/clip_color_lifecycle.rs"]
mod clip_color_lifecycle;

#[path = "captions/scorm_grant.rs"]
mod scorm_grant;

#[path = "captions/caption_typography.rs"]
mod caption_typography;

#[path = "captions/caption_font.rs"]
mod caption_font;

#[path = "captions/clip_color_adjust.rs"]
mod clip_color_adjust;

#[path = "captions/clip_chroma_key.rs"]
mod clip_chroma_key;
#[path = "captions/clip_matte.rs"]
mod clip_matte;

#[path = "captions/clip_picture_frame.rs"]
mod clip_picture_frame;

#[path = "captions/clip_shadow_glow.rs"]
mod clip_shadow_glow;

#[path = "captions/clip_device_frame.rs"]
mod clip_device_frame;

#[path = "captions/clip_mask.rs"]
mod clip_mask;

#[path = "captions/clip_motion_blur.rs"]
mod clip_motion_blur;

#[path = "captions/clip_lut.rs"]
mod clip_lut;

#[path = "captions/clip_freeze_region.rs"]
mod clip_freeze_region;

#[path = "captions/annotation_text.rs"]
mod annotation_text;

#[path = "captions/annotation_style.rs"]
mod annotation_style;

#[path = "captions/annotation_paint.rs"]
mod annotation_paint;

#[path = "captions/annotation_geometry.rs"]
mod annotation_geometry;

#[path = "captions/annotation_shadow.rs"]
mod annotation_shadow;

#[path = "captions/annotation_line_ends.rs"]
mod annotation_line_ends;

#[path = "captions/annotation_region.rs"]
mod annotation_region;

#[path = "captions/annotation_create.rs"]
mod annotation_create;

#[path = "captions/annotation_sketch.rs"]
mod annotation_sketch;

#[path = "captions/annotation_text_outline.rs"]
mod annotation_text_outline;

#[path = "captions/annotation_audio.rs"]
mod annotation_audio;

#[path = "captions/annotation_visualizer_create.rs"]
mod annotation_visualizer_create;

#[path = "captions/seek.rs"]
mod seek;

#[path = "captions/set_range.rs"]
mod set_range;

#[path = "captions/training_questions.rs"]
mod training_questions;

#[path = "captions/training_hotspots.rs"]
mod training_hotspots;

#[path = "captions/training_order.rs"]
mod training_order;

#[path = "captions/select_caption.rs"]
mod select_caption;

#[path = "captions/frame_png.rs"]
mod frame_png;

#[path = "captions/clip_markers.rs"]
mod clip_markers;

#[path = "captions/corner_keys_page.rs"]
mod corner_keys_page;

#[path = "captions/clip_keys.rs"]
mod clip_keys;

#[path = "captions/track_height.rs"]
mod track_height;

#[path = "captions/clip_links.rs"]
mod clip_links;

#[path = "captions/track_magnetic.rs"]
mod track_magnetic;

#[path = "captions/detach_audio.rs"]
mod detach_audio;
#[path = "captions/timed_layout_detach.rs"]
mod timed_layout_detach;

#[path = "captions/frame_holds.rs"]
mod frame_holds;

#[path = "captions/still_length.rs"]
mod still_length;

#[path = "captions/range_speed.rs"]
mod range_speed;

#[path = "captions/duplicate_at.rs"]
mod duplicate_at;

#[path = "captions/delete_range.rs"]
mod delete_range;

#[path = "captions/ripple_delete.rs"]
mod ripple_delete;

#[path = "captions/copy_range_at.rs"]
mod copy_range_at;

#[path = "captions/background_palette.rs"]
mod background_palette;

#[path = "captions/cursor_controls.rs"]
mod cursor_controls;

#[path = "captions/background_create.rs"]
mod background_create;

#[path = "captions/background_motion.rs"]
mod background_motion;

#[path = "captions/behavior_easing.rs"]
mod behavior_easing;
#[path = "captions/clip_behaviors.rs"]
mod clip_behaviors;
#[path = "captions/opacity_keys.rs"]
mod opacity_keys;
#[path = "captions/progress_timing.rs"]
mod progress_timing;
#[path = "captions/rotation_keys.rs"]
mod rotation_keys;

#[path = "captions/scale_keys.rs"]
mod scale_keys;
#[path = "captions/transform_keys.rs"]
mod transform_keys;

#[path = "captions/crop_keys.rs"]
mod crop_keys;

#[path = "captions/background_kind.rs"]
mod background_kind;
#[path = "captions/canvas_background.rs"]
mod canvas_background;
#[path = "captions/watermark_state.rs"]
mod watermark_state;
#[path = "captions/watermark_style.rs"]
mod watermark_style;

#[path = "captions/cursor_decorations.rs"]
mod cursor_decorations;

#[path = "captions/cursor_magnify.rs"]
mod cursor_magnify;

#[path = "captions/cursor_click_feedback.rs"]
mod cursor_click_feedback;

#[path = "captions/opacity_key_easing.rs"]
mod opacity_key_easing;

#[path = "captions/clip_motion_path.rs"]
mod clip_motion_path;
#[path = "captions/motion_points.rs"]
mod motion_points;
#[path = "captions/path_easing.rs"]
mod path_easing;

#[path = "captions/inspection_budget.rs"]
mod inspection_budget;

#[path = "captions/position_keys.rs"]
mod position_keys;

#[path = "captions/clip_corner_pin.rs"]
mod clip_corner_pin;
#[path = "captions/corner_keys.rs"]
mod corner_keys;
#[path = "captions/crop_gain_render.rs"]
mod crop_gain_render;

#[path = "captions/behavior_pages.rs"]
mod behavior_pages;

#[path = "captions/behavior_parameters.rs"]
mod behavior_parameters;
#[path = "captions/progress_keys.rs"]
mod progress_keys;

#[path = "captions/watermark_read.rs"]
mod watermark_read;

#[path = "captions/artwork_paint.rs"]
mod artwork_paint;
#[path = "captions/artwork_shapes.rs"]
mod artwork_shapes;
#[path = "captions/clip_matte_read.rs"]
mod clip_matte_read;
#[path = "captions/matte_mode.rs"]
mod matte_mode;
#[path = "captions/motion_points_page.rs"]
mod motion_points_page;

#[path = "captions/svg_gradient_colors.rs"]
mod svg_gradient_colors;

#[path = "captions/lut_from_grant.rs"]
mod lut_from_grant;

#[path = "captions/color_effect_review.rs"]
mod color_effect_review;

#[path = "captions/cursor_builtin.rs"]
mod cursor_builtin;

#[path = "captions/cursor_hotspot.rs"]
mod cursor_hotspot;

#[path = "captions/cursor_image_media.rs"]
mod cursor_image_media;

#[path = "captions/audio_wav.rs"]
mod audio_wav;

#[path = "captions/audio_flac.rs"]
mod audio_flac;

#[path = "captions/animated_gif.rs"]
mod animated_gif;

#[path = "captions/compressed_audio.rs"]
mod compressed_audio;

#[path = "captions/software_webm.rs"]
mod software_webm;

#[path = "captions/software_mkv.rs"]
mod software_mkv;

#[path = "captions/fixed_video.rs"]
mod fixed_video;
