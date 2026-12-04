//! Versioned, bounded DTOs. No paths, secrets, shell commands or arbitrary actions.
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

pub const API_VERSION: u32 = 1;
#[path = "protocol/clip_matte_mode.rs"]
mod clip_matte_mode;
pub use clip_matte_mode::ClipMatteMode;
#[path = "protocol/watermark_anchor.rs"]
mod watermark_anchor;
pub use watermark_anchor::WatermarkAnchor;
pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
pub const MAX_REPLY_BYTES: usize = 1024 * 1024;
pub const MAX_BATCH: usize = 64;
pub const MAX_EDIT_CLIPS: usize = 64;
pub const MAX_CLIP_BEHAVIORS: usize = 32;
pub const MAX_CLIP_BEHAVIOR_AMOUNT_PPM: u64 = 1_000_000_000;
pub const MIN_CLIP_BEHAVIOR_CYCLES_PPM: u64 = 100_000;
pub const MAX_CLIP_BEHAVIOR_CYCLES_PPM: u64 = 100_000_000;
pub const MAX_PROGRESS_KEYS: usize = 64;
pub const MIN_PROGRESS_DURATION_TICKS: i64 = ct_model::Time::from_millis(1).ticks();
pub const MAX_PROGRESS_DURATION_TICKS: i64 = ct_model::Time::from_millis(3_600_000).ticks();

pub(in crate::automation) fn valid_progress_duration(duration: i64) -> bool {
    (MIN_PROGRESS_DURATION_TICKS..=MAX_PROGRESS_DURATION_TICKS).contains(&duration)
}
pub(in crate::automation) fn valid_behavior_timing(start: i64, duration: i64) -> bool {
    (-MAX_PROGRESS_DURATION_TICKS..=MAX_PROGRESS_DURATION_TICKS).contains(&start)
        && valid_progress_duration(duration)
}
pub const MAX_CLIP_OPACITY_PPM: u64 = 1_000_000;
pub const MAX_CLIP_CROP_PPM: u64 = 950_000;
pub const MAX_CLIP_CROP_SUM_PPM: u64 = 990_000;
pub const CLIP_CROP_PPM_DENOMINATOR: u64 = 1_000_000;
pub const MIN_CLIP_CORNER_PIN_PPM: i64 = -2_000_000;
pub const MAX_CLIP_CORNER_PIN_PPM: i64 = 3_000_000;
pub const MAX_CORNER_KEYS: usize = 64;
pub const MAX_CLIP_GAIN_PPM: u64 = 4_000_000;
pub const CLIP_GAIN_PPM_DENOMINATOR: u64 = 1_000_000;
pub const MIN_CLIP_PITCH_MILLISEMITONES: i64 = -12_000;
pub const MAX_CLIP_PITCH_MILLISEMITONES: i64 = 12_000;
pub const MIN_CLIP_LIMITER_CEILING_MILLIDB: i64 = -24_000;
pub const MAX_CLIP_LIMITER_CEILING_MILLIDB: i64 = 0;
pub const MIN_CLIP_LIMITER_RELEASE_MS: u64 = 1;
pub const MAX_CLIP_LIMITER_RELEASE_MS: u64 = 1000;
pub const MIN_CLIP_COMPRESSOR_THRESHOLD_MILLIDB: i64 = -60_000;
pub const MAX_CLIP_COMPRESSOR_THRESHOLD_MILLIDB: i64 = 0;
pub const MIN_CLIP_COMPRESSOR_RATIO_MILLI: u64 = 1000;
pub const MAX_CLIP_COMPRESSOR_RATIO_MILLI: u64 = 20_000;
pub const MIN_CLIP_COMPRESSOR_ATTACK_MICROS: u64 = 100;
pub const MAX_CLIP_COMPRESSOR_ATTACK_MICROS: u64 = 200_000;
pub const MIN_CLIP_COMPRESSOR_RELEASE_MS: u64 = 10;
pub const MAX_CLIP_COMPRESSOR_RELEASE_MS: u64 = 2000;
pub const MAX_CLIP_COMPRESSOR_MAKEUP_MILLIDB: u64 = 24_000;
pub const MAX_CLIP_COMPRESSOR_KNEE_MILLIDB: u64 = 24_000;
pub const MAX_CLIP_NOISE_REMOVAL_AMOUNT_PPM: u64 = 1_000_000;
pub const MIN_CLIP_COLOR_ADJUST_MILLI: i64 = -1000;
pub const MAX_CLIP_COLOR_ADJUST_MILLI: i64 = 1000;
pub const MIN_CLIP_COLOR_ADJUST_GAMMA_MILLI: u64 = 200;
pub const MAX_CLIP_COLOR_ADJUST_GAMMA_MILLI: u64 = 3000;
pub const MAX_CLIP_CHROMA_KEY_PPM: u64 = 1_000_000;
pub const MAX_CLIP_CORNER_RADIUS_MILLIPIXELS: u64 = 400_000;
pub const MAX_CLIP_BORDER_WIDTH_MILLIPIXELS: u64 = 100_000;
pub const MIN_ANNOTATION_STROKE_WIDTH_MILLIPIXELS: u64 = 500;
pub const MAX_ANNOTATION_STROKE_WIDTH_MILLIPIXELS: u64 = 100_000;
pub const MIN_ANNOTATION_SIZE_MILLIPIXELS: u64 = 4000;
pub const MAX_ANNOTATION_SIZE_MILLIPIXELS: u64 = 16_384_000;
pub const MAX_ANNOTATION_CORNER_RADIUS_MILLIPIXELS: u64 = 1_000_000;
pub const MAX_ANNOTATION_SHADOW_DISTANCE_MILLIPIXELS: i64 = 200_000;
pub const MAX_ANNOTATION_SHADOW_BLUR_MILLIPIXELS: u64 = 100_000;

pub const MIN_ANNOTATION_REGION_AMOUNT_MILLIPIXELS: u64 = 1000;
pub const MAX_ANNOTATION_REGION_AMOUNT_MILLIPIXELS: u64 = 200_000;
pub const MAX_ANNOTATION_REGION_RATIO_PPM: u64 = 1_000_000;
pub const MAX_ANNOTATION_REGION_FEATHER_MILLIPIXELS: u64 = 200_000;
pub const MIN_ANNOTATION_SKETCH_DURATION_TICKS: i64 = ct_model::Time::from_millis(50).ticks();
pub const MAX_ANNOTATION_SKETCH_DURATION_TICKS: i64 = ct_model::Time::from_millis(60_000).ticks();
pub const MAX_CLIP_SHADOW_OFFSET_MILLIPIXELS: i64 = 400_000;
pub const MAX_CLIP_SHADOW_BLUR_MILLIPIXELS: u64 = 150_000;
pub const MAX_CLIP_GLOW_RADIUS_MILLIPIXELS: u64 = 150_000;
pub const MAX_CLIP_GLOW_INTENSITY_PPM: u64 = 2_000_000;
pub const MIN_CLIP_MASK_POSITION_PPM: i64 = -1_000_000;
pub const MAX_CLIP_MASK_POSITION_PPM: i64 = 2_000_000;
pub const MIN_CLIP_MASK_SIZE_PPM: u64 = 10_000;
pub const MAX_CLIP_MASK_SIZE_PPM: u64 = 3_000_000;
pub const MAX_CLIP_MASK_RADIUS_MILLIPIXELS: u64 = 400_000;
pub const MAX_CLIP_MASK_FEATHER_MILLIPIXELS: u64 = 200_000;
pub const MAX_CLIP_MOTION_BLUR_EXPOSURE_TICKS: i64 =
    ct_model::effects::MotionBlur::MAX_EXPOSURE.ticks();
pub const MAX_CLIP_LUT_STRENGTH_PPM: u64 = 1_000_000;
pub const MAX_CLIP_FREEZE_POSITION_PPM: u64 = 990_000;
pub const MIN_CLIP_FREEZE_SIZE_PPM: u64 = 10_000;
pub const MAX_CLIP_FREEZE_SIZE_PPM: u64 = 1_000_000;
pub const MAX_CLIP_TRANSITION_TICKS: i64 = 7_056_000_000;
pub const MIN_CLIP_LEVELING_TARGET_MILLILUFS: i64 = -36_000;
pub const MAX_CLIP_LEVELING_TARGET_MILLILUFS: i64 = -6000;
pub const MIN_CLIP_NORMALIZE_PEAK_MILLIDB: i64 = -24_000;
pub const MAX_CLIP_NORMALIZE_PEAK_MILLIDB: i64 = 0;
pub const MAX_CLIP_POSITION_MILLIPIXELS: i64 = 100_000_000;
pub const MIN_CLIP_SCALE_PPM: u64 = 10_000;
pub const MAX_CLIP_SCALE_PPM: u64 = 20_000_000;
pub const MAX_CLIP_ROTATION_MILLIDEGREES: i64 = 3_600_000;
pub const MAX_TEXT_BYTES: usize = 4096;
pub const CAPTION_MILLIPIXELS_PER_PIXEL: u64 = 1000;
pub const MIN_CAPTION_SIZE_MILLIPIXELS: u64 = 8000;
pub const MAX_CAPTION_SIZE_MILLIPIXELS: u64 = 300_000;
pub const MAX_CAPTION_MARGIN_MILLIPIXELS: u64 = 1_000_000;
pub const MAX_CAPTION_FONT_BYTES: usize = 256;
pub const MIN_ANNOTATION_TEXT_SIZE_MILLIPIXELS: u64 = 6000;
pub const MAX_ANNOTATION_TEXT_SIZE_MILLIPIXELS: u64 = 600_000;
pub const MAX_PAGE: u32 = 64;
pub const MIN_TRACK_GAIN_MILLIDB: i64 = -60_000;
pub const MAX_TRACK_GAIN_MILLIDB: i64 = 12_000;
pub const MAX_TRACK_DUCKING_DEPTH_MILLIDB: u64 = 40_000;
pub const MIN_TRACK_DUCKING_THRESHOLD_MILLIDB: i64 = -70_000;
pub const MAX_TRACK_DUCKING_THRESHOLD_MILLIDB: i64 = -10_000;
pub const MIN_TRACK_DUCKING_ATTACK_MS: u64 = 5;
pub const MAX_TRACK_DUCKING_ATTACK_MS: u64 = 1000;
pub const MIN_TRACK_DUCKING_RELEASE_MS: u64 = 50;
pub const MAX_TRACK_DUCKING_RELEASE_MS: u64 = 5000;
pub const MAX_INSPECT_TEXT_BYTES: usize = 1024;
pub const MAX_TRAINING_PAGE: u32 = 16;
pub const MAX_TRAINING_TEXT_BYTES: usize = 512;
pub const MAX_TRAINING_CHOICES: usize = 8;
pub const MAX_TRAINING_QUESTION_TEXT_BYTES: usize = ct_model::training::MAX_TEXT_BYTES;
pub const MAX_TRAINING_HOTSPOT_TEXT_BYTES: usize = ct_model::training::MAX_TEXT_BYTES;
pub const MAX_TRAINING_HOTSPOT_PPM: u64 = 1_000_000;
pub const MAX_TRAINING_FLOAT_BYTES: usize = 384;
pub const MAX_LEDGER_RECORDS: usize = 128;
pub const MAX_LEDGER_BYTES: usize = 8 * 1024 * 1024;

macro_rules! decimal {
    ($name:ident, $inner:ty) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        pub struct $name(pub $inner);
        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.0.to_string())
            }
        }
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = String::deserialize(deserializer)?;
                let value = text.parse::<$inner>().map_err(de::Error::custom)?;
                if value.to_string() != text {
                    return Err(de::Error::custom("expected a canonical decimal string"));
                }
                Ok(Self(value))
            }
        }
    };
}
decimal!(U64, u64);
decimal!(I64, i64);

#[path = "protocol/clip_name.rs"]
mod clip_name;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentRef {
    pub token: String,
    pub instance: U64,
    pub epoch: U64,
    pub revision: U64,
    /// Root-to-focused-composition ClipIds, never filtered UI row positions.
    pub focus: Vec<U64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u32,
    pub sequence: U64,
    pub document: Option<DocumentRef>,
    pub command: Command,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Capabilities {},
    Inspect {
        clip_offset: U64,
        marker_offset: U64,
        limit: u32,
    },
    InspectCaptions {
        offset: U64,
        limit: u32,
    },
    InspectTracks {
        offset: U64,
        limit: u32,
    },
    InspectClipMarkers {
        clip: U64,
        offset: U64,
        limit: u32,
    },
    InspectClipCornerKeys {
        clip: U64,
        corner_index: U64,
        offset: U64,
        limit: u32,
    },
    InspectClipKeys {
        clip: U64,
        animation_channel: AnimationChannel,
        offset: U64,
        limit: u32,
    },
    InspectClipBehaviors {
        clip: U64,
        offset: U64,
        limit: u32,
    },
    InspectClipProgressKeys {
        clip: U64,
        target: ClipProgressTarget,
        offset: U64,
        limit: u32,
    },
    InspectClipMotionPoints {
        clip: U64,
        offset: U64,
        limit: u32,
    },
    InspectArtworkShapes {
        clip: U64,
        layer_index: U64,
        offset: U64,
        limit: u32,
    },
    InspectSvgGradientStops {
        clip: U64,
        shape_index: U64,
        stroke: bool,
        offset: U64,
        limit: u32,
    },
    /// Accepted root training metadata, independently paged questions/hotspots.
    InspectTraining {
        question_offset: U64,
        hotspot_offset: U64,
        limit: u32,
    },
    InspectMedia {
        offset: U64,
        limit: u32,
    },
    /// Raw saved GLOBAL stream rows from exactly one root-media identity.
    InspectMediaStreams {
        media: U64,
        offset: U64,
        limit: u32,
    },
    /// Bind one current successful approved media import as the root clip matte.
    MatteFromMedia {
        clip: U64,
        media: U64,
        matte_mode: ClipMatteMode,
    },
    /// Existing cursor image choice from one successful current-session still import.
    CursorImageFromMedia {
        clip: U64,
        media: U64,
    },
    /// One-shot explicitly approved and validated LUT candidate, never a wire path.
    LutFromGrant {
        clip: U64,
        grant: U64,
    },
    /// Saved GLOBAL audio index of exactly the current selected ordinary Media clip.
    WatermarkFromMedia {
        media: U64,
    },
    ChooseAudioStream {
        clip: U64,
        audio_stream: U64,
    },
    /// Explicit UI clip selection in the current focused timeline, without links.
    SelectClips {
        clips: Vec<U64>,
    },
    SelectCaption {
        #[serde(deserialize_with = "select_caption::required_caption")]
        caption: SelectionCaption,
    },
    /// Exact paused playhead seek in the current focused composition clock.
    Seek {
        time: I64,
    },
    SetRange {
        start: I64,
        end: I64,
    },
    ClearRange {},
    EditBatch {
        operations: Vec<Edit>,
    },
    /// Open one explicit local Group clip through ordinary group navigation.
    FocusGroup {
        clip: U64,
    },
    /// Ordinary GroupTabs navigation to the root; no model edit or arbitrary path.
    FocusRoot {},
    Undo {},
    Redo {},
    Grants {},
    ReviewColorEffectFromGrant {
        clip: U64,
        grant: U64,
    },
    ProjectOpen {
        grant: U64,
    },
    MediaImport {
        grant: U64,
    },
    /// Place one current-session approved import on an existing root track.
    PlaceMedia {
        media: U64,
        track: U64,
        at: I64,
    },
    /// Fresh moving-media placement with one explicit existing GLOBAL audio binding.
    PlaceMediaWithAudio {
        media: U64,
        track: U64,
        at: I64,
        audio_stream: U64,
    },
    /// Explicit local placement inside an already focused existing Group.
    PlaceMediaInFocus {
        media: U64,
        track: U64,
        at: I64,
        audio: PlacementAudio,
    },
    SaveAs {
        grant: U64,
    },
    ExportStart {
        grant: U64,
    },
    JobStatus {
        job: U64,
    },
    JobCancel {
        job: U64,
    },
    RecordStart {
        grant: U64,
    },
    RecordSetPaused {
        recording: U64,
        paused: bool,
    },
    RecordStop {
        recording: U64,
    },
    RecordStatus {
        recording: U64,
    },
}

/// Required explicit source-binding mode, not a nullable attach/detach request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlacementAudio {
    First {},
    Global { index: U64 },
}

/// Bottom-up timeline order, matching the existing InsertAbove/Below UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackSide {
    Above,
    Below,
}
impl<'de> Deserialize<'de> for TrackSide {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "above" => Ok(Self::Above),
            "below" => Ok(Self::Below),
            value => Err(de::Error::unknown_variant(value, &["above", "below"])),
        }
    }
}

#[path = "protocol/clip_trim.rs"]
mod clip_trim;
pub use clip_trim::ClipTrimEdge;

#[path = "protocol/frame_holds.rs"]
mod frame_holds;

#[cfg(test)]
#[path = "protocol/delete_range.rs"]
mod delete_range;

#[cfg(test)]
#[path = "protocol/still_length.rs"]
mod still_length;

#[path = "protocol/duplicate_clips.rs"]
mod duplicate_clips;

#[path = "protocol/group_edits.rs"]
mod group_edits;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "edit", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    SetClipCursorBuiltin {
        clip: U64,
        cursor_shape: CursorBuiltinShape,
    },
    ClearClipCursorReplacement {
        clip: U64,
    },
    SetClipCursorHotspot {
        clip: U64,
        cursor_hotspot_x_ppm: U64,
        cursor_hotspot_y_ppm: U64,
    },
    SetClipTrackMatte {
        clip: U64,
        matte_track: U64,
        matte_mode: ClipMatteMode,
    },
    ClearClipMatte {
        clip: U64,
    },
    SetClipMatteMode {
        clip: U64,
        matte_mode: ClipMatteMode,
    },
    SetArtworkPaint {
        clip: U64,
        layer_index: U64,
        shape_index: U64,
        stroke: bool,
        color: [u8; 4],
    },
    ResetArtworkPaint {
        clip: U64,
        layer_index: U64,
        shape_index: U64,
        stroke: bool,
    },
    SetWatermarkEnabled {
        enabled: bool,
    },
    SetWatermarkAnchor {
        watermark_anchor: WatermarkAnchor,
    },
    ClearWatermark {},
    /// Insert one ordinary empty track relative to an explicit local saved ID.
    InsertTrack {
        anchor: U64,
        side: TrackSide,
    },
    /// Move one saved focused track relative to a different saved anchor.
    MoveTrack {
        track: U64,
        anchor: U64,
        side: TrackSide,
    },
    /// Append one ordinary default track to the current focused timeline.
    AddTrack {},
    /// Remove exactly one empty, unlocked saved track in the current focus.
    RemoveTrack {
        track: U64,
    },
    MoveClips {
        clips: Vec<U64>,
        delta: I64,
    },
    /// Explicit focused pair recovery; take only saved recipes, preserving all baked keys.
    DetachTimedLayout {
        screen: U64,
        camera: U64,
    },
    /// Existing root media operation; no new source binding or destination argument.
    DetachAudio {
        clip: U64,
    },
    /// Existing focused duplication; IDs are explicit and placement is not caller-controlled.
    DuplicateClips {
        clips: Vec<U64>,
    },
    DuplicateClipsAt {
        clips: Vec<U64>,
        time: I64,
        track: U64,
    },
    CopyRangeAt {
        start: I64,
        end: I64,
        time: I64,
        track: U64,
    },
    /// Explicit complete saved IDs; the core never adds unrequested partners.
    GroupClips {
        clips: Vec<U64>,
    },
    UngroupClip {
        clip: U64,
    },
    LinkClips {
        clips: Vec<U64>,
    },
    UnlinkClips {
        clips: Vec<U64>,
    },
    SetClipTransition {
        clip: U64,
        edge: ClipTrimEdge,
        transition: ClipTransition,
    },
    ClearClipTransition {
        clip: U64,
        edge: ClipTrimEdge,
    },
    SplitClip {
        clip: U64,
        time: I64,
    },
    /// Exact desired start/end in current focused timeline ticks; never clamp.
    TrimClip {
        clip: U64,
        edge: ClipTrimEdge,
        time: I64,
    },
    SpeedRange {
        start: I64,
        end: I64,
        factor_ppm: U64,
    },
    FreezeFrame {
        time: I64,
        length: I64,
    },
    HoldFrames {
        clips: Vec<U64>,
        edge: ClipTrimEdge,
        length: I64,
    },
    SetStillLength {
        clip: U64,
        length: I64,
    },
    DeleteRange {
        start: I64,
        end: I64,
        ripple: bool,
    },
    RippleDeleteClips {
        clips: Vec<U64>,
    },
    DeleteClips {
        clips: Vec<U64>,
    },
    RenameClip {
        clip: U64,
        #[serde(deserialize_with = "clip_name::required")]
        name: Option<String>,
    },
    SetClipSpeed {
        clip: U64,
        speed_ppm: U64,
    },
    AddClipBehavior {
        clip: U64,
        behavior_kind: ClipBehaviorKind,
        behavior_phase: ClipBehaviorPhase,
    },
    RemoveClipBehavior {
        clip: U64,
        index: U64,
    },
    SetClipBehaviorTiming {
        clip: U64,
        index: U64,
        start: I64,
        duration: I64,
    },
    SetClipMotionPathDuration {
        clip: U64,
        duration: I64,
    },
    SetClipBehaviorEasing {
        clip: U64,
        index: U64,
        easing: TransitionEasing,
    },
    SetClipBehaviorParameters {
        clip: U64,
        index: U64,
        behavior_amount_ppm: U64,
        behavior_cycles_ppm: U64,
    },
    SetSvgGradientStopColor {
        clip: U64,
        shape_index: U64,
        stroke: bool,
        stop_index: U64,
        color: [u8; 4],
    },
    ResetSvgGradientStopColor {
        clip: U64,
        shape_index: U64,
        stroke: bool,
        stop_index: U64,
    },
    UpsertClipPositionKey {
        clip: U64,
        time: I64,
        x_millipixels: I64,
        y_millipixels: I64,
    },
    RemoveClipPositionKey {
        clip: U64,
        time: I64,
    },
    SetClipPositionKeyEasing {
        clip: U64,
        time: I64,
        easing: TransitionEasing,
    },
    UpsertClipRotationKey {
        clip: U64,
        time: I64,
        millidegrees: I64,
    },
    RemoveClipRotationKey {
        clip: U64,
        time: I64,
    },
    SetClipRotationKeyEasing {
        clip: U64,
        time: I64,
        easing: TransitionEasing,
    },
    SetClipScaleKeyEasing {
        clip: U64,
        time: I64,
        easing: TransitionEasing,
    },
    UpsertClipScaleKey {
        clip: U64,
        time: I64,
        scale_ppm: U64,
    },
    RemoveClipScaleKey {
        clip: U64,
        time: I64,
    },
    SetClipOpacityKeyEasing {
        clip: U64,
        time: I64,
        easing: TransitionEasing,
    },
    UpsertClipOpacityKey {
        clip: U64,
        time: I64,
        opacity_ppm: U64,
    },
    RemoveClipOpacityKey {
        clip: U64,
        time: I64,
    },
    /// Constant picture opacity only; authored keys are never replaced.
    SetClipOpacity {
        clip: U64,
        opacity_ppm: U64,
    },
    /// Saved audio fades; each duration fits the clip, opposing sums may overlap.
    SetClipFades {
        clip: U64,
        fade_in: I64,
        fade_out: I64,
    },
    /// Constant left/top/right/bottom crop only; never replace authored keys.
    SetClipCrop {
        clip: U64,
        left_ppm: U64,
        top_ppm: U64,
        right_ppm: U64,
        bottom_ppm: U64,
    },
    UpsertClipCropKey {
        clip: U64,
        time: I64,
        left_ppm: U64,
        top_ppm: U64,
        right_ppm: U64,
        bottom_ppm: U64,
    },
    RemoveClipCropKey {
        clip: U64,
        time: I64,
    },
    SetClipCropKeyEasing {
        clip: U64,
        time: I64,
        easing: TransitionEasing,
    },
    UpsertClipGainKey {
        clip: U64,
        time: I64,
        gain_ppm: U64,
    },
    RemoveClipGainKey {
        clip: U64,
        time: I64,
    },
    SetClipGainKeyEasing {
        clip: U64,
        time: I64,
        easing: TransitionEasing,
    },
    /// Four static unit-square corners in top-left, top-right, bottom-right, bottom-left order.
    SetClipCornerPin {
        clip: U64,
        corners: [ClipCornerPoint; 4],
    },
    /// Explicitly remove only the saved corner pin, including authored keys.
    ClearClipCornerPin {
        clip: U64,
    },
    UpsertClipCornerKey {
        clip: U64,
        corner_index: U64,
        time: I64,
        x_ppm: I64,
        y_ppm: I64,
    },
    RemoveClipCornerKey {
        clip: U64,
        corner_index: U64,
        time: I64,
    },
    SetClipCornerKeyEasing {
        clip: U64,
        corner_index: U64,
        time: I64,
        easing: TransitionEasing,
    },
    /// Constant linear clip gain only; never replace a volume envelope.
    SetClipGain {
        clip: U64,
        gain_ppm: U64,
    },
    /// Existing Keep Pitch checkbox, only on a non-normal-speed audio clip.
    SetClipKeepPitch {
        clip: U64,
        enabled: bool,
    },
    /// Only the enable flag of an existing validated supported effect slot.
    SetClipColorEnabled {
        clip: U64,
        enabled: bool,
    },
    /// One declared parameter of an existing validated supported effect slot.
    SetClipColorParameter {
        clip: U64,
        parameter: String,
        value: ClipPoseValue,
    },
    /// Only the stored scalar pitch; volume envelopes and keep_pitch stay intact.
    SetClipPitch {
        clip: U64,
        millisemitones: I64,
    },
    /// Replace only the existing whole limiter slot with explicit UI-bounded values.
    SetClipLimiter {
        clip: U64,
        ceiling_millidb: I64,
        release_ms: U64,
    },
    ClearClipLimiter {
        clip: U64,
    },
    /// Whole existing compressor configuration; all six parameters are explicit.
    SetClipCompressor {
        clip: U64,
        threshold_millidb: I64,
        ratio_milli: U64,
        attack_micros: U64,
        release_ms: U64,
        makeup_millidb: U64,
        knee_millidb: U64,
    },
    ClearClipCompressor {
        clip: U64,
    },
    /// Explicit whole noise-removal slot; zero remains present, not removed.
    SetClipNoiseRemoval {
        clip: U64,
        amount_ppm: U64,
    },
    ClearClipNoiseRemoval {
        clip: U64,
    },
    /// Existing mutually exclusive target controls; Set also clears Normalize.
    SetClipLeveling {
        clip: U64,
        target_millilufs: I64,
    },
    ClearClipLeveling {
        clip: U64,
    },
    /// Set also clears Leveling; each Clear changes only its named slot.
    SetClipNormalize {
        clip: U64,
        peak_millidb: I64,
    },
    ClearClipNormalize {
        clip: U64,
    },
    /// Complete existing built-in adjustment; distinct from custom shader slots.
    SetClipColorAdjust {
        clip: U64,
        brightness_milli: I64,
        contrast_milli: I64,
        saturation_milli: I64,
        temperature_milli: I64,
        gamma_milli: U64,
    },
    ClearClipColorAdjust {
        clip: U64,
    },
    /// Complete existing chroma-key slot; straight RGB, no alpha or defaults.
    SetClipChromaKey {
        clip: U64,
        color: [u8; 3],
        tolerance_ppm: U64,
        softness_ppm: U64,
        despill_ppm: U64,
    },
    ClearClipChromaKey {
        clip: U64,
    },
    SetClipCorners {
        clip: U64,
        radius_millipixels: U64,
    },
    ClearClipCorners {
        clip: U64,
    },
    SetClipBorder {
        clip: U64,
        color: [u8; 4],
        width_millipixels: U64,
    },
    ClearClipBorder {
        clip: U64,
    },
    SetClipShadow {
        clip: U64,
        color: [u8; 4],
        offset_x_millipixels: I64,
        offset_y_millipixels: I64,
        blur_millipixels: U64,
    },
    ClearClipShadow {
        clip: U64,
    },
    SetClipGlow {
        clip: U64,
        color: [u8; 4],
        radius_millipixels: U64,
        intensity_ppm: U64,
    },
    ClearClipGlow {
        clip: U64,
    },
    SetBackgroundKind {
        clip: U64,
        kind: BackgroundCreateKind,
    },
    SetWatermarkStyle {
        size_ppm: U64,
        opacity_ppm: U64,
        margin_millipixels: U64,
    },
    SetCanvasBackground {
        rgba: [u8; 4],
    },
    SetBackgroundColors {
        clip: U64,
        colors: [[u8; 4]; 3],
    },
    SetBackgroundMotion {
        clip: U64,
        #[serde(rename = "motion_speed_ppm")]
        speed_ppm: U64,
        scale_ppm: U64,
        angle_millidegrees: U64,
    },
    SetClipDeviceFrame {
        clip: U64,
        kind: ClipDeviceKind,
        light: bool,
    },
    ClearClipDeviceFrame {
        clip: U64,
    },
    SetClipMask {
        clip: U64,
        shape: ClipMaskShape,
        left_ppm: I64,
        top_ppm: I64,
        width_ppm: U64,
        height_ppm: U64,
        radius_millipixels: U64,
        feather_millipixels: U64,
        invert: bool,
    },
    ClearClipMask {
        clip: U64,
    },
    SetClipMotionPoint {
        clip: U64,
        index: U64,
        x_millipixels: I64,
        y_millipixels: I64,
    },
    InsertClipMotionPoint {
        clip: U64,
        index: U64,
        x_millipixels: I64,
        y_millipixels: I64,
    },
    RemoveClipMotionPoint {
        clip: U64,
        index: U64,
    },
    SetClipMotionPath {
        clip: U64,
        points: Vec<MotionPathPoint>,
        easing: TransitionEasing,
    },
    ClearClipMotionPath {
        clip: U64,
    },
    SetClipMotionPathEasing {
        clip: U64,
        easing: TransitionEasing,
    },
    SetClipMotionBlur {
        clip: U64,
        exposure: I64,
        include_camera: bool,
        /// Optional; absent means false (center-time content, transform sampling).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        include_content: bool,
    },
    ClearClipMotionBlur {
        clip: U64,
    },
    SetClipLutStrength {
        clip: U64,
        strength_ppm: U64,
    },
    ClearClipLut {
        clip: U64,
    },
    SetClipFreezeRegion {
        clip: U64,
        shape: ClipMaskShape,
        left_ppm: U64,
        top_ppm: U64,
        width_ppm: U64,
        height_ppm: U64,
        radius_millipixels: U64,
        feather_millipixels: U64,
        frame: I64,
    },
    ClearClipFreezeRegion {
        clip: U64,
    },
    SetAnnotationFill {
        clip: U64,
        fill: CaptionBackground,
    },
    SetAnnotationStroke {
        clip: U64,
        color: [u8; 4],
        width_millipixels: U64,
        dashed: bool,
    },
    ClearAnnotationStroke {
        clip: U64,
    },
    SetAnnotationSize {
        clip: U64,
        width_millipixels: U64,
        height_millipixels: U64,
    },
    SetAnnotationCornerRadius {
        clip: U64,
        radius_millipixels: U64,
    },
    SetAnnotationLineEnds {
        clip: U64,
        #[serde(rename = "start_end")]
        start: AnnotationLineEnd,
        #[serde(rename = "end_end")]
        end: AnnotationLineEnd,
    },

    SetAnnotationShadow {
        clip: U64,
        color: [u8; 4],
        distance_millipixels: I64,
        blur_millipixels: U64,
    },
    ClearAnnotationShadow {
        clip: U64,
    },

    SetAnnotationRegion {
        clip: U64,
        amount: AnnotationRegionAmount,
        feather_millipixels: U64,
        ellipse: bool,
    },
    SetAnnotationSketch {
        clip: U64,
        duration: I64,
    },
    ClearAnnotationSketch {
        clip: U64,
    },
    SetAnnotationTextOutline {
        clip: U64,
        color: [u8; 4],
        width_millipixels: U64,
    },
    ClearAnnotationTextOutline {
        clip: U64,
    },
    SetAnnotationAudioSource {
        clip: U64,
        source: AnnotationAudioSource,
    },
    SetAnnotationSpectrumBands {
        clip: U64,
        bands: u8,
    },

    AddAnnotation {
        track: U64,
        start: I64,
        duration: I64,
        #[serde(rename = "annotation")]
        kind: AnnotationCreateKind,
    },
    AddBackground {
        track: U64,
        start: I64,
        duration: I64,
        kind: BackgroundCreateKind,
    },
    UpdateAnnotationText {
        clip: U64,
        text: String,
    },
    SetAnnotationTextStyle {
        clip: U64,
        font: String,
        size_millipixels: U64,
        color: [u8; 4],
        bold: bool,
        italic: bool,
        #[serde(deserialize_with = "annotation_style::alignment")]
        align: CaptionAlignment,
        valign: AnnotationVAlign,
    },
    /// Recovery action: clear only the existing custom-color slot, without validating it.
    RemoveClipColorEffect {
        clip: U64,
    },
    /// Constant saved picture position in millipixels; no authored-key replacement.
    SetClipPosition {
        clip: U64,
        x_millipixels: I64,
        y_millipixels: I64,
    },
    /// Constant picture scale; the scale channel must have no authored keys.
    SetClipCursorMagnify {
        clip: U64,
        cursor_radius_millipixels: U64,
        zoom_ppm: U64,
    },
    ClearClipCursorMagnify {
        clip: U64,
    },
    SetClipCursorHidden {
        clip: U64,
        hidden: bool,
    },
    SetClipCursorScale {
        clip: U64,
        scale_ppm: U64,
    },
    SetClipCursorSmoothing {
        clip: U64,
        smoothing_ppm: U64,
    },
    SetClipCursorHighlight {
        clip: U64,
        color: [u8; 4],
        cursor_radius_millipixels: U64,
    },
    ClearClipCursorHighlight {
        clip: U64,
    },
    SetClipCursorSpotlight {
        clip: U64,
        cursor_radius_millipixels: U64,
        dim_ppm: U64,
    },
    ClearClipCursorSpotlight {
        clip: U64,
    },
    SetClipCursorClickFeedback {
        clip: U64,
        click_style: ClipCursorClickStyle,
        left_color: [u8; 4],
        right_color: [u8; 4],
        cursor_radius_millipixels: U64,
    },
    ClearClipCursorClickFeedback {
        clip: U64,
    },
    SetClipScale {
        clip: U64,
        scale_ppm: U64,
    },
    /// Constant picture rotation in degrees; rotation keys are never replaced.
    SetClipRotation {
        clip: U64,
        millidegrees: I64,
    },
    /// A unique saved track ID in the currently focused timeline.
    RenameTrack {
        track: U64,
        name: TrackName,
    },
    /// Exact saved track identity in the currently focused timeline only.
    SetTrackMuted {
        track: U64,
        muted: bool,
    },
    SetTrackMagnetic {
        track: U64,
        magnetic: bool,
    },
    SetTrackHidden {
        track: U64,
        hidden: bool,
    },
    SetTrackHeight {
        track: U64,
        #[serde(deserialize_with = "track_height::required_height")]
        height: TrackHeight,
    },
    SetTrackGain {
        track: U64,
        gain_millidb: I64,
    },
    /// Complete existing track ducking controls, never a partial/default update.
    SetTrackDucking {
        track: U64,
        depth_millidb: U64,
        threshold_millidb: I64,
        attack_ms: U64,
        release_ms: U64,
    },
    ClearTrackDucking {
        track: U64,
    },
    /// Saved camera-follow exemption, for one unique focused track only.
    SetTrackCameraExempt {
        track: U64,
        camera_exempt: bool,
    },
    /// Root-only accepted training metadata; every root track must be unlocked.
    SetProjectFormat {
        canvas: [u32; 2],
        frame_rate_num: u32,
        frame_rate_den: u32,
    },
    SetTrainingPassPercent {
        percent: u8,
    },
    UpsertTrainingQuestion {
        question: TrainingQuestionInput,
    },
    RemoveTrainingQuestion {
        question: U64,
    },
    UpsertTrainingHotspot {
        hotspot: TrainingHotspotInput,
    },
    RemoveTrainingHotspot {
        hotspot: U64,
    },
    MoveTrainingItem {
        item: U64,
        anchor: U64,
        #[serde(rename = "placement")]
        side: TrainingSide,
    },
    /// Literal text only, for an existing cue in the focused caption lane.
    UpdateCaptionText {
        caption: U64,
        text: String,
    },
    UpdateCaptionTiming {
        caption: U64,
        start: I64,
        end: I64,
    },
    SetCaptionFade {
        caption: U64,
        entry: I64,
        exit: I64,
    },
    ClearCaptionFade {
        caption: U64,
    },
    SetCaptionTypewriter {
        caption: U64,
        duration: I64,
    },
    ClearCaptionTypewriter {
        caption: U64,
    },
    SetCaptionColors {
        caption: U64,
        foreground: [u8; 4],
        background: CaptionBackground,
    },
    SetCaptionAlignment {
        caption: U64,
        alignment: CaptionAlignment,
    },
    SetCaptionEmphasis {
        caption: U64,
        bold: bool,
        italic: bool,
    },
    SetCaptionSize {
        caption: U64,
        size_millipixels: U64,
    },
    SetCaptionMargin {
        caption: U64,
        margin_millipixels: U64,
    },
    SetCaptionFont {
        caption: U64,
        font: String,
    },
    AddCaption {
        start: I64,
        end: I64,
        text: String,
    },
    RemoveCaption {
        caption: U64,
    },
    /// A marker in the focused timeline's marker lane, not a clip-source marker.
    AddMarker {
        time: I64,
        label: String,
    },
    UpdateMarker {
        marker: U64,
        time: I64,
        label: String,
    },
    RemoveMarker {
        marker: U64,
    },
    /// Explicit marker identities in one clip's saved source-clock vector.
    AddClipMarker {
        clip: U64,
        marker: U64,
        source_time: I64,
        label: String,
    },
    UpdateClipMarker {
        clip: U64,
        marker: U64,
        source_time: I64,
        label: String,
    },
    RemoveClipMarker {
        clip: U64,
        marker: U64,
    },
}

/// Required nullable literal name: null restores the default; even "" is stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TrackName {
    None,
    Name(String),
}
impl TrackName {
    pub fn as_deref(&self) -> Option<&str> {
        match self {
            Self::None => None,
            Self::Name(value) => Some(value),
        }
    }
}

/// Exact stored horizontal alignment, with no default for older read responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptionAlignment {
    Left,
    Center,
    Right,
}
impl From<ct_model::annotation::HAlign> for CaptionAlignment {
    fn from(value: ct_model::annotation::HAlign) -> Self {
        match value {
            ct_model::annotation::HAlign::Left => Self::Left,
            ct_model::annotation::HAlign::Center => Self::Center,
            ct_model::annotation::HAlign::Right => Self::Right,
        }
    }
}
impl From<CaptionAlignment> for ct_model::annotation::HAlign {
    fn from(value: CaptionAlignment) -> Self {
        match value {
            CaptionAlignment::Left => Self::Left,
            CaptionAlignment::Center => Self::Center,
            CaptionAlignment::Right => Self::Right,
        }
    }
}

/// A required nullable field: absence is invalid, explicit null removes the fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CaptionBackground {
    None,
    Rgba([u8; 4]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    InvalidRequest,
    UnsupportedVersion,
    Revoked,
    WrongDocument,
    StaleDocument,
    Busy,
    Locked,
    NotFound,
    InvalidEdit,
    SequenceGap,
    RetryConflict,
    RetryExpired,
    ResourceLimit,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub code: Code,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation: Option<u32>,
}

impl Failure {
    pub fn new(code: Code, message: &str) -> Self {
        Self {
            code,
            message: message.to_owned(),
            operation: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub sequence: U64,
    pub result: Result<Outcome, Failure>,
}

#[path = "protocol/export_grant.rs"]
mod export_grant;
pub use export_grant::ExportGrantProfile;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Outcome {
    Capabilities(Capabilities),
    Grants {
        save: Option<U64>,
        export: Option<U64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        export_profile: Option<ExportGrantProfile>,
        project: Option<U64>,
        media: Option<U64>,
        #[serde(default)]
        recording: Option<U64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lut: Option<U64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color_effect: Option<U64>,
    },
    ColorEffectReviewOpened {
        document: DocumentRef,
        clip: U64,
    },
    Opened {
        session_revoked: bool,
    },
    Import {
        job: U64,
        state: String,
        items: Vec<ImportResult>,
    },
    MediaPlaced {
        document: DocumentRef,
        media: U64,
        track: U64,
        clip: U64,
        start: I64,
        duration: I64,
    },
    Saved {
        document: DocumentRef,
    },
    Job {
        job: U64,
        state: String,
        error: Option<String>,
        completed_frames: Option<U64>,
        total_frames: Option<U64>,
    },
    Recording {
        recording: U64,
        state: RecordingState,
    },
    Inspection(Inspection),
    CaptionInspection(CaptionInspection),
    TrainingInspection(TrainingInspection),
    TracksInfo {
        inspection: TracksInspection,
    },
    ClipMarkersInfo {
        document: DocumentRef,
        clip: U64,
        marker_count: U64,
        markers: Vec<ClipMarkerInfo>,
        next_offset: Option<U64>,
    },
    ClipCornerKeysInfo {
        inspection: ClipCornerKeysInspection,
    },
    ClipKeysInfo {
        inspection: ClipKeysInspection,
    },
    ClipBehaviorsInfo {
        inspection: ClipBehaviorsInspection,
    },
    ClipProgressKeysInfo {
        inspection: ClipProgressKeysInspection,
    },
    ClipMotionPointsInfo {
        inspection: ClipMotionPointsInspection,
    },
    ArtworkShapesInfo {
        inspection: ArtworkShapesInspection,
    },
    SvgGradientStopsInfo {
        inspection: SvgGradientStopsInspection,
    },
    MediaInspection {
        inspection: MediaInspection,
    },
    MediaStreamsInfo {
        inspection: MediaStreamsInspection,
    },
    WatermarkSet {
        document: DocumentRef,
        changed: bool,
    },
    ClipMatteSet {
        document: DocumentRef,
        clip: U64,
        changed: bool,
    },
    ClipCursorImageSet {
        document: DocumentRef,
        clip: U64,
        changed: bool,
    },
    ClipLutSet {
        document: DocumentRef,
        clip: U64,
        changed: bool,
    },
    AudioStreamChosen {
        document: DocumentRef,
        clip: U64,
        audio_stream: U64,
        changed: bool,
    },
    SelectionChanged {
        document: DocumentRef,
        changed: bool,
    },
    CaptionSelected {
        document: DocumentRef,
        #[serde(deserialize_with = "select_caption::required_caption")]
        caption: SelectionCaption,
        changed: bool,
    },
    Seeked {
        document: DocumentRef,
        time: I64,
        changed: bool,
    },
    RangeChanged {
        document: DocumentRef,
        #[serde(deserialize_with = "set_range::required_range")]
        range: Option<InspectionRange>,
        changed: bool,
    },
    Edited {
        document: DocumentRef,
        changed: bool,
        operations: Vec<EditResult>,
    },
    FocusChanged {
        document: DocumentRef,
        changed: bool,
    },
    GroupFocused {
        document: DocumentRef,
        clip: U64,
    },
    History {
        document: DocumentRef,
        changed: bool,
        can_undo: bool,
        can_redo: bool,
    },
}

/// The app-owned recording lifecycle, not an instruction to start or retry work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordingState {
    Queued,
    Countdown,
    Starting,
    Recording,
    Paused,
    Retiring,
    Importing,
    Completed,
    Failed,
    Recoverable,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    pub api_version: u32,
    pub commands: Vec<String>,
    pub batch_edits: Vec<String>,
    pub marker_scope: String,
    pub max_message_bytes: usize,
    pub max_batch: usize,
    pub max_page: u32,
    pub retry_records: usize,
    pub retry_serialized_bytes: usize,
    pub project_open: bool,
    pub file_access: bool,
    pub granted_destinations: bool,
    pub recording: bool,
}

impl Default for Capabilities {
    fn default() -> Self {
        let mut commands: Vec<String> = [
            "capabilities",
            "inspect",
            "inspect_captions",
            "inspect_tracks",
            "inspect_clip_markers",
            "inspect_clip_keys",
            "inspect_clip_corner_keys",
            "inspect_clip_behaviors",
            "inspect_clip_progress_keys",
            "inspect_clip_motion_points",
            "inspect_artwork_shapes",
            "inspect_svg_gradient_stops",
            "inspect_training",
            "inspect_media",
            "inspect_media_streams",
            "choose_audio_stream",
            "lut_from_grant",
            "review_color_effect_from_grant",
            "watermark_from_media",
            "cursor_image_from_media",
            "matte_from_media",
            "select_clips",
            "select_caption",
            "seek",
            "set_range",
            "clear_range",
            "edit_batch",
            "focus_root",
            "focus_group",
            "undo",
            "redo",
            "grants",
            "project_open",
            "media_import",
            "place_media",
            "place_media_with_audio",
            "place_media_in_focus",
            "save_as",
            "export_start",
            "job_status",
            "job_cancel",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        if cfg!(windows) {
            commands.extend(
                [
                    "record_start",
                    "record_set_paused",
                    "record_stop",
                    "record_status",
                ]
                .into_iter()
                .map(str::to_owned),
            );
        }
        Self {
            api_version: API_VERSION,
            commands,
            batch_edits: [
                "add_track",
                "insert_track",
                "move_track",
                "remove_track",
                "rename_clip",
                "set_clip_speed",
                "add_clip_behavior",
                "set_clip_behavior_parameters",
                "set_svg_gradient_stop_color",
                "reset_svg_gradient_stop_color",
                "remove_clip_behavior",
                "set_clip_behavior_easing",
                "set_clip_behavior_timing",
                "set_clip_motion_path_duration",
                "set_clip_opacity",
                "upsert_clip_position_key",
                "remove_clip_position_key",
                "set_clip_position_key_easing",
                "upsert_clip_scale_key",
                "remove_clip_scale_key",
                "set_clip_scale_key_easing",
                "upsert_clip_rotation_key",
                "remove_clip_rotation_key",
                "set_clip_rotation_key_easing",
                "upsert_clip_opacity_key",
                "set_clip_opacity_key_easing",
                "remove_clip_opacity_key",
                "set_clip_crop",
                "upsert_clip_crop_key",
                "remove_clip_crop_key",
                "set_clip_crop_key_easing",
                "set_clip_corner_pin",
                "upsert_clip_corner_key",
                "remove_clip_corner_key",
                "set_clip_corner_key_easing",
                "clear_clip_corner_pin",
                "set_clip_gain",
                "upsert_clip_gain_key",
                "remove_clip_gain_key",
                "set_clip_gain_key_easing",
                "set_clip_fades",
                "set_clip_pitch",
                "set_clip_limiter",
                "clear_clip_limiter",
                "set_clip_compressor",
                "clear_clip_compressor",
                "set_clip_noise_removal",
                "clear_clip_noise_removal",
                "set_clip_leveling",
                "clear_clip_leveling",
                "set_clip_normalize",
                "clear_clip_normalize",
                "set_clip_color_adjust",
                "clear_clip_color_adjust",
                "set_clip_chroma_key",
                "set_clip_track_matte",
                "clear_clip_matte",
                "set_clip_matte_mode",
                "set_artwork_paint",
                "reset_artwork_paint",
                "clear_clip_chroma_key",
                "set_clip_corners",
                "clear_clip_corners",
                "set_clip_border",
                "clear_clip_border",
                "set_clip_shadow",
                "clear_clip_shadow",
                "set_clip_glow",
                "clear_clip_glow",
                "set_background_motion",
                "set_clip_device_frame",
                "set_background_kind",
                "set_background_colors",
                "set_canvas_background",
                "set_watermark_style",
                "set_watermark_enabled",
                "set_watermark_anchor",
                "clear_watermark",
                "clear_clip_device_frame",
                "set_clip_mask",
                "clear_clip_mask",
                "set_clip_motion_point",
                "insert_clip_motion_point",
                "remove_clip_motion_point",
                "set_clip_motion_path",
                "clear_clip_motion_path",
                "set_clip_motion_path_easing",
                "set_clip_motion_blur",
                "clear_clip_motion_blur",
                "set_clip_lut_strength",
                "clear_clip_lut",
                "set_clip_freeze_region",
                "clear_clip_freeze_region",
                "set_annotation_fill",
                "set_annotation_stroke",
                "clear_annotation_stroke",
                "set_annotation_size",
                "set_annotation_corner_radius",
                "set_annotation_line_ends",
                "set_annotation_shadow",
                "clear_annotation_shadow",
                "set_annotation_region",
                "set_annotation_sketch",
                "clear_annotation_sketch",
                "set_annotation_text_outline",
                "clear_annotation_text_outline",
                "set_annotation_audio_source",
                "set_annotation_spectrum_bands",
                "add_annotation",
                "add_background",
                "update_annotation_text",
                "set_annotation_text_style",
                "remove_clip_color_effect",
                "set_clip_keep_pitch",
                "set_clip_color_enabled",
                "set_clip_color_parameter",
                "set_clip_position",
                "set_clip_scale",
                "set_clip_cursor_magnify",
                "clear_clip_cursor_magnify",
                "set_clip_cursor_hidden",
                "set_clip_cursor_builtin",
                "clear_clip_cursor_replacement",
                "set_clip_cursor_hotspot",
                "set_clip_cursor_scale",
                "set_clip_cursor_smoothing",
                "set_clip_cursor_highlight",
                "clear_clip_cursor_highlight",
                "set_clip_cursor_spotlight",
                "clear_clip_cursor_spotlight",
                "set_clip_cursor_click_feedback",
                "clear_clip_cursor_click_feedback",
                "set_clip_rotation",
                "rename_track",
                "set_track_muted",
                "set_track_magnetic",
                "set_track_hidden",
                "set_track_height",
                "set_track_gain",
                "set_track_ducking",
                "clear_track_ducking",
                "set_track_camera_exempt",
                "set_project_format",
                "set_training_pass_percent",
                "upsert_training_question",
                "remove_training_question",
                "upsert_training_hotspot",
                "remove_training_hotspot",
                "move_training_item",
                "add_marker",
                "update_marker",
                "remove_marker",
                "add_clip_marker",
                "update_clip_marker",
                "remove_clip_marker",
                "move_clips",
                "split_clip",
                "trim_clip",
                "speed_range",
                "freeze_frame",
                "hold_frames",
                "set_still_length",
                "delete_range",
                "delete_clips",
                "ripple_delete_clips",
                "duplicate_clips",
                "duplicate_clips_at",
                "copy_range_at",
                "detach_timed_layout",
                "detach_audio",
                "group_clips",
                "ungroup_clip",
                "link_clips",
                "unlink_clips",
                "set_clip_transition",
                "clear_clip_transition",
                "update_caption_text",
                "update_caption_timing",
                "set_caption_fade",
                "clear_caption_fade",
                "set_caption_typewriter",
                "clear_caption_typewriter",
                "set_caption_colors",
                "set_caption_alignment",
                "set_caption_emphasis",
                "set_caption_size",
                "set_caption_margin",
                "set_caption_font",
                "add_caption",
                "remove_caption",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            marker_scope: "focused_timeline_lane".into(),
            max_message_bytes: MAX_MESSAGE_BYTES,
            max_batch: MAX_BATCH,
            max_page: MAX_PAGE,
            retry_records: MAX_LEDGER_RECORDS,
            retry_serialized_bytes: MAX_LEDGER_BYTES,
            project_open: true,
            file_access: false,
            granted_destinations: true,
            recording: cfg!(windows),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "edit", rename_all = "snake_case")]
pub enum EditResult {
    MoveTrainingItem {
        item: U64,
        anchor: U64,
        #[serde(rename = "placement")]
        side: TrainingSide,
    },
    UpsertTrainingQuestion {
        question: U64,
    },
    RemoveTrainingQuestion {
        question: U64,
    },
    UpsertTrainingHotspot {
        hotspot: U64,
    },
    RemoveTrainingHotspot {
        hotspot: U64,
    },
    SetAnnotationAudioSource {
        clip: U64,
    },
    SetAnnotationSpectrumBands {
        clip: U64,
    },
    SetAnnotationSketch {
        clip: U64,
    },
    ClearAnnotationSketch {
        clip: U64,
    },
    SetAnnotationTextOutline {
        clip: U64,
    },
    ClearAnnotationTextOutline {
        clip: U64,
    },
    AddAnnotation {
        clip: U64,
    },
    AddBackground {
        clip: U64,
    },
    SetAnnotationShadow {
        clip: U64,
    },
    ClearAnnotationShadow {
        clip: U64,
    },

    SetAnnotationRegion {
        clip: U64,
    },
    SetAnnotationSize {
        clip: U64,
    },
    SetAnnotationCornerRadius {
        clip: U64,
    },

    SetAnnotationLineEnds {
        clip: U64,
    },
    SetAnnotationTextStyle {
        clip: U64,
    },
    SetAnnotationFill {
        clip: U64,
    },
    SetAnnotationStroke {
        clip: U64,
    },
    ClearAnnotationStroke {
        clip: U64,
    },
    SetClipLutStrength {
        clip: U64,
    },
    ClearClipLut {
        clip: U64,
    },
    SetClipFreezeRegion {
        clip: U64,
    },
    ClearClipFreezeRegion {
        clip: U64,
    },
    UpdateAnnotationText {
        clip: U64,
    },
    SetClipMotionPoint {
        clip: U64,
        index: U64,
    },
    InsertClipMotionPoint {
        clip: U64,
        index: U64,
    },
    RemoveClipMotionPoint {
        clip: U64,
        index: U64,
    },
    SetClipMotionPath {
        clip: U64,
    },
    ClearClipMotionPath {
        clip: U64,
    },
    SetClipMotionPathEasing {
        clip: U64,
    },
    SetClipMotionBlur {
        clip: U64,
    },
    ClearClipMotionBlur {
        clip: U64,
    },
    SetClipMask {
        clip: U64,
    },
    ClearClipMask {
        clip: U64,
    },
    SetBackgroundKind {
        clip: U64,
    },
    SetWatermarkStyle {},
    SetCanvasBackground {},
    SetWatermarkEnabled {},
    SetWatermarkAnchor {},
    ClearWatermark {},
    SetBackgroundColors {
        clip: U64,
    },
    SetBackgroundMotion {
        clip: U64,
    },
    SetClipDeviceFrame {
        clip: U64,
    },
    ClearClipDeviceFrame {
        clip: U64,
    },
    SetClipShadow {
        clip: U64,
    },
    ClearClipShadow {
        clip: U64,
    },
    SetClipGlow {
        clip: U64,
    },
    ClearClipGlow {
        clip: U64,
    },
    SetClipChromaKey {
        clip: U64,
    },
    SetClipTrackMatte {
        clip: U64,
    },
    ClearClipMatte {
        clip: U64,
    },
    SetClipMatteMode {
        clip: U64,
    },
    SetArtworkPaint {
        clip: U64,
    },
    ResetArtworkPaint {
        clip: U64,
    },
    ClearClipChromaKey {
        clip: U64,
    },
    SetClipCorners {
        clip: U64,
    },
    ClearClipCorners {
        clip: U64,
    },
    SetClipBorder {
        clip: U64,
    },
    ClearClipBorder {
        clip: U64,
    },
    SetClipColorAdjust {
        clip: U64,
    },
    ClearClipColorAdjust {
        clip: U64,
    },
    SetClipTransition {
        clip: U64,
        edge: ClipTrimEdge,
    },
    ClearClipTransition {
        clip: U64,
        edge: ClipTrimEdge,
    },
    SetClipLeveling {
        clip: U64,
    },
    ClearClipLeveling {
        clip: U64,
    },
    SetClipNormalize {
        clip: U64,
    },
    ClearClipNormalize {
        clip: U64,
    },
    SetClipNoiseRemoval {
        clip: U64,
    },
    ClearClipNoiseRemoval {
        clip: U64,
    },
    SetClipCompressor {
        clip: U64,
    },
    ClearClipCompressor {
        clip: U64,
    },
    SetClipLimiter {
        clip: U64,
    },
    ClearClipLimiter {
        clip: U64,
    },
    InsertTrack {
        track: U64,
    },
    MoveTrack {
        track: U64,
    },
    AddTrack {
        track: U64,
    },
    RemoveTrack {
        track: U64,
    },
    MoveClips {
        clips: Vec<U64>,
    },
    DetachTimedLayout {
        screen: U64,
        camera: U64,
    },
    DetachAudio {
        clip: U64,
        audio: U64,
        track: U64,
    },
    DuplicateClips {
        created: Vec<U64>,
    },
    DuplicateClipsAt {
        created: Vec<U64>,
    },
    CopyRangeAt {
        created: Vec<U64>,
    },
    GroupClips {
        group: U64,
    },
    UngroupClip {
        created: Vec<U64>,
    },
    LinkClips {
        link: U64,
        clips: Vec<U64>,
    },
    UnlinkClips {
        clips: Vec<U64>,
    },
    SplitClip {
        clip: U64,
        created: Vec<U64>,
    },
    TrimClip {
        clip: U64,
        time: I64,
    },
    SpeedRange {
        start: I64,
        end: I64,
    },
    FreezeFrame {
        created: Vec<U64>,
    },
    HoldFrames {
        created: Vec<U64>,
    },
    SetStillLength {
        clip: U64,
        stills: Vec<U64>,
    },
    DeleteRange {
        removed: Vec<U64>,
        created: Vec<U64>,
    },
    RippleDeleteClips {
        removed: Vec<U64>,
    },
    DeleteClips {
        clips: Vec<U64>,
    },
    RenameClip {
        clip: U64,
    },
    SetClipSpeed {
        clip: U64,
        speed_clips: Vec<U64>,
        speed_ppm: U64,
    },
    AddClipBehavior {
        clip: U64,
        index: U64,
    },
    RemoveClipBehavior {
        clip: U64,
        index: U64,
    },
    SetClipBehaviorTiming {
        clip: U64,
        index: U64,
    },
    SetClipMotionPathDuration {
        clip: U64,
    },
    SetClipBehaviorEasing {
        clip: U64,
        index: U64,
    },
    SetClipBehaviorParameters {
        clip: U64,
        index: U64,
    },
    SetSvgGradientStopColor {
        clip: U64,
        shape_index: U64,
        stroke: bool,
        stop_index: U64,
    },
    ResetSvgGradientStopColor {
        clip: U64,
        shape_index: U64,
        stroke: bool,
        stop_index: U64,
    },
    UpsertClipPositionKey {
        clip: U64,
    },
    RemoveClipPositionKey {
        clip: U64,
    },
    SetClipPositionKeyEasing {
        clip: U64,
    },
    SetClipScaleKeyEasing {
        clip: U64,
    },
    UpsertClipScaleKey {
        clip: U64,
    },
    RemoveClipScaleKey {
        clip: U64,
    },
    UpsertClipRotationKey {
        clip: U64,
    },
    RemoveClipRotationKey {
        clip: U64,
    },
    SetClipRotationKeyEasing {
        clip: U64,
    },
    SetClipOpacityKeyEasing {
        clip: U64,
    },
    UpsertClipOpacityKey {
        clip: U64,
    },
    RemoveClipOpacityKey {
        clip: U64,
    },
    SetClipOpacity {
        clip: U64,
    },
    SetClipFades {
        clip: U64,
    },
    SetClipCrop {
        clip: U64,
    },
    UpsertClipCropKey {
        clip: U64,
    },
    RemoveClipCropKey {
        clip: U64,
    },
    SetClipCropKeyEasing {
        clip: U64,
    },
    UpsertClipGainKey {
        clip: U64,
    },
    RemoveClipGainKey {
        clip: U64,
    },
    SetClipGainKeyEasing {
        clip: U64,
    },
    SetClipCornerPin {
        clip: U64,
    },
    ClearClipCornerPin {
        clip: U64,
    },
    UpsertClipCornerKey {
        clip: U64,
    },
    RemoveClipCornerKey {
        clip: U64,
    },
    SetClipCornerKeyEasing {
        clip: U64,
    },
    SetClipGain {
        clip: U64,
    },
    SetClipKeepPitch {
        clip: U64,
    },
    SetClipColorEnabled {
        clip: U64,
        enabled: bool,
    },
    SetClipColorParameter {
        clip: U64,
        parameter: String,
    },
    SetClipPitch {
        clip: U64,
    },
    RemoveClipColorEffect {
        clip: U64,
    },
    SetClipPosition {
        clip: U64,
    },
    SetClipCursorMagnify {
        clip: U64,
    },
    ClearClipCursorMagnify {
        clip: U64,
    },
    SetClipCursorHidden {
        clip: U64,
    },
    SetClipCursorBuiltin {
        clip: U64,
    },
    ClearClipCursorReplacement {
        clip: U64,
    },
    SetClipCursorHotspot {
        clip: U64,
    },
    SetClipCursorScale {
        clip: U64,
    },
    SetClipCursorSmoothing {
        clip: U64,
    },
    SetClipCursorHighlight {
        clip: U64,
    },
    ClearClipCursorHighlight {
        clip: U64,
    },
    SetClipCursorSpotlight {
        clip: U64,
    },
    ClearClipCursorSpotlight {
        clip: U64,
    },
    SetClipCursorClickFeedback {
        clip: U64,
    },
    ClearClipCursorClickFeedback {
        clip: U64,
    },
    SetClipScale {
        clip: U64,
    },
    SetClipRotation {
        clip: U64,
    },
    RenameTrack {
        track: U64,
    },
    SetTrackMuted {
        track: U64,
    },
    SetTrackMagnetic {
        track: U64,
    },
    SetTrackHidden {
        track: U64,
    },
    SetTrackHeight {
        track: U64,
    },
    SetTrackGain {
        track: U64,
    },
    SetTrackDucking {
        track: U64,
    },
    ClearTrackDucking {
        track: U64,
    },
    SetTrackCameraExempt {
        track: U64,
    },
    SetProjectFormat {},
    SetTrainingPassPercent {
        percent: u8,
    },
    UpdateCaptionText {
        caption: U64,
    },
    UpdateCaptionTiming {
        caption: U64,
    },
    SetCaptionFade {
        caption: U64,
    },
    ClearCaptionFade {
        caption: U64,
    },
    SetCaptionTypewriter {
        caption: U64,
    },
    ClearCaptionTypewriter {
        caption: U64,
    },
    SetCaptionColors {
        caption: U64,
    },
    SetCaptionAlignment {
        caption: U64,
    },
    SetCaptionEmphasis {
        caption: U64,
    },
    SetCaptionSize {
        caption: U64,
    },
    SetCaptionMargin {
        caption: U64,
    },
    SetCaptionFont {
        caption: U64,
    },
    AddCaption {
        caption: U64,
    },
    RemoveCaption {
        caption: U64,
    },
    AddMarker {
        marker: U64,
    },
    UpdateMarker {
        marker: U64,
    },
    RemoveMarker {
        marker: U64,
    },
    AddClipMarker {
        clip: U64,
        marker: U64,
    },
    UpdateClipMarker {
        clip: U64,
        marker: U64,
    },
    RemoveClipMarker {
        clip: U64,
        marker: U64,
    },
}

#[path = "protocol/clip_markers.rs"]
mod clip_markers;
pub use clip_markers::ClipMarkerInfo;

#[path = "protocol/corner_keys_page.rs"]
mod corner_keys_page;
pub use corner_keys_page::{ClipCornerKeyInfo, ClipCornerKeysInspection};

#[path = "protocol/clip_keys.rs"]
mod clip_keys;
pub use clip_keys::{AnimationChannel, ClipKeyInfo, ClipKeyValue, ClipKeysInspection};

#[path = "protocol/behavior_pages.rs"]
mod behavior_pages;
pub use behavior_pages::ClipBehaviorsInspection;

#[path = "protocol/progress_keys.rs"]
mod progress_keys;
pub use progress_keys::{ClipProgressKeyInfo, ClipProgressKeysInspection, ClipProgressTarget};

#[path = "protocol/motion_points_page.rs"]
mod motion_points_page;
pub use motion_points_page::{ClipMotionPointInfo, ClipMotionPointsInspection};
#[path = "protocol/artwork_shapes.rs"]
mod artwork_shapes;
pub use artwork_shapes::{ArtworkPaintInfo, ArtworkShapeInfo, ArtworkShapesInspection};

#[path = "protocol/svg_gradient_colors.rs"]
mod svg_gradient_colors;
pub use svg_gradient_colors::{SvgGradientStopInfo, SvgGradientStopsInspection};

#[path = "protocol/cursor_magnify.rs"]
mod cursor_magnify;
pub use cursor_magnify::ClipCursorMagnify;
pub(super) use cursor_magnify::valid_cursor_magnify;

#[path = "protocol/cursor_controls.rs"]
mod cursor_controls;
pub use cursor_controls::ClipCursorControls;
#[path = "protocol/cursor_replacement.rs"]
mod cursor_replacement;
pub(super) use cursor_controls::{valid_cursor_scale, valid_cursor_smoothing};
pub use cursor_replacement::{ClipCursorReplacement, CursorBuiltinShape};

#[path = "protocol/cursor_hotspot.rs"]
mod cursor_hotspot;
pub(in crate::automation) use cursor_hotspot::valid_cursor_hotspot;
#[path = "protocol/position_keys.rs"]
mod position_keys;
pub(in crate::automation) use position_keys::valid_position_key_edit;
pub use position_keys::{ClipPositionKey, ClipPositionKeys, MAX_POSITION_KEYS};

#[path = "protocol/opacity_keys.rs"]
mod opacity_keys;
pub use opacity_keys::{ClipOpacityKey, ClipOpacityKeys, MAX_OPACITY_KEYS};
#[path = "protocol/scale_keys.rs"]
mod scale_keys;
pub(in crate::automation) use scale_keys::valid_scale_key_ppm;
pub use scale_keys::{ClipScaleKey, ClipScaleKeys, MAX_SCALE_KEYS};
#[path = "protocol/rotation_keys.rs"]
mod rotation_keys;
pub(in crate::automation) use rotation_keys::valid_rotation_key_value;
pub use rotation_keys::{ClipRotationKey, ClipRotationKeys, MAX_ROTATION_KEYS};

#[path = "protocol/crop_keys.rs"]
mod crop_keys;
pub(in crate::automation) use crop_keys::valid_crop_key_edit;
pub use crop_keys::{ClipCropKey, ClipCropKeys, MAX_CROP_KEYS};

#[path = "protocol/cursor_decorations.rs"]
mod cursor_decorations;
pub use cursor_decorations::{ClipCursorDecorations, ClipCursorHighlight, ClipCursorSpotlight};
pub(in crate::automation) use cursor_decorations::{
    valid_cursor_highlight, valid_cursor_spotlight,
};
#[path = "protocol/cursor_click_feedback.rs"]
mod cursor_click_feedback;
pub(in crate::automation) use cursor_click_feedback::valid_cursor_click_radius;
pub use cursor_click_feedback::{ClipCursorClickFeedback, ClipCursorClickStyle};

/// Strict wire strings for the existing model preset kinds only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipBehaviorKind {
    Fade,
    Pop,
    Slide,
    Typewriter,
    Pulse,
    Shake,
}
impl<'de> Deserialize<'de> for ClipBehaviorKind {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.as_str() {
            "fade" => Ok(Self::Fade),
            "pop" => Ok(Self::Pop),
            "slide" => Ok(Self::Slide),
            "typewriter" => Ok(Self::Typewriter),
            "pulse" => Ok(Self::Pulse),
            "shake" => Ok(Self::Shake),
            value => Err(de::Error::unknown_variant(
                value,
                &["fade", "pop", "slide", "typewriter", "pulse", "shake"],
            )),
        }
    }
}
impl ClipBehaviorKind {
    pub(in crate::automation) fn to_model(self) -> ct_model::behavior::BehaviorKind {
        use ct_model::behavior::BehaviorKind as Model;
        match self {
            Self::Fade => Model::Fade,
            Self::Pop => Model::Pop,
            Self::Slide => Model::Slide,
            Self::Typewriter => Model::Typewriter,
            Self::Pulse => Model::Pulse,
            Self::Shake => Model::Shake,
        }
    }
}
impl From<ct_model::behavior::BehaviorKind> for ClipBehaviorKind {
    fn from(value: ct_model::behavior::BehaviorKind) -> Self {
        use ct_model::behavior::BehaviorKind as Model;
        match value {
            Model::Fade => Self::Fade,
            Model::Pop => Self::Pop,
            Model::Slide => Self::Slide,
            Model::Typewriter => Self::Typewriter,
            Model::Pulse => Self::Pulse,
            Model::Shake => Self::Shake,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipBehaviorPhase {
    Entry,
    During,
    Exit,
}
impl<'de> Deserialize<'de> for ClipBehaviorPhase {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.as_str() {
            "entry" => Ok(Self::Entry),
            "during" => Ok(Self::During),
            "exit" => Ok(Self::Exit),
            value => Err(de::Error::unknown_variant(
                value,
                &["entry", "during", "exit"],
            )),
        }
    }
}
impl ClipBehaviorPhase {
    pub(in crate::automation) fn to_model(self) -> ct_model::behavior::BehaviorPhase {
        use ct_model::behavior::BehaviorPhase as Model;
        match self {
            Self::Entry => Model::Entry,
            Self::During => Model::During,
            Self::Exit => Model::Exit,
        }
    }
}
impl From<ct_model::behavior::BehaviorPhase> for ClipBehaviorPhase {
    fn from(value: ct_model::behavior::BehaviorPhase) -> Self {
        use ct_model::behavior::BehaviorPhase as Model;
        match value {
            Model::Entry => Self::Entry,
            Model::During => Self::During,
            Model::Exit => Self::Exit,
        }
    }
}
fn required_behavior_nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(d)
}
/// Compact raw progress observation; first/last refer to stored order, not extrema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipBehaviorProgress {
    #[serde(deserialize_with = "required_behavior_nullable")]
    pub value: Option<ClipPoseValue>,
    pub key_count: U64,
    #[serde(deserialize_with = "required_behavior_nullable")]
    pub first_key: Option<I64>,
    #[serde(deserialize_with = "required_behavior_nullable")]
    pub last_key: Option<I64>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipBehaviorInfo {
    pub index: U64,
    pub kind: ClipBehaviorKind,
    pub phase: ClipBehaviorPhase,
    #[serde(deserialize_with = "required_behavior_nullable")]
    pub amount: Option<ClipPoseValue>,
    #[serde(deserialize_with = "required_behavior_nullable")]
    pub cycles: Option<ClipPoseValue>,
    pub progress: ClipBehaviorProgress,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipBehaviors {
    pub behavior_count: U64,
    pub behaviors: Vec<ClipBehaviorInfo>,
    pub behaviors_truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipInfo {
    pub id: U64,
    pub track: U64,
    pub track_index: U64,
    pub locked: bool,
    pub name: Option<String>,
    pub name_truncated: bool,
    pub start: I64,
    pub duration: I64,
    /// Missing in an older response is unavailable, never inferred not_media.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_binding: Option<ClipMediaBinding>,
    /// Missing in an older response is unavailable, never assumed zero/normal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_clock: Option<ClipSourceClock>,
    /// Raw saved clip volume, not measured/effective gain or source permission.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_gain: Option<ClipAudioGain>,
    /// Raw bounded stored volume keys; older outer omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_gain_keys: Option<ClipGainKeys>,
    /// Stored constant/custom/invalid opacity; old omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<ClipOpacity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity_keys: Option<ClipOpacityKeys>,
    /// Raw saved position keys; older omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_keys: Option<ClipPositionKeys>,
    /// Raw bounded saved scale keys; older omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_keys: Option<ClipScaleKeys>,
    /// Raw saved rotation keys; older omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_keys: Option<ClipRotationKeys>,
    /// Raw saved pose channels, not sampled/render/world coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<ClipPose>,
    /// Bounded raw behavior rows, without progress validation or sampling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behaviors: Option<ClipBehaviors>,
    /// Raw saved cursor controls only; older omission is unavailable, not default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_controls: Option<ClipCursorControls>,
    /// Raw saved replacement only; older omission is unknown, never Original.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_replacement: Option<ClipCursorReplacement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_decorations: Option<ClipCursorDecorations>,
    /// Raw saved optional magnifier; older omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_magnify: Option<ClipCursorMagnify>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_click_feedback: Option<ClipCursorClickFeedback>,
    /// Raw saved audio fade ticks; an older omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_fades: Option<ClipAudioFades>,
    /// Raw saved left/top/right/bottom crop; an older omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<ClipCrop>,
    /// Raw saved four-edge keys, without curve validity or sampling inference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop_keys: Option<ClipCropKeys>,
    /// Raw containing-clip pin metadata; an older missing field is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_pin: Option<ClipCornerPin>,
    /// Raw saved Keep Pitch flag, not source/DSP validity or edit permission.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_pitch: Option<bool>,
    /// Raw saved semitones; an older missing summary is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_pitch: Option<ClipAudioPitch>,
    /// Raw saved limiter only; an older missing summary is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_limiter: Option<ClipAudioLimiter>,
    /// Raw saved compressor configuration; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_compressor: Option<ClipAudioCompressor>,
    /// Raw saved noise-removal slot only; an older omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_noise_removal: Option<ClipNoiseRemoval>,
    /// Both saved target slots independently; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_levels: Option<ClipAudioLevels>,
    /// Both exact saved edge transitions; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transitions: Option<ClipTransitions>,
    /// Raw containing-clip recipe summary; no effective-layout or validity claim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed_layout: Option<ClipLayoutInfo>,
    /// Raw direct Group metadata only; an older omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<ClipGroupInfo>,
    /// An older missing summary is unavailable, not an absent saved sync group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_identity: Option<ClipSyncIdentity>,
    /// Bounded saved declarations/values only; older omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_effect: Option<ClipColorEffectInfo>,
    /// Raw built-in adjustment only; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_adjust: Option<ClipColorAdjust>,
    /// Raw saved chroma key only; an older missing summary is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chroma_key: Option<ClipChromaKey>,
    /// Both saved style slots independently; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture_frame: Option<ClipPictureFrame>,
    /// Both raw saved slots independently; older omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_glow: Option<ClipShadowGlow>,
    /// Raw saved generic drawn frame only; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_frame: Option<ClipDeviceFrame>,
    /// Raw three saved straight RGBA colors; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_palette: Option<ClipBackgroundPalette>,
    /// Raw saved procedural motion only; older omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_motion: Option<ClipBackgroundMotion>,
    /// Raw complete saved mask only; older omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<ClipMask>,
    /// Raw containing-clip matte; older omission is unavailable, never inferred absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matte: Option<ClipMatteInfo>,
    /// Raw saved transform exposure only; older omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_blur: Option<ClipMotionBlur>,
    /// Raw bounded saved path; older outer omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_path: Option<ClipMotionPathInfo>,
    /// Raw saved LUT strength only, without its path or name; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lut: Option<ClipLut>,
    /// Raw saved freeze region only; older missing is unavailable, not an empty slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freeze_region: Option<ClipFreezeRegion>,
    /// Bounded saved annotation text only; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation_text: Option<ClipAnnotationText>,
    /// Saved annotation text appearance only; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation_style: Option<AnnotationTextStyle>,
    /// Raw saved annotation fill and stroke; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation_paint: Option<AnnotationPaint>,
    /// Raw saved annotation dimensions and corner radius; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation_geometry: Option<AnnotationGeometry>,
    /// Raw saved Line ends, including freehand Lines; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation_line_ends: Option<AnnotationLineEnds>,

    /// Raw saved annotation shadow, with nullable individual legacy scalars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation_shadow: Option<AnnotationShadow>,
    /// Raw saved annotation region controls, with nullable legacy scalars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation_region: Option<AnnotationRegion>,
    /// Bounded saved sketch structure; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation_sketch: Option<AnnotationSketch>,
    /// Saved Shape text outline only; older missing is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation_text_outline: Option<AnnotationTextOutline>,
    /// Raw saved visualizer source and bands, without resolving local tracks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation_audio: Option<RawAnnotationAudio>,
}

#[path = "protocol/annotation_audio.rs"]
mod annotation_audio;
pub use annotation_audio::{AnnotationAudioSource, RawAnnotationAudio};

#[path = "protocol/annotation_sketch.rs"]
mod annotation_sketch;
pub use annotation_sketch::{AnnotationSketch, AnnotationSketchCurve};

#[path = "protocol/annotation_text_outline.rs"]
mod annotation_text_outline;
pub use annotation_text_outline::{AnnotationTextOutline, RawAnnotationTextOutline};

#[path = "protocol/annotation_shadow.rs"]
mod annotation_shadow;
pub use annotation_shadow::{AnnotationShadow, AnnotationShadowValue};

#[path = "protocol/annotation_region.rs"]
mod annotation_region;
pub use annotation_region::{AnnotationRegion, AnnotationRegionAmount, AnnotationRegionKind};

#[path = "protocol/annotation_geometry.rs"]
mod annotation_geometry;
pub use annotation_geometry::AnnotationGeometry;

#[path = "protocol/annotation_create.rs"]
mod annotation_create;
pub use annotation_create::{
    AnnotationCreateKind, AnnotationCreateShape, AnnotationCreateVisualizer,
};

#[path = "protocol/background_create.rs"]
mod background_create;
pub use background_create::BackgroundCreateKind;
pub(in crate::automation) use background_create::valid_background_create_interval;

#[path = "protocol/annotation_line_ends.rs"]
mod annotation_line_ends;
pub use annotation_line_ends::{AnnotationLineEnd, AnnotationLineEnds};

#[path = "protocol/annotation_style.rs"]
mod annotation_style;
pub use annotation_style::{AnnotationTextStyle, AnnotationVAlign};

#[path = "protocol/annotation_paint.rs"]
mod annotation_paint;
pub use annotation_paint::{AnnotationPaint, AnnotationStroke};

#[path = "protocol/clip_lut.rs"]
mod clip_lut;
pub use clip_lut::ClipLut;

#[path = "protocol/clip_freeze_region.rs"]
mod clip_freeze_region;
pub use clip_freeze_region::ClipFreezeRegion;

#[path = "protocol/annotation_text.rs"]
mod annotation_text;
pub use annotation_text::ClipAnnotationText;

pub const MAX_MOTION_PATH_POINTS: usize = 64;
pub const MAX_MOTION_PATH_KEYS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotionPathPoint {
    pub x_millipixels: I64,
    pub y_millipixels: I64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipMotionPathInfo {
    None {},
    Saved {
        point_count: U64,
        points: Vec<[Option<ClipPoseValue>; 2]>,
        points_truncated: bool,
        progress: ClipMotionPathProgress,
    },
}
fn required_motion_path_value<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Option<ClipPoseValue>, D::Error> {
    Option::<ClipPoseValue>::deserialize(d)
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipMotionPathProgress {
    #[serde(deserialize_with = "required_motion_path_value")]
    pub value: Option<ClipPoseValue>,
    pub key_count: U64,
    pub keys: Vec<ClipMotionPathKey>,
    pub keys_truncated: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipMotionPathKey {
    pub time: I64,
    #[serde(deserialize_with = "required_motion_path_value")]
    pub value: Option<ClipPoseValue>,
    pub easing: TransitionEasing,
}
pub(in crate::automation) fn valid_motion_path_points(points: &[MotionPathPoint]) -> bool {
    (2..=MAX_MOTION_PATH_POINTS).contains(&points.len())
        && points.iter().all(|point| {
            [point.x_millipixels.0, point.y_millipixels.0]
                .into_iter()
                .all(|value| {
                    (-MAX_CLIP_POSITION_MILLIPIXELS..=MAX_CLIP_POSITION_MILLIPIXELS)
                        .contains(&value)
                })
        })
}

#[path = "protocol/clip_motion_blur.rs"]
mod clip_motion_blur;
pub use clip_motion_blur::ClipMotionBlur;

#[path = "protocol/clip_mask.rs"]
mod clip_mask;
pub use clip_mask::{ClipMask, ClipMaskShape};

#[path = "protocol/clip_matte.rs"]
mod clip_matte;
pub use clip_matte::ClipMatteInfo;

#[path = "protocol/background_motion.rs"]
mod background_motion;
pub use background_motion::ClipBackgroundMotion;
pub(super) use background_motion::valid_background_motion;

#[path = "protocol/clip_device_frame.rs"]
mod clip_device_frame;
pub use clip_device_frame::{ClipDeviceFrame, ClipDeviceKind};

#[path = "protocol/background_palette.rs"]
mod background_palette;
pub use background_palette::ClipBackgroundPalette;

#[path = "protocol/clip_shadow_glow.rs"]
mod clip_shadow_glow;
pub use clip_shadow_glow::{ClipGlow, ClipShadow, ClipShadowGlow};

#[path = "protocol/clip_chroma_key.rs"]
mod clip_chroma_key;
pub use clip_chroma_key::ClipChromaKey;
#[path = "protocol/clip_picture_frame.rs"]
mod clip_picture_frame;
pub use clip_picture_frame::{ClipBorder, ClipCorners, ClipPictureFrame};

#[path = "protocol/clip_color_adjust.rs"]
mod clip_color_adjust;
pub use clip_color_adjust::ClipColorAdjust;

#[path = "protocol/clip_color_params.rs"]
mod clip_color_params;
pub use clip_color_params::{
    ClipColorEffectInfo, ClipColorParameterInfo, ClipEffectRange, ClipEffectText, ClipEffectValue,
};

#[path = "protocol/gain_keys.rs"]
mod gain_keys;
pub use gain_keys::{ClipGainKey, ClipGainKeys, MAX_GAIN_KEYS};

#[path = "protocol/clip_gain.rs"]
mod clip_gain;
pub use clip_gain::ClipAudioGain;

#[path = "protocol/clip_fades.rs"]
mod clip_fades;
pub use clip_fades::ClipAudioFades;

#[path = "protocol/clip_crop.rs"]
mod clip_crop;
pub use clip_crop::ClipCrop;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipCornerPoint {
    pub x_ppm: I64,
    pub y_ppm: I64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipCornerPin {
    None {},
    Constant {
        corners: [ClipCornerPinCorner; 4],
    },
    /// Any corner has authored keys; no key contents or curve validity are inferred.
    Custom {
        corners: [ClipCornerPinCorner; 4],
    },
}

fn required_corner_pin_time<'de, D: Deserializer<'de>>(d: D) -> Result<Option<I64>, D::Error> {
    Option::<I64>::deserialize(d)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipCornerPinCorner {
    /// Exact saved unit-square base x/y, independently null for a nonfinite value.
    pub base_value: [Option<ClipPoseValue>; 2],
    pub key_count: U64,
    #[serde(deserialize_with = "required_corner_pin_time")]
    pub first_key_time: Option<I64>,
    #[serde(deserialize_with = "required_corner_pin_time")]
    pub last_key_time: Option<I64>,
}

pub(super) fn valid_clip_corner_pin(corners: &[ClipCornerPoint; 4]) -> bool {
    corners.iter().all(|point| {
        [point.x_ppm.0, point.y_ppm.0]
            .into_iter()
            .all(|value| (MIN_CLIP_CORNER_PIN_PPM..=MAX_CLIP_CORNER_PIN_PPM).contains(&value))
    })
}

/// New corner-key input domain only; existing static-pin/other fields stay exact.
pub(in crate::automation) fn valid_corner_key_edit(edit: &Edit) -> bool {
    match edit {
        Edit::UpsertClipCornerKey {
            clip,
            corner_index,
            time,
            x_ppm,
            y_ppm,
        } => {
            clip.0 > 0
                && corner_index.0 <= 3
                && time.0 >= 0
                && [x_ppm.0, y_ppm.0].into_iter().all(|value| {
                    (MIN_CLIP_CORNER_PIN_PPM..=MAX_CLIP_CORNER_PIN_PPM).contains(&value)
                })
        }
        Edit::RemoveClipCornerKey {
            clip,
            corner_index,
            time,
        }
        | Edit::SetClipCornerKeyEasing {
            clip,
            corner_index,
            time,
            ..
        } => clip.0 > 0 && corner_index.0 <= 3 && time.0 >= 0,
        _ => true,
    }
}

#[path = "protocol/clip_pitch.rs"]
mod clip_pitch;
pub use clip_pitch::ClipAudioPitch;

#[path = "protocol/clip_limiter.rs"]
mod clip_limiter;
pub use clip_limiter::ClipAudioLimiter;

#[path = "protocol/clip_compressor.rs"]
mod clip_compressor;
pub use clip_compressor::ClipAudioCompressor;

#[path = "protocol/clip_noise_removal.rs"]
mod clip_noise_removal;
pub use clip_noise_removal::ClipNoiseRemoval;

#[path = "protocol/clip_levels.rs"]
mod clip_levels;
pub use clip_levels::{ClipAudioLevels, SavedAudioLevel};

#[path = "protocol/clip_transitions.rs"]
mod clip_transitions;
pub use clip_transitions::{
    ClipTransition, ClipTransitionKind, ClipTransitions, TransitionDirection, TransitionEasing,
};

#[path = "protocol/clip_layout.rs"]
mod clip_layout;
pub use clip_layout::{ClipLayoutInfo, LayoutRole};

#[path = "protocol/clip_group.rs"]
mod clip_group;
pub use clip_group::ClipGroupInfo;

#[path = "protocol/clip_pose.rs"]
mod clip_pose;
pub use clip_pose::{ClipPose, ClipPosePosition, ClipPoseScalar, ClipPoseValue};

/// The containing clip's saved field, never an inferred edit-partner closure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipSyncIdentity {
    pub sync_group: ClipSyncGroupId,
    /// Older missing is unavailable; present null is an absent saved edit link.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "clip_links::present_edit_link"
    )]
    pub edit_link: Option<ClipSyncGroupId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_sync_disabled: Option<bool>,
}

/// Required nullable saved ID. Explicit null differs from a stored zero ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ClipSyncGroupId {
    None,
    Id(U64),
}

#[path = "protocol/clip_links.rs"]
mod clip_links;

#[path = "protocol/clip_opacity.rs"]
mod clip_opacity;
pub use clip_opacity::{ClipOpacity, ClipOpacityValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipSourceClock {
    pub source_in: I64,
    pub source_len: ClipSourceLength,
    pub speed_ppm: U64,
}

/// Required nullable saved source length. Unknown null differs from Some(0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ClipSourceLength {
    None,
    Ticks(I64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipMediaBinding {
    NotMedia {},
    Media {
        media: U64,
        video_stream: ClipStreamIndex,
        audio_stream: ClipStreamIndex,
    },
}

/// Required nullable saved global file index. Missing is not explicit null.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ClipStreamIndex {
    None,
    Index(U64),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkerInfo {
    pub id: U64,
    pub time: I64,
    pub label: String,
    pub label_truncated: bool,
}

#[path = "protocol/view.rs"]
mod view;
pub use view::{InspectionRange, InspectionView};

#[path = "protocol/set_range.rs"]
mod set_range;

#[path = "protocol/selection.rs"]
mod selection;
pub use selection::{SelectionCaption, SelectionInfo};

#[path = "protocol/select_caption.rs"]
mod select_caption;

#[path = "protocol/watermark_read.rs"]
mod watermark_read;
pub use watermark_read::WatermarkInfo;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inspection {
    pub document: DocumentRef,
    pub name: String,
    pub dirty: bool,
    pub canvas: [u32; 2],
    /// Exact saved ROOT canvas color; older omission is unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canvas_background: Option<[u8; 4]>,
    /// Raw saved ROOT watermark; older omission is unavailable, never inferred absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watermark: Option<WatermarkInfo>,
    /// Exact current editor grid rate; old omission is unavailable, never guessed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_rate: Option<FrameRateInfo>,
    /// Raw focused UI state; older omission is unavailable, never zero/no range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<InspectionView>,
    /// Missing in older replies is unavailable, never inferred zero or root end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline_end: Option<TimelineEndInfo>,
    pub clip_count: U64,
    pub marker_count: U64,
    pub clips: Vec<ClipInfo>,
    pub markers: Vec<MarkerInfo>,
    pub next_clip_offset: Option<U64>,
    pub next_marker_offset: Option<U64>,
    pub selected_clips: Vec<U64>,
    pub selection_truncated: bool,
    /// Missing old metadata is unavailable; IDs remain in selected_clips above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<SelectionInfo>,
    pub scope_locked: bool,
    pub busy: bool,
    pub can_undo: bool,
    pub can_redo: bool,
}

/// Raw current editor rate, not a rounded FPS or a validation/normalization claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameRateInfo {
    pub num: U64,
    pub den: U64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum TimelineEndInfo {
    Known { time: I64 },
    Invalid {},
}

#[path = "protocol/track_gain.rs"]
mod track_gain;
pub use track_gain::{TrackGain, TrackLinearGain};

#[path = "protocol/track_ducking.rs"]
mod track_ducking;
pub use track_ducking::TrackDuckingInfo;

#[path = "protocol/media_catalogue.rs"]
mod media_catalogue;
pub use media_catalogue::{
    MediaAudioSummary, MediaCatalogueItem, MediaCatalogueKind, MediaInspection, MediaNullable,
    MediaVideoSummary,
};

#[path = "protocol/media_streams.rs"]
mod media_streams;
pub use media_streams::{MediaStreamInfo, MediaStreamsInspection};

#[path = "protocol/track_height.rs"]
mod track_height;
pub use track_height::TrackHeight;
pub(in crate::automation) use track_height::valid_track_height;

/// Stored focused-track metadata only; IDs are not row indices or validity claims.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackInfo {
    pub id: U64,
    pub track_index: U64,
    pub name: Option<String>,
    pub name_truncated: bool,
    pub locked: bool,
    pub hidden: bool,
    pub muted: bool,
    pub clip_count: U64,
    /// Older missing gain is unavailable, never inferred unity or zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain: Option<TrackGain>,
    /// Exact saved flag; older missing values are unavailable, never guessed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_exempt: Option<bool>,
    /// Raw saved metadata; older omission is unavailable, not absent ducking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ducking: Option<TrackDuckingInfo>,
    /// Missing older metadata is unavailable; present null is the saved default.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "track_height::present_height"
    )]
    pub height: Option<TrackHeight>,
    /// Older missing metadata is unavailable, not an inferred false flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub magnetic: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TracksInspection {
    pub document: DocumentRef,
    pub track_count: U64,
    pub tracks: Vec<TrackInfo>,
    pub next_offset: Option<U64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptionInfo {
    pub id: U64,
    pub start: I64,
    pub end: I64,
    pub text: String,
    pub text_truncated: bool,
    pub has_fade: bool,
    pub has_typewriter: bool,
    /// Missing in an older response means unavailable, never inferred absence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade: Option<CaptionFadeInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typewriter: Option<CaptionTypewriterInfo>,
    /// Missing in an older response is unavailable, not the model's default style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<CaptionColorsInfo>,
    /// Missing in an older reply is unavailable, never inferred center.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alignment: Option<CaptionAlignment>,
    /// Saved font flags only; older missing observations are unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emphasis: Option<CaptionEmphasis>,
    /// Missing older summaries are unavailable; inner nulls mean nonfinite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typography: Option<CaptionTypography>,
    /// A bounded saved name only; older missing is unavailable, not a default font.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<CaptionFontInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptionFontInfo {
    pub name: String,
    pub name_truncated: bool,
}

#[path = "protocol/caption_typography.rs"]
mod caption_typography;
pub use caption_typography::CaptionTypography;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptionEmphasis {
    pub bold: bool,
    pub italic: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptionColorsInfo {
    pub foreground: [u8; 4],
    pub background: CaptionBackground,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum CaptionFadeInfo {
    None,
    Canonical { entry: I64, exit: I64 },
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum CaptionTypewriterInfo {
    None,
    Canonical { duration: I64 },
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptionInspection {
    pub document: DocumentRef,
    pub count: U64,
    pub scope_locked: bool,
    pub captions: Vec<CaptionInfo>,
    pub next_offset: Option<U64>,
}

#[path = "protocol/training.rs"]
mod training;
pub use training::{
    TrainingFloat, TrainingHotspotInfo, TrainingInspection, TrainingQuestionInfo, TrainingRect,
    TrainingText,
};

#[path = "protocol/training_questions.rs"]
mod training_questions;
pub use training_questions::TrainingQuestionInput;
pub(in crate::automation) use training_questions::valid_training_question_input;
#[path = "protocol/training_hotspots.rs"]
mod training_hotspots;
pub use training_hotspots::TrainingHotspotInput;
pub(in crate::automation) use training_hotspots::valid_training_hotspot_input;

#[path = "protocol/training_order.rs"]
mod training_order;
pub use training_order::TrainingSide;

impl Request {
    pub fn validate(&self) -> Result<(), Failure> {
        if self.version != API_VERSION {
            return Err(Failure::new(
                Code::UnsupportedVersion,
                "unsupported API version",
            ));
        }
        if let Some(document) = &self.document
            && (document.token.len() > 128
                || document.focus.len() > ct_model::timeline::MAX_GROUP_DEPTH)
        {
            return Err(Failure::new(
                Code::InvalidRequest,
                "invalid document reference",
            ));
        }
        match &self.command {
            Command::InspectTraining { limit, .. } if *limit == 0 || *limit > MAX_TRAINING_PAGE => {
                Err(Failure::new(
                    Code::InvalidRequest,
                    "training inspection page limit must be 1..16",
                ))
            }
            Command::Inspect { limit, .. }
            | Command::InspectCaptions { limit, .. }
            | Command::InspectTracks { limit, .. }
            | Command::InspectClipMarkers { limit, .. }
            | Command::InspectClipKeys { limit, .. }
            | Command::InspectClipCornerKeys { limit, .. }
            | Command::InspectClipBehaviors { limit, .. }
            | Command::InspectClipProgressKeys { limit, .. }
            | Command::InspectClipMotionPoints { limit, .. }
            | Command::InspectArtworkShapes { limit, .. }
            | Command::InspectSvgGradientStops { limit, .. }
            | Command::InspectMedia { limit, .. }
            | Command::InspectMediaStreams { limit, .. }
                if *limit == 0 || *limit > MAX_PAGE =>
            {
                Err(Failure::new(
                    Code::InvalidRequest,
                    "inspection page limit must be 1..64",
                ))
            }
            Command::InspectClipMarkers { clip: U64(0), .. } => Err(Failure::new(
                Code::InvalidRequest,
                "clip marker inspection requires a positive saved clip ID",
            )),
            Command::InspectClipCornerKeys {
                clip, corner_index, ..
            } if clip.0 == 0 || corner_index.0 > 3 => Err(Failure::new(
                Code::InvalidRequest,
                "corner key inspection requires a positive saved clip and corner_index0..3",
            )),
            Command::InspectClipKeys { clip: U64(0), .. } => Err(Failure::new(
                Code::InvalidRequest,
                "key inspection requires a positive saved clip ID",
            )),
            Command::InspectClipBehaviors { clip: U64(0), .. } => Err(Failure::new(
                Code::InvalidRequest,
                "behavior inspection requires a positive saved clip ID",
            )),
            Command::InspectClipProgressKeys { clip: U64(0), .. } => Err(Failure::new(
                Code::InvalidRequest,
                "progress keys require a positive saved clip ID",
            )),
            Command::WatermarkFromMedia { media: U64(0) } => Err(Failure::new(
                Code::InvalidRequest,
                "watermark requires a positive approved MediaId",
            )),
            Command::MatteFromMedia { clip, media, .. } if clip.0 == 0 || media.0 == 0 => {
                Err(Failure::new(
                    Code::InvalidRequest,
                    "media matte requires positive saved clip and approved MediaId",
                ))
            }
            Command::InspectClipMotionPoints { clip: U64(0), .. } => Err(Failure::new(
                Code::InvalidRequest,
                "motion point inspection requires a positive saved clip ID",
            )),
            Command::InspectArtworkShapes { clip: U64(0), .. } => Err(Failure::new(
                Code::InvalidRequest,
                "artwork shapes require a positive saved clip ID",
            )),
            Command::InspectSvgGradientStops { clip: U64(0), .. } => Err(Failure::new(
                Code::InvalidRequest,
                "SVG gradient stop inspection requires a positive saved clip ID",
            )),
            Command::ReviewColorEffectFromGrant { clip, grant } if clip.0 == 0 || grant.0 == 0 => {
                Err(Failure::new(
                    Code::InvalidRequest,
                    "color package review requires positive clip and grant IDs",
                ))
            }
            Command::LutFromGrant { clip, grant } if clip.0 == 0 || grant.0 == 0 => {
                Err(Failure::new(
                    Code::InvalidRequest,
                    "LUT attachment requires positive clip/grant IDs",
                ))
            }
            Command::CursorImageFromMedia { clip, media } if clip.0 == 0 || media.0 == 0 => {
                Err(Failure::new(
                    Code::InvalidRequest,
                    "cursor image requires positive saved clip/media IDs",
                ))
            }
            Command::Seek { time } if time.0 < 0 => Err(Failure::new(
                Code::InvalidRequest,
                "seek time must be nonnegative exact focused-composition ticks",
            )),
            Command::SetRange { start, end } if start.0 < 0 || end.0 <= start.0 => {
                Err(Failure::new(
                    Code::InvalidRequest,
                    "view range must have nonnegative start and strictly greater end ticks",
                ))
            }
            Command::SelectCaption {
                caption: SelectionCaption::Id(U64(0)),
            } => Err(Failure::new(
                Code::InvalidRequest,
                "selected caption ID must be positive or explicit null",
            )),
            Command::SelectClips { clips }
                if clips.len() > MAX_EDIT_CLIPS
                    || clips
                        .iter()
                        .enumerate()
                        .any(|(index, id)| clips[..index].contains(id)) =>
            {
                Err(Failure::new(
                    Code::InvalidRequest,
                    "clip selection must contain at most 64 unique IDs",
                ))
            }
            Command::PlaceMedia { at, .. } | Command::PlaceMediaWithAudio { at, .. }
                if at.0 < 0 =>
            {
                Err(Failure::new(
                    Code::InvalidEdit,
                    "media placement start must be nonnegative root ticks",
                ))
            }
            Command::PlaceMediaInFocus { at, .. } if at.0 < 0 => Err(Failure::new(
                Code::InvalidEdit,
                "media placement start must be nonnegative current-composition ticks",
            )),
            Command::EditBatch { operations } => {
                if operations.is_empty() || operations.len() > MAX_BATCH {
                    return Err(Failure::new(
                        Code::InvalidRequest,
                        "edit batch must contain 1..64 operations",
                    ));
                }
                for edit in operations {
                    if matches!(
                        edit,
                        Edit::SetClipCursorBuiltin { clip: U64(0), .. }
                            | Edit::ClearClipCursorReplacement { clip: U64(0) }
                            | Edit::SetClipCursorHotspot { clip: U64(0), .. }
                    ) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "cursor replacement requires a positive saved clip ID",
                        ));
                    }
                    if let Edit::SetClipCursorHotspot {
                        cursor_hotspot_x_ppm,
                        cursor_hotspot_y_ppm,
                        ..
                    } = edit
                        && !valid_cursor_hotspot(cursor_hotspot_x_ppm.0, cursor_hotspot_y_ppm.0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "cursor hotspot requires both PPM axes0..1000000",
                        ));
                    }
                    if !svg_gradient_colors::valid_edit(edit) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "SVG gradient colors require positive clip and opaque Set RGBA",
                        ));
                    }
                    if matches!(edit,Edit::SetClipTrackMatte{clip,matte_track,..} if clip.0==0 || matte_track.0==0)
                        || matches!(edit, Edit::ClearClipMatte { clip: U64(0) })
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "matte edits require positive saved clip and source track IDs",
                        ));
                    }
                    if matches!(edit, Edit::SetClipMatteMode { clip: U64(0), .. }) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "matte mode requires a positive saved clip ID",
                        ));
                    }
                    if matches!(
                        edit,
                        Edit::SetArtworkPaint { clip: U64(0), .. }
                            | Edit::ResetArtworkPaint { clip: U64(0), .. }
                    ) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "artwork paint requires a positive saved clip ID",
                        ));
                    }
                    if let Edit::SetProjectFormat {
                        canvas,
                        frame_rate_num,
                        frame_rate_den,
                    } = edit
                        && project_format_draft(*canvas, *frame_rate_num, *frame_rate_den)
                            .validate()
                            .is_err()
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "project format is outside the existing draft bounds",
                        ));
                    }
                    if matches!(edit, Edit::SetClipMotionPathEasing { clip: U64(0), .. }) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "path easing requires a positive saved clip ID",
                        ));
                    }
                    if let Edit::SetWatermarkStyle {
                        size_ppm,
                        opacity_ppm,
                        margin_millipixels,
                    } = edit
                        && !valid_watermark_style(size_ppm.0, opacity_ppm.0, margin_millipixels.0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "watermark style is outside Properties bounds",
                        ));
                    }
                    if !valid_corner_key_edit(edit) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "corner keys require positive clip, corner_index0..3, nonnegative local ticks and coordinates -2000000..3000000 PPM",
                        ));
                    }
                    if matches!(
                        edit,
                        Edit::AddClipBehavior { clip: U64(0), .. }
                            | Edit::RemoveClipBehavior { clip: U64(0), .. }
                            | Edit::SetClipBehaviorParameters { clip: U64(0), .. }
                            | Edit::SetClipBehaviorEasing { clip: U64(0), .. }
                    ) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "behavior presets require a positive saved clip ID",
                        ));
                    }
                    if let Edit::SetClipBehaviorParameters {
                        behavior_amount_ppm,
                        behavior_cycles_ppm,
                        ..
                    } = edit
                        && !valid_behavior_parameters(behavior_amount_ppm.0, behavior_cycles_ppm.0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "behavior parameters require amount0..1000000000 and cycles100000..100000000 integer PPM",
                        ));
                    }
                    if matches!(edit, Edit::SetClipMotionPath { clip, points, .. }
                        if clip.0 == 0 || !valid_motion_path_points(points))
                        || matches!(edit, Edit::ClearClipMotionPath { clip: U64(0) })
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "motion path requires a positive saved clip and2..64 bounded millipixel points",
                        ));
                    }
                    if matches!(edit,Edit::SetClipBehaviorTiming{clip,start,duration,..}
                        if clip.0==0 || !valid_behavior_timing(start.0,duration.0))
                        || matches!(edit,Edit::SetClipMotionPathDuration{clip,duration}
                            if clip.0==0 || !valid_progress_duration(duration.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "progress timing requires positive clip, behavior start +/-3600s and duration1ms..3600s in exact ticks",
                        ));
                    }
                    if matches!(edit, Edit::SetClipMotionPoint {clip,x_millipixels,y_millipixels,..}
                        | Edit::InsertClipMotionPoint {clip,x_millipixels,y_millipixels,..}
                        if clip.0 == 0 || [x_millipixels.0,y_millipixels.0].into_iter().any(|v|
                            !(-MAX_CLIP_POSITION_MILLIPIXELS..=MAX_CLIP_POSITION_MILLIPIXELS).contains(&v)))
                        || matches!(edit, Edit::RemoveClipMotionPoint { clip: U64(0), .. })
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "motion points require a positive clip and bounded signed millipixels",
                        ));
                    }
                    if matches!(edit, Edit::UpsertClipRotationKey { clip, time, millidegrees }
                        if clip.0 == 0 || time.0 < 0 || !valid_rotation_key_value(millidegrees.0))
                        || matches!(edit, Edit::RemoveClipRotationKey { clip, time }
                            | Edit::SetClipRotationKeyEasing { clip, time, .. }
                            if clip.0 == 0 || time.0 < 0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "rotation keys require a positive saved clip, nonnegative relative ticks and millidegrees -3600000..3600000",
                        ));
                    }
                    if !valid_position_key_edit(edit) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "position keys require a positive saved clip, nonnegative relative ticks and bounded millipixels",
                        ));
                    }
                    if matches!(edit, Edit::UpsertClipScaleKey { clip, time, scale_ppm }
                        if clip.0 == 0 || time.0 < 0 || !valid_scale_key_ppm(scale_ppm.0))
                        || matches!(edit, Edit::RemoveClipScaleKey { clip, time }
                            | Edit::SetClipScaleKeyEasing { clip, time, .. }
                            if clip.0 == 0 || time.0 < 0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "scale keys require a positive clip, nonnegative relative ticks and scale_ppm10000..20000000",
                        ));
                    }
                    if !valid_crop_key_edit(edit) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "crop keys require a positive saved clip, nonnegative local ticks and valid crop PPM rectangle",
                        ));
                    }
                    if matches!(edit, Edit::UpsertClipGainKey { clip, time, gain_ppm }
                        if clip.0 == 0 || time.0 < 0 || gain_ppm.0 > MAX_CLIP_GAIN_PPM)
                        || matches!(edit, Edit::RemoveClipGainKey { clip, time }
                            | Edit::SetClipGainKeyEasing { clip, time, .. }
                            if clip.0 == 0 || time.0 < 0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "gain keys require a positive clip, nonnegative relative ticks and gain_ppm0..4000000",
                        ));
                    }
                    if matches!(edit, Edit::SetClipOpacityKeyEasing { clip, time, .. } if clip.0 == 0 || time.0 < 0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "opacity key easing requires a positive saved clip and nonnegative relative ticks",
                        ));
                    }
                    if matches!(edit, Edit::UpsertClipOpacityKey { clip, time, opacity_ppm }
                        if clip.0 == 0 || time.0 < 0 || opacity_ppm.0 > MAX_CLIP_OPACITY_PPM)
                        || matches!(edit, Edit::RemoveClipOpacityKey { clip, time } if clip.0 == 0 || time.0 < 0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "opacity keys require a positive clip, nonnegative relative ticks and opacity_ppm0..1000000",
                        ));
                    }
                    if let Edit::RippleDeleteClips { clips } = edit
                        && (!(1..=MAX_EDIT_CLIPS).contains(&clips.len())
                            || clips
                                .iter()
                                .enumerate()
                                .any(|(index, id)| id.0 == 0 || clips[..index].contains(id)))
                    {
                        return Err(Failure::new(
                            Code::InvalidRequest,
                            "ripple delete requires1..64 unique positive saved clip IDs",
                        ));
                    }
                    if matches!(
                        edit,
                        Edit::SetClipCursorMagnify { clip: U64(0), .. }
                            | Edit::ClearClipCursorMagnify { clip: U64(0) }
                    ) || matches!(edit,Edit::SetClipCursorMagnify {cursor_radius_millipixels,zoom_ppm,..} if !valid_cursor_magnify(cursor_radius_millipixels.0,zoom_ppm.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "cursor magnify requires a positive saved clip ID and bounded integer values",
                        ));
                    }
                    if matches!(
                        edit,
                        Edit::SetClipCursorHidden { clip: U64(0), .. }
                            | Edit::SetClipCursorScale { clip: U64(0), .. }
                            | Edit::SetClipCursorSmoothing { clip: U64(0), .. }
                    ) || matches!(edit, Edit::SetClipCursorScale { scale_ppm, .. } if !valid_cursor_scale(scale_ppm.0))
                        || matches!(edit, Edit::SetClipCursorSmoothing { smoothing_ppm, .. } if !valid_cursor_smoothing(smoothing_ppm.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "cursor controls require a positive saved clip ID and bounded integer values",
                        ));
                    }
                    if matches!(
                        edit,
                        Edit::SetClipCursorHighlight { clip: U64(0), .. }
                            | Edit::ClearClipCursorHighlight { clip: U64(0) }
                            | Edit::SetClipCursorSpotlight { clip: U64(0), .. }
                            | Edit::ClearClipCursorSpotlight { clip: U64(0) }
                    ) || matches!(edit,Edit::SetClipCursorHighlight {cursor_radius_millipixels,..} if !valid_cursor_highlight(cursor_radius_millipixels.0))
                        || matches!(edit,Edit::SetClipCursorSpotlight {cursor_radius_millipixels,dim_ppm,..} if !valid_cursor_spotlight(cursor_radius_millipixels.0,dim_ppm.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "cursor decoration requires positive clip ID and bounded explicit values",
                        ));
                    }
                    if matches!(
                        edit,
                        Edit::SetClipCursorClickFeedback { clip: U64(0), .. }
                            | Edit::ClearClipCursorClickFeedback { clip: U64(0) }
                    ) || matches!(edit, Edit::SetClipCursorClickFeedback { cursor_radius_millipixels, .. } if !valid_cursor_click_radius(cursor_radius_millipixels.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "visual click feedback requires a positive clip ID and radius10000..150000 millipixels",
                        ));
                    }
                    if matches!(edit, Edit::SpeedRange { start, end, factor_ppm }
                        if start.0 < 0 || end.0 <= start.0 || !(100_000..=10_000_000).contains(&factor_ppm.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "speed_range requires nonnegative increasing ticks and factor_ppm100000..10000000",
                        ));
                    }
                    if matches!(edit, Edit::DetachTimedLayout {screen,camera} if screen.0==0||camera.0==0||screen==camera)
                    {
                        return Err(Failure::new(
                            Code::InvalidRequest,
                            "detach_timed_layout requires two distinct positive saved clip IDs",
                        ));
                    }
                    if matches!(edit, Edit::DetachAudio { clip: U64(0) }) {
                        return Err(Failure::new(
                            Code::InvalidRequest,
                            "detach_audio requires a positive saved clip ID",
                        ));
                    }
                    let text = match edit {
                        Edit::RenameClip { name, .. } => name.as_deref(),
                        Edit::RenameTrack { name, .. } => name.as_deref(),
                        Edit::AddMarker { label, .. } => Some(label.as_str()),
                        Edit::UpdateMarker { label, .. } => Some(label.as_str()),
                        Edit::AddClipMarker { label, .. }
                        | Edit::UpdateClipMarker { label, .. } => Some(label.as_str()),
                        Edit::UpdateCaptionText { text, .. } => Some(text.as_str()),
                        Edit::UpdateAnnotationText { text, .. } => Some(text.as_str()),
                        Edit::AddCaption { text, .. } => Some(text.as_str()),
                        Edit::AddAnnotation {
                            kind: AnnotationCreateKind::Text { text },
                            ..
                        } => Some(text.as_str()),
                        Edit::AddTrack {}
                        | Edit::InsertTrack { .. }
                        | Edit::MoveTrack { .. }
                        | Edit::RemoveTrack { .. }
                        | Edit::RemoveMarker { .. }
                        | Edit::RemoveClipMarker { .. }
                        | Edit::RemoveCaption { .. }
                        | Edit::UpdateCaptionTiming { .. }
                        | Edit::SetCaptionFade { .. }
                        | Edit::ClearCaptionFade { .. }
                        | Edit::SetCaptionTypewriter { .. }
                        | Edit::ClearCaptionTypewriter { .. }
                        | Edit::SetCaptionColors { .. }
                        | Edit::SetCaptionAlignment { .. }
                        | Edit::SetCaptionEmphasis { .. }
                        | Edit::SetCaptionSize { .. }
                        | Edit::SetCaptionMargin { .. }
                        | Edit::SetCaptionFont { .. }
                        | Edit::SetAnnotationTextStyle { .. }
                        | Edit::SetTrackMuted { .. }
                        | Edit::SetTrackMagnetic { .. }
                        | Edit::SetTrackHidden { .. }
                        | Edit::SetTrackHeight { .. }
                        | Edit::SetClipSpeed { .. }
                        | Edit::AddClipBehavior { .. }
                        | Edit::RemoveClipBehavior { .. }
                        | Edit::SetClipBehaviorParameters { .. }
                        | Edit::SetSvgGradientStopColor { .. }
                        | Edit::ResetSvgGradientStopColor { .. }
                        | Edit::SetClipBehaviorEasing { .. }
                        | Edit::SetClipBehaviorTiming { .. }
                        | Edit::SetClipMotionPathDuration { .. }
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
                        | Edit::SetClipOpacity { .. }
                        | Edit::SetClipCrop { .. }
                        | Edit::UpsertClipCropKey { .. }
                        | Edit::RemoveClipCropKey { .. }
                        | Edit::SetClipCropKeyEasing { .. }
                        | Edit::SetClipCornerPin { .. }
                        | Edit::ClearClipCornerPin { .. }
                        | Edit::UpsertClipCornerKey { .. }
                        | Edit::RemoveClipCornerKey { .. }
                        | Edit::SetClipCornerKeyEasing { .. }
                        | Edit::SetClipGain { .. }
                        | Edit::UpsertClipGainKey { .. }
                        | Edit::RemoveClipGainKey { .. }
                        | Edit::SetClipGainKeyEasing { .. }
                        | Edit::SetClipFades { .. }
                        | Edit::SetClipPitch { .. }
                        | Edit::SetClipLimiter { .. }
                        | Edit::ClearClipLimiter { .. }
                        | Edit::SetClipCompressor { .. }
                        | Edit::ClearClipCompressor { .. }
                        | Edit::SetClipNoiseRemoval { .. }
                        | Edit::ClearClipNoiseRemoval { .. }
                        | Edit::SetClipLeveling { .. }
                        | Edit::ClearClipLeveling { .. }
                        | Edit::SetClipNormalize { .. }
                        | Edit::ClearClipNormalize { .. }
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
                        | Edit::SetCanvasBackground { .. }
                        | Edit::SetWatermarkStyle { .. }
                        | Edit::SetWatermarkEnabled { .. }
                        | Edit::SetWatermarkAnchor { .. }
                        | Edit::ClearWatermark {}
                        | Edit::ClearClipDeviceFrame { .. }
                        | Edit::SetClipMask { .. }
                        | Edit::ClearClipMask { .. }
                        | Edit::SetClipMotionPoint { .. }
                        | Edit::InsertClipMotionPoint { .. }
                        | Edit::RemoveClipMotionPoint { .. }
                        | Edit::SetClipMotionPath { .. }
                        | Edit::ClearClipMotionPath { .. }
                        | Edit::SetClipMotionPathEasing { .. }
                        | Edit::SetClipMotionBlur { .. }
                        | Edit::ClearClipMotionBlur { .. }
                        | Edit::SetClipLutStrength { .. }
                        | Edit::ClearClipLut { .. }
                        | Edit::SetClipFreezeRegion { .. }
                        | Edit::ClearClipFreezeRegion { .. }
                        | Edit::SetAnnotationFill { .. }
                        | Edit::SetAnnotationStroke { .. }
                        | Edit::ClearAnnotationStroke { .. }
                        | Edit::SetAnnotationSize { .. }
                        | Edit::SetAnnotationCornerRadius { .. }
                        | Edit::SetAnnotationLineEnds { .. }
                        | Edit::SetAnnotationShadow { .. }
                        | Edit::ClearAnnotationShadow { .. }
                        | Edit::SetAnnotationRegion { .. }
                        | Edit::SetAnnotationSketch { .. }
                        | Edit::ClearAnnotationSketch { .. }
                        | Edit::SetAnnotationTextOutline { .. }
                        | Edit::ClearAnnotationTextOutline { .. }
                        | Edit::SetAnnotationAudioSource { .. }
                        | Edit::SetAnnotationSpectrumBands { .. }
                        | Edit::AddAnnotation { .. }
                        | Edit::AddBackground { .. }
                        | Edit::RemoveClipColorEffect { .. }
                        | Edit::SetClipKeepPitch { .. }
                        | Edit::SetClipColorEnabled { .. }
                        | Edit::SetClipColorParameter { .. }
                        | Edit::SetClipPosition { .. }
                        | Edit::SetClipScale { .. }
                        | Edit::SetClipCursorMagnify { .. }
                        | Edit::ClearClipCursorMagnify { .. }
                        | Edit::SetClipCursorHidden { .. }
                        | Edit::SetClipCursorBuiltin { .. }
                        | Edit::ClearClipCursorReplacement { .. }
                        | Edit::SetClipCursorHotspot { .. }
                        | Edit::SetClipCursorScale { .. }
                        | Edit::SetClipCursorSmoothing { .. }
                        | Edit::SetClipCursorHighlight { .. }
                        | Edit::ClearClipCursorHighlight { .. }
                        | Edit::SetClipCursorSpotlight { .. }
                        | Edit::ClearClipCursorSpotlight { .. }
                        | Edit::SetClipCursorClickFeedback { .. }
                        | Edit::ClearClipCursorClickFeedback { .. }
                        | Edit::SetClipRotation { .. }
                        | Edit::SetTrackGain { .. }
                        | Edit::SetTrackDucking { .. }
                        | Edit::ClearTrackDucking { .. }
                        | Edit::SetTrackCameraExempt { .. }
                        | Edit::SetProjectFormat { .. }
                        | Edit::SetTrainingPassPercent { .. }
                        | Edit::UpsertTrainingQuestion { .. }
                        | Edit::RemoveTrainingQuestion { .. }
                        | Edit::UpsertTrainingHotspot { .. }
                        | Edit::RemoveTrainingHotspot { .. }
                        | Edit::MoveTrainingItem { .. }
                        | Edit::MoveClips { .. }
                        | Edit::DuplicateClips { .. }
                        | Edit::DuplicateClipsAt { .. }
                        | Edit::CopyRangeAt { .. }
                        | Edit::DetachTimedLayout { .. }
                        | Edit::DetachAudio { .. }
                        | Edit::GroupClips { .. }
                        | Edit::UngroupClip { .. }
                        | Edit::LinkClips { .. }
                        | Edit::UnlinkClips { .. }
                        | Edit::SetClipTransition { .. }
                        | Edit::ClearClipTransition { .. }
                        | Edit::SplitClip { .. }
                        | Edit::TrimClip { .. }
                        | Edit::SpeedRange { .. }
                        | Edit::FreezeFrame { .. }
                        | Edit::HoldFrames { .. }
                        | Edit::SetStillLength { .. }
                        | Edit::DeleteRange { .. }
                        | Edit::RippleDeleteClips { .. }
                        | Edit::DeleteClips { .. } => None,
                    };
                    if text.is_some_and(|text| text.len() > MAX_TEXT_BYTES || text.contains('\0')) {
                        return Err(Failure::new(
                            Code::InvalidRequest,
                            "edit text exceeds its bound or contains NUL",
                        ));
                    }
                    if let Edit::SetAnnotationTextStyle {
                        font,
                        size_millipixels,
                        ..
                    } = edit
                        && (!valid_caption_font(font)
                            || !(MIN_ANNOTATION_TEXT_SIZE_MILLIPIXELS
                                ..=MAX_ANNOTATION_TEXT_SIZE_MILLIPIXELS)
                                .contains(&size_millipixels.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "annotation font must be a literal bounded control-free string and size 6000..600000 millipixels",
                        ));
                    }
                    if matches!(edit, Edit::SetCaptionFont { font, .. } if !valid_caption_font(font))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "caption font must be at most 256 UTF-8 bytes without control characters",
                        ));
                    }
                    if matches!(edit, Edit::MoveTrack { track, anchor, .. } if track == anchor) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "moving a track relative to itself is not allowed",
                        ));
                    }
                    if let Edit::SetTrackHeight { track, height } = edit {
                        if track.0 == 0 {
                            return Err(Failure::new(
                                Code::InvalidRequest,
                                "track height requires a positive saved track ID",
                            ));
                        }
                        if !valid_track_height(*height) {
                            return Err(Failure::new(
                                Code::InvalidEdit,
                                "track height must be explicit null or 58..240 pixels",
                            ));
                        }
                    }
                    if matches!(edit, Edit::SetTrackMagnetic { track: U64(0), .. }) {
                        return Err(Failure::new(
                            Code::InvalidRequest,
                            "magnetic track setting requires a positive saved track ID",
                        ));
                    }
                    if matches!(edit, Edit::SetCaptionSize { size_millipixels, .. }
                        if !(MIN_CAPTION_SIZE_MILLIPIXELS..=MAX_CAPTION_SIZE_MILLIPIXELS).contains(&size_millipixels.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "caption size must be 8000 through 300000 millipixels",
                        ));
                    }
                    if matches!(edit, Edit::SetCaptionMargin { margin_millipixels, .. }
                        if margin_millipixels.0 > MAX_CAPTION_MARGIN_MILLIPIXELS)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "caption margin must be 0 through 1000000 millipixels",
                        ));
                    }
                    if matches!(edit, Edit::AddMarker { time, .. } | Edit::UpdateMarker { time, .. } if time.0 < 0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "marker time must be nonnegative",
                        ));
                    }
                    match edit {
                        Edit::AddClipMarker {
                            clip,
                            marker,
                            source_time,
                            ..
                        }
                        | Edit::UpdateClipMarker {
                            clip,
                            marker,
                            source_time,
                            ..
                        } if clip.0 == 0 || marker.0 == 0 || source_time.0 < 0 => {
                            return Err(Failure::new(
                                Code::InvalidEdit,
                                "clip marker IDs must be positive and source time nonnegative",
                            ));
                        }
                        Edit::RemoveClipMarker { clip, marker } if clip.0 == 0 || marker.0 == 0 => {
                            return Err(Failure::new(
                                Code::InvalidEdit,
                                "clip marker IDs must be positive",
                            ));
                        }
                        _ => {}
                    }
                    if matches!(edit, Edit::TrimClip { time, .. } if time.0 < 0) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "clip trim time must be nonnegative current-timeline ticks",
                        ));
                    }
                    if matches!(edit, Edit::FreezeFrame { time, .. } if time.0 < 0) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "freeze frame time must be nonnegative root-timeline ticks",
                        ));
                    }
                    if matches!(edit, Edit::FreezeFrame { length, .. } | Edit::HoldFrames { length, .. }
                        if !frame_holds::valid_length(length.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "frame hold length must be at least the minimum clip duration",
                        ));
                    }
                    if matches!(edit, Edit::HoldFrames { clips, .. } if !frame_holds::valid_clips(clips))
                    {
                        return Err(Failure::new(
                            Code::InvalidRequest,
                            "hold frames requires 1..64 unique positive saved clip IDs",
                        ));
                    }
                    if let Edit::DeleteRange { start, end, .. } = edit
                        && (start.0 < 0 || end.0 <= start.0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "delete range requires nonnegative start before end",
                        ));
                    }
                    if matches!(edit, Edit::SetBackgroundKind { clip, .. } if clip.0 == 0) {
                        return Err(Failure::new(
                            Code::InvalidRequest,
                            "background kind requires a positive saved clip ID",
                        ));
                    }
                    if matches!(edit, Edit::SetBackgroundColors { clip, .. } if clip.0 == 0) {
                        return Err(Failure::new(
                            Code::InvalidRequest,
                            "background palette requires a positive saved clip ID",
                        ));
                    }
                    if let Edit::SetStillLength { clip, length } = edit {
                        if clip.0 == 0 {
                            return Err(Failure::new(
                                Code::InvalidRequest,
                                "still length requires a positive saved clip ID",
                            ));
                        }
                        if !frame_holds::valid_length(length.0) {
                            return Err(Failure::new(
                                Code::InvalidEdit,
                                "still length must be at least the minimum clip duration",
                            ));
                        }
                    }
                    if let Edit::SetClipPosition {
                        x_millipixels,
                        y_millipixels,
                        ..
                    } = edit
                        && [x_millipixels.0, y_millipixels.0].into_iter().any(|value| {
                            !(-MAX_CLIP_POSITION_MILLIPIXELS..=MAX_CLIP_POSITION_MILLIPIXELS)
                                .contains(&value)
                        })
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "picture position must be within +/-100000000 millipixels on both axes",
                        ));
                    }
                    if matches!(edit, Edit::SetClipOpacity { opacity_ppm, .. } if opacity_ppm.0 > MAX_CLIP_OPACITY_PPM)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "opacity PPM must be 0 through 1000000",
                        ));
                    }
                    if matches!(edit, Edit::SetClipGain { gain_ppm, .. } if gain_ppm.0 > MAX_CLIP_GAIN_PPM)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "clip gain must be 0 through 4000000 linear PPM",
                        ));
                    }
                    if let Edit::SetClipColorParameter {
                        parameter, value, ..
                    } = edit
                        && (!valid_clip_color_parameter_id(parameter)
                            || clip_color_parameter_value(value).is_none())
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "color parameter requires a declared ASCII ID and finite value in -2..2",
                        ));
                    }
                    if matches!(edit, Edit::MoveTrainingItem { item, anchor, .. }
                        if item.0 == 0 || anchor.0 == 0 || item == anchor)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "training move item and anchor IDs must be positive and distinct",
                        ));
                    }
                    if matches!(edit, Edit::SetTrainingPassPercent { percent } if *percent > 100) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "training pass percent must be an integer in 0..100",
                        ));
                    }
                    if matches!(edit, Edit::UpsertTrainingQuestion { question }
                        if !valid_training_question_input(question))
                        || matches!(edit, Edit::RemoveTrainingQuestion { question } if question.0 == 0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "training question needs a positive ID, nonnegative time, 2..8 nonempty choices, valid correct index and bounded NUL-free text",
                        ));
                    }
                    if matches!(edit, Edit::UpsertTrainingHotspot { hotspot }
                        if !valid_training_hotspot_input(hotspot))
                        || matches!(edit, Edit::RemoveTrainingHotspot { hotspot } if hotspot.0 == 0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "training hotspot needs a positive ID, bounded nonempty NUL-free label, ordered nonnegative times and a fitting integer-PPM rectangle",
                        ));
                    }
                    if matches!(edit, Edit::SetClipFades { fade_in, fade_out, .. }
                        if fade_in.0 < 0 || fade_out.0 < 0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "audio fade durations must be nonnegative ticks",
                        ));
                    }
                    if matches!(edit, Edit::SetClipPitch { millisemitones, .. }
                        if !(MIN_CLIP_PITCH_MILLISEMITONES..=MAX_CLIP_PITCH_MILLISEMITONES).contains(&millisemitones.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "clip pitch must be -12000 through 12000 millisemitones",
                        ));
                    }
                    if let Edit::SetClipLimiter {
                        ceiling_millidb,
                        release_ms,
                        ..
                    } = edit
                        && !valid_clip_limiter(ceiling_millidb.0, release_ms.0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "clip limiter requires ceiling -24000..0 milli-decibels and release 1..1000 milliseconds",
                        ));
                    }
                    if let Edit::SetClipCompressor {
                        threshold_millidb,
                        ratio_milli,
                        attack_micros,
                        release_ms,
                        makeup_millidb,
                        knee_millidb,
                        ..
                    } = edit
                        && !valid_clip_compressor(
                            threshold_millidb.0,
                            ratio_milli.0,
                            attack_micros.0,
                            release_ms.0,
                            makeup_millidb.0,
                            knee_millidb.0,
                        )
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "clip compressor parameters must fit the existing UI bounds",
                        ));
                    }
                    if matches!(edit, Edit::SetClipNoiseRemoval { amount_ppm, .. }
                        if !valid_clip_noise_removal(amount_ppm.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "clip noise removal amount must be 0..1000000 PPM",
                        ));
                    }
                    if matches!(edit, Edit::SetClipLeveling { target_millilufs, .. }
                        if !valid_clip_leveling(target_millilufs.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "clip leveling target must be -36000..-6000 milli-LUFS",
                        ));
                    }
                    if matches!(edit, Edit::SetClipNormalize { peak_millidb, .. }
                        if !valid_clip_normalize(peak_millidb.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "clip normalization peak must be -24000..0 milli-decibels",
                        ));
                    }
                    if let Edit::SetBackgroundMotion {
                        clip,
                        speed_ppm,
                        scale_ppm,
                        angle_millidegrees,
                    } = edit
                    {
                        if clip.0 == 0 {
                            return Err(Failure::new(
                                Code::InvalidRequest,
                                "background motion requires a positive saved clip ID",
                            ));
                        }
                        if !valid_background_motion(speed_ppm.0, scale_ppm.0, angle_millidegrees.0)
                        {
                            return Err(Failure::new(
                                Code::InvalidEdit,
                                "background motion is outside the existing UI bounds",
                            ));
                        }
                    }
                    if let Edit::SetClipColorAdjust {
                        brightness_milli,
                        contrast_milli,
                        saturation_milli,
                        temperature_milli,
                        gamma_milli,
                        ..
                    } = edit
                        && !valid_clip_color_adjust(
                            brightness_milli.0,
                            contrast_milli.0,
                            saturation_milli.0,
                            temperature_milli.0,
                            gamma_milli.0,
                        )
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "built-in color adjustment requires four -1000..1000 milli-values and gamma 200..3000",
                        ));
                    }
                    if let Edit::SetClipChromaKey {
                        tolerance_ppm,
                        softness_ppm,
                        despill_ppm,
                        ..
                    } = edit
                        && !valid_clip_chroma_key(tolerance_ppm.0, softness_ppm.0, despill_ppm.0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "chroma-key tolerance, softness and despill must each be 0..1000000 PPM",
                        ));
                    }
                    if matches!(edit, Edit::SetClipCorners { radius_millipixels, .. }
                        if !valid_clip_corner_radius(radius_millipixels.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "corner radius must be 0..400000 millipixels",
                        ));
                    }
                    if let Edit::SetAnnotationSize {
                        width_millipixels,
                        height_millipixels,
                        ..
                    } = edit
                        && [width_millipixels.0, height_millipixels.0]
                            .into_iter()
                            .any(|value| {
                                !(MIN_ANNOTATION_SIZE_MILLIPIXELS..=MAX_ANNOTATION_SIZE_MILLIPIXELS)
                                    .contains(&value)
                            })
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "annotation width and height must be 4000..16384000 millipixels",
                        ));
                    }
                    if matches!(edit, Edit::SetAnnotationCornerRadius { radius_millipixels, .. }
                        if radius_millipixels.0 > MAX_ANNOTATION_CORNER_RADIUS_MILLIPIXELS)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "annotation corner radius must be 0..1000000 millipixels",
                        ));
                    }
                    if matches!(edit, Edit::SetAnnotationTextOutline { width_millipixels, .. }
                        if !valid_annotation_text_outline_width(width_millipixels.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "annotation text outline width must be 500..100000 millipixels",
                        ));
                    }
                    if matches!(edit, Edit::SetAnnotationStroke { width_millipixels, .. }
                        if !(MIN_ANNOTATION_STROKE_WIDTH_MILLIPIXELS
                            ..=MAX_ANNOTATION_STROKE_WIDTH_MILLIPIXELS)
                            .contains(&width_millipixels.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "annotation stroke width must be 500..100000 millipixels",
                        ));
                    }
                    if matches!(edit, Edit::SetClipBorder { width_millipixels, .. }
                        if !valid_clip_border_width(width_millipixels.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "border width must be 0..100000 millipixels",
                        ));
                    }
                    if let Edit::SetAnnotationShadow {
                        distance_millipixels,
                        blur_millipixels,
                        ..
                    } = edit
                        && !valid_annotation_shadow(distance_millipixels.0, blur_millipixels.0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "annotation shadow distance must be -200000..200000 and blur 0..100000 millipixels",
                        ));
                    }

                    if matches!(edit, Edit::SetAnnotationSketch { duration, .. }
                        if !valid_annotation_sketch_duration(duration.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "annotation sketch duration must be 50ms..60s in exact clip-local ticks",
                        ));
                    }
                    if matches!(edit, Edit::SetAnnotationSpectrumBands { bands, .. }
                        if !valid_annotation_spectrum_bands(*bands))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "annotation spectrum bands must be exactly 8, 16 or 32",
                        ));
                    }
                    if let Edit::SetAnnotationRegion {
                        amount,
                        feather_millipixels,
                        ..
                    } = edit
                        && (!valid_annotation_region_amount(amount)
                            || feather_millipixels.0 > MAX_ANNOTATION_REGION_FEATHER_MILLIPIXELS)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "annotation region amount must fit its explicit unit and feather 0..200000 millipixels",
                        ));
                    }
                    if let Edit::SetClipShadow {
                        offset_x_millipixels,
                        offset_y_millipixels,
                        blur_millipixels,
                        ..
                    } = edit
                        && !valid_clip_shadow(
                            offset_x_millipixels.0,
                            offset_y_millipixels.0,
                            blur_millipixels.0,
                        )
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "shadow offsets must be -400000..400000 and blur 0..150000 millipixels",
                        ));
                    }
                    if let Edit::SetClipGlow {
                        radius_millipixels,
                        intensity_ppm,
                        ..
                    } = edit
                        && !valid_clip_glow(radius_millipixels.0, intensity_ppm.0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "glow radius must be 0..150000 millipixels and intensity 0..2000000 PPM",
                        ));
                    }
                    if let Edit::SetClipMask {
                        left_ppm,
                        top_ppm,
                        width_ppm,
                        height_ppm,
                        radius_millipixels,
                        feather_millipixels,
                        ..
                    } = edit
                        && !valid_clip_mask(
                            left_ppm.0,
                            top_ppm.0,
                            width_ppm.0,
                            height_ppm.0,
                            radius_millipixels.0,
                            feather_millipixels.0,
                        )
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "mask geometry must fit the existing UI ranges",
                        ));
                    }
                    if let Edit::SetClipMotionBlur { exposure, .. } = edit
                        && !valid_clip_motion_blur(exposure.0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "motion blur exposure must be 0..705600000 owning-composition ticks",
                        ));
                    }
                    if let Edit::SetClipLutStrength { strength_ppm, .. } = edit
                        && !valid_clip_lut_strength(strength_ppm.0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "LUT strength must be 0..1000000 integer PPM",
                        ));
                    }
                    if let Edit::SetClipFreezeRegion {
                        left_ppm,
                        top_ppm,
                        width_ppm,
                        height_ppm,
                        radius_millipixels,
                        feather_millipixels,
                        frame,
                        ..
                    } = edit
                        && !valid_clip_freeze_region(
                            left_ppm.0,
                            top_ppm.0,
                            width_ppm.0,
                            height_ppm.0,
                            radius_millipixels.0,
                            feather_millipixels.0,
                            frame.0,
                        )
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "freeze region must fit its bounded picture area with nonnegative source-frame ticks",
                        ));
                    }
                    if matches!(
                        edit,
                        Edit::SetClipCornerPin { clip: U64(0), .. }
                            | Edit::ClearClipCornerPin { clip: U64(0) }
                    ) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "corner pin editing requires a positive saved clip ID",
                        ));
                    }
                    if let Edit::SetClipCornerPin { corners, .. } = edit
                        && !valid_clip_corner_pin(corners)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "corner pin coordinates must be -2000000..3000000 integer PPM",
                        ));
                    }
                    if let Edit::SetClipCrop {
                        left_ppm,
                        top_ppm,
                        right_ppm,
                        bottom_ppm,
                        ..
                    } = edit
                        && !valid_clip_crop_ppm([left_ppm.0, top_ppm.0, right_ppm.0, bottom_ppm.0])
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "crop edges must be 0..950000 PPM with opposing sums at most 990000",
                        ));
                    }
                    if matches!(edit, Edit::SetClipScale { scale_ppm, .. }
                        if !(MIN_CLIP_SCALE_PPM..=MAX_CLIP_SCALE_PPM).contains(&scale_ppm.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "clip scale must be 10000..20000000 integer PPM",
                        ));
                    }
                    if matches!(edit, Edit::SetClipRotation { millidegrees, .. }
                        if !(-MAX_CLIP_ROTATION_MILLIDEGREES..=MAX_CLIP_ROTATION_MILLIDEGREES).contains(&millidegrees.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "clip rotation must be -3600000..3600000 integer millidegrees",
                        ));
                    }
                    if matches!(edit, Edit::SetClipSpeed { speed_ppm, .. } if !(100_000..=10_000_000).contains(&speed_ppm.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "clip speed must be 100000..10000000 integer PPM",
                        ));
                    }
                    if matches!(edit, Edit::SetTrackGain { gain_millidb, .. }
                        if !(MIN_TRACK_GAIN_MILLIDB..=MAX_TRACK_GAIN_MILLIDB).contains(&gain_millidb.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "track gain must be -60000..12000 milli-decibels",
                        ));
                    }
                    if let Edit::SetTrackDucking {
                        depth_millidb,
                        threshold_millidb,
                        attack_ms,
                        release_ms,
                        ..
                    } = edit
                        && !valid_track_ducking(
                            depth_millidb.0,
                            threshold_millidb.0,
                            attack_ms.0,
                            release_ms.0,
                        )
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "ducking parameters must match the existing track control ranges",
                        ));
                    }
                    if matches!(edit, Edit::SplitClip { time, .. } if time.0 < 0) {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "split time must be nonnegative",
                        ));
                    }
                    if matches!(edit, Edit::SetCaptionFade { entry, exit, .. } if entry.0 < 0 || exit.0 < 0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "caption fade durations must be nonnegative",
                        ));
                    }
                    if matches!(edit, Edit::SetCaptionTypewriter { duration, .. } if duration.0 < 0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "caption Typewriter duration must be nonnegative",
                        ));
                    }
                    if let Edit::AddAnnotation {
                        start, duration, ..
                    } = edit
                        && !valid_annotation_create_interval(start.0, duration.0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "annotation start must be nonnegative with duration at least 1ms and representable end",
                        ));
                    }
                    if let Edit::AddBackground {
                        track,
                        start,
                        duration,
                        ..
                    } = edit
                    {
                        if track.0 == 0 {
                            return Err(Failure::new(
                                Code::InvalidRequest,
                                "background creation requires a positive saved track ID",
                            ));
                        }
                        if !valid_background_create_interval(start.0, duration.0) {
                            return Err(Failure::new(
                                Code::InvalidEdit,
                                "background requires nonnegative start, duration at least1ms and representable end",
                            ));
                        }
                    }
                    if let Edit::AddCaption { start, end, .. }
                    | Edit::UpdateCaptionTiming { start, end, .. } = edit
                        && !valid_caption_interval(start.0, end.0)
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "caption interval must be nonnegative and at least one millisecond",
                        ));
                    }
                    if matches!(edit, Edit::SetClipTransition { transition, .. }
                        if !valid_clip_transition_duration(transition.duration.0))
                    {
                        return Err(Failure::new(
                            Code::InvalidEdit,
                            "clip transition duration must be positive and at most 7056000000 ticks",
                        ));
                    }
                    if let Edit::GroupClips { clips } = edit
                        && !group_edits::valid(clips)
                    {
                        return Err(Failure::new(
                            Code::InvalidRequest,
                            "group clip list must contain 1..64 unique IDs",
                        ));
                    }
                    match edit {
                        Edit::LinkClips { clips } if !clip_links::valid(clips, 2) => {
                            return Err(Failure::new(
                                Code::InvalidRequest,
                                "link clips requires 2..64 unique positive saved clip IDs",
                            ));
                        }
                        Edit::UnlinkClips { clips } if !clip_links::valid(clips, 1) => {
                            return Err(Failure::new(
                                Code::InvalidRequest,
                                "unlink clips requires 1..64 unique positive saved clip IDs",
                            ));
                        }
                        _ => {}
                    }
                    if let Edit::DuplicateClips { clips } = edit
                        && !duplicate_clips::valid(clips)
                    {
                        return Err(Failure::new(
                            Code::InvalidRequest,
                            "duplicate clip list must contain 1..64 unique IDs",
                        ));
                    }
                    if let Edit::DuplicateClipsAt { clips, time, track } = edit {
                        if track.0 == 0
                            || clips.is_empty()
                            || clips.len() > MAX_EDIT_CLIPS
                            || clips
                                .iter()
                                .enumerate()
                                .any(|(index, id)| id.0 == 0 || clips[..index].contains(id))
                        {
                            return Err(Failure::new(
                                Code::InvalidRequest,
                                "duplicate-at requires a positive track ID and 1..64 unique positive clip IDs",
                            ));
                        }
                        if time.0 < 0 {
                            return Err(Failure::new(
                                Code::InvalidEdit,
                                "duplicate-at time must be nonnegative root-timeline ticks",
                            ));
                        }
                    }
                    if let Edit::CopyRangeAt {
                        start,
                        end,
                        time,
                        track,
                    } = edit
                    {
                        if track.0 == 0 {
                            return Err(Failure::new(
                                Code::InvalidRequest,
                                "range copy requires a positive saved target track ID",
                            ));
                        }
                        if start.0 < 0 || end.0 <= start.0 || time.0 < 0 {
                            return Err(Failure::new(
                                Code::InvalidEdit,
                                "range copy requires 0<=start<end and nonnegative destination time",
                            ));
                        }
                    }
                    if let Edit::MoveClips { clips, .. } | Edit::DeleteClips { clips } = edit
                        && (clips.is_empty()
                            || clips.len() > MAX_EDIT_CLIPS
                            || clips
                                .iter()
                                .enumerate()
                                .any(|(index, id)| clips[..index].contains(id)))
                    {
                        return Err(Failure::new(
                            Code::InvalidRequest,
                            "clip list must contain 1..64 unique IDs",
                        ));
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

/// Validate explicit annotation duration before constructing a clip.
pub(crate) fn valid_annotation_create_interval(start: i64, duration: i64) -> bool {
    start >= 0
        && duration >= ct_model::Time::from_millis(1).ticks()
        && i128::from(start) + i128::from(duration) <= i128::from(i64::MAX)
}

/// Wide subtraction also proves CaptionTrack::add's start+1ms cannot overflow.
/// Reject before that ordinary UI/model helper can clamp or widen the interval.
pub(super) fn valid_caption_interval(start: i64, end: i64) -> bool {
    start >= 0
        && i128::from(end) - i128::from(start) >= i128::from(ct_model::Time::from_millis(1).ticks())
}

/// Bounds precede every addition/cast, including direct helper callers.
pub(super) fn valid_behavior_parameters(amount: u64, cycles: u64) -> bool {
    amount <= MAX_CLIP_BEHAVIOR_AMOUNT_PPM
        && (MIN_CLIP_BEHAVIOR_CYCLES_PPM..=MAX_CLIP_BEHAVIOR_CYCLES_PPM).contains(&cycles)
}

pub(in crate::automation) fn project_format_draft(
    canvas: [u32; 2],
    num: u32,
    den: u32,
) -> crate::project_format::FormatDraft {
    crate::project_format::FormatDraft {
        canvas,
        frame_rate: ct_model::FrameRate { num, den },
    }
}
pub(in crate::automation) fn valid_watermark_style(size: u64, opacity: u64, margin: u64) -> bool {
    (20000..=600000).contains(&size) && opacity <= 1000000 && margin <= 1000000
}

pub(super) fn valid_clip_crop_ppm(edges: [u64; 4]) -> bool {
    edges.iter().all(|edge| *edge <= MAX_CLIP_CROP_PPM)
        && edges[0] + edges[2] <= MAX_CLIP_CROP_SUM_PPM
        && edges[1] + edges[3] <= MAX_CLIP_CROP_SUM_PPM
}

/// Prove the entire existing UI input domain before any float conversion.
pub(super) fn valid_track_ducking(depth: u64, threshold: i64, attack: u64, release: u64) -> bool {
    depth <= MAX_TRACK_DUCKING_DEPTH_MILLIDB
        && (MIN_TRACK_DUCKING_THRESHOLD_MILLIDB..=MAX_TRACK_DUCKING_THRESHOLD_MILLIDB)
            .contains(&threshold)
        && (MIN_TRACK_DUCKING_ATTACK_MS..=MAX_TRACK_DUCKING_ATTACK_MS).contains(&attack)
        && (MIN_TRACK_DUCKING_RELEASE_MS..=MAX_TRACK_DUCKING_RELEASE_MS).contains(&release)
}

pub(super) fn valid_caption_font(font: &str) -> bool {
    font.len() <= MAX_CAPTION_FONT_BYTES && !font.chars().any(char::is_control)
}

pub(super) fn valid_clip_limiter(ceiling_millidb: i64, release_ms: u64) -> bool {
    (MIN_CLIP_LIMITER_CEILING_MILLIDB..=MAX_CLIP_LIMITER_CEILING_MILLIDB).contains(&ceiling_millidb)
        && (MIN_CLIP_LIMITER_RELEASE_MS..=MAX_CLIP_LIMITER_RELEASE_MS).contains(&release_ms)
}

pub(super) fn valid_clip_compressor(
    threshold_millidb: i64,
    ratio_milli: u64,
    attack_micros: u64,
    release_ms: u64,
    makeup_millidb: u64,
    knee_millidb: u64,
) -> bool {
    (MIN_CLIP_COMPRESSOR_THRESHOLD_MILLIDB..=MAX_CLIP_COMPRESSOR_THRESHOLD_MILLIDB)
        .contains(&threshold_millidb)
        && (MIN_CLIP_COMPRESSOR_RATIO_MILLI..=MAX_CLIP_COMPRESSOR_RATIO_MILLI)
            .contains(&ratio_milli)
        && (MIN_CLIP_COMPRESSOR_ATTACK_MICROS..=MAX_CLIP_COMPRESSOR_ATTACK_MICROS)
            .contains(&attack_micros)
        && (MIN_CLIP_COMPRESSOR_RELEASE_MS..=MAX_CLIP_COMPRESSOR_RELEASE_MS).contains(&release_ms)
        && makeup_millidb <= MAX_CLIP_COMPRESSOR_MAKEUP_MILLIDB
        && knee_millidb <= MAX_CLIP_COMPRESSOR_KNEE_MILLIDB
}

pub(super) fn valid_clip_noise_removal(amount_ppm: u64) -> bool {
    amount_ppm <= MAX_CLIP_NOISE_REMOVAL_AMOUNT_PPM
}

pub(super) fn valid_clip_color_adjust(
    brightness_milli: i64,
    contrast_milli: i64,
    saturation_milli: i64,
    temperature_milli: i64,
    gamma_milli: u64,
) -> bool {
    [
        brightness_milli,
        contrast_milli,
        saturation_milli,
        temperature_milli,
    ]
    .into_iter()
    .all(|value| (MIN_CLIP_COLOR_ADJUST_MILLI..=MAX_CLIP_COLOR_ADJUST_MILLI).contains(&value))
        && (MIN_CLIP_COLOR_ADJUST_GAMMA_MILLI..=MAX_CLIP_COLOR_ADJUST_GAMMA_MILLI)
            .contains(&gamma_milli)
}

pub(super) fn valid_clip_transition_duration(duration: i64) -> bool {
    (1..=MAX_CLIP_TRANSITION_TICKS).contains(&duration)
}

pub(super) fn valid_clip_chroma_key(
    tolerance_ppm: u64,
    softness_ppm: u64,
    despill_ppm: u64,
) -> bool {
    [tolerance_ppm, softness_ppm, despill_ppm]
        .into_iter()
        .all(|value| value <= MAX_CLIP_CHROMA_KEY_PPM)
}

pub(super) fn valid_clip_corner_radius(radius_millipixels: u64) -> bool {
    radius_millipixels <= MAX_CLIP_CORNER_RADIUS_MILLIPIXELS
}

pub(super) fn valid_clip_border_width(width_millipixels: u64) -> bool {
    width_millipixels <= MAX_CLIP_BORDER_WIDTH_MILLIPIXELS
}

pub(crate) fn valid_annotation_shadow(distance_millipixels: i64, blur_millipixels: u64) -> bool {
    (-MAX_ANNOTATION_SHADOW_DISTANCE_MILLIPIXELS..=MAX_ANNOTATION_SHADOW_DISTANCE_MILLIPIXELS)
        .contains(&distance_millipixels)
        && blur_millipixels <= MAX_ANNOTATION_SHADOW_BLUR_MILLIPIXELS
}

pub(crate) fn valid_annotation_sketch_duration(duration: i64) -> bool {
    (MIN_ANNOTATION_SKETCH_DURATION_TICKS..=MAX_ANNOTATION_SKETCH_DURATION_TICKS)
        .contains(&duration)
}

pub(crate) fn valid_annotation_text_outline_width(width_millipixels: u64) -> bool {
    (MIN_ANNOTATION_STROKE_WIDTH_MILLIPIXELS..=MAX_ANNOTATION_STROKE_WIDTH_MILLIPIXELS)
        .contains(&width_millipixels)
}

pub(crate) fn valid_annotation_spectrum_bands(bands: u8) -> bool {
    matches!(bands, 8 | 16 | 32)
}

pub(crate) fn valid_annotation_region_amount(amount: &AnnotationRegionAmount) -> bool {
    match amount {
        AnnotationRegionAmount::Pixels { millipixels } => (MIN_ANNOTATION_REGION_AMOUNT_MILLIPIXELS
            ..=MAX_ANNOTATION_REGION_AMOUNT_MILLIPIXELS)
            .contains(&millipixels.0),
        AnnotationRegionAmount::Ratio { ppm } => ppm.0 <= MAX_ANNOTATION_REGION_RATIO_PPM,
    }
}

pub(super) fn valid_clip_shadow(offset_x: i64, offset_y: i64, blur: u64) -> bool {
    [offset_x, offset_y].into_iter().all(|value| {
        (-MAX_CLIP_SHADOW_OFFSET_MILLIPIXELS..=MAX_CLIP_SHADOW_OFFSET_MILLIPIXELS).contains(&value)
    }) && blur <= MAX_CLIP_SHADOW_BLUR_MILLIPIXELS
}

pub(super) fn valid_clip_glow(radius: u64, intensity: u64) -> bool {
    radius <= MAX_CLIP_GLOW_RADIUS_MILLIPIXELS && intensity <= MAX_CLIP_GLOW_INTENSITY_PPM
}

pub(super) fn valid_clip_mask(
    left: i64,
    top: i64,
    width: u64,
    height: u64,
    radius: u64,
    feather: u64,
) -> bool {
    [left, top]
        .into_iter()
        .all(|value| (MIN_CLIP_MASK_POSITION_PPM..=MAX_CLIP_MASK_POSITION_PPM).contains(&value))
        && [width, height]
            .into_iter()
            .all(|value| (MIN_CLIP_MASK_SIZE_PPM..=MAX_CLIP_MASK_SIZE_PPM).contains(&value))
        && radius <= MAX_CLIP_MASK_RADIUS_MILLIPIXELS
        && feather <= MAX_CLIP_MASK_FEATHER_MILLIPIXELS
}

pub(super) fn valid_clip_motion_blur(exposure: i64) -> bool {
    (0..=MAX_CLIP_MOTION_BLUR_EXPOSURE_TICKS).contains(&exposure)
}

pub(super) fn valid_clip_lut_strength(strength_ppm: u64) -> bool {
    strength_ppm <= MAX_CLIP_LUT_STRENGTH_PPM
}

pub(super) fn valid_clip_freeze_region(
    left: u64,
    top: u64,
    width: u64,
    height: u64,
    radius: u64,
    feather: u64,
    frame: i64,
) -> bool {
    left <= MAX_CLIP_FREEZE_POSITION_PPM
        && top <= MAX_CLIP_FREEZE_POSITION_PPM
        && (MIN_CLIP_FREEZE_SIZE_PPM..=MAX_CLIP_FREEZE_SIZE_PPM).contains(&width)
        && (MIN_CLIP_FREEZE_SIZE_PPM..=MAX_CLIP_FREEZE_SIZE_PPM).contains(&height)
        // All operands are bounded above before these additions.
        && left + width <= MAX_CLIP_FREEZE_SIZE_PPM
        && top + height <= MAX_CLIP_FREEZE_SIZE_PPM
        && radius <= MAX_CLIP_MASK_RADIUS_MILLIPIXELS
        && feather <= MAX_CLIP_MASK_FEATHER_MILLIPIXELS
        && frame >= 0
}

pub(super) fn valid_clip_leveling(target_millilufs: i64) -> bool {
    (MIN_CLIP_LEVELING_TARGET_MILLILUFS..=MAX_CLIP_LEVELING_TARGET_MILLILUFS)
        .contains(&target_millilufs)
}

pub(super) fn valid_clip_normalize(peak_millidb: i64) -> bool {
    (MIN_CLIP_NORMALIZE_PEAK_MILLIDB..=MAX_CLIP_NORMALIZE_PEAK_MILLIDB).contains(&peak_millidb)
}

pub(super) fn valid_clip_color_parameter_id(id: &str) -> bool {
    let mut bytes = id.bytes();
    id.len() <= 32
        && bytes
            .next()
            .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

pub(super) fn clip_color_parameter_value(value: &ClipPoseValue) -> Option<f32> {
    value
        .as_str()
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite() && (-2.0..=2.0).contains(value))
}

pub fn decode_request(bytes: &[u8]) -> Result<Request, Failure> {
    if bytes.len() > MAX_MESSAGE_BYTES {
        return Err(Failure::new(
            Code::ResourceLimit,
            "request exceeds the message bound",
        ));
    }
    let request: Request = serde_json::from_slice(bytes)
        .map_err(|_| Failure::new(Code::InvalidRequest, "invalid request JSON"))?;
    Ok(request)
}

pub fn encode_reply(reply: &Reply) -> Result<Vec<u8>, Failure> {
    let bytes = serde_json::to_vec(reply)
        .map_err(|_| Failure::new(Code::Internal, "could not encode reply"))?;
    if bytes.len() > MAX_REPLY_BYTES {
        return Err(Failure::new(
            Code::ResourceLimit,
            "reply exceeds the message bound",
        ));
    }
    Ok(bytes)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportResult {
    pub index: u32,
    pub media: Option<U64>,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "protocol/move_track.rs"]
mod move_track_tests;

#[cfg(test)]
#[path = "protocol/seek.rs"]
mod seek_tests;
