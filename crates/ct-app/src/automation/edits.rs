//! One allowlisted batch, one existing scoped transaction, no external side effects.
use crate::EditorApp;
use ct_model::timeline::MIN_CLIP_DURATION;
use ct_model::{Clip, ClipId, ClipSource, EditError, MarkerId, Time, Timeline};

use super::protocol::{Code, Edit, EditResult, Failure, MAX_EDIT_CLIPS, U64};

#[path = "edits/annotation_text.rs"]
mod annotation_text;

#[path = "edits/add_track.rs"]
mod add_track;

#[path = "edits/insert_track.rs"]
mod insert_track;

#[path = "edits/remove_track.rs"]
mod remove_track;

#[path = "edits/move_track.rs"]
mod move_track;
#[path = "edits/track_magnetic.rs"]
mod track_magnetic;

#[path = "edits/copy_range_at.rs"]
mod copy_range_at;
#[path = "edits/duplicate_at.rs"]
mod duplicate_at;
#[path = "edits/duplicate_clips.rs"]
mod duplicate_clips;

#[path = "edits/timed_layout_detach.rs"]
mod timed_layout_detach;

#[path = "edits/detach_audio.rs"]
mod detach_audio;

#[path = "edits/frame_holds.rs"]
mod frame_holds;

#[path = "edits/ripple_delete.rs"]
mod ripple_delete;

#[path = "edits/range_speed.rs"]
mod range_speed;
#[path = "edits/still_length.rs"]
mod still_length;

#[path = "edits/delete_range.rs"]
mod delete_range;

#[path = "edits/group_clips.rs"]
mod group_clips;

#[path = "edits/annotation_region.rs"]
mod annotation_region;
#[path = "edits/annotation_shadow.rs"]
mod annotation_shadow;

#[path = "edits/annotation_sketch.rs"]
mod annotation_sketch;

#[path = "edits/annotation_create.rs"]
mod annotation_create;
#[path = "edits/background_create.rs"]
mod background_create;

#[path = "edits/annotation_audio_source.rs"]
mod annotation_audio_source;

#[path = "edits/annotation_geometry.rs"]
mod annotation_geometry;
#[path = "edits/annotation_line_ends.rs"]
mod annotation_line_ends;

#[path = "edits/annotation_paint.rs"]
mod annotation_paint;
#[path = "edits/annotation_text_outline.rs"]
mod annotation_text_outline;

#[path = "edits/annotation_style.rs"]
mod annotation_style;

#[path = "edits/caption_cues.rs"]
mod caption_cues;

#[path = "edits/caption_fade.rs"]
mod caption_fade;

#[path = "edits/caption_typewriter.rs"]
mod caption_typewriter;

#[path = "edits/caption_colors.rs"]
mod caption_colors;

#[path = "edits/caption_alignment.rs"]
mod caption_alignment;
#[path = "edits/caption_emphasis.rs"]
mod caption_emphasis;
#[path = "edits/caption_font.rs"]
mod caption_font;
#[path = "edits/caption_typography.rs"]
mod caption_typography;

#[path = "edits/clip_markers.rs"]
mod clip_markers;
#[path = "edits/marker_updates.rs"]
mod marker_updates;

#[path = "edits/track_flags.rs"]
mod track_flags;
#[path = "edits/track_height.rs"]
mod track_height;
#[path = "edits/track_names.rs"]
mod track_names;

#[path = "edits/background_kind.rs"]
mod background_kind;
#[path = "edits/background_motion.rs"]
mod background_motion;

#[path = "edits/background_palette.rs"]
mod background_palette;

#[path = "edits/clip_device_frame.rs"]
mod clip_device_frame;
#[path = "edits/clip_fades.rs"]
mod clip_fades;

#[path = "edits/artwork_paint.rs"]
mod artwork_paint;
#[path = "edits/clip_chroma_key.rs"]
mod clip_chroma_key;
#[path = "edits/clip_color_adjust.rs"]
mod clip_color_adjust;
#[path = "edits/clip_color_enabled.rs"]
mod clip_color_enabled;
#[path = "edits/clip_color_param.rs"]
mod clip_color_param;
#[path = "edits/clip_color_remove.rs"]
mod clip_color_remove;
#[path = "edits/clip_compressor.rs"]
mod clip_compressor;
#[path = "edits/clip_corner_pin.rs"]
mod clip_corner_pin;
#[path = "edits/clip_crop.rs"]
mod clip_crop;
#[path = "edits/clip_freeze_region.rs"]
mod clip_freeze_region;
#[path = "edits/clip_gain.rs"]
mod clip_gain;
#[path = "edits/clip_keep_pitch.rs"]
mod clip_keep_pitch;
#[path = "edits/clip_levels.rs"]
mod clip_levels;
#[path = "edits/clip_limiter.rs"]
mod clip_limiter;
#[path = "edits/clip_links.rs"]
mod clip_links;
#[path = "edits/clip_lut.rs"]
mod clip_lut;
#[path = "edits/clip_matte.rs"]
mod clip_matte;
#[path = "edits/corner_keys.rs"]
mod corner_keys;
#[path = "edits/crop_keys.rs"]
mod crop_keys;
#[path = "edits/gain_keys.rs"]
mod gain_keys;
#[path = "edits/matte_mode.rs"]
mod matte_mode;

#[path = "edits/clip_mask.rs"]
mod clip_mask;
#[path = "edits/clip_motion_blur.rs"]
mod clip_motion_blur;
#[path = "edits/clip_motion_path.rs"]
mod clip_motion_path;
#[path = "edits/clip_noise_removal.rs"]
mod clip_noise_removal;
#[path = "edits/clip_opacity.rs"]
mod clip_opacity;
#[path = "edits/motion_points.rs"]
mod motion_points;
#[path = "edits/path_easing.rs"]
mod path_easing;
#[path = "edits/svg_gradient_colors.rs"]
mod svg_gradient_colors;

#[path = "edits/clip_picture_frame.rs"]
mod clip_picture_frame;
#[path = "edits/clip_pitch.rs"]
mod clip_pitch;
#[path = "edits/clip_position_write.rs"]
mod clip_position_write;
#[path = "edits/clip_scalar_pose.rs"]
mod clip_scalar_pose;
#[path = "edits/clip_shadow_glow.rs"]
mod clip_shadow_glow;
#[path = "edits/clip_speeds.rs"]
mod clip_speeds;
#[path = "edits/clip_transitions.rs"]
mod clip_transitions;
#[path = "edits/clip_trim.rs"]
mod clip_trim;
#[path = "edits/cursor_magnify.rs"]
mod cursor_magnify;

#[path = "edits/behavior_easing.rs"]
mod behavior_easing;
#[path = "edits/behavior_parameters.rs"]
mod behavior_parameters;
#[path = "edits/behavior_timing.rs"]
mod behavior_timing;
#[path = "edits/clip_behaviors.rs"]
mod clip_behaviors;
#[path = "edits/cursor_builtin.rs"]
mod cursor_builtin;
#[path = "edits/cursor_click_feedback.rs"]
mod cursor_click_feedback;
#[path = "edits/cursor_controls.rs"]
mod cursor_controls;
#[path = "edits/cursor_decorations.rs"]
mod cursor_decorations;
#[path = "edits/cursor_hotspot.rs"]
mod cursor_hotspot;
#[path = "edits/opacity_key_easing.rs"]
mod opacity_key_easing;
#[path = "edits/opacity_keys.rs"]
mod opacity_keys;
#[path = "edits/path_duration.rs"]
mod path_duration;
#[path = "edits/position_keys.rs"]
mod position_keys;
#[path = "edits/progress_timing.rs"]
mod progress_timing;
#[path = "edits/rotation_keys.rs"]
mod rotation_keys;
#[path = "edits/scale_keys.rs"]
mod scale_keys;
#[path = "edits/track_camera.rs"]
mod track_camera;
#[path = "edits/track_ducking.rs"]
mod track_ducking;
#[path = "edits/track_gain.rs"]
mod track_gain;

#[path = "edits/canvas_background.rs"]
mod canvas_background;
#[path = "edits/project_format.rs"]
mod project_format;
#[path = "edits/training_hotspots.rs"]
mod training_hotspots;
#[path = "edits/training_order.rs"]
mod training_order;
#[path = "edits/training_pass.rs"]
mod training_pass;
#[path = "edits/training_questions.rs"]
mod training_questions;
#[path = "edits/watermark_state.rs"]
mod watermark_state;
#[path = "edits/watermark_style.rs"]
mod watermark_style;

pub(super) fn cursor_replacement_admit(
    project: &ct_model::Project,
    id: ClipId,
) -> ct_model::EditResult<()> {
    cursor_builtin::locate(project, id).map(|_| ())
}

pub struct Applied {
    pub changed: bool,
    pub operations: Vec<EditResult>,
}

pub fn apply(app: &mut EditorApp, edits: &[Edit], label: &str) -> Result<Applied, Failure> {
    if app.doc.editor.is_scope_locked() {
        return Err(Failure::new(
            Code::Locked,
            "the focused composition is locked",
        ));
    }
    // This snapshot exists only during this UI-thread transaction. Commands retain
    // IDs, never cached clips or a candidate from an earlier document revision.
    let original = app.root_project().timeline.clone();
    let focus = app.doc.editor.path().to_vec();
    if edits
        .iter()
        .any(|edit| matches!(edit, Edit::DetachTimedLayout { .. }))
        && app.state.project_format.is_open()
    {
        return Err(Failure::new(
            Code::Busy,
            "finish the human project-format draft first",
        ));
    }
    if edits.iter().any(watermark_state::is_edit) {
        if !focus.is_empty() {
            return Err(Failure::new(
                Code::InvalidEdit,
                "watermark state requires root focus",
            ));
        }
        if original.tracks.iter().any(|track| track.locked) {
            return Err(Failure::new(
                Code::Locked,
                "watermark state requires every root track unlocked",
            ));
        }
        if app.state.project_format.is_open() {
            return Err(Failure::new(
                Code::Busy,
                "finish the human project-format draft before changing watermark state",
            ));
        }
    }
    if !focus.is_empty()
        && edits
            .iter()
            .any(|edit| matches!(edit, Edit::AddBackground { .. }))
    {
        return Err(Failure::new(
            Code::InvalidEdit,
            "background creation requires root focus",
        ));
    }
    if !focus.is_empty()
        && edits
            .iter()
            .any(|edit| matches!(edit, Edit::CopyRangeAt { .. }))
    {
        return Err(Failure::new(
            Code::InvalidEdit,
            "range copy requires root focus",
        ));
    }
    if !focus.is_empty()
        && edits
            .iter()
            .any(|edit| matches!(edit, Edit::RippleDeleteClips { .. }))
    {
        return Err(Failure::new(
            Code::InvalidEdit,
            "ripple clip deletion requires root focus",
        ));
    }
    if !focus.is_empty()
        && edits
            .iter()
            .any(|edit| matches!(edit, Edit::DuplicateClipsAt { .. }))
    {
        return Err(Failure::new(
            Code::InvalidEdit,
            "duplicate-at requires root focus",
        ));
    }
    if !focus.is_empty()
        && edits
            .iter()
            .any(|edit| matches!(edit, Edit::SetTrackMagnetic { .. }))
    {
        return Err(Failure::new(
            Code::InvalidEdit,
            "magnetic track edits require root focus",
        ));
    }
    if !focus.is_empty()
        && edits
            .iter()
            .any(|edit| matches!(edit, Edit::SpeedRange { .. }))
    {
        return Err(Failure::new(
            Code::InvalidEdit,
            "range speed requires root focus",
        ));
    }
    if !focus.is_empty()
        && edits
            .iter()
            .any(|edit| matches!(edit, Edit::FreezeFrame { .. } | Edit::HoldFrames { .. }))
    {
        return Err(Failure::new(
            Code::InvalidEdit,
            "frame insertion requires root focus",
        ));
    }
    if !focus.is_empty()
        && edits
            .iter()
            .any(|edit| matches!(edit, Edit::SetStillLength { .. }))
    {
        return Err(Failure::new(
            Code::InvalidEdit,
            "still resizing requires root focus",
        ));
    }
    if !focus.is_empty()
        && edits
            .iter()
            .any(|edit| matches!(edit, Edit::DeleteRange { .. }))
    {
        return Err(Failure::new(
            Code::InvalidEdit,
            "range deletion requires root focus",
        ));
    }
    if !focus.is_empty()
        && edits
            .iter()
            .any(|edit| matches!(edit, Edit::AddAnnotation { .. }))
    {
        return Err(Failure::new(
            Code::InvalidEdit,
            "annotation creation requires root focus",
        ));
    }
    if !focus.is_empty()
        && edits
            .iter()
            .any(|edit| matches!(edit, Edit::DetachAudio { .. }))
    {
        return Err(Failure::new(
            Code::InvalidEdit,
            "audio detachment requires root focus",
        ));
    }
    if edits
        .iter()
        .any(|edit| matches!(edit, Edit::SetCanvasBackground { .. }))
    {
        if !focus.is_empty() {
            return Err(Failure::new(
                Code::InvalidEdit,
                "canvas background requires root focus",
            ));
        }
        if original.tracks.iter().any(|track| track.locked) {
            return Err(Failure::new(
                Code::Locked,
                "canvas background requires every root track unlocked",
            ));
        }
    }
    if edits
        .iter()
        .any(|edit| matches!(edit, Edit::SetProjectFormat { .. }))
    {
        if !focus.is_empty() {
            return Err(Failure::new(
                Code::InvalidEdit,
                "project format requires root focus",
            ));
        }
        if original.tracks.iter().any(|track| track.locked) {
            return Err(Failure::new(
                Code::Locked,
                "project format requires every root track unlocked",
            ));
        }
        if app.state.project_format.is_open() {
            return Err(Failure::new(
                Code::Busy,
                "finish the human project-format draft first",
            ));
        }
    }
    if edits
        .iter()
        .any(|edit| matches!(edit, Edit::SetWatermarkStyle { .. }))
    {
        if !focus.is_empty() {
            return Err(Failure::new(
                Code::InvalidEdit,
                "watermark style requires root focus",
            ));
        }
        if original.tracks.iter().any(|track| track.locked) {
            return Err(Failure::new(
                Code::Locked,
                "watermark style requires every root track unlocked",
            ));
        }
        if app.state.project_format.is_open() {
            return Err(Failure::new(
                Code::Busy,
                "finish the human project-format draft first",
            ));
        }
    }
    if edits.iter().any(|edit| {
        matches!(
            edit,
            Edit::SetTrainingPassPercent { .. }
                | Edit::UpsertTrainingQuestion { .. }
                | Edit::RemoveTrainingQuestion { .. }
                | Edit::UpsertTrainingHotspot { .. }
                | Edit::RemoveTrainingHotspot { .. }
                | Edit::MoveTrainingItem { .. }
        )
    }) {
        if !focus.is_empty() {
            return Err(Failure::new(
                Code::InvalidEdit,
                "training pass percent requires root focus",
            ));
        }
        if original.tracks.iter().any(|track| track.locked) {
            return Err(Failure::new(
                Code::Locked,
                "training pass percent requires every root track unlocked",
            ));
        }
    }
    if !focus.is_empty()
        && edits.iter().any(|edit| {
            matches!(
                edit,
                Edit::AddClipMarker { .. }
                    | Edit::DetachTimedLayout { .. }
                    | Edit::UpdateClipMarker { .. }
                    | Edit::RemoveClipMarker { .. }
                    | Edit::RemoveTrack { .. }
                    | Edit::InsertTrack { .. }
                    | Edit::MoveTrack { .. }
                    | Edit::GroupClips { .. }
                    | Edit::UngroupClip { .. }
                    | Edit::SetClipCrop { .. }
                    | Edit::UpsertClipCropKey { .. }
                    | Edit::RemoveClipCropKey { .. }
                    | Edit::SetClipCropKeyEasing { .. }
                    | Edit::AddClipBehavior { .. }
                    | Edit::RemoveClipBehavior { .. }
                    | Edit::SetClipBehaviorParameters { .. }
                    | Edit::SetSvgGradientStopColor { .. }
                    | Edit::ResetSvgGradientStopColor { .. }
                    | Edit::SetClipBehaviorEasing { .. }
                    | Edit::SetClipBehaviorTiming { .. }
                    | Edit::SetClipMotionPathDuration { .. }
                    | Edit::SetClipCornerPin { .. }
                    | Edit::ClearClipCornerPin { .. }
                    | Edit::UpsertClipCornerKey { .. }
                    | Edit::RemoveClipCornerKey { .. }
                    | Edit::SetClipCornerKeyEasing { .. }
                    | Edit::SetClipCursorHidden { .. }
                    | Edit::SetClipCursorBuiltin { .. }
                    | Edit::ClearClipCursorReplacement { .. }
                    | Edit::SetClipCursorHotspot { .. }
                    | Edit::SetClipCursorScale { .. }
                    | Edit::SetClipCursorSmoothing { .. }
                    | Edit::SetClipCursorMagnify { .. }
                    | Edit::ClearClipCursorMagnify { .. }
                    | Edit::SetClipCursorClickFeedback { .. }
                    | Edit::ClearClipCursorClickFeedback { .. }
                    | Edit::UpsertClipPositionKey { .. }
                    | Edit::RemoveClipPositionKey { .. }
                    | Edit::SetClipPositionKeyEasing { .. }
                    | Edit::UpsertClipRotationKey { .. }
                    | Edit::RemoveClipRotationKey { .. }
                    | Edit::SetClipRotationKeyEasing { .. }
                    | Edit::SetClipOpacityKeyEasing { .. }
                    | Edit::UpsertClipScaleKey { .. }
                    | Edit::RemoveClipScaleKey { .. }
                    | Edit::SetClipScaleKeyEasing { .. }
                    | Edit::UpsertClipOpacityKey { .. }
                    | Edit::RemoveClipOpacityKey { .. }
                    | Edit::SetClipCursorHighlight { .. }
                    | Edit::ClearClipCursorHighlight { .. }
                    | Edit::SetClipCursorSpotlight { .. }
                    | Edit::ClearClipCursorSpotlight { .. }
                    | Edit::TrimClip { .. }
                    | Edit::SetClipTransition { .. }
                    | Edit::ClearClipTransition { .. }
                    | Edit::SetClipGain { .. }
                    | Edit::UpsertClipGainKey { .. }
                    | Edit::RemoveClipGainKey { .. }
                    | Edit::SetClipGainKeyEasing { .. }
                    | Edit::SetClipFades { .. }
                    | Edit::SetClipPitch { .. }
                    | Edit::SetClipLimiter { .. }
                    | Edit::ClearClipLimiter { .. }
                    | Edit::SetClipColorAdjust { .. }
                    | Edit::ClearClipColorAdjust { .. }
                    | Edit::SetClipChromaKey { .. }
                    | Edit::SetClipTrackMatte { .. }
                    | Edit::ClearClipMatte { .. }
                    | Edit::SetClipMatteMode { .. }
                    | Edit::SetArtworkPaint { .. }
                    | Edit::ResetArtworkPaint { .. }
                    | Edit::ClearClipChromaKey { .. }
                    | Edit::SetClipCorners { .. }
                    | Edit::ClearClipCorners { .. }
                    | Edit::SetClipBorder { .. }
                    | Edit::ClearClipBorder { .. }
                    | Edit::SetClipShadow { .. }
                    | Edit::ClearClipShadow { .. }
                    | Edit::SetClipGlow { .. }
                    | Edit::ClearClipGlow { .. }
                    | Edit::SetBackgroundMotion { .. }
                    | Edit::SetClipDeviceFrame { .. }
                    | Edit::SetBackgroundKind { .. }
                    | Edit::SetBackgroundColors { .. }
                    | Edit::ClearClipDeviceFrame { .. }
                    | Edit::SetClipMask { .. }
                    | Edit::ClearClipMask { .. }
                    | Edit::SetClipFreezeRegion { .. }
                    | Edit::ClearClipFreezeRegion { .. }
                    | Edit::UpdateAnnotationText { .. }
                    | Edit::SetAnnotationSketch { .. }
                    | Edit::ClearAnnotationSketch { .. }
                    | Edit::SetAnnotationShadow { .. }
                    | Edit::ClearAnnotationShadow { .. }
                    | Edit::SetAnnotationRegion { .. }
                    | Edit::SetAnnotationSize { .. }
                    | Edit::SetAnnotationCornerRadius { .. }
                    | Edit::SetAnnotationLineEnds { .. }
                    | Edit::SetAnnotationFill { .. }
                    | Edit::SetAnnotationStroke { .. }
                    | Edit::ClearAnnotationStroke { .. }
                    | Edit::SetClipMotionPoint { .. }
                    | Edit::InsertClipMotionPoint { .. }
                    | Edit::RemoveClipMotionPoint { .. }
                    | Edit::SetClipMotionPath { .. }
                    | Edit::ClearClipMotionPath { .. }
                    | Edit::SetClipMotionPathEasing { .. }
                    | Edit::SetClipMotionBlur { .. }
                    | Edit::ClearClipMotionBlur { .. }
                    | Edit::SetAnnotationTextOutline { .. }
                    | Edit::ClearAnnotationTextOutline { .. }
                    | Edit::SetAnnotationAudioSource { .. }
                    | Edit::SetAnnotationSpectrumBands { .. }
                    | Edit::SetAnnotationTextStyle { .. }
                    | Edit::SetClipLutStrength { .. }
                    | Edit::ClearClipLut { .. }
                    | Edit::SetClipCompressor { .. }
                    | Edit::ClearClipCompressor { .. }
                    | Edit::SetClipNoiseRemoval { .. }
                    | Edit::ClearClipNoiseRemoval { .. }
                    | Edit::SetClipLeveling { .. }
                    | Edit::ClearClipLeveling { .. }
                    | Edit::SetClipNormalize { .. }
                    | Edit::ClearClipNormalize { .. }
                    | Edit::RemoveClipColorEffect { .. }
                    | Edit::SetClipKeepPitch { .. }
                    | Edit::SetClipColorEnabled { .. }
                    | Edit::SetClipColorParameter { .. }
                    | Edit::SetCaptionSize { .. }
                    | Edit::SetCaptionMargin { .. }
                    | Edit::SetCaptionFont { .. }
                    | Edit::SetTrackDucking { .. }
                    | Edit::LinkClips { .. }
                    | Edit::UnlinkClips { .. }
                    | Edit::SetTrackHeight { .. }
                    | Edit::ClearTrackDucking { .. }
            )
        })
    {
        // These edits must not normalize old Root wrappers
        // when the normal ScopedEditor merge refreshes all Group lengths.
        super::focused_scope::admit(&app.root_project().timeline, &focus, Time::ZERO)?;
    }
    // Detach only takes Option slots. Check every pair/lock before comparing
    // recipe presence, avoiding unrelated NaN history and review cancellation.
    if !edits.is_empty()
        && edits
            .iter()
            .all(|edit| matches!(edit, Edit::DetachTimedLayout { .. }))
    {
        let mut candidate = app.project().clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            operations.push(
                timed_layout_detach::apply(&mut candidate, edit).map_err(|error| {
                    let code = match error {
                        EditError::Locked => Code::Locked,
                        EditError::NotFound => Code::NotFound,
                        _ => Code::InvalidEdit,
                    };
                    let mut failure = Failure::new(
                        code,
                        "timed-layout detach batch refused; nothing was applied",
                    );
                    failure.operation = Some(index as u32);
                    failure
                })?,
            );
        }
        if timed_layout_detach::same(&app.project().timeline, &candidate.timeline) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    if let Some(operations) = svg_gradient_colors::unchanged(&app.project().timeline, edits)? {
        return Ok(Applied {
            changed: false,
            operations,
        });
    }
    // Pure corner-pin no-ops compare only the complete guarded saved slot;
    // unrelated legacy NaN must not create history or revoke async custody.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::SetClipCornerPin { .. } | Edit::ClearClipCornerPin { .. }
            )
        })
    {
        let mut candidate = app.project().timeline.clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            operations.push(
                clip_corner_pin::apply(&mut candidate, edit).map_err(|error| {
                    let code = match error {
                        EditError::Locked => Code::Locked,
                        EditError::NotFound => Code::NotFound,
                        _ => Code::InvalidEdit,
                    };
                    let mut failure = Failure::new(
                        code,
                        "the atomic corner pin batch was refused; nothing was applied",
                    );
                    failure.operation = Some(index as u32);
                    failure
                })?,
            );
        }
        if clip_corner_pin::same(&app.project().timeline, &candidate) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // A guarded equal kind must not create history for unrelated legacy NaN.
    if !edits.is_empty()
        && edits
            .iter()
            .all(|edit| matches!(edit, Edit::SetBackgroundKind { .. }))
    {
        let mut candidate = app.project().timeline.clone();
        let mut previous = Vec::with_capacity(edits.len());
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let Edit::SetBackgroundKind { clip, kind } = edit else {
                unreachable!()
            };
            let id = ClipId(clip.0);
            let old = (|| {
                let old = background_kind::kind(&app.project().timeline, id)?;
                background_kind::set(&mut candidate, id, *kind)?;
                Ok::<_, EditError>(old)
            })()
            .map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure = Failure::new(
                    code,
                    "the atomic background kind batch was refused; nothing was applied",
                );
                failure.operation = Some(index as u32);
                failure
            })?;
            previous.push((id, old));
            operations.push(EditResult::SetBackgroundKind { clip: *clip });
        }
        if previous.into_iter().all(|(id, old)| {
            background_kind::kind(&candidate, id).is_ok_and(|current| current == old)
        }) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Compare only this complete slot after every target has passed its guards.
    // Unrelated legacy NaN metadata must not create history for equal motion.
    if !edits.is_empty()
        && edits
            .iter()
            .all(|edit| matches!(edit, Edit::SetBackgroundMotion { .. }))
    {
        let mut candidate = app.project().timeline.clone();
        let mut previous = Vec::with_capacity(edits.len());
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let Edit::SetBackgroundMotion {
                clip,
                speed_ppm,
                scale_ppm,
                angle_millidegrees,
            } = edit
            else {
                unreachable!()
            };
            let id = ClipId(clip.0);
            let old = (|| {
                let old = background_motion::values(&app.project().timeline, id)?;
                background_motion::set(
                    &mut candidate,
                    id,
                    speed_ppm.0,
                    scale_ppm.0,
                    angle_millidegrees.0,
                )?;
                Ok::<_, EditError>(old)
            })()
            .map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure = Failure::new(
                    code,
                    "the atomic background motion batch was refused; nothing was applied",
                );
                failure.operation = Some(index as u32);
                failure
            })?;
            previous.push((id, old));
            operations.push(EditResult::SetBackgroundMotion { clip: *clip });
        }
        if previous.into_iter().all(|(id, old)| {
            background_motion::values(&candidate, id).is_ok_and(|current| current == old)
        }) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Compare only the byte palette for a pure palette batch. Unrelated legacy
    // NaN floats must not create history for an admitted equal palette.
    if !edits.is_empty()
        && edits
            .iter()
            .all(|edit| matches!(edit, Edit::SetBackgroundColors { .. }))
    {
        let mut candidate = app.project().timeline.clone();
        let mut previous = Vec::with_capacity(edits.len());
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let Edit::SetBackgroundColors { clip, colors } = edit else {
                unreachable!()
            };
            let id = ClipId(clip.0);
            let old = (|| {
                let old = background_palette::colors(&app.project().timeline, id)?;
                background_palette::set(&mut candidate, id, *colors)?;
                Ok::<_, EditError>(old)
            })()
            .map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure = Failure::new(
                    code,
                    "the atomic palette batch was refused; nothing was applied",
                );
                failure.operation = Some(index as u32);
                failure
            })?;
            previous.push((id, old));
            operations.push(EditResult::SetBackgroundColors { clip: *clip });
        }
        if previous.into_iter().all(|(id, old)| {
            background_palette::colors(&candidate, id).is_ok_and(|current| current == old)
        }) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // A pure ordering batch may be a true no-op even when unrelated legacy
    // floating fields contain NaN. Compare only the order it is allowed to edit.
    if edits
        .iter()
        .all(|edit| matches!(edit, Edit::MoveTrainingItem { .. }))
    {
        let mut candidate = app.root_project().clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let Edit::MoveTrainingItem { item, anchor, side } = edit else {
                unreachable!()
            };
            training_order::move_relative(&mut candidate, *item, *anchor, *side).map_err(
                |error| {
                    let code = match error {
                        EditError::Locked => Code::Locked,
                        EditError::NotFound => Code::NotFound,
                        _ => Code::InvalidEdit,
                    };
                    let mut failure = Failure::new(
                        code,
                        "the atomic order batch was refused; nothing was applied",
                    );
                    failure.operation = Some(index as u32);
                    failure
                },
            )?;
            operations.push(EditResult::MoveTrainingItem {
                item: *item,
                anchor: *anchor,
                side: *side,
            });
        }
        let current = &app.root_project().training;
        if candidate
            .training
            .questions
            .iter()
            .map(|q| q.id)
            .eq(current.questions.iter().map(|q| q.id))
            && candidate
                .training
                .hotspots
                .iter()
                .map(|h| h.id)
                .eq(current.hotspots.iter().map(|h| h.id))
        {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Guarded 1x avoids a timing call and even snapshot-PartialEq history when
    // unrelated legacy floating metadata contains NaN. This is range-speed only.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::SpeedRange {
                    factor_ppm: U64(1_000_000),
                    ..
                }
            )
        })
    {
        let mut candidate = app.root_project().clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let Edit::SpeedRange {
                start,
                end,
                factor_ppm,
            } = edit
            else {
                unreachable!()
            };
            let (start, end) =
                range_speed::change(&mut candidate, Time(start.0), Time(end.0), factor_ppm.0)
                    .map_err(|error| {
                        let code = match error {
                            EditError::Locked => Code::Locked,
                            EditError::NotFound => Code::NotFound,
                            _ => Code::InvalidEdit,
                        };
                        let mut failure = Failure::new(
                            code,
                            "the guarded range speed request was refused; nothing was applied",
                        );
                        failure.operation = Some(index as u32);
                        failure
                    })?;
            operations.push(EditResult::SpeedRange {
                start: super::protocol::I64(start.ticks()),
                end: super::protocol::I64(end.ticks()),
            });
        }
        return Ok(Applied {
            changed: false,
            operations,
        });
    }
    // These cursor-only batches can return before snapshot equality touches any
    // unrelated legacy NaN. Every target/owner/lock/fixed-point guard runs first.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::SetClipCursorHidden { .. }
                    | Edit::SetClipCursorScale { .. }
                    | Edit::SetClipCursorSmoothing { .. }
                    | Edit::SetClipCursorHighlight { .. }
                    | Edit::ClearClipCursorHighlight { .. }
                    | Edit::SetClipCursorSpotlight { .. }
                    | Edit::ClearClipCursorSpotlight { .. }
                    | Edit::SetClipCursorMagnify { .. }
                    | Edit::ClearClipCursorMagnify { .. }
                    | Edit::SetClipCursorClickFeedback { .. }
                    | Edit::ClearClipCursorClickFeedback { .. }
            )
        })
    {
        let mut candidate = app.project().clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let result = (|| -> ct_model::EditResult<EditResult> {
                Ok(match edit {
                    Edit::SetClipCursorHidden { clip, hidden } => {
                        cursor_controls::hidden(&mut candidate, ClipId(clip.0), *hidden)?;
                        EditResult::SetClipCursorHidden { clip: *clip }
                    }
                    Edit::SetClipCursorScale { clip, scale_ppm } => {
                        cursor_controls::scale(&mut candidate, ClipId(clip.0), scale_ppm.0)?;
                        EditResult::SetClipCursorScale { clip: *clip }
                    }
                    Edit::SetClipCursorSmoothing {
                        clip,
                        smoothing_ppm,
                    } => {
                        cursor_controls::smoothing(
                            &mut candidate,
                            ClipId(clip.0),
                            smoothing_ppm.0,
                        )?;
                        EditResult::SetClipCursorSmoothing { clip: *clip }
                    }
                    Edit::SetClipCursorHighlight { .. }
                    | Edit::ClearClipCursorHighlight { .. }
                    | Edit::SetClipCursorSpotlight { .. }
                    | Edit::ClearClipCursorSpotlight { .. } => {
                        cursor_decorations::apply(&mut candidate, edit)?
                    }
                    Edit::SetClipCursorMagnify {
                        clip,
                        cursor_radius_millipixels,
                        zoom_ppm,
                    } => {
                        cursor_magnify::set(
                            &mut candidate,
                            ClipId(clip.0),
                            cursor_radius_millipixels.0,
                            zoom_ppm.0,
                        )?;
                        EditResult::SetClipCursorMagnify { clip: *clip }
                    }
                    Edit::ClearClipCursorMagnify { clip } => {
                        cursor_magnify::clear(&mut candidate, ClipId(clip.0))?;
                        EditResult::ClearClipCursorMagnify { clip: *clip }
                    }
                    Edit::SetClipCursorClickFeedback {
                        clip,
                        click_style,
                        left_color,
                        right_color,
                        cursor_radius_millipixels,
                    } => {
                        cursor_click_feedback::set(
                            &mut candidate,
                            ClipId(clip.0),
                            *click_style,
                            *left_color,
                            *right_color,
                            cursor_radius_millipixels.0,
                        )?;
                        EditResult::SetClipCursorClickFeedback { clip: *clip }
                    }
                    Edit::ClearClipCursorClickFeedback { clip } => {
                        cursor_click_feedback::clear(&mut candidate, ClipId(clip.0))?;
                        EditResult::ClearClipCursorClickFeedback { clip: *clip }
                    }
                    _ => unreachable!(),
                })
            })()
            .map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure = Failure::new(
                    code,
                    "the cursor control batch was refused; nothing was applied",
                );
                failure.operation = Some(index as u32);
                failure
            })?;
            operations.push(result);
        }
        if cursor_controls::same_controls(app.project(), &candidate)
            && cursor_decorations::same_decorations(app.project(), &candidate)
            && cursor_magnify::same_slot(app.project(), &candidate)
            && cursor_click_feedback::same_feedback(app.project(), &candidate)
        {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Complete pure scale-key batches compare only the guarded saved scale
    // channel, so unrelated legacy NaN cannot create history or cancel custody.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::UpsertClipScaleKey { .. }
                    | Edit::RemoveClipScaleKey { .. }
                    | Edit::SetClipScaleKeyEasing { .. }
            )
        })
    {
        let mut candidate = app.project().clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let result = (|| -> ct_model::EditResult<EditResult> {
                Ok(match edit {
                    Edit::UpsertClipScaleKey {
                        clip,
                        time,
                        scale_ppm,
                    } => {
                        scale_keys::upsert(
                            &mut candidate.timeline,
                            ClipId(clip.0),
                            Time(time.0),
                            scale_ppm.0,
                        )?;
                        EditResult::UpsertClipScaleKey { clip: *clip }
                    }
                    Edit::RemoveClipScaleKey { clip, time } => {
                        scale_keys::remove(&mut candidate.timeline, ClipId(clip.0), Time(time.0))?;
                        EditResult::RemoveClipScaleKey { clip: *clip }
                    }
                    Edit::SetClipScaleKeyEasing { clip, time, easing } => {
                        scale_keys::set_easing(
                            &mut candidate.timeline,
                            ClipId(clip.0),
                            Time(time.0),
                            *easing,
                        )?;
                        EditResult::SetClipScaleKeyEasing { clip: *clip }
                    }
                    _ => unreachable!(),
                })
            })()
            .map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure =
                    Failure::new(code, "scale key batch refused; nothing was applied");
                failure.operation = Some(index as u32);
                failure
            })?;
            operations.push(result);
        }
        if scale_keys::same(&app.project().timeline, &candidate.timeline) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Guard pure key no-ops before Editor snapshot equality/custody changes;
    // unrelated legacy NaN must not create history. All normal admission runs first.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::UpsertClipOpacityKey { .. }
                    | Edit::RemoveClipOpacityKey { .. }
                    | Edit::SetClipOpacityKeyEasing { .. }
            )
        })
    {
        let mut candidate = app.project().clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let result = (|| -> ct_model::EditResult<EditResult> {
                Ok(match edit {
                    Edit::UpsertClipOpacityKey {
                        clip,
                        time,
                        opacity_ppm,
                    } => {
                        opacity_keys::upsert(
                            &mut candidate.timeline,
                            ClipId(clip.0),
                            Time(time.0),
                            opacity_ppm.0,
                        )?;
                        EditResult::UpsertClipOpacityKey { clip: *clip }
                    }
                    Edit::RemoveClipOpacityKey { clip, time } => {
                        opacity_keys::remove(
                            &mut candidate.timeline,
                            ClipId(clip.0),
                            Time(time.0),
                        )?;
                        EditResult::RemoveClipOpacityKey { clip: *clip }
                    }
                    Edit::SetClipOpacityKeyEasing { clip, time, easing } => {
                        opacity_key_easing::set(
                            &mut candidate.timeline,
                            ClipId(clip.0),
                            Time(time.0),
                            *easing,
                        )?;
                        EditResult::SetClipOpacityKeyEasing { clip: *clip }
                    }
                    _ => unreachable!(),
                })
            })()
            .map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure =
                    Failure::new(code, "opacity key batch refused; nothing was applied");
                failure.operation = Some(index as u32);
                failure
            })?;
            operations.push(result);
        }
        if opacity_keys::same(&app.project().timeline, &candidate.timeline) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Guard pure key no-ops before Editor snapshot equality/custody changes;
    // unrelated legacy NaN must not create history. All normal admission runs first.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::UpsertClipPositionKey { .. }
                    | Edit::RemoveClipPositionKey { .. }
                    | Edit::SetClipPositionKeyEasing { .. }
            )
        })
    {
        let mut candidate = app.project().clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let result = (|| -> ct_model::EditResult<EditResult> {
                Ok(match edit {
                    Edit::UpsertClipPositionKey {
                        clip,
                        time,
                        x_millipixels,
                        y_millipixels,
                    } => {
                        position_keys::upsert(
                            &mut candidate.timeline,
                            ClipId(clip.0),
                            Time(time.0),
                            x_millipixels.0,
                            y_millipixels.0,
                        )?;
                        EditResult::UpsertClipPositionKey { clip: *clip }
                    }
                    Edit::RemoveClipPositionKey { clip, time } => {
                        position_keys::remove(
                            &mut candidate.timeline,
                            ClipId(clip.0),
                            Time(time.0),
                        )?;
                        EditResult::RemoveClipPositionKey { clip: *clip }
                    }
                    Edit::SetClipPositionKeyEasing { clip, time, easing } => {
                        position_keys::set_easing(
                            &mut candidate.timeline,
                            ClipId(clip.0),
                            Time(time.0),
                            *easing,
                        )?;
                        EditResult::SetClipPositionKeyEasing { clip: *clip }
                    }
                    _ => unreachable!(),
                })
            })()
            .map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure =
                    Failure::new(code, "position key batch refused; nothing was applied");
                failure.operation = Some(index as u32);
                failure
            })?;
            operations.push(result);
        }
        if position_keys::same(&app.project().timeline, &candidate.timeline) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Pure rotation-key no-ops compare only their channel, after every guard.
    // Unrelated legacy NaN must preserve history and asynchronous custody.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::UpsertClipRotationKey { .. }
                    | Edit::RemoveClipRotationKey { .. }
                    | Edit::SetClipRotationKeyEasing { .. }
            )
        })
    {
        let mut candidate = app.project().timeline.clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let result = rotation_keys::apply(&mut candidate, edit).map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure =
                    Failure::new(code, "rotation key batch refused; nothing was applied");
                failure.operation = Some(index as u32);
                failure
            })?;
            operations.push(result);
        }
        if rotation_keys::same(&app.project().timeline, &candidate) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Validate the entire ordered crop-key batch before bitwise channel equality.
    // Legacy NaN in unrelated content must not create history or revoke custody.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::UpsertClipCropKey { .. }
                    | Edit::RemoveClipCropKey { .. }
                    | Edit::SetClipCropKeyEasing { .. }
            )
        })
    {
        let mut candidate = app.project().timeline.clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            operations.push(crop_keys::apply(&mut candidate, edit).map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure = Failure::new(code, "crop key batch refused; nothing was applied");
                failure.operation = Some(index as u32);
                failure
            })?);
        }
        if crop_keys::same(&app.project().timeline, &candidate) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Compare the complete volume channel bitwise only after every guard. This
    // protects a pure envelope no-op from unrelated legacy NaN snapshot inequality.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::UpsertClipGainKey { .. }
                    | Edit::RemoveClipGainKey { .. }
                    | Edit::SetClipGainKeyEasing { .. }
            )
        })
    {
        let mut candidate = app.project().timeline.clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let result = gain_keys::apply(&mut candidate, edit).map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure = Failure::new(code, "gain key batch refused; nothing was applied");
                failure.operation = Some(index as u32);
                failure
            })?;
            operations.push(result);
        }
        if gain_keys::same(&app.project().timeline, &candidate) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // An ordered append/remove/easing batch can leave the complete behavior vector
    // unchanged. Compare its bits after all guards, without unrelated NaN history.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::AddClipBehavior { .. }
                    | Edit::RemoveClipBehavior { .. }
                    | Edit::SetClipBehaviorEasing { .. }
                    | Edit::SetClipBehaviorParameters { .. }
                    | Edit::SetClipBehaviorTiming { .. }
            )
        })
    {
        let mut candidate = app.project().timeline.clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            operations.push(
                (match edit {
                    Edit::SetClipBehaviorTiming { .. } => {
                        behavior_timing::apply(&mut candidate, edit)
                    }
                    Edit::SetClipBehaviorParameters { .. } => {
                        behavior_parameters::apply(&mut candidate, edit)
                    }
                    Edit::SetClipBehaviorEasing { .. } => {
                        behavior_easing::apply(&mut candidate, edit)
                    }
                    _ => clip_behaviors::apply(&mut candidate, edit),
                })
                .map_err(|error| {
                    let code = match error {
                        EditError::Locked => Code::Locked,
                        EditError::NotFound => Code::NotFound,
                        _ => Code::InvalidEdit,
                    };
                    let mut failure =
                        Failure::new(code, "behavior preset batch refused; nothing was applied");
                    failure.operation = Some(index as u32);
                    failure
                })?,
            );
        }
        if clip_behaviors::same(&app.project().timeline, &candidate) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Complete path-family no-ops include whole-path, indexed point and easing edits.
    // They must not touch unrelated NaN/history/async ownership.
    // Resolve every target and all scope guards before this bitwise comparison.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::SetClipMotionPath { .. }
                    | Edit::ClearClipMotionPath { .. }
                    | Edit::SetClipMotionPoint { .. }
                    | Edit::InsertClipMotionPoint { .. }
                    | Edit::RemoveClipMotionPoint { .. }
                    | Edit::SetClipMotionPathDuration { .. }
                    | Edit::SetClipMotionPathEasing { .. }
            )
        })
    {
        let mut candidate = app.project().timeline.clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let result = (match edit {
                Edit::SetClipMotionPathDuration { .. } => {
                    path_duration::apply(&mut candidate, edit)
                }
                Edit::SetClipMotionPathEasing { .. } => path_easing::apply(&mut candidate, edit),
                Edit::SetClipMotionPoint { .. }
                | Edit::InsertClipMotionPoint { .. }
                | Edit::RemoveClipMotionPoint { .. } => motion_points::apply(&mut candidate, edit),
                _ => clip_motion_path::apply(&mut candidate, edit),
            })
            .map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure =
                    Failure::new(code, "motion path batch refused; nothing was applied");
                failure.operation = Some(index as u32);
                failure
            })?;
            operations.push(result);
        }
        if clip_motion_path::same(&app.project().timeline, &candidate) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Only complete guarded corner-key batches use this slot-bit comparison;
    // unrelated legacy NaN must not create history or revoke async custody.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::UpsertClipCornerKey { .. }
                    | Edit::RemoveClipCornerKey { .. }
                    | Edit::SetClipCornerKeyEasing { .. }
            )
        })
    {
        let mut candidate = app.project().timeline.clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            operations.push(corner_keys::apply(&mut candidate, edit).map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure =
                    Failure::new(code, "corner key batch refused; nothing was applied");
                failure.operation = Some(index as u32);
                failure
            })?);
        }
        if corner_keys::same(&app.project().timeline, &candidate) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // These root-setting operations own only format and the saved canvas RGBA.
    // Check every operation before comparing their complete final slots.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::SetCanvasBackground { .. } | Edit::SetProjectFormat { .. }
            )
        })
    {
        let mut candidate = app.project().clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let result = match edit {
                Edit::SetCanvasBackground { rgba } => canvas_background::set(&mut candidate, *rgba)
                    .map(|_| EditResult::SetCanvasBackground {}),
                Edit::SetProjectFormat {
                    canvas,
                    frame_rate_num,
                    frame_rate_den,
                } => project_format::set(&mut candidate, *canvas, *frame_rate_num, *frame_rate_den)
                    .map(|_| EditResult::SetProjectFormat {}),
                _ => unreachable!(),
            }
            .map_err(|error| {
                let code = if matches!(error, EditError::Locked) {
                    Code::Locked
                } else {
                    Code::InvalidEdit
                };
                let mut failure =
                    Failure::new(code, "root settings batch refused; nothing was applied");
                failure.operation = Some(index as u32);
                failure
            })?;
            operations.push(result);
        }
        if project_format::same(app.root_project(), &candidate)
            && candidate.settings.background == app.root_project().settings.background
        {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Mixed behavior/path authoring owns these two complete saved slots only.
    let behavior_edit = |edit: &Edit| {
        matches!(
            edit,
            Edit::AddClipBehavior { .. }
                | Edit::RemoveClipBehavior { .. }
                | Edit::SetClipBehaviorTiming { .. }
                | Edit::SetClipBehaviorParameters { .. }
                | Edit::SetClipBehaviorEasing { .. }
        )
    };
    let path_edit = |edit: &Edit| {
        matches!(
            edit,
            Edit::SetClipMotionPath { .. }
                | Edit::ClearClipMotionPath { .. }
                | Edit::SetClipMotionPoint { .. }
                | Edit::InsertClipMotionPoint { .. }
                | Edit::RemoveClipMotionPoint { .. }
                | Edit::SetClipMotionPathEasing { .. }
                | Edit::SetClipMotionPathDuration { .. }
        )
    };
    if edits.iter().any(behavior_edit)
        && edits.iter().any(path_edit)
        && edits
            .iter()
            .all(|edit| behavior_edit(edit) || path_edit(edit))
    {
        let mut candidate = app.project().timeline.clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let result = (match edit {
                Edit::SetClipBehaviorTiming { .. } => behavior_timing::apply(&mut candidate, edit),
                Edit::SetClipBehaviorParameters { .. } => {
                    behavior_parameters::apply(&mut candidate, edit)
                }
                Edit::SetClipBehaviorEasing { .. } => behavior_easing::apply(&mut candidate, edit),
                Edit::AddClipBehavior { .. } | Edit::RemoveClipBehavior { .. } => {
                    clip_behaviors::apply(&mut candidate, edit)
                }
                Edit::SetClipMotionPathDuration { .. } => {
                    path_duration::apply(&mut candidate, edit)
                }
                Edit::SetClipMotionPathEasing { .. } => path_easing::apply(&mut candidate, edit),
                Edit::SetClipMotionPoint { .. }
                | Edit::InsertClipMotionPoint { .. }
                | Edit::RemoveClipMotionPoint { .. } => motion_points::apply(&mut candidate, edit),
                _ => clip_motion_path::apply(&mut candidate, edit),
            })
            .map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure =
                    Failure::new(code, "motion authoring batch refused; nothing was applied");
                failure.operation = Some(index as u32);
                failure
            })?;
            operations.push(result);
        }
        if clip_behaviors::same(&app.project().timeline, &candidate)
            && clip_motion_path::same(&app.project().timeline, &candidate)
        {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Complete admitted slot bits protect style-only equal/net-no-op batches
    // from unrelated legacy NaN Project equality and asynchronous cancellation.
    if !edits.is_empty()
        && edits
            .iter()
            .all(|edit| matches!(edit, Edit::SetWatermarkStyle { .. }))
    {
        let mut candidate = app.project().clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let Edit::SetWatermarkStyle {
                size_ppm,
                opacity_ppm,
                margin_millipixels,
            } = edit
            else {
                unreachable!()
            };
            watermark_style::set(
                &mut candidate,
                size_ppm.0,
                opacity_ppm.0,
                margin_millipixels.0,
            )
            .map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure =
                    Failure::new(code, "watermark-style batch refused; nothing was applied");
                failure.operation = Some(index as u32);
                failure
            })?;
            operations.push(EditResult::SetWatermarkStyle {});
        }
        if watermark_style::same(app.root_project(), &candidate) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Compare only the complete owned slot after every normal family guard.
    // Unrelated and retained watermark NaN must not create no-op history/custody.
    if !edits.is_empty() && edits.iter().all(watermark_state::is_edit) {
        let mut candidate = app.root_project().clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            operations.push(
                watermark_state::apply(&mut candidate, edit).map_err(|error| {
                    let code = match error {
                        EditError::Locked => Code::Locked,
                        EditError::NotFound => Code::NotFound,
                        _ => Code::InvalidEdit,
                    };
                    let mut failure =
                        Failure::new(code, "watermark state batch refused; nothing was applied");
                    failure.operation = Some(index as u32);
                    failure
                })?,
            );
        }
        if watermark_state::same(
            app.root_project().settings.watermark.as_ref(),
            candidate.settings.watermark.as_ref(),
        ) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // State and style share one complete saved watermark slot, even in a mixed batch.
    if edits.iter().any(watermark_state::is_edit)
        && edits
            .iter()
            .any(|edit| matches!(edit, Edit::SetWatermarkStyle { .. }))
        && edits.iter().all(|edit| {
            watermark_state::is_edit(edit) || matches!(edit, Edit::SetWatermarkStyle { .. })
        })
    {
        let mut candidate = app.root_project().clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let result = match edit {
                Edit::SetWatermarkStyle {
                    size_ppm,
                    opacity_ppm,
                    margin_millipixels,
                } => watermark_style::set(
                    &mut candidate,
                    size_ppm.0,
                    opacity_ppm.0,
                    margin_millipixels.0,
                )
                .map(|_| EditResult::SetWatermarkStyle {}),
                _ => watermark_state::apply(&mut candidate, edit),
            }
            .map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure =
                    Failure::new(code, "watermark batch refused; nothing was applied");
                failure.operation = Some(index as u32);
                failure
            })?;
            operations.push(result);
        }
        if watermark_state::same(
            app.root_project().settings.watermark.as_ref(),
            candidate.settings.watermark.as_ref(),
        ) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Complete guarded matte-family equality is independent of source readiness.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::SetClipTrackMatte { .. }
                    | Edit::ClearClipMatte { .. }
                    | Edit::SetClipMatteMode { .. }
            )
        })
    {
        let mut candidate = app.project().timeline.clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            let result = match edit {
                Edit::SetClipMatteMode { .. } => matte_mode::apply(&mut candidate, edit),
                _ => clip_matte::apply(&mut candidate, edit),
            }
            .map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure = Failure::new(code, "matte batch refused; nothing was applied");
                failure.operation = Some(index as u32);
                failure
            })?;
            operations.push(result);
        }
        let unchanged = if edits
            .iter()
            .all(|edit| matches!(edit, Edit::SetClipMatteMode { .. }))
        {
            matte_mode::same(&app.project().timeline, &candidate)
        } else {
            clip_matte::same(&app.project().timeline, &candidate)
        };
        if unchanged {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // All existing source/identity/lock/fixed-point guards run before complete
    // override-slot equality, independent of unrelated legacy float equality.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::SetArtworkPaint { .. } | Edit::ResetArtworkPaint { .. }
            )
        })
    {
        let mut candidate = app.project().timeline.clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            operations.push(artwork_paint::apply(&mut candidate, edit).map_err(|error| {
                let code = match error {
                    EditError::Locked => Code::Locked,
                    EditError::NotFound => Code::NotFound,
                    _ => Code::InvalidEdit,
                };
                let mut failure =
                    Failure::new(code, "artwork paint batch refused; nothing was applied");
                failure.operation = Some(index as u32);
                failure
            })?);
        }
        if artwork_paint::same(&app.project().timeline, &candidate) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    // Complete owned replacement equality remains independent of all other
    // cursor/source floats, after every normal admission and fixed-point guard.
    if !edits.is_empty()
        && edits.iter().all(|edit| {
            matches!(
                edit,
                Edit::SetClipCursorBuiltin { .. }
                    | Edit::ClearClipCursorReplacement { .. }
                    | Edit::SetClipCursorHotspot { .. }
            )
        })
    {
        let mut candidate = app.project().clone();
        let mut operations = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            operations.push(
                (match edit {
                    Edit::SetClipCursorHotspot { .. } => {
                        cursor_hotspot::apply(&mut candidate, edit)
                    }
                    _ => cursor_builtin::apply(&mut candidate, edit),
                })
                .map_err(|error| {
                    let code = match error {
                        EditError::Locked => Code::Locked,
                        EditError::NotFound => Code::NotFound,
                        _ => Code::InvalidEdit,
                    };
                    let mut failure = Failure::new(
                        code,
                        "cursor replacement batch refused; nothing was applied",
                    );
                    failure.operation = Some(index as u32);
                    failure
                })?,
            );
        }
        if cursor_builtin::same(app.project(), &candidate) {
            return Ok(Applied {
                changed: false,
                operations,
            });
        }
    }
    let revision = app.doc.editor.revision();
    let tracks_caption_ids = edits.iter().any(|edit| {
        matches!(
            edit,
            Edit::AddCaption { .. }
                | Edit::RemoveCaption { .. }
                | Edit::TrimClip { .. }
                | Edit::GroupClips { .. }
                | Edit::UngroupClip { .. }
                | Edit::SetTrackMagnetic { .. }
                | Edit::FreezeFrame { .. }
                | Edit::HoldFrames { .. }
                | Edit::SetStillLength { .. }
                | Edit::SpeedRange { .. }
                | Edit::DeleteRange { .. }
                | Edit::RippleDeleteClips { .. }
        )
    });
    let mut failed_at = None;
    let tracks_marker_ids = edits
        .iter()
        .any(|edit| matches!(edit, Edit::UpdateMarker { .. }));
    let result = app.doc.editor.apply_edit(label, |project| {
        let mut caption_ids =
            tracks_caption_ids.then(|| caption_cues::Lifetime::new(&project.timeline.captions));
        let mut marker_ids =
            tracks_marker_ids.then(|| marker_updates::Lifetime::new(&project.timeline));
        let mut removed_training_ids = std::collections::HashSet::new();
        let mut removed_clip_markers = std::collections::HashSet::new();
        let mut results = Vec::with_capacity(edits.len());
        for (index, edit) in edits.iter().enumerate() {
            // Earlier format edits in this same atomic batch already own the grid.
            let rate = project.settings.frame_rate;
            failed_at = Some(index as u32);
            let result = match edit {
                Edit::MoveTrainingItem { item, anchor, side } => {
                    if removed_training_ids.contains(&item.0)
                        || removed_training_ids.contains(&anchor.0)
                    {
                        return Err(EditError::InvalidTime);
                    }
                    training_order::move_relative(project, *item, *anchor, *side)?;
                    EditResult::MoveTrainingItem {
                        item: *item,
                        anchor: *anchor,
                        side: *side,
                    }
                }

                Edit::UpsertTrainingHotspot { hotspot } => {
                    if removed_training_ids.contains(&hotspot.id.0) {
                        return Err(EditError::InvalidTime);
                    }
                    training_hotspots::upsert(project, hotspot)?;
                    EditResult::UpsertTrainingHotspot {
                        hotspot: hotspot.id,
                    }
                }
                Edit::RemoveTrainingHotspot { hotspot } => {
                    if removed_training_ids.contains(&hotspot.0) {
                        return Err(EditError::InvalidTime);
                    }
                    training_hotspots::remove(project, *hotspot)?;
                    removed_training_ids.insert(hotspot.0);
                    EditResult::RemoveTrainingHotspot { hotspot: *hotspot }
                }

                Edit::UpsertTrainingQuestion { question } => {
                    if removed_training_ids.contains(&question.id.0) {
                        return Err(EditError::InvalidTime);
                    }
                    training_questions::upsert(project, question)?;
                    EditResult::UpsertTrainingQuestion {
                        question: question.id,
                    }
                }
                Edit::RemoveTrainingQuestion { question } => {
                    if removed_training_ids.contains(&question.0) {
                        return Err(EditError::InvalidTime);
                    }
                    training_questions::remove(project, *question)?;
                    removed_training_ids.insert(question.0);
                    EditResult::RemoveTrainingQuestion {
                        question: *question,
                    }
                }

                Edit::AddAnnotation {
                    track,
                    start,
                    duration,
                    kind,
                } => EditResult::AddAnnotation {
                    clip: U64(annotation_create::insert(
                        project,
                        ct_model::TrackId(track.0),
                        start.0,
                        duration.0,
                        kind,
                    )?
                    .0),
                },
                Edit::AddBackground {
                    track,
                    start,
                    duration,
                    kind,
                } => EditResult::AddBackground {
                    clip: U64(background_create::insert(
                        project,
                        ct_model::TrackId(track.0),
                        start.0,
                        duration.0,
                        *kind,
                    )?
                    .0),
                },
                Edit::SetClipTransition {
                    clip,
                    edge,
                    transition,
                } => {
                    clip_transitions::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        *edge,
                        transition.to_model(),
                    )?;
                    EditResult::SetClipTransition {
                        clip: *clip,
                        edge: *edge,
                    }
                }
                Edit::ClearClipTransition { clip, edge } => {
                    clip_transitions::clear(&mut project.timeline, ClipId(clip.0), *edge)?;
                    EditResult::ClearClipTransition {
                        clip: *clip,
                        edge: *edge,
                    }
                }
                Edit::GroupClips { clips } => EditResult::GroupClips {
                    group: U64(group_clips::group(&mut project.timeline, clips)?.0),
                },
                Edit::UngroupClip { clip } => EditResult::UngroupClip {
                    created: group_clips::ungroup(&mut project.timeline, ClipId(clip.0))?
                        .into_iter()
                        .map(|id| U64(id.0))
                        .collect(),
                },
                Edit::MoveTrack {
                    track,
                    anchor,
                    side,
                } => {
                    move_track::move_relative(
                        &mut project.timeline,
                        ct_model::TrackId(track.0),
                        ct_model::TrackId(anchor.0),
                        *side,
                    )?;
                    EditResult::MoveTrack { track: *track }
                }
                Edit::DetachTimedLayout { .. } => timed_layout_detach::apply(project, edit)?,
                Edit::DetachAudio { clip } => {
                    let (audio, track) = detach_audio::detach(project, ClipId(clip.0))?;
                    EditResult::DetachAudio {
                        clip: *clip,
                        audio: U64(audio.0),
                        track: U64(track.0),
                    }
                }
                Edit::DuplicateClips { clips } => EditResult::DuplicateClips {
                    created: duplicate_clips::duplicate(project, clips)?
                        .into_iter()
                        .map(|id| U64(id.0))
                        .collect(),
                },
                Edit::DuplicateClipsAt { clips, time, track } => EditResult::DuplicateClipsAt {
                    created: duplicate_at::duplicate(
                        project,
                        clips,
                        Time(time.0),
                        ct_model::TrackId(track.0),
                    )?
                    .into_iter()
                    .map(|id| U64(id.0))
                    .collect(),
                },
                Edit::InsertTrack { anchor, side } => EditResult::InsertTrack {
                    track: U64(insert_track::insert(
                        &mut project.timeline,
                        ct_model::TrackId(anchor.0),
                        *side,
                    )?
                    .0),
                },
                Edit::AddTrack {} => EditResult::AddTrack {
                    track: U64(add_track::append(&mut project.timeline).0),
                },
                Edit::RemoveTrack { track } => {
                    remove_track::remove(&mut project.timeline, ct_model::TrackId(track.0))?;
                    EditResult::RemoveTrack { track: *track }
                }
                Edit::LinkClips { clips } => {
                    let (link, clips) = clip_links::link(&mut project.timeline, clips)?;
                    EditResult::LinkClips { link, clips }
                }
                Edit::UnlinkClips { clips } => {
                    let clips = clip_links::unlink(&mut project.timeline, clips)?;
                    EditResult::UnlinkClips { clips }
                }
                Edit::MoveClips { clips, delta } => {
                    let ids = targets(&project.timeline, clips)?;
                    project
                        .timeline
                        .validate()
                        .map_err(|_| EditError::InvalidTime)?;
                    for id in &ids {
                        let clip = project.timeline.clip(*id).ok_or(EditError::NotFound)?;
                        let start = checked(i128::from(clip.start.ticks()) + i128::from(delta.0))?;
                        if start < Time::ZERO {
                            return Err(EditError::InvalidTime);
                        }
                        checked(i128::from(start.ticks()) + i128::from(clip.duration.ticks()))?;
                    }
                    // Avoid normalization/group settlement for a true no-op.
                    if delta.0 != 0 {
                        project.timeline.move_clips(&ids, Time(delta.0), 0)?;
                    }
                    EditResult::MoveClips {
                        clips: ids.into_iter().map(|id| U64(id.0)).collect(),
                    }
                }
                Edit::TrimClip { clip, edge, time } => EditResult::TrimClip {
                    clip: *clip,
                    time: super::protocol::I64(
                        clip_trim::trim(
                            &mut project.timeline,
                            ClipId(clip.0),
                            *edge,
                            Time(time.0),
                        )?
                        .ticks(),
                    ),
                },
                Edit::SplitClip { clip, time } => {
                    let ids = targets(&project.timeline, &[*clip])?;
                    project
                        .timeline
                        .validate()
                        .map_err(|_| EditError::InvalidTime)?;
                    let at = Time(time.0);
                    checked(i128::from(time.0) + i128::from(MIN_CLIP_DURATION.ticks()))?;
                    let chosen = project
                        .timeline
                        .clip(ClipId(clip.0))
                        .ok_or(EditError::NotFound)?;
                    if !can_split(chosen, at) {
                        return Err(EditError::InvalidTime);
                    }
                    for id in &ids {
                        let part = project.timeline.clip(*id).ok_or(EditError::NotFound)?;
                        if can_split(part, at) {
                            check_rebase(part, at - part.start)?;
                        }
                    }
                    for cue in &project.timeline.captions.cues {
                        if cue.start < at
                            && at < cue.end
                            && let Some(fade) = &cue.fade
                        {
                            for key in &fade.opacity.keyframes {
                                checked(
                                    i128::from(key.time.ticks()) + i128::from(cue.start.ticks())
                                        - i128::from(at.ticks()),
                                )?;
                            }
                        }
                    }
                    let created = project.timeline.split(&ids, at)?;
                    EditResult::SplitClip {
                        clip: *clip,
                        created: created.into_iter().map(|id| U64(id.0)).collect(),
                    }
                }
                Edit::RippleDeleteClips { clips } => EditResult::RippleDeleteClips {
                    removed: ripple_delete::remove(project, clips)?
                        .into_iter()
                        .map(|id| U64(id.0))
                        .collect(),
                },
                Edit::DeleteClips { clips } => {
                    let ids = targets(&project.timeline, clips)?;
                    project
                        .timeline
                        .validate()
                        .map_err(|_| EditError::InvalidTime)?;
                    let removed = project.timeline.delete_clips(&ids)?;
                    EditResult::DeleteClips {
                        clips: removed.into_iter().map(|clip| U64(clip.id.0)).collect(),
                    }
                }
                Edit::DeleteRange { start, end, ripple } => {
                    let delta = delete_range::delete(project, Time(start.0), Time(end.0), *ripple)?;
                    EditResult::DeleteRange {
                        removed: delta.removed.into_iter().map(|id| U64(id.0)).collect(),
                        created: delta.created.into_iter().map(|id| U64(id.0)).collect(),
                    }
                }
                Edit::SetStillLength { clip, length } => EditResult::SetStillLength {
                    clip: *clip,
                    stills: still_length::set(project, ClipId(clip.0), Time(length.0))?
                        .into_iter()
                        .map(|id| U64(id.0))
                        .collect(),
                },
                Edit::CopyRangeAt {
                    start,
                    end,
                    time,
                    track,
                } => EditResult::CopyRangeAt {
                    created: copy_range_at::copy(
                        project,
                        Time(start.0),
                        Time(end.0),
                        Time(time.0),
                        ct_model::TrackId(track.0),
                    )?
                    .into_iter()
                    .map(|id| U64(id.0))
                    .collect(),
                },
                Edit::SpeedRange {
                    start,
                    end,
                    factor_ppm,
                } => {
                    let (start, end) =
                        range_speed::change(project, Time(start.0), Time(end.0), factor_ppm.0)?;
                    EditResult::SpeedRange {
                        start: super::protocol::I64(start.ticks()),
                        end: super::protocol::I64(end.ticks()),
                    }
                }
                Edit::FreezeFrame { time, length } => EditResult::FreezeFrame {
                    created: frame_holds::freeze(project, Time(time.0), Time(length.0))?
                        .into_iter()
                        .map(|id| U64(id.0))
                        .collect(),
                },
                Edit::HoldFrames {
                    clips,
                    edge,
                    length,
                } => {
                    let ids: Vec<_> = clips.iter().map(|id| ClipId(id.0)).collect();
                    let edge = match edge {
                        super::protocol::ClipTrimEdge::Start => ct_model::Edge::Start,
                        super::protocol::ClipTrimEdge::End => ct_model::Edge::End,
                    };
                    EditResult::HoldFrames {
                        created: frame_holds::hold(project, &ids, edge, Time(length.0), rate)?
                            .into_iter()
                            .map(|id| U64(id.0))
                            .collect(),
                    }
                }
                Edit::RenameClip { clip, name } => {
                    let id = ClipId(clip.0);
                    let at = project.timeline.find(id).ok_or(EditError::NotFound)?;
                    if project.timeline.tracks[at.track].locked {
                        return Err(EditError::Locked);
                    }
                    project.timeline.rename_clip(id, name.clone())?;
                    EditResult::RenameClip { clip: *clip }
                }
                Edit::SetClipPosition {
                    clip,
                    x_millipixels,
                    y_millipixels,
                } => {
                    clip_position_write::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        x_millipixels.0,
                        y_millipixels.0,
                    )?;
                    EditResult::SetClipPosition { clip: *clip }
                }
                Edit::SetClipPositionKeyEasing { clip, time, easing } => {
                    position_keys::set_easing(
                        &mut project.timeline,
                        ClipId(clip.0),
                        Time(time.0),
                        *easing,
                    )?;
                    EditResult::SetClipPositionKeyEasing { clip: *clip }
                }
                Edit::UpsertClipPositionKey {
                    clip,
                    time,
                    x_millipixels,
                    y_millipixels,
                } => {
                    position_keys::upsert(
                        &mut project.timeline,
                        ClipId(clip.0),
                        Time(time.0),
                        x_millipixels.0,
                        y_millipixels.0,
                    )?;
                    EditResult::UpsertClipPositionKey { clip: *clip }
                }
                Edit::RemoveClipPositionKey { clip, time } => {
                    position_keys::remove(&mut project.timeline, ClipId(clip.0), Time(time.0))?;
                    EditResult::RemoveClipPositionKey { clip: *clip }
                }
                Edit::UpsertClipScaleKey {
                    clip,
                    time,
                    scale_ppm,
                } => {
                    scale_keys::upsert(
                        &mut project.timeline,
                        ClipId(clip.0),
                        Time(time.0),
                        scale_ppm.0,
                    )?;
                    EditResult::UpsertClipScaleKey { clip: *clip }
                }
                Edit::RemoveClipScaleKey { clip, time } => {
                    scale_keys::remove(&mut project.timeline, ClipId(clip.0), Time(time.0))?;
                    EditResult::RemoveClipScaleKey { clip: *clip }
                }
                Edit::SetClipScaleKeyEasing { clip, time, easing } => {
                    scale_keys::set_easing(
                        &mut project.timeline,
                        ClipId(clip.0),
                        Time(time.0),
                        *easing,
                    )?;
                    EditResult::SetClipScaleKeyEasing { clip: *clip }
                }
                Edit::UpsertClipRotationKey { .. }
                | Edit::RemoveClipRotationKey { .. }
                | Edit::SetClipRotationKeyEasing { .. } => {
                    rotation_keys::apply(&mut project.timeline, edit)?
                }
                Edit::SetClipOpacityKeyEasing { clip, time, easing } => {
                    opacity_key_easing::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        Time(time.0),
                        *easing,
                    )?;
                    EditResult::SetClipOpacityKeyEasing { clip: *clip }
                }
                Edit::UpsertClipOpacityKey {
                    clip,
                    time,
                    opacity_ppm,
                } => {
                    opacity_keys::upsert(
                        &mut project.timeline,
                        ClipId(clip.0),
                        Time(time.0),
                        opacity_ppm.0,
                    )?;
                    EditResult::UpsertClipOpacityKey { clip: *clip }
                }
                Edit::RemoveClipOpacityKey { clip, time } => {
                    opacity_keys::remove(&mut project.timeline, ClipId(clip.0), Time(time.0))?;
                    EditResult::RemoveClipOpacityKey { clip: *clip }
                }
                Edit::SetClipOpacity { clip, opacity_ppm } => {
                    clip_opacity::set(&mut project.timeline, ClipId(clip.0), opacity_ppm.0)?;
                    EditResult::SetClipOpacity { clip: *clip }
                }
                Edit::SetClipFades {
                    clip,
                    fade_in,
                    fade_out,
                } => {
                    clip_fades::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        Time(fade_in.0),
                        Time(fade_out.0),
                    )?;
                    EditResult::SetClipFades { clip: *clip }
                }
                Edit::SetClipCornerPin { .. } | Edit::ClearClipCornerPin { .. } => {
                    clip_corner_pin::apply(&mut project.timeline, edit)?
                }
                Edit::UpsertClipCornerKey { .. }
                | Edit::RemoveClipCornerKey { .. }
                | Edit::SetClipCornerKeyEasing { .. } => {
                    corner_keys::apply(&mut project.timeline, edit)?
                }
                Edit::SetClipCrop {
                    clip,
                    left_ppm,
                    top_ppm,
                    right_ppm,
                    bottom_ppm,
                } => {
                    clip_crop::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        [left_ppm.0, top_ppm.0, right_ppm.0, bottom_ppm.0],
                    )?;
                    EditResult::SetClipCrop { clip: *clip }
                }
                Edit::UpsertClipCropKey { .. }
                | Edit::RemoveClipCropKey { .. }
                | Edit::SetClipCropKeyEasing { .. } => {
                    crop_keys::apply(&mut project.timeline, edit)?
                }
                Edit::UpsertClipGainKey { .. }
                | Edit::RemoveClipGainKey { .. }
                | Edit::SetClipGainKeyEasing { .. } => {
                    gain_keys::apply(&mut project.timeline, edit)?
                }
                Edit::SetClipGain { clip, gain_ppm } => {
                    clip_gain::set(&mut project.timeline, ClipId(clip.0), gain_ppm.0)?;
                    EditResult::SetClipGain { clip: *clip }
                }
                Edit::SetClipKeepPitch { clip, enabled } => {
                    clip_keep_pitch::set(&mut project.timeline, ClipId(clip.0), *enabled)?;
                    EditResult::SetClipKeepPitch { clip: *clip }
                }
                Edit::SetClipColorEnabled { clip, enabled } => {
                    clip_color_enabled::set(&mut project.timeline, ClipId(clip.0), *enabled)?;
                    EditResult::SetClipColorEnabled {
                        clip: *clip,
                        enabled: *enabled,
                    }
                }
                Edit::SetClipColorParameter {
                    clip,
                    parameter,
                    value,
                } => {
                    clip_color_param::set(&mut project.timeline, ClipId(clip.0), parameter, value)?;
                    EditResult::SetClipColorParameter {
                        clip: *clip,
                        parameter: parameter.clone(),
                    }
                }
                Edit::SetClipPitch {
                    clip,
                    millisemitones,
                } => {
                    clip_pitch::set(&mut project.timeline, ClipId(clip.0), millisemitones.0)?;
                    EditResult::SetClipPitch { clip: *clip }
                }
                Edit::SetClipChromaKey {
                    clip,
                    color,
                    tolerance_ppm,
                    softness_ppm,
                    despill_ppm,
                } => {
                    clip_chroma_key::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        clip_chroma_key::Parameters {
                            color: *color,
                            tolerance_ppm: tolerance_ppm.0,
                            softness_ppm: softness_ppm.0,
                            despill_ppm: despill_ppm.0,
                        },
                    )?;
                    EditResult::SetClipChromaKey { clip: *clip }
                }
                Edit::ClearClipChromaKey { clip } => {
                    clip_chroma_key::clear(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipChromaKey { clip: *clip }
                }
                Edit::SetClipTrackMatte { .. } | Edit::ClearClipMatte { .. } => {
                    clip_matte::apply(&mut project.timeline, edit)?
                }
                Edit::SetClipMatteMode { .. } => matte_mode::apply(&mut project.timeline, edit)?,
                Edit::SetArtworkPaint { .. } | Edit::ResetArtworkPaint { .. } => {
                    artwork_paint::apply(&mut project.timeline, edit)?
                }
                Edit::SetAnnotationTextOutline {
                    clip,
                    color,
                    width_millipixels,
                } => {
                    annotation_text_outline::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        *color,
                        width_millipixels.0,
                    )?;
                    EditResult::SetAnnotationTextOutline { clip: *clip }
                }
                Edit::ClearAnnotationTextOutline { clip } => {
                    annotation_text_outline::clear(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearAnnotationTextOutline { clip: *clip }
                }
                Edit::SetAnnotationAudioSource { clip, source } => {
                    annotation_audio_source::set_source(
                        &mut project.timeline,
                        ClipId(clip.0),
                        source,
                    )?;
                    EditResult::SetAnnotationAudioSource { clip: *clip }
                }
                Edit::SetAnnotationSpectrumBands { clip, bands } => {
                    annotation_audio_source::set_bands(
                        &mut project.timeline,
                        ClipId(clip.0),
                        *bands,
                    )?;
                    EditResult::SetAnnotationSpectrumBands { clip: *clip }
                }
                Edit::SetAnnotationTextStyle {
                    clip,
                    font,
                    size_millipixels,
                    color,
                    bold,
                    italic,
                    align,
                    valign,
                } => {
                    annotation_style::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        annotation_style::Parameters {
                            font,
                            size_millipixels: size_millipixels.0,
                            color: *color,
                            bold: *bold,
                            italic: *italic,
                            align: *align,
                            valign: *valign,
                        },
                    )?;
                    EditResult::SetAnnotationTextStyle { clip: *clip }
                }
                Edit::SetClipLutStrength { clip, strength_ppm } => {
                    clip_lut::set(&mut project.timeline, ClipId(clip.0), strength_ppm.0)?;
                    EditResult::SetClipLutStrength { clip: *clip }
                }
                Edit::ClearClipLut { clip } => {
                    clip_lut::clear(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipLut { clip: *clip }
                }
                Edit::SetClipFreezeRegion {
                    clip,
                    shape,
                    left_ppm,
                    top_ppm,
                    width_ppm,
                    height_ppm,
                    radius_millipixels,
                    feather_millipixels,
                    frame,
                } => {
                    clip_freeze_region::set(
                        project,
                        ClipId(clip.0),
                        clip_freeze_region::Parameters {
                            shape: *shape,
                            left_ppm: left_ppm.0,
                            top_ppm: top_ppm.0,
                            width_ppm: width_ppm.0,
                            height_ppm: height_ppm.0,
                            radius_millipixels: radius_millipixels.0,
                            feather_millipixels: feather_millipixels.0,
                            frame: frame.0,
                        },
                    )?;
                    EditResult::SetClipFreezeRegion { clip: *clip }
                }
                Edit::ClearClipFreezeRegion { clip } => {
                    clip_freeze_region::clear(project, ClipId(clip.0))?;
                    EditResult::ClearClipFreezeRegion { clip: *clip }
                }
                Edit::SetAnnotationSketch { clip, duration } => {
                    annotation_sketch::set(&mut project.timeline, ClipId(clip.0), duration.0)?;
                    EditResult::SetAnnotationSketch { clip: *clip }
                }
                Edit::ClearAnnotationSketch { clip } => {
                    annotation_sketch::clear(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearAnnotationSketch { clip: *clip }
                }
                Edit::SetAnnotationShadow {
                    clip,
                    color,
                    distance_millipixels,
                    blur_millipixels,
                } => {
                    annotation_shadow::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        *color,
                        distance_millipixels.0,
                        blur_millipixels.0,
                    )?;
                    EditResult::SetAnnotationShadow { clip: *clip }
                }
                Edit::ClearAnnotationShadow { clip } => {
                    annotation_shadow::clear(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearAnnotationShadow { clip: *clip }
                }
                Edit::SetAnnotationRegion {
                    clip,
                    amount,
                    feather_millipixels,
                    ellipse,
                } => {
                    annotation_region::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        amount,
                        feather_millipixels.0,
                        *ellipse,
                    )?;
                    EditResult::SetAnnotationRegion { clip: *clip }
                }
                Edit::SetAnnotationSize {
                    clip,
                    width_millipixels,
                    height_millipixels,
                } => {
                    annotation_geometry::set_size(
                        &mut project.timeline,
                        ClipId(clip.0),
                        width_millipixels.0,
                        height_millipixels.0,
                    )?;
                    EditResult::SetAnnotationSize { clip: *clip }
                }
                Edit::SetAnnotationCornerRadius {
                    clip,
                    radius_millipixels,
                } => {
                    annotation_geometry::set_corner_radius(
                        &mut project.timeline,
                        ClipId(clip.0),
                        radius_millipixels.0,
                    )?;
                    EditResult::SetAnnotationCornerRadius { clip: *clip }
                }
                Edit::SetAnnotationLineEnds { clip, start, end } => {
                    annotation_line_ends::set(&mut project.timeline, ClipId(clip.0), *start, *end)?;
                    EditResult::SetAnnotationLineEnds { clip: *clip }
                }
                Edit::SetAnnotationFill { clip, fill } => {
                    annotation_paint::set_fill(&mut project.timeline, ClipId(clip.0), *fill)?;
                    EditResult::SetAnnotationFill { clip: *clip }
                }
                Edit::SetAnnotationStroke {
                    clip,
                    color,
                    width_millipixels,
                    dashed,
                } => {
                    annotation_paint::set_stroke(
                        &mut project.timeline,
                        ClipId(clip.0),
                        *color,
                        width_millipixels.0,
                        *dashed,
                    )?;
                    EditResult::SetAnnotationStroke { clip: *clip }
                }
                Edit::ClearAnnotationStroke { clip } => {
                    annotation_paint::clear_stroke(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearAnnotationStroke { clip: *clip }
                }
                Edit::UpdateAnnotationText { clip, text } => {
                    annotation_text::update(&mut project.timeline, ClipId(clip.0), text)?;
                    EditResult::UpdateAnnotationText { clip: *clip }
                }
                Edit::SetClipMotionPoint { .. }
                | Edit::InsertClipMotionPoint { .. }
                | Edit::RemoveClipMotionPoint { .. } => {
                    motion_points::apply(&mut project.timeline, edit)?
                }
                Edit::SetClipMotionPath { .. } | Edit::ClearClipMotionPath { .. } => {
                    clip_motion_path::apply(&mut project.timeline, edit)?
                }
                Edit::SetClipMotionPathEasing { .. } => {
                    path_easing::apply(&mut project.timeline, edit)?
                }
                Edit::SetClipMotionBlur {
                    clip,
                    exposure,
                    include_camera,
                    include_content,
                } => {
                    clip_motion_blur::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        exposure.0,
                        *include_camera,
                        *include_content,
                    )?;
                    EditResult::SetClipMotionBlur { clip: *clip }
                }
                Edit::ClearClipMotionBlur { clip } => {
                    clip_motion_blur::clear(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipMotionBlur { clip: *clip }
                }
                Edit::SetClipMask {
                    clip,
                    shape,
                    left_ppm,
                    top_ppm,
                    width_ppm,
                    height_ppm,
                    radius_millipixels,
                    feather_millipixels,
                    invert,
                } => {
                    clip_mask::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        clip_mask::Parameters {
                            shape: *shape,
                            left_ppm: left_ppm.0,
                            top_ppm: top_ppm.0,
                            width_ppm: width_ppm.0,
                            height_ppm: height_ppm.0,
                            radius_millipixels: radius_millipixels.0,
                            feather_millipixels: feather_millipixels.0,
                            invert: *invert,
                        },
                    )?;
                    EditResult::SetClipMask { clip: *clip }
                }
                Edit::ClearClipMask { clip } => {
                    clip_mask::clear(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipMask { clip: *clip }
                }
                Edit::SetBackgroundKind { clip, kind } => {
                    background_kind::set(&mut project.timeline, ClipId(clip.0), *kind)?;
                    EditResult::SetBackgroundKind { clip: *clip }
                }
                Edit::SetWatermarkStyle {
                    size_ppm,
                    opacity_ppm,
                    margin_millipixels,
                } => {
                    watermark_style::set(project, size_ppm.0, opacity_ppm.0, margin_millipixels.0)?;
                    EditResult::SetWatermarkStyle {}
                }
                Edit::SetCanvasBackground { rgba } => {
                    canvas_background::set(project, *rgba)?;
                    EditResult::SetCanvasBackground {}
                }
                Edit::SetWatermarkEnabled { .. }
                | Edit::SetWatermarkAnchor { .. }
                | Edit::ClearWatermark {} => watermark_state::apply(project, edit)?,
                Edit::SetBackgroundColors { clip, colors } => {
                    background_palette::set(&mut project.timeline, ClipId(clip.0), *colors)?;
                    EditResult::SetBackgroundColors { clip: *clip }
                }
                Edit::SetBackgroundMotion {
                    clip,
                    speed_ppm,
                    scale_ppm,
                    angle_millidegrees,
                } => {
                    background_motion::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        speed_ppm.0,
                        scale_ppm.0,
                        angle_millidegrees.0,
                    )?;
                    EditResult::SetBackgroundMotion { clip: *clip }
                }
                Edit::SetClipDeviceFrame { clip, kind, light } => {
                    clip_device_frame::set(&mut project.timeline, ClipId(clip.0), *kind, *light)?;
                    EditResult::SetClipDeviceFrame { clip: *clip }
                }
                Edit::ClearClipDeviceFrame { clip } => {
                    clip_device_frame::clear(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipDeviceFrame { clip: *clip }
                }
                Edit::SetClipShadow {
                    clip,
                    color,
                    offset_x_millipixels,
                    offset_y_millipixels,
                    blur_millipixels,
                } => {
                    clip_shadow_glow::set_shadow(
                        &mut project.timeline,
                        ClipId(clip.0),
                        clip_shadow_glow::ShadowParameters {
                            color: *color,
                            offset_x_millipixels: offset_x_millipixels.0,
                            offset_y_millipixels: offset_y_millipixels.0,
                            blur_millipixels: blur_millipixels.0,
                        },
                    )?;
                    EditResult::SetClipShadow { clip: *clip }
                }
                Edit::ClearClipShadow { clip } => {
                    clip_shadow_glow::clear_shadow(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipShadow { clip: *clip }
                }
                Edit::SetClipGlow {
                    clip,
                    color,
                    radius_millipixels,
                    intensity_ppm,
                } => {
                    clip_shadow_glow::set_glow(
                        &mut project.timeline,
                        ClipId(clip.0),
                        clip_shadow_glow::GlowParameters {
                            color: *color,
                            radius_millipixels: radius_millipixels.0,
                            intensity_ppm: intensity_ppm.0,
                        },
                    )?;
                    EditResult::SetClipGlow { clip: *clip }
                }
                Edit::ClearClipGlow { clip } => {
                    clip_shadow_glow::clear_glow(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipGlow { clip: *clip }
                }
                Edit::SetClipCorners {
                    clip,
                    radius_millipixels,
                } => {
                    clip_picture_frame::set_corners(
                        &mut project.timeline,
                        ClipId(clip.0),
                        radius_millipixels.0,
                    )?;
                    EditResult::SetClipCorners { clip: *clip }
                }
                Edit::ClearClipCorners { clip } => {
                    clip_picture_frame::clear_corners(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipCorners { clip: *clip }
                }
                Edit::SetClipBorder {
                    clip,
                    color,
                    width_millipixels,
                } => {
                    clip_picture_frame::set_border(
                        &mut project.timeline,
                        ClipId(clip.0),
                        *color,
                        width_millipixels.0,
                    )?;
                    EditResult::SetClipBorder { clip: *clip }
                }
                Edit::ClearClipBorder { clip } => {
                    clip_picture_frame::clear_border(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipBorder { clip: *clip }
                }
                Edit::SetClipColorAdjust {
                    clip,
                    brightness_milli,
                    contrast_milli,
                    saturation_milli,
                    temperature_milli,
                    gamma_milli,
                } => {
                    clip_color_adjust::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        clip_color_adjust::Parameters {
                            brightness_milli: brightness_milli.0,
                            contrast_milli: contrast_milli.0,
                            saturation_milli: saturation_milli.0,
                            temperature_milli: temperature_milli.0,
                            gamma_milli: gamma_milli.0,
                        },
                    )?;
                    EditResult::SetClipColorAdjust { clip: *clip }
                }
                Edit::ClearClipColorAdjust { clip } => {
                    clip_color_adjust::clear(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipColorAdjust { clip: *clip }
                }
                Edit::SetClipLimiter {
                    clip,
                    ceiling_millidb,
                    release_ms,
                } => {
                    clip_limiter::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        ceiling_millidb.0,
                        release_ms.0,
                    )?;
                    EditResult::SetClipLimiter { clip: *clip }
                }
                Edit::ClearClipLimiter { clip } => {
                    clip_limiter::clear(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipLimiter { clip: *clip }
                }
                Edit::SetClipCompressor {
                    clip,
                    threshold_millidb,
                    ratio_milli,
                    attack_micros,
                    release_ms,
                    makeup_millidb,
                    knee_millidb,
                } => {
                    clip_compressor::set(
                        &mut project.timeline,
                        ClipId(clip.0),
                        clip_compressor::Parameters {
                            threshold_millidb: threshold_millidb.0,
                            ratio_milli: ratio_milli.0,
                            attack_micros: attack_micros.0,
                            release_ms: release_ms.0,
                            makeup_millidb: makeup_millidb.0,
                            knee_millidb: knee_millidb.0,
                        },
                    )?;
                    EditResult::SetClipCompressor { clip: *clip }
                }
                Edit::ClearClipCompressor { clip } => {
                    clip_compressor::clear(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipCompressor { clip: *clip }
                }
                Edit::SetClipNoiseRemoval { clip, amount_ppm } => {
                    clip_noise_removal::set(&mut project.timeline, ClipId(clip.0), amount_ppm.0)?;
                    EditResult::SetClipNoiseRemoval { clip: *clip }
                }
                Edit::ClearClipNoiseRemoval { clip } => {
                    clip_noise_removal::clear(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipNoiseRemoval { clip: *clip }
                }
                Edit::SetClipLeveling {
                    clip,
                    target_millilufs,
                } => {
                    clip_levels::set_leveling(
                        &mut project.timeline,
                        ClipId(clip.0),
                        target_millilufs.0,
                    )?;
                    EditResult::SetClipLeveling { clip: *clip }
                }
                Edit::ClearClipLeveling { clip } => {
                    clip_levels::clear_leveling(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipLeveling { clip: *clip }
                }
                Edit::SetClipNormalize { clip, peak_millidb } => {
                    clip_levels::set_normalize(
                        &mut project.timeline,
                        ClipId(clip.0),
                        peak_millidb.0,
                    )?;
                    EditResult::SetClipNormalize { clip: *clip }
                }
                Edit::ClearClipNormalize { clip } => {
                    clip_levels::clear_normalize(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::ClearClipNormalize { clip: *clip }
                }
                Edit::RemoveClipColorEffect { clip } => {
                    clip_color_remove::remove(&mut project.timeline, ClipId(clip.0))?;
                    EditResult::RemoveClipColorEffect { clip: *clip }
                }
                Edit::SetClipCursorMagnify {
                    clip,
                    cursor_radius_millipixels,
                    zoom_ppm,
                } => {
                    cursor_magnify::set(
                        project,
                        ClipId(clip.0),
                        cursor_radius_millipixels.0,
                        zoom_ppm.0,
                    )?;
                    EditResult::SetClipCursorMagnify { clip: *clip }
                }
                Edit::ClearClipCursorMagnify { clip } => {
                    cursor_magnify::clear(project, ClipId(clip.0))?;
                    EditResult::ClearClipCursorMagnify { clip: *clip }
                }
                Edit::SetClipCursorHidden { clip, hidden } => {
                    cursor_controls::hidden(project, ClipId(clip.0), *hidden)?;
                    EditResult::SetClipCursorHidden { clip: *clip }
                }
                Edit::SetClipCursorBuiltin { .. } | Edit::ClearClipCursorReplacement { .. } => {
                    cursor_builtin::apply(project, edit)?
                }
                Edit::SetClipCursorHotspot { .. } => cursor_hotspot::apply(project, edit)?,
                Edit::SetClipCursorScale { clip, scale_ppm } => {
                    cursor_controls::scale(project, ClipId(clip.0), scale_ppm.0)?;
                    EditResult::SetClipCursorScale { clip: *clip }
                }
                Edit::SetClipCursorSmoothing {
                    clip,
                    smoothing_ppm,
                } => {
                    cursor_controls::smoothing(project, ClipId(clip.0), smoothing_ppm.0)?;
                    EditResult::SetClipCursorSmoothing { clip: *clip }
                }
                Edit::SetClipCursorHighlight { .. }
                | Edit::ClearClipCursorHighlight { .. }
                | Edit::SetClipCursorSpotlight { .. }
                | Edit::ClearClipCursorSpotlight { .. } => {
                    cursor_decorations::apply(project, edit)?
                }
                Edit::SetClipCursorClickFeedback {
                    clip,
                    click_style,
                    left_color,
                    right_color,
                    cursor_radius_millipixels,
                } => {
                    cursor_click_feedback::set(
                        project,
                        ClipId(clip.0),
                        *click_style,
                        *left_color,
                        *right_color,
                        cursor_radius_millipixels.0,
                    )?;
                    EditResult::SetClipCursorClickFeedback { clip: *clip }
                }
                Edit::ClearClipCursorClickFeedback { clip } => {
                    cursor_click_feedback::clear(project, ClipId(clip.0))?;
                    EditResult::ClearClipCursorClickFeedback { clip: *clip }
                }
                Edit::SetClipScale { clip, scale_ppm } => {
                    clip_scalar_pose::set_scale(
                        &mut project.timeline,
                        ClipId(clip.0),
                        scale_ppm.0,
                    )?;
                    EditResult::SetClipScale { clip: *clip }
                }
                Edit::SetClipRotation { clip, millidegrees } => {
                    clip_scalar_pose::set_rotation(
                        &mut project.timeline,
                        ClipId(clip.0),
                        millidegrees.0,
                    )?;
                    EditResult::SetClipRotation { clip: *clip }
                }
                Edit::SetClipSpeed { clip, speed_ppm } => {
                    let ids =
                        clip_speeds::set(&mut project.timeline, ClipId(clip.0), speed_ppm.0, rate)?;
                    EditResult::SetClipSpeed {
                        clip: *clip,
                        speed_clips: ids.into_iter().map(|id| U64(id.0)).collect(),
                        speed_ppm: *speed_ppm,
                    }
                }
                Edit::AddClipBehavior { .. } | Edit::RemoveClipBehavior { .. } => {
                    clip_behaviors::apply(&mut project.timeline, edit)?
                }
                Edit::SetClipBehaviorParameters { .. } => {
                    behavior_parameters::apply(&mut project.timeline, edit)?
                }
                Edit::SetSvgGradientStopColor { .. } | Edit::ResetSvgGradientStopColor { .. } => {
                    svg_gradient_colors::apply(&mut project.timeline, edit)?
                }
                Edit::SetClipBehaviorEasing { .. } => {
                    behavior_easing::apply(&mut project.timeline, edit)?
                }
                Edit::SetClipBehaviorTiming { .. } => {
                    behavior_timing::apply(&mut project.timeline, edit)?
                }
                Edit::SetClipMotionPathDuration { .. } => {
                    path_duration::apply(&mut project.timeline, edit)?
                }
                Edit::SetTrackHeight { track, height } => {
                    let height = match height {
                        super::protocol::TrackHeight::None => None,
                        super::protocol::TrackHeight::Value(value) => {
                            Some(u16::try_from(value.0).map_err(|_| EditError::InvalidTime)?)
                        }
                    };
                    track_height::set(&mut project.timeline, ct_model::TrackId(track.0), height)?;
                    EditResult::SetTrackHeight { track: *track }
                }
                Edit::SetTrackMagnetic { track, magnetic } => {
                    track_magnetic::set(
                        &mut project.timeline,
                        ct_model::TrackId(track.0),
                        *magnetic,
                    )?;
                    EditResult::SetTrackMagnetic { track: *track }
                }
                Edit::RenameTrack { track, name } => {
                    track_names::rename(&mut project.timeline, ct_model::TrackId(track.0), name)?;
                    EditResult::RenameTrack { track: *track }
                }
                Edit::SetTrackGain {
                    track,
                    gain_millidb,
                } => {
                    track_gain::set(
                        &mut project.timeline,
                        ct_model::TrackId(track.0),
                        gain_millidb.0,
                    )?;
                    EditResult::SetTrackGain { track: *track }
                }
                Edit::SetTrackDucking {
                    track,
                    depth_millidb,
                    threshold_millidb,
                    attack_ms,
                    release_ms,
                } => {
                    track_ducking::set(
                        &mut project.timeline,
                        ct_model::TrackId(track.0),
                        depth_millidb.0,
                        threshold_millidb.0,
                        attack_ms.0,
                        release_ms.0,
                    )?;
                    EditResult::SetTrackDucking { track: *track }
                }
                Edit::ClearTrackDucking { track } => {
                    track_ducking::clear(&mut project.timeline, ct_model::TrackId(track.0))?;
                    EditResult::ClearTrackDucking { track: *track }
                }
                Edit::SetTrackCameraExempt {
                    track,
                    camera_exempt,
                } => {
                    track_camera::set(
                        &mut project.timeline,
                        ct_model::TrackId(track.0),
                        *camera_exempt,
                    )?;
                    EditResult::SetTrackCameraExempt { track: *track }
                }
                Edit::SetProjectFormat {
                    canvas,
                    frame_rate_num,
                    frame_rate_den,
                } => {
                    project_format::set(project, *canvas, *frame_rate_num, *frame_rate_den)?;
                    EditResult::SetProjectFormat {}
                }
                Edit::SetTrainingPassPercent { percent } => {
                    training_pass::set(project, *percent)?;
                    EditResult::SetTrainingPassPercent { percent: *percent }
                }
                Edit::SetTrackMuted { track, muted } => {
                    track_flags::set_muted(&mut project.timeline, *track, *muted)?;
                    EditResult::SetTrackMuted { track: *track }
                }
                Edit::SetTrackHidden { track, hidden } => {
                    track_flags::set_hidden(&mut project.timeline, *track, *hidden)?;
                    EditResult::SetTrackHidden { track: *track }
                }
                Edit::AddClipMarker {
                    clip,
                    marker,
                    source_time,
                    label,
                } => {
                    if removed_clip_markers.contains(&(clip.0, marker.0)) {
                        return Err(EditError::InvalidTime);
                    }
                    clip_markers::add(
                        &mut project.timeline,
                        ClipId(clip.0),
                        MarkerId(marker.0),
                        Time(source_time.0),
                        label,
                    )?;
                    EditResult::AddClipMarker {
                        clip: *clip,
                        marker: *marker,
                    }
                }
                Edit::UpdateClipMarker {
                    clip,
                    marker,
                    source_time,
                    label,
                } => {
                    if removed_clip_markers.contains(&(clip.0, marker.0)) {
                        return Err(EditError::InvalidTime);
                    }
                    clip_markers::update(
                        &mut project.timeline,
                        ClipId(clip.0),
                        MarkerId(marker.0),
                        Time(source_time.0),
                        label,
                    )?;
                    EditResult::UpdateClipMarker {
                        clip: *clip,
                        marker: *marker,
                    }
                }
                Edit::RemoveClipMarker { clip, marker } => {
                    if removed_clip_markers.contains(&(clip.0, marker.0)) {
                        return Err(EditError::InvalidTime);
                    }
                    clip_markers::remove(
                        &mut project.timeline,
                        ClipId(clip.0),
                        MarkerId(marker.0),
                    )?;
                    removed_clip_markers.insert((clip.0, marker.0));
                    EditResult::RemoveClipMarker {
                        clip: *clip,
                        marker: *marker,
                    }
                }
                Edit::AddMarker { time, label } => {
                    if time.0 < 0 {
                        return Err(EditError::InvalidTime);
                    }
                    let marker = project.timeline.add_marker(Time(time.0), label.clone());
                    EditResult::AddMarker {
                        marker: U64(marker.0),
                    }
                }
                Edit::UpdateMarker {
                    marker,
                    time,
                    label,
                } => {
                    marker_updates::update(
                        &mut project.timeline,
                        MarkerId(marker.0),
                        *time,
                        label,
                    )?;
                    EditResult::UpdateMarker { marker: *marker }
                }
                Edit::UpdateCaptionText { caption, text } => {
                    let cue = project
                        .timeline
                        .captions
                        .cue_mut(ct_model::captions::CaptionId(caption.0))
                        .ok_or(EditError::NotFound)?;
                    // Match literal UI text editing, without touching timing,
                    // ordering, import metadata or either authored visual curve.
                    if cue.text != *text {
                        cue.text.clone_from(text);
                    }
                    EditResult::UpdateCaptionText { caption: *caption }
                }
                Edit::UpdateCaptionTiming {
                    caption,
                    start,
                    end,
                } => {
                    caption_cues::update_timing(
                        &mut project.timeline.captions,
                        ct_model::captions::CaptionId(caption.0),
                        *start,
                        *end,
                    )?;
                    EditResult::UpdateCaptionTiming { caption: *caption }
                }
                Edit::SetCaptionFade {
                    caption,
                    entry,
                    exit,
                } => {
                    caption_fade::set(
                        &mut project.timeline.captions,
                        ct_model::captions::CaptionId(caption.0),
                        *entry,
                        *exit,
                    )?;
                    EditResult::SetCaptionFade { caption: *caption }
                }
                Edit::ClearCaptionFade { caption } => {
                    caption_fade::clear(
                        &mut project.timeline.captions,
                        ct_model::captions::CaptionId(caption.0),
                    )?;
                    EditResult::ClearCaptionFade { caption: *caption }
                }
                Edit::SetCaptionTypewriter { caption, duration } => {
                    caption_typewriter::set(
                        &mut project.timeline.captions,
                        ct_model::captions::CaptionId(caption.0),
                        *duration,
                    )?;
                    EditResult::SetCaptionTypewriter { caption: *caption }
                }
                Edit::ClearCaptionTypewriter { caption } => {
                    caption_typewriter::clear(
                        &mut project.timeline.captions,
                        ct_model::captions::CaptionId(caption.0),
                    )?;
                    EditResult::ClearCaptionTypewriter { caption: *caption }
                }
                Edit::SetCaptionColors {
                    caption,
                    foreground,
                    background,
                } => {
                    caption_colors::set(
                        &mut project.timeline.captions,
                        ct_model::captions::CaptionId(caption.0),
                        *foreground,
                        *background,
                    )?;
                    EditResult::SetCaptionColors { caption: *caption }
                }
                Edit::SetCaptionAlignment { caption, alignment } => {
                    caption_alignment::set(
                        &mut project.timeline.captions,
                        ct_model::captions::CaptionId(caption.0),
                        *alignment,
                    )?;
                    EditResult::SetCaptionAlignment { caption: *caption }
                }
                Edit::SetCaptionEmphasis {
                    caption,
                    bold,
                    italic,
                } => {
                    caption_emphasis::set(
                        &mut project.timeline.captions,
                        ct_model::captions::CaptionId(caption.0),
                        *bold,
                        *italic,
                    )?;
                    EditResult::SetCaptionEmphasis { caption: *caption }
                }
                Edit::SetCaptionSize {
                    caption,
                    size_millipixels,
                } => {
                    caption_typography::set_size(
                        &mut project.timeline.captions,
                        ct_model::captions::CaptionId(caption.0),
                        size_millipixels.0,
                    )?;
                    EditResult::SetCaptionSize { caption: *caption }
                }
                Edit::SetCaptionMargin {
                    caption,
                    margin_millipixels,
                } => {
                    caption_typography::set_margin(
                        &mut project.timeline.captions,
                        ct_model::captions::CaptionId(caption.0),
                        margin_millipixels.0,
                    )?;
                    EditResult::SetCaptionMargin { caption: *caption }
                }
                Edit::SetCaptionFont { caption, font } => {
                    caption_font::set(
                        &mut project.timeline.captions,
                        ct_model::captions::CaptionId(caption.0),
                        font,
                    )?;
                    EditResult::SetCaptionFont { caption: *caption }
                }
                Edit::AddCaption { start, end, text } => {
                    let ids = caption_ids.as_mut().ok_or(EditError::Nothing)?;
                    let caption = ids.add(&mut project.timeline.captions, *start, *end, text)?;
                    EditResult::AddCaption {
                        caption: U64(caption.0),
                    }
                }
                Edit::RemoveCaption { caption } => {
                    caption_cues::remove(
                        &mut project.timeline.captions,
                        ct_model::captions::CaptionId(caption.0),
                    )?;
                    EditResult::RemoveCaption { caption: *caption }
                }
                Edit::RemoveMarker { marker } => {
                    project.timeline.remove_marker(MarkerId(marker.0))?;
                    EditResult::RemoveMarker { marker: *marker }
                }
            };
            if let Some(ids) = &mut caption_ids {
                let added = match &result {
                    EditResult::AddCaption { caption } => {
                        Some(ct_model::captions::CaptionId(caption.0))
                    }
                    _ => None,
                };
                ids.observe(&project.timeline.captions, added)?;
            }
            if let Some(ids) = &mut marker_ids {
                ids.observe(&project.timeline)?;
            }
            // Magnetic followers may touch other tracks. Refuse any actual change
            // to a locked saved partner rather than silently detaching it.
            let before = original.at_path(&focus).ok_or(EditError::NotFound)?;
            for track in before.tracks.iter().filter(|track| track.locked) {
                if project
                    .timeline
                    .tracks
                    .iter()
                    .find(|next| next.id == track.id)
                    != Some(track)
                {
                    return Err(EditError::Locked);
                }
            }
            if !focus.is_empty() {
                refreshed_end(&original, Some(&focus), &project.timeline)?;
            }
            results.push(result);
        }
        failed_at = None;
        Ok(results)
    });
    let operations = result.map_err(|error| {
        let code = match error {
            EditError::Locked => Code::Locked,
            EditError::NotFound => Code::NotFound,
            _ => Code::InvalidEdit,
        };
        let mut failure = Failure::new(
            code,
            "the atomic edit batch was refused; nothing was applied",
        );
        failure.operation = failed_at;
        failure
    })?;
    let changed = app.doc.editor.revision() != revision;
    if changed
        && tracks_caption_ids
        && app
            .state
            .timeline
            .captions
            .selected
            .is_some_and(|id| app.project().timeline.captions.cue(id).is_none())
    {
        crate::ui::captions::select(app, None);
    }
    if changed
        && operations.iter().any(|result| {
            matches!(
                result,
                EditResult::DeleteClips { .. }
                    | EditResult::RippleDeleteClips { .. }
                    | EditResult::GroupClips { .. }
                    | EditResult::UngroupClip { .. }
                    | EditResult::SetStillLength { .. }
                    | EditResult::DeleteRange { .. }
            )
        })
    {
        let remaining = app
            .state
            .selection
            .iter()
            .copied()
            .filter(|id| app.project().timeline.find(*id).is_some())
            .collect();
        app.set_selection(remaining);
    }
    if changed
        && app.state.markers.selected.as_ref().is_some_and(|address| {
            // UI marker paths are relative to app.project()'s focused timeline;
            // the absolute document focus is carried separately by the session.
            (address.path.is_empty() && address.clip.is_some_and(|clip| operations.iter().any(|result| {
                    matches!(result, EditResult::RemoveClipMarker { clip: target, marker } if target.0 == clip.0 && marker.0 == address.id.0)
                })))
                || (address.path.is_empty() && address.clip.is_none()
                && operations.iter().any(|result| {
                    matches!(result, EditResult::RemoveMarker { marker } if marker.0 == address.id.0)
                }))
                || (operations.iter().any(|result| matches!(result, EditResult::DeleteClips { .. }
                    | EditResult::RippleDeleteClips { .. }
                    | EditResult::GroupClips { .. } | EditResult::UngroupClip { .. }
                    | EditResult::SetStillLength { .. } | EditResult::DeleteRange { .. }))
                    && app.project().timeline.at_path(&address.path).is_none_or(|timeline| {
                        address.clip.is_some_and(|clip| timeline.clip(clip).is_none())
                    }))
        })
    {
        app.state.markers.selected = None;
        app.state.markers.cancel_reveal();
    }
    Ok(Applied {
        changed,
        operations,
    })
}

fn checked(ticks: i128) -> ct_model::EditResult<Time> {
    i64::try_from(ticks)
        .map(Time)
        .map_err(|_| EditError::InvalidTime)
}

/// The model expands ordinary edits through unlocked sync partners. Automation
/// additionally refuses a saved partner's lock instead of breaking that group.
fn targets(timeline: &Timeline, requested: &[U64]) -> ct_model::EditResult<Vec<ClipId>> {
    if requested.is_empty()
        || requested.len() > MAX_EDIT_CLIPS
        || requested
            .iter()
            .enumerate()
            .any(|(index, id)| requested[..index].contains(id))
    {
        return Err(EditError::InvalidTime);
    }
    let ids = timeline.edit_group_ids(&requested.iter().map(|id| ClipId(id.0)).collect::<Vec<_>>());
    if ids.len() > MAX_EDIT_CLIPS {
        return Err(EditError::UnsupportedGroup(
            "automation edit exceeds 64 linked clips".into(),
        ));
    }
    let mut groups = std::collections::HashSet::new();
    for id in &ids {
        let at = timeline.find(*id).ok_or(EditError::NotFound)?;
        let track = &timeline.tracks[at.track];
        if track.locked {
            return Err(EditError::Locked);
        }
        groups.extend(track.clips[at.index].sync_group);
    }
    if timeline
        .tracks
        .iter()
        .filter(|track| track.locked)
        .flat_map(|track| &track.clips)
        .any(|clip| clip.sync_group.is_some_and(|group| groups.contains(&group)))
    {
        return Err(EditError::Locked);
    }
    Ok(ids)
}

fn can_split(clip: &Clip, at: Time) -> bool {
    let offset = i128::from(at.ticks()) - i128::from(clip.start.ticks());
    let minimum = i128::from(MIN_CLIP_DURATION.ticks());
    offset >= minimum && i128::from(clip.duration.ticks()) - offset >= minimum
}

fn check_rebase(clip: &Clip, offset: Time) -> ct_model::EditResult<()> {
    fn keys<T>(
        channel: &ct_model::animation::Animatable<T>,
        offset: Time,
    ) -> ct_model::EditResult<()> {
        for key in &channel.keyframes {
            checked(i128::from(key.time.ticks()) - i128::from(offset.ticks()))?;
        }
        Ok(())
    }
    let transform = &clip.transform;
    keys(&transform.position, offset)?;
    keys(&transform.scale, offset)?;
    keys(&transform.rotation, offset)?;
    keys(&transform.opacity, offset)?;
    keys(&transform.crop, offset)?;
    keys(&clip.audio.volume, offset)?;
    for behavior in &transform.behaviors {
        keys(&behavior.progress, offset)?;
    }
    if let Some(path) = &transform.motion_path {
        keys(&path.progress, offset)?;
    }
    if let Some(pin) = &transform.corner_pin {
        for point in &pin.points {
            keys(point, offset)?;
        }
    }
    if let ClipSource::Annotation(annotation) = &clip.source
        && let Some(sketch) = &annotation.sketch
    {
        keys(&sketch.progress, offset)?;
    }
    Ok(())
}

/// Check the exact refresh that ScopedEditor performs after merging a child.
/// Sibling positions and trimmed/retimed parents keep the model's existing rules.
fn refreshed_end(
    original: &Timeline,
    path: Option<&[ClipId]>,
    replacement: &Timeline,
) -> ct_model::EditResult<Time> {
    let timeline = if path.is_some_and(<[ClipId]>::is_empty) {
        replacement
    } else {
        original
    };
    let mut end = timeline.captions.end();
    for track in &timeline.tracks {
        for (index, clip) in track.clips.iter().enumerate() {
            let mut duration = clip.duration;
            if let ClipSource::Group(group) = &clip.source {
                let child_path = path
                    .and_then(|path| path.split_first())
                    .filter(|(id, _)| **id == clip.id)
                    .map(|(_, rest)| rest);
                let child_end =
                    refreshed_end(&group.timeline, child_path, replacement)?.max(MIN_CLIP_DURATION);
                let full = clip.source_in == Time::ZERO
                    && clip.speed.is_normal()
                    && clip.source_len == Some(clip.duration);
                if full && !track.magnetic {
                    let proposed =
                        checked(i128::from(clip.start.ticks()) + i128::from(child_end.ticks()))?;
                    if track
                        .clips
                        .get(index + 1)
                        .is_none_or(|next| proposed <= next.start)
                    {
                        duration = child_end;
                    }
                }
                let span = checked(
                    (i128::from(duration.ticks()) * i128::from(clip.speed.ppm()))
                        .div_euclid(1_000_000),
                )?;
                checked(i128::from(clip.source_in.ticks()) + i128::from(span.ticks()))?;
            }
            end = end.max(checked(
                i128::from(clip.start.ticks()) + i128::from(duration.ticks()),
            )?);
        }
    }
    Ok(end)
}

#[cfg(test)]
#[path = "edits/caption_text_tests.rs"]
mod caption_text_tests;

#[cfg(test)]
#[path = "edits/clip_speed_api_tests.rs"]
pub(super) mod clip_speed_api_tests;

#[cfg(test)]
#[path = "edits/clip_markers/focused_tests.rs"]
mod clip_markers_focused_tests;
