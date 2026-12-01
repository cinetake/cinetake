//! Timeline data: tracks, clips and markers, plus all editing operations.
//!
//! Tracks are stored bottom-up: `tracks[0]` is the lowest layer; higher tracks are
//! composited on top. Clips on a track are kept sorted by start time and never overlap.

use serde::{Deserialize, Serialize};

use crate::animation::Animatable;
use crate::annotation::Annotation;
use crate::audio::{AudioEffects, ChannelMode, Ducking};
use crate::background::Background;
use crate::cursor_effects::CursorEffects;
use crate::effects::VisualEffects;
use crate::media::MediaId;
use crate::speed::Speed;
use crate::time::{FrameRate, Time};
use crate::transition::{EdgeTransitions, Transition};

mod batch_move;
mod clipboard_audio;
mod gaps;
pub use gaps::{next_point, previous_point};
mod groups;
mod ids;
mod links;
mod loading;
mod markers;
mod range_speed;
mod recordings;
mod speed;
mod sync_groups;
mod track_settings;
pub use groups::{CompositionExtract, Group, MAX_GROUP_DEPTH};
pub use markers::{ClipMarker, MarkerAddress, ResolvedMarker, ResolvedMarkerRef};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClipId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TrackId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MarkerId(pub u64);

/// The recording (source clock) clips come from, see [`Clip::link`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LinkId(pub u64);

/// Clips that play on one clock and are edited as one (see [`Clip::sync_group`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SyncGroupId(pub u64);

/// A user-created set of clips edited together in one local timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EditLinkId(pub u64);

/// Default length of clips without intrinsic duration (images, colors).
pub const DEFAULT_STILL_DURATION: Time = Time::from_millis(5_000);

/// Shortest clip the editor allows.
pub const MIN_CLIP_DURATION: Time = Time::from_millis(1);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ClipSource {
    /// A media file; `None` streams are not used by this clip (e.g. after detaching audio).
    Media {
        media: MediaId,
        video_stream: Option<usize>,
        audio_stream: Option<usize>,
    },
    /// A solid color matte (RGBA).
    Color([u8; 4]),
    /// Text, shape, arrow or region effect.
    Annotation(Box<Annotation>),
    /// Embedded, validated paths with independent fill and stroke colors.
    Svg(std::sync::Arc<crate::svg::SvgArtwork>),
    /// Self-contained shape layers evaluated on their animation's frame grid.
    Lottie(std::sync::Arc<crate::lottie::LottieArtwork>),
    /// A procedural (optionally animated) background covering the canvas.
    Background(Background),
    /// An independently editable timeline on the project canvas. Its time is the
    /// containing clip's source clock; media identifiers refer to the root project.
    Group(Box<Group>),
}

impl ClipSource {
    pub fn media_id(&self) -> Option<MediaId> {
        match self {
            ClipSource::Media { media, .. } => Some(*media),
            ClipSource::Color(_)
            | ClipSource::Annotation(_)
            | ClipSource::Svg(_)
            | ClipSource::Lottie(_)
            | ClipSource::Background(_)
            | ClipSource::Group(_) => None,
        }
    }

    pub fn has_video(&self) -> bool {
        match self {
            ClipSource::Media { video_stream, .. } => video_stream.is_some(),
            ClipSource::Color(_)
            | ClipSource::Annotation(_)
            | ClipSource::Svg(_)
            | ClipSource::Lottie(_)
            | ClipSource::Background(_)
            | ClipSource::Group(_) => true,
        }
    }

    pub fn has_audio(&self) -> bool {
        if let Self::Group(group) = self {
            return group.timeline.clips_recursive().iter().any(|c| {
                matches!(
                    c.source,
                    Self::Media {
                        audio_stream: Some(_),
                        ..
                    }
                )
            });
        }
        matches!(
            self,
            ClipSource::Media {
                audio_stream: Some(_),
                ..
            }
        )
    }
}

/// One end of a clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Start,
    End,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: ClipId,
    /// Position on the timeline.
    pub start: Time,
    /// Length on the timeline.
    pub duration: Time,
    pub source: ClipSource,
    /// Offset into the source where the clip begins.
    pub source_in: Time,
    /// Usable length of the source (`None`: unlimited, e.g. images and colors).
    pub source_len: Option<Time>,
    /// How fast the media plays (see [`Speed`]); [`Speed::STILL`] shows the frame at
    /// `source_in` for the whole clip (freeze frame or held frame).
    #[serde(default, skip_serializing_if = "Speed::is_normal")]
    pub speed: Speed,
    /// The recording the clip comes from (its source clock): the parts of a recording
    /// share it, and so do their pieces, stills and detached sounds; copies get one of
    /// their own. Which clips are edited together is the [`Clip::sync_group`]; a clip
    /// with a link never pairs with others through the file rule of
    /// [`Timeline::linked_partners`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<LinkId>,
    /// The clips edited with this one (see [`Timeline::edit_group_ids`]) and changing
    /// speed with it (see [`Timeline::linked_partners`]): the parts of a recording, the
    /// stills one Freeze Frame or Hold First Frame made of them, a sound detached from
    /// one of them. They start together at the same media time and speed; their lengths
    /// may differ. The edit that changes it decides it, and it is saved; files of
    /// version 8 and older derive it once from [`Clip::link`] when they are loaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_group: Option<SyncGroupId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit_link: Option<EditLinkId>,
    /// Unlink opts out of automatic same-media/recording speed partners.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_sync_disabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<ClipMarker>,
    #[serde(default)]
    pub transform: Transform,
    /// Persistent layout editing metadata; ordinary transform keys render it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed_layout: Option<crate::timed_layout::Recipe>,
    #[serde(default)]
    pub audio: AudioProps,
    #[serde(default, skip_serializing_if = "EdgeTransitions::is_empty")]
    pub transitions: EdgeTransitions,
    /// How the recorded cursor is drawn (clips of recordings with cursor data).
    #[serde(default, skip_serializing_if = "CursorEffects::is_default")]
    pub cursor: CursorEffects,
    /// Color, shape and frame effects of visual clips.
    #[serde(default, skip_serializing_if = "VisualEffects::is_empty")]
    pub effects: VisualEffects,
}

/// Placement of a visual clip on the canvas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transform {
    /// Offset of the clip's centre from the canvas centre, in canvas pixels.
    pub position: Animatable<[f32; 2]>,
    /// Uniform scale relative to the clip's fitted size (1.0 = fits the canvas).
    pub scale: Animatable<f32>,
    /// Clockwise rotation in degrees.
    pub rotation: Animatable<f32>,
    /// 0 (transparent) ..= 1 (opaque).
    pub opacity: Animatable<f32>,
    /// Crop as fractions of the source size: left, top, right, bottom.
    #[serde(with = "crate::animation::crop")]
    pub crop: Animatable<[f32; 4]>,
    /// Unzoomed scale and position, stored when a zoom & pan animation of `scale` and
    /// `position` is created (see [`crate::zoom::rest_transform`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom_rest: Option<crate::zoom::ZoomRest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub behaviors: Vec<crate::behavior::Behavior>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_path: Option<crate::motion::MotionPath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_pin: Option<crate::motion::CornerPin>,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            position: Animatable::constant([0.0, 0.0]),
            scale: Animatable::constant(1.0),
            rotation: Animatable::constant(0.0),
            opacity: Animatable::constant(1.0),
            crop: Animatable::constant([0.0; 4]),
            zoom_rest: None,
            behaviors: Vec::new(),
            motion_path: None,
            corner_pin: None,
        }
    }
}

impl Transform {
    /// Shifts all keyframes by `delta`; the zoom rest holds no times.
    fn shift(&mut self, delta: Time) {
        self.position.shift(delta);
        self.scale.shift(delta);
        self.rotation.shift(delta);
        self.opacity.shift(delta);
        self.crop.shift(delta);
        for behavior in &mut self.behaviors {
            behavior.progress.shift(delta);
        }
        if let Some(path) = &mut self.motion_path {
            path.progress.shift(delta);
        }
        if let Some(pin) = &mut self.corner_pin {
            for point in &mut pin.points {
                point.shift(delta);
            }
        }
    }

    /// Maps all keyframe times through `f` (monotonic); the zoom rest holds no times.
    fn map_times(&mut self, f: impl Fn(Time) -> Time) {
        self.position.map_times(&f);
        self.scale.map_times(&f);
        self.rotation.map_times(&f);
        self.opacity.map_times(&f);
        self.crop.map_times(&f);
        for behavior in &mut self.behaviors {
            behavior.progress.map_times(&f);
        }
        if let Some(path) = &mut self.motion_path {
            path.progress.map_times(&f);
        }
        if let Some(pin) = &mut self.corner_pin {
            for point in &mut pin.points {
                point.map_times(&f);
            }
        }
    }

    /// [`Animatable::cut_out`] on every property.
    fn cut_out(&mut self, from: Time, to: Time) {
        self.position.cut_out(from, to);
        self.scale.cut_out(from, to);
        self.rotation.cut_out(from, to);
        self.opacity.cut_out(from, to);
        crate::animation::crop::cut_out(&mut self.crop, from, to);
        for behavior in &mut self.behaviors {
            behavior.progress.cut_out(from, to);
        }
        if let Some(path) = &mut self.motion_path {
            path.progress.cut_out(from, to);
        }
        if let Some(pin) = &mut self.corner_pin {
            for point in &mut pin.points {
                point.cut_out(from, to);
            }
        }
    }

    /// Samples the new animation clocks at a range boundary before mapping its time.
    fn split_motion_at(&mut self, at: Time) {
        crate::animation::crop::split(&mut self.crop, at);
        for behavior in &mut self.behaviors {
            behavior.progress.split_at(at);
        }
        if let Some(path) = &mut self.motion_path {
            path.progress.split_at(at);
        }
        if let Some(pin) = &mut self.corner_pin {
            for point in &mut pin.points {
                point.split_at(at);
            }
        }
    }

    /// Keeps motion clocks attached to content when a hold inserts time, or a cut
    /// removes it. A hold begins one tick before the insertion boundary.
    fn prepare_motion_shift(&mut self, at: Time, delta: Time) {
        crate::animation::crop::prepare_shift(&mut self.crop, at, delta);
        fn prepare<T: crate::Lerp + PartialEq>(value: &mut Animatable<T>, at: Time, delta: Time) {
            if delta > Time::ZERO {
                let held = value.at(at);
                value.split_at(at);
                value.split_at(at - Time(1));
                if let Some(key) = value
                    .keyframes
                    .iter_mut()
                    .find(|key| key.time == at - Time(1))
                {
                    key.value = held;
                    key.easing = crate::Easing::Hold;
                }
            } else if delta < Time::ZERO {
                value.split_at(at + delta);
                value.split_at(at);
            }
        }
        for behavior in &mut self.behaviors {
            prepare(&mut behavior.progress, at, delta);
        }
        if let Some(path) = &mut self.motion_path {
            prepare(&mut path.progress, at, delta);
        }
        if let Some(pin) = &mut self.corner_pin {
            for point in &mut pin.points {
                prepare(point, at, delta);
            }
        }
    }

    /// Transform including behaviors and a motion path; the path adds to position.
    pub fn evaluated(&self, local: Time) -> EvaluatedTransform {
        let effect = crate::behavior::sample(&self.behaviors, local);
        let mut position = self.position.at(local);
        let path = self
            .motion_path
            .as_ref()
            .map_or([0.0; 2], |path| path.at(local));
        for axis in 0..2 {
            position[axis] += path[axis] + effect.offset[axis];
        }
        EvaluatedTransform {
            position,
            scale: self.scale.at(local) * effect.scale,
            rotation: self.rotation.at(local),
            opacity: self.opacity.at(local) * effect.opacity,
            crop: self.crop.at(local),
            text: effect.text,
        }
    }

    /// The transform as it is at clip-relative time `local`, without animation: what a
    /// still of that moment shows. The crop is sampled; the zoom rest is dropped, as
    /// nothing is animated any more.
    pub fn baked_at(&self, local: Time) -> Transform {
        let evaluated = self.evaluated(local);
        Transform {
            position: Animatable::constant(evaluated.position),
            scale: Animatable::constant(evaluated.scale),
            rotation: Animatable::constant(evaluated.rotation),
            opacity: Animatable::constant(evaluated.opacity),
            crop: Animatable::constant(evaluated.crop),
            zoom_rest: None,
            behaviors: Vec::new(),
            motion_path: None,
            corner_pin: self
                .corner_pin
                .as_ref()
                .map(|pin| crate::motion::CornerPin {
                    points: pin.at(local).map(Animatable::constant),
                }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EvaluatedTransform {
    pub position: [f32; 2],
    pub scale: f32,
    pub rotation: f32,
    pub opacity: f32,
    pub crop: [f32; 4],
    pub text: f32,
}

/// Audio settings of a clip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioProps {
    /// Linear gain (1.0 = unchanged); keyframes form the volume envelope.
    pub volume: Animatable<f32>,
    /// Length of the fade in from the clip start (zero = none).
    #[serde(skip_serializing_if = "Time::is_zero")]
    pub fade_in: Time,
    /// Length of the fade out to the clip end (zero = none).
    #[serde(skip_serializing_if = "Time::is_zero")]
    pub fade_out: Time,
    #[serde(skip_serializing_if = "AudioEffects::is_empty")]
    pub effects: AudioEffects,
    /// Pitch change in semitones (up to [`MAX_PITCH`] up or down), independent of the
    /// speed.
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub pitch: f32,
    /// Keeps the pitch when the clip plays faster or slower (time stretching); off, the
    /// pitch rises and falls with the speed like a tape.
    #[serde(skip_serializing_if = "is_true")]
    pub keep_pitch: bool,
    /// Which source channels play on the left and right, before the effects (format
    /// 46 and later).
    #[serde(skip_serializing_if = "ChannelMode::is_stereo")]
    pub channels: ChannelMode,
}

impl AudioProps {
    /// Whether it uses a setting of format 46: a channel mapping or the equalizer.
    pub fn uses_channels_or_equalizer(&self) -> bool {
        !self.channels.is_stereo() || self.effects.equalizer.is_some()
    }
}

/// Largest pitch change in semitones, up or down.
pub const MAX_PITCH: f32 = 12.0;

fn is_zero_f32(value: &f32) -> bool {
    *value == 0.0
}

fn is_true(value: &bool) -> bool {
    *value
}

impl Default for AudioProps {
    fn default() -> Self {
        Self {
            volume: Animatable::constant(1.0),
            fade_in: Time::ZERO,
            fade_out: Time::ZERO,
            effects: AudioEffects::default(),
            pitch: 0.0,
            keep_pitch: true,
            channels: ChannelMode::Stereo,
        }
    }
}

impl Clip {
    /// A clip with default transform and audio settings.
    pub fn new(
        start: Time,
        duration: Time,
        source: ClipSource,
        source_in: Time,
        source_len: Option<Time>,
    ) -> Self {
        Self {
            id: ClipId(0),
            start,
            duration,
            source,
            source_in,
            source_len,
            speed: Speed::NORMAL,
            link: None,
            sync_group: None,
            edit_link: None,
            auto_sync_disabled: false,
            name: None,
            markers: Vec::new(),
            transform: Transform::default(),
            timed_layout: None,
            audio: AudioProps::default(),
            transitions: EdgeTransitions::default(),
            cursor: CursorEffects::default(),
            effects: VisualEffects::default(),
        }
    }

    /// Re-bases keyframes after the clip start moved by `delta` (positive = later).
    fn rebase_animations(&mut self, delta: Time) {
        self.transform.shift(-delta);
        self.audio.volume.shift(-delta);
        if let ClipSource::Annotation(annotation) = &mut self.source {
            annotation.shift(-delta);
        }
    }

    /// Multiplies all keyframe times of transform and volume by `old / new` (rounded),
    /// so after a speed change the animations stay on the same picture and sound (a
    /// zoom on a click keeps hitting the click).
    fn rescale_animations(&mut self, old: Speed, new: Speed) {
        if old == new || old.is_still() || new.is_still() {
            return;
        }
        let (old, new) = (i128::from(old.ppm()), i128::from(new.ppm()));
        let scale = |t: Time| {
            // Rounded half away from zero, so times before the start mirror later ones.
            let n = i128::from(t.ticks()) * old;
            let magnitude = (n.abs() + new / 2) / new;
            Time((if n < 0 { -magnitude } else { magnitude }) as i64)
        };
        self.transform.map_times(scale);
        self.audio.volume.map_times(scale);
        if let ClipSource::Annotation(annotation) = &mut self.source {
            annotation.map_times(scale);
        }
    }

    pub fn end(&self) -> Time {
        self.start + self.duration
    }

    /// Whether the clip covers time `t` (start inclusive, end exclusive).
    pub fn contains(&self, t: Time) -> bool {
        self.start <= t && t < self.end()
    }

    pub fn overlaps(&self, start: Time, end: Time) -> bool {
        self.start < end && start < self.end()
    }

    /// Source position shown at timeline time `t` (also outside the clip: transitions
    /// show material beyond the cut): `source_in + floor((t − start) · speed)`.
    pub fn source_time(&self, t: Time) -> Time {
        self.source_in + self.speed.source_len(t - self.start)
    }

    /// Length of the media the clip plays (`duration` at normal speed, zero for stills).
    pub fn source_span(&self) -> Time {
        self.speed.source_len(self.duration)
    }

    /// Media time where the clip stops playing (exclusive).
    pub fn source_out(&self) -> Time {
        self.source_in + self.source_span()
    }

    /// First timeline time at which media time `s` plays:
    /// `start + ceil((s − source_in) / speed)`. `None` for stills.
    pub fn timeline_time(&self, s: Time) -> Option<Time> {
        self.speed
            .timeline_len(s - self.source_in)
            .map(|d| self.start + d)
    }

    /// Whether the clip shows one frame of its media for its whole length.
    pub fn is_still(&self) -> bool {
        self.speed.is_still()
    }

    /// Whether the clip has a known source duration and a moving source clock.
    fn is_timed_media(&self) -> bool {
        matches!(
            self.source,
            ClipSource::Media { .. } | ClipSource::Group(_) | ClipSource::Lottie(_)
        ) && self.source_len.is_some()
    }

    /// Whether the clip's media can play at another speed: video or audio files with a
    /// known length that are not stills.
    pub fn can_change_speed(&self) -> bool {
        self.is_timed_media() && !self.is_still()
    }

    /// Whether the clip can hold one frame of its timed visual source.
    pub fn can_be_still(&self) -> bool {
        self.is_timed_media() && self.source.has_video()
    }

    /// Whether a frame of the clip can be frozen or held (Freeze Frame, Hold First/Last
    /// Frame): a video file that is not a still.
    pub fn can_hold_frame(&self) -> bool {
        self.can_be_still() && !self.is_still()
    }

    /// Whether the mixer must retime this clip's audio (changed speed or pitch).
    pub fn retimes_audio(&self) -> bool {
        self.source.has_audio() && (!self.speed.is_normal() || self.audio.pitch != 0.0)
    }

    /// Timeline time of the clip's first frame of `rate` (`Start`: the first frame
    /// boundary in it) or last one (`End`: the boundary before its end), clamped into
    /// the clip.
    fn edge_time(&self, edge: Edge, rate: FrameRate) -> Time {
        let t = match edge {
            Edge::Start => rate.snap_ceil(self.start),
            Edge::End => rate.snap_floor(self.end() - Time(1)),
        };
        t.clamp(self.start, (self.end() - Time(1)).max(self.start))
    }

    /// Media time of the frame the clip shows on its first or last frame of `rate`:
    /// what a frame held at that edge shows.
    pub fn edge_frame(&self, edge: Edge, rate: FrameRate) -> Time {
        self.source_time(self.edge_time(edge, rate))
    }

    /// How far the start can move back before the media begins: `None` when unlimited
    /// (stills, pictures, colors, …).
    fn media_before(&self) -> Option<Time> {
        self.source_len?;
        self.speed.timeline_len_floor(self.source_in)
    }

    /// Longest duration the source allows from the current in point at the clip's
    /// speed (`None`: unlimited, as for stills).
    fn max_duration(&self) -> Option<Time> {
        if self.is_still() {
            return None;
        }
        self.source_len
            .and_then(|len| self.speed.max_timeline_len(len - self.source_in))
    }

    /// Repairs what a project file may hold although the editor never creates it: a
    /// speed on a clip that cannot have one, a still with sound, a pitch or equalizer
    /// setting out of range, a clip that reads past the end of its media. Returns
    /// whether anything changed.
    fn sanitize(&mut self) -> Result<bool, String> {
        let before = self.clone();
        let allowed = if self.speed.is_normal() {
            true
        } else if self.is_still() {
            self.can_be_still()
        } else {
            self.can_change_speed()
        };
        if !allowed {
            self.speed = Speed::NORMAL;
        }
        if self.is_still()
            && let ClipSource::Media { audio_stream, .. } = &mut self.source
        {
            // Stills are silent.
            *audio_stream = None;
        }
        self.audio.pitch = if self.audio.pitch.is_nan() {
            0.0
        } else {
            self.audio.pitch.clamp(-MAX_PITCH, MAX_PITCH)
        };
        if let Some(equalizer) = &mut self.audio.effects.equalizer {
            *equalizer = equalizer.sanitized();
        }
        loading::fit_source(self)?;
        Ok(*self != before)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: TrackId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Optional editor row height in logical points; default heights stay omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u16>,
    #[serde(default)]
    pub locked: bool,
    /// Video of this track is not rendered.
    #[serde(default)]
    pub hidden: bool,
    /// Keeps this track in the output frame when the composition camera moves.
    #[serde(default, skip_serializing_if = "is_false")]
    pub camera_exempt: bool,
    /// Audio of this track is not played.
    #[serde(default)]
    pub muted: bool,
    /// Clips are kept gapless, starting at zero.
    #[serde(default)]
    pub magnetic: bool,
    /// Linear gain of the whole track (1.0 = unchanged).
    #[serde(default = "unit_gain", skip_serializing_if = "is_unit_gain")]
    pub volume: f32,
    /// Lowers this track while speech plays on tracks without ducking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ducking: Option<Ducking>,
    pub clips: Vec<Clip>,
}

fn unit_gain() -> f32 {
    1.0
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_unit_gain(gain: &f32) -> bool {
    *gain == 1.0
}

impl Track {
    pub fn new(id: TrackId) -> Self {
        Self {
            id,
            name: None,
            height: None,
            locked: false,
            hidden: false,
            camera_exempt: false,
            muted: false,
            magnetic: false,
            volume: 1.0,
            ducking: None,
            clips: Vec::new(),
        }
    }

    pub fn end(&self) -> Time {
        self.clips.last().map_or(Time::ZERO, Clip::end)
    }

    pub fn clip_at(&self, t: Time) -> Option<&Clip> {
        self.clips.iter().find(|c| c.contains(t))
    }

    /// True when `[start, end)` is free, ignoring the clips in `ignore`.
    pub fn is_free(&self, start: Time, end: Time, ignore: &[ClipId]) -> bool {
        self.clips
            .iter()
            .filter(|c| !ignore.contains(&c.id))
            .all(|c| !c.overlaps(start, end))
    }

    fn sort(&mut self) {
        self.clips.sort_by_key(|c| c.start);
    }

    /// The transition between clip `index` and the next one, if both are visual, their
    /// edges touch and both carry a transition (the outgoing clip's settings apply).
    /// It never lasts longer than either clip, so neither is drawn after its neighbour
    /// has ended (edits and loading keep the stored lengths within that; this also
    /// covers tracks assembled directly).
    pub fn transition_between(&self, index: usize) -> Option<Transition> {
        let a = self.clips.get(index)?;
        let b = self.clips.get(index + 1)?;
        if !forms_pair(a, b) {
            return None;
        }
        a.transitions.end.map(|mut t| {
            t.duration = t.duration.min(a.duration).min(b.duration);
            t
        })
    }

    /// Packs clips gaplessly from zero (magnetic tracks).
    fn compact(&mut self) {
        self.sort();
        let mut t = Time::ZERO;
        for clip in &mut self.clips {
            clip.start = t;
            t = clip.end();
        }
    }

    /// Re-applies the rules of [`Timeline::set_transition`] after clips were moved,
    /// trimmed, split or added, and after loading: clips without video carry no
    /// transitions, both edges of a transition between clips are identical (the
    /// outgoing clip's settings apply), and the transitions of a clip fit into it.
    /// When they no longer do, they all shrink in proportion to their lengths (see
    /// [`Share`]); a transition between clips takes the smaller share of the two, so
    /// it fits into both. A transition with less than [`MIN_CLIP_DURATION`] left is
    /// removed. Transitions that fit stay as they are.
    fn fit_transitions(&mut self) {
        for clip in &mut self.clips {
            if !clip.source.has_video() {
                // Transitions are visual.
                clip.transitions = EdgeTransitions::default();
            }
        }
        let paired: Vec<bool> = self
            .clips
            .windows(2)
            .map(|pair| forms_pair(&pair[0], &pair[1]))
            .collect();
        for (i, _) in paired.iter().enumerate().filter(|(_, paired)| **paired) {
            self.clips[i + 1].transitions.start = self.clips[i].transitions.end;
        }
        // Taken before any edge changes, so no clip is fitted at another's expense.
        let shares: Vec<Share> = self.clips.iter().map(Share::of).collect();
        for i in 0..self.clips.len() {
            // A start edge shared with the previous clip was fitted as that clip's end.
            if !(i > 0 && paired[i - 1]) {
                let start = &mut self.clips[i].transitions.start;
                *start = shrink(*start, &shares[i..=i]);
            }
            let paired_after = paired.get(i) == Some(&true);
            let end_shares = if paired_after {
                &shares[i..=i + 1]
            } else {
                &shares[i..=i]
            };
            let end = shrink(self.clips[i].transitions.end, end_shares);
            self.clips[i].transitions.end = end;
            if paired_after {
                self.clips[i + 1].transitions.start = end;
            }
        }
    }

    fn normalize(&mut self) {
        if self.magnetic {
            self.compact();
        } else {
            self.sort();
        }
        self.fit_transitions();
    }
}

/// Whether the end of `a` and the start of `b` can form one transition between the
/// clips: they touch and both are visual.
fn can_pair(a: &Clip, b: &Clip) -> bool {
    a.end() == b.start && a.source.has_video() && b.source.has_video()
}

/// Whether the end of `a` and the start of `b` form a transition between the clips.
fn forms_pair(a: &Clip, b: &Clip) -> bool {
    can_pair(a, b) && a.transitions.end.is_some() && b.transitions.start.is_some()
}

/// Length of the transition at an edge (zero without one).
fn edge_length(transition: Option<Transition>) -> Time {
    transition.map_or(Time::ZERO, |t| t.duration)
}

/// A transition length limited to `room`, but never shorter than a clip may be;
/// `None` when not even that fits.
fn fit_into(duration: Time, room: Time) -> Option<Time> {
    (room >= MIN_CLIP_DURATION).then(|| duration.clamp(MIN_CLIP_DURATION, room))
}

/// How much of its length each transition of a clip keeps: all of it while the
/// transitions fit into the clip together, otherwise the same fraction for each, so
/// that they fill the clip (a transition between clips counts fully on both).
#[derive(Debug, Clone, Copy)]
struct Share {
    /// Length of the clip.
    room: i128,
    /// Length of its transitions.
    total: i128,
}

impl Share {
    fn of(clip: &Clip) -> Self {
        let length = |t: Option<Transition>| i128::from(edge_length(t).ticks().max(0));
        Self {
            room: i128::from(clip.duration.ticks().max(0)),
            total: length(clip.transitions.start) + length(clip.transitions.end),
        }
    }

    /// What is kept of `length` (rounded down, so the parts never exceed the clip).
    fn apply(self, length: Time) -> Time {
        if self.total <= self.room {
            length
        } else {
            Time((i128::from(length.ticks()) * self.room / self.total) as i64)
        }
    }
}

/// `transition` shortened to the smallest of `shares`; `None` when less than
/// [`MIN_CLIP_DURATION`] is left.
fn shrink(transition: Option<Transition>, shares: &[Share]) -> Option<Transition> {
    let mut t = transition?;
    t.duration = shares.iter().map(|share| share.apply(t.duration)).min()?;
    (t.duration >= MIN_CLIP_DURATION).then_some(t)
}

/// Reads the tracks of a saved timeline with their transitions fitted to the clips,
/// as projects saved by older versions may hold transitions longer than their clips.
/// Clips that a hand-edited file may have broken are repaired (see
/// [`Clip::sanitize`]): a file never fails to load on what can be repaired.
fn fitted_tracks<'de, D>(deserializer: D) -> Result<Vec<Track>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let mut tracks = Vec::<Track>::deserialize(deserializer)?;
    for track in &mut tracks {
        let mut repaired = false;
        for clip in &mut track.clips {
            repaired |= clip.sanitize().map_err(serde::de::Error::custom)?;
        }
        loading::finish_track(track, repaired).map_err(serde::de::Error::custom)?;
    }
    Ok(tracks)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub id: MarkerId,
    pub time: Time,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum EditError {
    #[error(transparent)]
    Camera(#[from] crate::camera::CameraError),
    #[error(transparent)]
    ReplacedMedia(#[from] crate::media_replacement::MediaReplacementError),
    #[error("a copied media source cannot be identified")]
    ClipboardMedia,
    #[error("the mask track must accompany the copied clip")]
    ClipboardMatte,
    #[error("the target position is occupied")]
    Overlap,
    #[error("the track is locked")]
    Locked,
    #[error("item not found")]
    NotFound,
    #[error("the source media is not long enough")]
    SourceTooShort,
    #[error("invalid time or duration")]
    InvalidTime,
    #[error("nothing to do")]
    Nothing,
    #[error("clips can play at 0.1× to 10×")]
    SpeedOutOfRange,
    #[error("group operation cannot preserve the result: {0}")]
    UnsupportedGroup(String),
}

pub type EditResult<T> = Result<T, EditError>;

/// Location of a clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipRef {
    pub track: usize,
    pub index: usize,
}

/// A copied set of clips with positions relative to the earliest one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClipboardContent {
    /// (relative track offset from the lowest copied track, clip with start relative to the range start)
    pub clips: Vec<(usize, Clip)>,
    /// Subtitle portions on the same relative clock as the clips.
    pub captions: Vec<crate::captions::Caption>,
    /// Source metadata retained by the editor across media-bin cleanup and Undo.
    pub media: Vec<crate::MediaItem>,
    /// Original paths of explicitly relinked sources. Local to this editor session.
    pub media_origins: std::collections::HashMap<crate::MediaId, std::path::PathBuf>,
    pub duration: Time,
    /// Original local TrackIds for the relative offsets actually present in clips.
    /// Runtime-only ownership metadata; an absent or ambiguous map never guesses.
    pub source_tracks: Vec<(usize, TrackId)>,
    /// The caller proves this temporary clipboard was copied synchronously from
    /// the same destination timeline. Only then may uncopied local sources survive.
    /// Ordinary stored clipboards must keep this false, including after Undo/load.
    pub preserve_external_audio_sources: bool,
    /// An editor can also prove that a stored clipboard still belongs to the
    /// same timeline and history branch when retaining an external mask track.
    pub preserve_external_matte_sources: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Timeline {
    #[serde(deserialize_with = "fitted_tracks")]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub markers: Vec<Marker>,
    #[serde(
        default,
        skip_serializing_if = "crate::captions::CaptionTrack::is_empty"
    )]
    pub captions: crate::captions::CaptionTrack,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<crate::camera::CompositionCamera>,
    /// Next identifier for tracks, clips and markers.
    #[serde(default)]
    next_id: u64,
    /// Pending identities belong to this runtime branch, not serialized content.
    #[serde(skip)]
    issued_ids: ids::Reservations,
}

impl Timeline {
    fn caption_tracks(&self) -> Option<Vec<Track>> {
        (!self.captions.cues.is_empty()).then(|| self.tracks.clone())
    }

    fn sync_caption_tracks(&mut self, before: Option<Vec<Track>>) {
        if let Some(before) = before {
            self.captions.follow_clips(&before, &self.tracks);
        }
    }

    /// A timeline with `tracks` empty tracks.
    pub fn with_tracks(tracks: usize) -> Self {
        let mut timeline = Timeline::default();
        for _ in 0..tracks {
            timeline.add_track(timeline.tracks.len());
        }
        timeline
    }

    fn next_id(&mut self) -> u64 {
        self.allocate_id()
    }

    /// Never hands out an id that a loaded file already uses: a counter still at zero
    /// (a stripped or hand-made file) starts above every id in use, without handing
    /// one out.
    fn ensure_next_id(&mut self) {
        if self.next_id == 0 {
            let max_clip = self
                .tracks
                .iter()
                .flat_map(|t| &t.clips)
                .flat_map(|c| {
                    [
                        Some(c.id.0),
                        c.link.map(|l| l.0),
                        c.sync_group.map(|g| g.0),
                        c.edit_link.map(|l| l.0),
                    ]
                })
                .flatten()
                .max()
                .unwrap_or(0);
            let max_track = self.tracks.iter().map(|t| t.id.0).max().unwrap_or(0);
            let max_marker = self.markers.iter().map(|m| m.id.0).max().unwrap_or(0);
            self.next_id = max_clip.max(max_track).max(max_marker);
        }
    }

    pub fn new_clip_id(&mut self) -> ClipId {
        ClipId(self.next_id())
    }

    /// A link no clip uses yet, for the clips of one recording.
    pub fn new_link_id(&mut self) -> LinkId {
        LinkId(self.next_id())
    }

    /// A sync group no clip uses yet, for clips that play on one clock and are edited
    /// as one (see [`Clip::sync_group`]).
    pub fn new_sync_group_id(&mut self) -> SyncGroupId {
        SyncGroupId(self.next_id())
    }

    /// End of the last clip on any track.
    pub fn end(&self) -> Time {
        self.tracks
            .iter()
            .map(Track::end)
            .max()
            .unwrap_or(Time::ZERO)
            .max(self.captions.end())
    }

    /// The same end as [`Self::end`], if every last clip's end is representable.
    pub fn checked_end(&self) -> Option<Time> {
        let mut tracks_end: Option<Time> = None;
        for track in &self.tracks {
            let end = if let Some(clip) = track.clips.last() {
                Time::from_ticks(clip.start.ticks().checked_add(clip.duration.ticks())?)
            } else {
                Time::ZERO
            };
            // Preserve negative saved ends until an actual zero or later end wins.
            tracks_end = Some(tracks_end.map_or(end, |previous| previous.max(end)));
        }
        Some(tracks_end.unwrap_or(Time::ZERO).max(self.captions.end()))
    }

    pub fn find(&self, id: ClipId) -> Option<ClipRef> {
        self.tracks.iter().enumerate().find_map(|(track, t)| {
            t.clips
                .iter()
                .position(|c| c.id == id)
                .map(|index| ClipRef { track, index })
        })
    }

    pub fn clip(&self, id: ClipId) -> Option<&Clip> {
        self.find(id).map(|r| &self.tracks[r.track].clips[r.index])
    }

    fn clip_mut(&mut self, id: ClipId) -> Option<&mut Clip> {
        let r = self.find(id)?;
        Some(&mut self.tracks[r.track].clips[r.index])
    }

    pub fn track_index(&self, id: TrackId) -> Option<usize> {
        self.tracks.iter().position(|t| t.id == id)
    }

    pub fn all_clip_ids(&self) -> Vec<ClipId> {
        self.tracks
            .iter()
            .flat_map(|t| t.clips.iter().map(|c| c.id))
            .collect()
    }

    /// Clips that cover `t` on unlocked tracks.
    pub fn clips_at(&self, t: Time) -> Vec<ClipId> {
        self.tracks
            .iter()
            .filter(|tr| !tr.locked)
            .filter_map(|tr| tr.clip_at(t).map(|c| c.id))
            .collect()
    }

    // ---------------------------------------------------------------- tracks

    /// Inserts an empty track at `index` (0 = bottom) and returns its id.
    pub fn add_track(&mut self, index: usize) -> TrackId {
        let id = TrackId(self.next_id());
        let index = index.min(self.tracks.len());
        self.tracks.insert(index, Track::new(id));
        id
    }

    pub fn remove_track(&mut self, index: usize) -> EditResult<Track> {
        let track = self.tracks.get(index).ok_or(EditError::NotFound)?;
        if track.locked {
            return Err(EditError::Locked);
        }
        let removed = self.tracks.remove(index);
        for clip in self.tracks.iter_mut().flat_map(|track| &mut track.clips) {
            clip.remap_audio_source(|id| (id != removed.id).then_some(id));
        }
        // A group may be left with one member.
        self.settle_sync_groups();
        Ok(removed)
    }

    pub fn move_track(&mut self, from: usize, to: usize) -> EditResult<()> {
        if from >= self.tracks.len() || to >= self.tracks.len() {
            return Err(EditError::NotFound);
        }
        let track = self.tracks.remove(from);
        self.tracks.insert(to, track);
        Ok(())
    }

    /// Turns packing on or off. A locked track keeps its clips where they are, so its
    /// setting stays as it is (`Locked`).
    fn set_magnetic_single(&mut self, index: usize, magnetic: bool) -> EditResult<()> {
        let caption_tracks = self.caption_tracks();
        let track = self.unlocked(index)?;
        track.magnetic = magnetic;
        track.normalize();
        self.sync_caption_tracks(caption_tracks);
        Ok(())
    }

    /// Removes trailing empty tracks above `keep` tracks (housekeeping after moves).
    pub fn trim_empty_tracks(&mut self, keep: usize) {
        while self.tracks.len() > keep
            && self.tracks.last().is_some_and(|t| {
                t.clips.is_empty()
                    && !t.locked
                    && !self.references_audio_track(t.id)
                    && !self
                        .tracks
                        .iter()
                        .flat_map(|track| &track.clips)
                        .any(|clip| {
                            clip.effects.matte.is_some_and(|matte| {
                                matte.source == crate::matte::MatteSource::Track(t.id)
                            })
                        })
            })
        {
            self.tracks.pop();
        }
    }

    fn unlocked(&mut self, index: usize) -> EditResult<&mut Track> {
        let track = self.tracks.get_mut(index).ok_or(EditError::NotFound)?;
        if track.locked {
            return Err(EditError::Locked);
        }
        Ok(track)
    }

    // ---------------------------------------------------------------- clips

    /// Places a clip on a track. On magnetic tracks the clip is inserted at the gap
    /// nearest to `start` and later clips move right; elsewhere the spot must be free.
    fn insert_clip_single(&mut self, track: usize, mut clip: Clip) -> EditResult<ClipId> {
        let caption_tracks = self.caption_tracks();
        if clip.duration < MIN_CLIP_DURATION || clip.start < Time::ZERO {
            return Err(EditError::InvalidTime);
        }
        if clip.max_duration().is_some_and(|max| clip.duration > max) {
            return Err(EditError::SourceTooShort);
        }
        let destination = self.tracks.get(track).ok_or(EditError::NotFound)?;
        if destination.locked {
            return Err(EditError::Locked);
        }
        // On a packed track the last edge moves even for an insertion at zero.
        let start = if destination.magnetic {
            destination.end()
        } else {
            clip.start
        };
        start
            .checked_add(clip.duration)
            .ok_or(EditError::InvalidTime)?;
        if clip.id.0 == 0 || self.find(clip.id).is_some() {
            clip.id = ClipId(self.allocate_id_avoiding(Some(&clip)));
        }
        let id = clip.id;
        let t = &mut self.tracks[track];
        if t.magnetic {
            // Insert before the first clip whose midpoint lies after `start`.
            let pos = t
                .clips
                .iter()
                .position(|c| c.start + c.duration / 2 > clip.start)
                .unwrap_or(t.clips.len());
            clip.start = if pos == 0 {
                Time::ZERO
            } else {
                t.clips[pos - 1].end()
            };
            for later in &mut t.clips[pos..] {
                later.start += clip.duration;
            }
            t.clips.insert(pos, clip);
        } else {
            if !t.is_free(clip.start, clip.end(), &[]) {
                return Err(EditError::Overlap);
            }
            t.clips.push(clip);
        }
        t.normalize();
        self.sync_caption_tracks(caption_tracks);
        Ok(id)
    }

    /// Removes clips, leaving gaps (magnetic tracks close them). The other parts of a
    /// recording go too (see [`Timeline::edit_group_ids`]).
    pub fn delete_clips(&mut self, ids: &[ClipId]) -> EditResult<Vec<Clip>> {
        let expanded = self.edit_group_ids(ids);
        self.guarded(&expanded, |next| next.delete_clips_single(&expanded))
    }

    fn delete_clips_single(&mut self, ids: &[ClipId]) -> EditResult<Vec<Clip>> {
        let caption_tracks = self.caption_tracks();
        self.check_unlocked(ids)?;
        let mut removed = Vec::new();
        for track in &mut self.tracks {
            let (gone, kept): (Vec<_>, Vec<_>) =
                track.clips.drain(..).partition(|c| ids.contains(&c.id));
            track.clips = kept;
            removed.extend(gone);
            track.normalize();
        }
        if removed.is_empty() {
            return Err(EditError::NotFound);
        }
        self.sync_caption_tracks(caption_tracks);
        Ok(removed)
    }

    /// Removes clips and shifts later clips on the same track left to close each gap.
    /// The other parts of a recording go too, and recordings after them move along
    /// as a whole (see [`Timeline::edit_group_ids`]).
    pub fn ripple_delete_clips(&mut self, ids: &[ClipId]) -> EditResult<Vec<Clip>> {
        let expanded = self.edit_group_ids(ids);
        self.guarded(&expanded, |next| next.ripple_delete_clips_single(&expanded))
    }

    fn ripple_delete_clips_single(&mut self, ids: &[ClipId]) -> EditResult<Vec<Clip>> {
        let caption_tracks = self.caption_tracks();
        self.check_unlocked(ids)?;
        let mut removed = Vec::new();
        for track in &mut self.tracks {
            // Process right to left so shifts do not affect positions still to handle.
            let mut targets: Vec<usize> = track
                .clips
                .iter()
                .enumerate()
                .filter(|(_, c)| ids.contains(&c.id))
                .map(|(i, _)| i)
                .collect();
            targets.sort_unstable_by(|a, b| b.cmp(a));
            for i in targets {
                let clip = track.clips.remove(i);
                for later in &mut track.clips[i..] {
                    later.start -= clip.duration;
                }
                removed.push(clip);
            }
            track.normalize();
        }
        if removed.is_empty() {
            return Err(EditError::NotFound);
        }
        self.sync_caption_tracks(caption_tracks);
        Ok(removed)
    }

    /// `NotFound` for the first of `ids` that is not on the timeline, else `Locked` for
    /// the first on a locked track. One pass over the timeline.
    fn check_unlocked(&self, ids: &[ClipId]) -> EditResult<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let wanted: std::collections::HashSet<ClipId> = ids.iter().copied().collect();
        let locked: std::collections::HashMap<ClipId, bool> = self
            .tracks
            .iter()
            .flat_map(|track| track.clips.iter().map(move |clip| (clip.id, track.locked)))
            .filter(|(id, _)| wanted.contains(id))
            .collect();
        for id in ids {
            if *locked.get(id).ok_or(EditError::NotFound)? {
                return Err(EditError::Locked);
            }
        }
        Ok(())
    }

    /// Moves clips by `delta` in time and `track_delta` tracks (positive = up).
    /// Fails without changes when any clip would overlap, leave the timeline or land
    /// on a locked or missing track. Linear in the clips (moved and not) but for the
    /// clips going to magnetic tracks, which find their place one by one.
    fn move_clips_single(
        &mut self,
        ids: &[ClipId],
        delta: Time,
        track_delta: isize,
    ) -> EditResult<()> {
        let caption_tracks = self.caption_tracks();
        if ids.is_empty() {
            return Err(EditError::Nothing);
        }
        self.check_unlocked(ids)?;
        let positions = self.positions();
        let moving: std::collections::HashSet<ClipId> = ids.iter().copied().collect();
        // (id, target track, new start, duration), in the order of `ids`.
        let mut moves = Vec::with_capacity(ids.len());
        for id in ids {
            let (track, index) = *positions.get(id).ok_or(EditError::NotFound)?;
            let clip = &self.tracks[track].clips[index];
            let target = track as isize + track_delta;
            if target < 0 || target as usize >= self.tracks.len() {
                return Err(EditError::NotFound);
            }
            let target = target as usize;
            if self.tracks[target].locked {
                return Err(EditError::Locked);
            }
            let start = clip.start + delta;
            if start < Time::ZERO {
                return Err(EditError::InvalidTime);
            }
            moves.push((*id, target, start, clip.duration));
        }
        // Destination check against non-moving clips (a track's clips are in order and
        // never overlap, so their ends are in order too) and among moved clips (in order
        // of their starts per target, only neighbours can overlap first).
        let mut arriving: Vec<Vec<(Time, Time)>> = vec![Vec::new(); self.tracks.len()];
        for &(_, target, start, duration) in &moves {
            let (end, track) = (start + duration, &self.tracks[target]);
            let after = track.clips.partition_point(|c| c.end() <= start);
            if !track.magnetic
                && track.clips[after..]
                    .iter()
                    .take_while(|c| c.start < end)
                    .any(|c| !moving.contains(&c.id))
            {
                return Err(EditError::Overlap);
            }
            arriving[target].push((start, end));
        }
        for spans in &mut arriving {
            spans.sort_unstable();
            if spans.windows(2).any(|pair| pair[1].0 < pair[0].1) {
                return Err(EditError::Overlap);
            }
        }
        let mut lifted: std::collections::HashMap<ClipId, Clip> =
            std::collections::HashMap::with_capacity(moves.len());
        for track in &mut self.tracks {
            if track.clips.iter().any(|clip| moving.contains(&clip.id)) {
                let (gone, kept): (Vec<Clip>, Vec<Clip>) = std::mem::take(&mut track.clips)
                    .into_iter()
                    .partition(|clip| moving.contains(&clip.id));
                track.clips = kept;
                lifted.extend(gone.into_iter().map(|clip| (clip.id, clip)));
            }
        }
        for (id, target, start, _) in moves {
            let mut clip = lifted.remove(&id).expect("validated above");
            clip.start = start;
            let track = &mut self.tracks[target];
            if track.magnetic {
                // Re-insert by position, then pack.
                let pos = track
                    .clips
                    .iter()
                    .position(|c| c.start + c.duration / 2 > clip.start)
                    .unwrap_or(track.clips.len());
                track.clips.insert(pos, clip);
            } else {
                track.clips.push(clip);
            }
        }
        for track in &mut self.tracks {
            track.normalize();
        }
        self.sync_caption_tracks(caption_tracks);
        Ok(())
    }

    /// Moves the clip's start edge to `new_start` (keeping its end), adjusting the
    /// source in point. Clamped to the source and to the previous clip. On magnetic
    /// tracks the clip keeps its place in the order: it shows as much more (or less)
    /// of its media as the edge moved and packing moves the clips after it. Returns
    /// where the clip starts afterwards.
    fn trim_start_single(&mut self, id: ClipId, new_start: Time) -> EditResult<Time> {
        let caption_tracks = self.caption_tracks();
        let r = self.find(id).ok_or(EditError::NotFound)?;
        let track = self.unlocked(r.track)?;
        let prev_end = if r.index > 0 {
            track.clips[r.index - 1].end()
        } else {
            Time::ZERO
        };
        let magnetic = track.magnetic;
        let clip = &mut track.clips[r.index];
        let end = clip.end();
        // A clip whose source clock starts before its media (only a hand-edited file
        // holds one) has no media before its start: it is not pushed forward.
        let lower_by_source = clip.media_before().map_or(Time(i64::MIN / 2), |before| {
            clip.start - before.max(Time::ZERO)
        });
        let lower = if magnetic {
            lower_by_source
        } else {
            lower_by_source.max(prev_end).max(Time::ZERO)
        };
        // Not `clamp`, which panics on crossed bounds: whatever a loaded file holds,
        // the clip keeps at least its shortest length.
        let new_start = new_start.max(lower).min(end - MIN_CLIP_DURATION);
        let delta = new_start - clip.start;
        clip.source_in = clip.source_time(new_start);
        if !magnetic {
            // Packing keeps the start of clips on magnetic tracks.
            clip.start = new_start;
        }
        clip.duration = end - new_start;
        clip.rebase_animations(delta);
        track.normalize();
        let result = track.clips[r.index].start;
        self.sync_caption_tracks(caption_tracks);
        Ok(result)
    }

    /// Moves the clip's end edge to `new_end`, clamped to the source and the next clip.
    fn trim_end_single(&mut self, id: ClipId, new_end: Time) -> EditResult<Time> {
        let caption_tracks = self.caption_tracks();
        let r = self.find(id).ok_or(EditError::NotFound)?;
        let track = self.unlocked(r.track)?;
        let next_start = track.clips.get(r.index + 1).map(|c| c.start);
        let magnetic = track.magnetic;
        let clip = &mut track.clips[r.index];
        let mut upper = clip
            .max_duration()
            .map_or(Time::MAX, |max| clip.start + max);
        if !magnetic && let Some(next) = next_start {
            upper = upper.min(next);
        }
        // Not `clamp`, which panics on crossed bounds: a source shorter than a clip
        // may be (a hand-edited file) puts `upper` below the shortest end. The clip
        // then keeps its shortest length.
        let new_end = new_end.min(upper).max(clip.start + MIN_CLIP_DURATION);
        clip.duration = new_end - clip.start;
        let result = clip.end();
        track.normalize();
        self.sync_caption_tracks(caption_tracks);
        Ok(result)
    }

    /// Splits the given clips at `t`, with the other parts of their recordings (see
    /// [`Timeline::edit_group_ids`]). Clips not covering `t` are ignored. The right-hand
    /// parts of a recording form a group of their own; its parts that are not cut (on a
    /// locked track) leave it (see [`Timeline::separate_sync_groups_at`]).
    /// Returns the ids of the new right-hand parts.
    pub fn split(&mut self, ids: &[ClipId], t: Time) -> EditResult<Vec<ClipId>> {
        let expanded = self.edit_group_ids(ids);
        if self.has_edit_links(&expanded) {
            self.check_unlocked(&expanded)?;
        }
        let ids = &expanded;
        let mut created = Vec::new();
        for id in ids {
            let Some(r) = self.find(*id) else { continue };
            if self.tracks[r.track].locked {
                continue;
            }
            let clip = &self.tracks[r.track].clips[r.index];
            if !(clip.start + MIN_CLIP_DURATION <= t && t + MIN_CLIP_DURATION <= clip.end()) {
                continue;
            }
            created.push(self.split_clip(r, t));
            // The shorter parts may no longer hold their outer transitions.
            self.tracks[r.track].normalize();
        }
        if created.is_empty() {
            Err(EditError::Nothing)
        } else {
            let cut_links: Vec<_> = created
                .iter()
                .filter_map(|id| self.clip(*id)?.edit_link)
                .collect();
            let _ = self.separate_edit_links_at(t, &cut_links);
            self.separate_sync_groups_at(t, &created);
            self.settle_sync_groups();
            self.captions.split_at(t);
            Ok(created)
        }
    }

    /// Splits the clip at `r` at `t` (both parts long enough) without normalizing its
    /// track. Both parts keep its links and sync group: the caller separates the groups
    /// (see [`Timeline::separate_sync_groups_at`]). Returns the id of the right-hand
    /// part.
    fn split_clip(&mut self, r: ClipRef, t: Time) -> ClipId {
        let new_id = self.new_clip_id();
        let track = &mut self.tracks[r.track];
        let left = &mut track.clips[r.index];
        let mut right = left.clone();
        let offset = t - left.start;
        // Exactly where the left part stops playing.
        right.source_in = left.source_time(t);
        left.duration = offset;
        // The cut gets no transition or audio fade; the outer edges keep theirs.
        left.transitions.end = None;
        right.transitions.start = None;
        left.audio.fade_out = Time::ZERO;
        right.audio.fade_in = Time::ZERO;
        right.id = new_id;
        right.start = t;
        right.duration -= offset;
        right.rebase_animations(offset);
        track.clips.insert(r.index + 1, right);
        new_id
    }

    /// Splits a clip at `at`. A part shorter than [`MIN_CLIP_DURATION`] is dropped
    /// instead (the rest then starts or ends at `at`); a clip too short for both parts
    /// is removed. Either way nothing crosses `at` afterwards. Magnetic tracks are not
    /// packed here, as that would pull a rest without its head back before `at`: the
    /// caller packs them, and separates the sync groups of the parts (see
    /// [`Timeline::separate_sync_groups_at`]). Returns the id of the right-hand part
    /// when the clip was split.
    fn cut_at(&mut self, id: ClipId, at: Time) -> Option<ClipId> {
        let r = self.find(id)?;
        let clip = &self.tracks[r.track].clips[r.index];
        let (head, tail) = (at - clip.start, clip.end() - at);
        if head >= MIN_CLIP_DURATION && tail >= MIN_CLIP_DURATION {
            let right = self.split_clip(r, at);
            self.tracks[r.track].fit_transitions();
            return Some(right);
        }
        if tail >= MIN_CLIP_DURATION {
            self.keep_part(r, at, true);
        } else if head >= MIN_CLIP_DURATION {
            self.keep_part(r, at, false);
        } else {
            self.tracks[r.track].clips.remove(r.index);
        }
        self.tracks[r.track].fit_transitions();
        None
    }

    /// Cuts the clip at `r` down to its part after `at` (`after`) or before it, dropping
    /// the other part as `split` would cut it off. The cut edge gets no transition or
    /// audio fade. The track is not normalized.
    fn keep_part(&mut self, r: ClipRef, at: Time, after: bool) {
        let clip = &mut self.tracks[r.track].clips[r.index];
        if after {
            let head = at - clip.start;
            clip.source_in = clip.source_time(at);
            clip.rebase_animations(head);
            clip.duration = clip.end() - at;
            clip.start = at;
            clip.transitions.start = None;
            clip.audio.fade_in = Time::ZERO;
        } else {
            clip.duration = at - clip.start;
            clip.transitions.end = None;
            clip.audio.fade_out = Time::ZERO;
        }
    }

    // ---------------------------------------------------------------- ranges

    /// Track selectors are sets. Preserve timeline order and visit each unlocked
    /// row once, even if several selected clips supplied the same track index.
    fn range_tracks(&self, selected: Option<&[usize]>) -> Vec<usize> {
        let selected = selected.map(|items| {
            items
                .iter()
                .copied()
                .collect::<std::collections::HashSet<_>>()
        });
        self.tracks
            .iter()
            .enumerate()
            .filter_map(|(index, track)| {
                (!track.locked && selected.as_ref().is_none_or(|rows| rows.contains(&index)))
                    .then_some(index)
            })
            .collect()
    }

    /// Removes the time range `[start, end)` from the given tracks (all unlocked ones
    /// when `None`), cutting clips at the boundaries. With `ripple`, later material
    /// moves left to close the gap ("stitch").
    pub fn delete_range(
        &mut self,
        start: Time,
        end: Time,
        tracks: Option<&[usize]>,
        ripple: bool,
    ) -> EditResult<()> {
        if end <= start || start < Time::ZERO {
            return Err(EditError::InvalidTime);
        }
        let indices = self.range_tracks(tracks);
        self.check_linked_tracks(&indices, start, (!ripple).then_some(end))?;
        let camera = if tracks.is_none() && ripple {
            self.camera
                .as_ref()
                .map(|camera| camera.delete_range(start, end))
                .transpose()?
        } else {
            self.camera.clone()
        };
        let original = self.has_sync_groups().then(|| self.clone());
        let mut cut_links = Vec::new();
        let mut changed = camera != self.camera;
        // The right-hand parts made at the start and at the end of the range.
        let mut rights: [Vec<ClipId>; 2] = Default::default();
        for &index in &indices {
            // Cut at both boundaries so that only whole clips lie inside the range (a
            // part too short to be a clip is dropped, so nothing crosses a boundary).
            for (boundary, at) in [start, end].into_iter().enumerate() {
                let crossing: Vec<ClipId> = self.tracks[index]
                    .clips
                    .iter()
                    .filter(|c| c.start < at && at < c.end())
                    .map(|c| c.id)
                    .collect();
                changed |= !crossing.is_empty();
                for id in crossing {
                    let Some(right) = self.cut_at(id, at) else {
                        continue;
                    };
                    rights[boundary].push(right);
                    if let Some(link) = self.clip(right).and_then(|clip| clip.edit_link) {
                        cut_links.push(link);
                    }
                }
            }
        }
        // The parts after the range form groups of their own, and so do the parts inside
        // it; parts of a recording on other tracks that cross a boundary leave.
        self.separate_sync_groups_at(start, &rights[0]);
        self.separate_sync_groups_at(end, &rights[1]);
        // The parts of a recording cut at the boundaries still play in sync here; after
        // magnetic tracks have packed, the parts on other tracks follow.
        let cut = original.as_ref().map(|_| self.clone());
        let mut removed = Vec::new();
        for &index in &indices {
            let track = &mut self.tracks[index];
            let before = track.clips.len();
            track.clips.retain(|c| {
                let inside = c.start >= start && c.end() <= end;
                if inside {
                    removed.push(c.id);
                }
                !inside
            });
            changed |= track.clips.len() != before;
            if ripple {
                let width = end - start;
                for clip in &mut track.clips {
                    if clip.start >= end {
                        clip.start -= width;
                        changed = true;
                    }
                }
            }
            track.normalize();
        }
        if tracks.is_none() && ripple && self.markers.iter().any(|marker| marker.time >= end) {
            for marker in &mut self.markers {
                if marker.time >= end {
                    marker.time -= end - start;
                }
            }
            changed = true;
        }
        if tracks.is_none() {
            let before_captions = self.captions.clone();
            self.captions.delete_range(start, end, ripple);
            changed |= self.captions != before_captions;
        }
        if !changed {
            return Err(EditError::Nothing);
        }
        if let (Some(original), Some(cut)) = (original, cut)
            && let Err(error) = self.follow_recordings(&cut, &removed)
        {
            *self = original;
            return Err(error);
        }
        let new_links = self.separate_edit_links_at(start, &cut_links);
        cut_links.extend(new_links);
        let _ = self.separate_edit_links_at(if ripple { start } else { end }, &cut_links);
        self.settle_sync_groups();
        self.camera = camera;
        Ok(())
    }

    /// Copies the part of the given clips that lies in `[start, end)`. A part shorter
    /// than [`MIN_CLIP_DURATION`] is left out, as a cut drops it (it could not be
    /// pasted).
    pub fn copy_range(&self, start: Time, end: Time) -> ClipboardContent {
        self.range_content(start, end, true)
    }

    /// Copy the same unlocked rows that the ripple deletion can change.
    pub fn cut_range(&mut self, start: Time, end: Time) -> EditResult<ClipboardContent> {
        let content = self.range_content(start, end, false);
        self.delete_range(start, end, None, true)?;
        Ok(content)
    }

    fn range_content(&self, start: Time, end: Time, include_locked: bool) -> ClipboardContent {
        if start < Time::ZERO || end <= start {
            return ClipboardContent::default();
        }
        let mut lowest = None;
        let mut clips = Vec::new();
        for (index, track) in self.tracks.iter().enumerate() {
            if track.locked && !include_locked {
                continue;
            }
            for clip in &track.clips {
                if !clip.overlaps(start, end)
                    || clip.end().min(end) - clip.start.max(start) < MIN_CLIP_DURATION
                {
                    continue;
                }
                let mut part = clip.clone();
                // Cuts at the range boundaries get no transition (as in `split`).
                if part.start < start {
                    let cut = start - part.start;
                    part.source_in = clip.source_time(start);
                    part.duration -= cut;
                    part.start = start;
                    part.rebase_animations(cut);
                    part.transitions.start = None;
                    part.audio.fade_in = Time::ZERO;
                }
                if part.end() > end {
                    part.duration = end - part.start;
                    part.transitions.end = None;
                    part.audio.fade_out = Time::ZERO;
                }
                part.start -= start;
                clips.push((index - *lowest.get_or_insert(index), part));
            }
        }
        let captions = self
            .captions
            .cues
            .iter()
            .filter(|cue| cue.start.max(start) < cue.end.min(end))
            .map(|cue| {
                let mut part = cue.clone();
                let from = cue.start.max(start);
                for curve in part.visual_curves_mut() {
                    curve.shift(cue.start - from);
                }
                part.start = from - start;
                part.end = cue.end.min(end) - start;
                part
            })
            .collect();
        ClipboardContent {
            source_tracks: self.copied_audio_tracks(&clips, lowest.unwrap_or(0)),
            clips,
            captions,
            duration: end - start,
            ..Default::default()
        }
    }

    /// Copies whole clips, with the other parts of their recordings, from the lowest
    /// track up (and on each track from the left).
    pub fn copy_clips(&self, ids: &[ClipId]) -> ClipboardContent {
        let expanded: std::collections::HashSet<ClipId> =
            self.edit_group_ids(ids).into_iter().collect();
        let copied: Vec<(usize, &Clip)> = self
            .tracks
            .iter()
            .enumerate()
            .flat_map(|(index, track)| track.clips.iter().map(move |clip| (index, clip)))
            .filter(|(_, clip)| expanded.contains(&clip.id))
            .collect();
        let Some(first) = copied.iter().map(|(_, clip)| clip.start).min() else {
            return ClipboardContent::default();
        };
        let lowest = copied[0].0;
        let mut end = first;
        let clips: Vec<_> = copied
            .into_iter()
            .map(|(index, clip)| {
                let mut clip = clip.clone();
                end = end.max(clip.end());
                clip.start -= first;
                (index - lowest, clip)
            })
            .collect();
        ClipboardContent {
            source_tracks: self.copied_audio_tracks(&clips, lowest),
            clips,
            duration: end - first,
            ..Default::default()
        }
    }

    /// Pastes clipboard content at `at`, starting on track `base_track`. Each clip goes
    /// to its relative track if free there, otherwise to the next free track above
    /// (new tracks are created as needed). Copies of linked clips are linked among
    /// themselves, not to the originals, and the copies of each sync group form one of
    /// their own. Returns the new clip ids.
    fn paste_single(
        &mut self,
        content: &ClipboardContent,
        at: Time,
        base_track: usize,
    ) -> EditResult<Vec<ClipId>> {
        if content.clips.is_empty() && content.captions.is_empty() {
            return Err(EditError::Nothing);
        }
        let mut created = Vec::new();
        let mut links: Vec<(LinkId, LinkId)> = Vec::new();
        let mut edit_links = std::collections::HashMap::new();
        let mut sync_groups = std::collections::HashMap::new();
        for (offset, clip) in &content.clips {
            let mut clip = clip.clone();
            if let ClipSource::Group(group) = &mut clip.source {
                // Above every id here, not only above the copied ones.
                self.remap_instance(&mut group.timeline);
            }
            clip.id = self.new_clip_id();
            if let Some(link) = clip.link {
                let copy = match links.iter().find(|(original, _)| *original == link) {
                    Some((_, copy)) => *copy,
                    None => {
                        let copy = self.new_link_id();
                        links.push((link, copy));
                        copy
                    }
                };
                clip.link = Some(copy);
            }
            if let Some(link) = clip.edit_link {
                clip.edit_link = Some(
                    *edit_links
                        .entry(link)
                        .or_insert_with(|| EditLinkId(self.next_id())),
                );
            }
            if let Some(group) = clip.sync_group {
                clip.sync_group = Some(
                    *sync_groups
                        .entry(group)
                        .or_insert_with(|| self.new_sync_group_id()),
                );
            }
            clip.start = at.checked_add(clip.start).ok_or(EditError::InvalidTime)?;
            let end = clip.start.checked_add(clip.duration);
            let mut target = base_track
                .checked_add(*offset)
                .ok_or(EditError::InvalidTime)?;
            loop {
                // Copied tracks may lie apart: add every missing one up to the target.
                while target >= self.tracks.len() {
                    self.add_track(self.tracks.len());
                }
                let track = &self.tracks[target];
                if !track.locked
                    && (track.magnetic
                        || track.is_free(clip.start, end.ok_or(EditError::InvalidTime)?, &[]))
                {
                    break;
                }
                target += 1;
            }
            created.push(self.insert_clip_single(target, clip)?);
        }
        if !content.captions.is_empty() {
            let reserved = content.captions.iter().map(|cue| cue.id).collect();
            let mut ids =
                crate::captions::CaptionIds::with_reserved(&self.captions.cues, &reserved);
            for source in &content.captions {
                let mut cue = source.clone();
                cue.id = ids.fresh();
                cue.start = at.checked_add(source.start).ok_or(EditError::InvalidTime)?;
                cue.end = at.checked_add(source.end).ok_or(EditError::InvalidTime)?;
                self.captions.cues.push(cue);
            }
            self.captions.sort();
            self.captions
                .validate()
                .map_err(|_| EditError::InvalidTime)?;
        }
        Ok(created)
    }

    /// Separates the audio of a media clip into a new clip on a free track below or
    /// above. The sound joins the sync group of its picture; a picture of a recording
    /// without one forms one with its sound. Returns the id of the new audio clip.
    pub fn detach_audio(&mut self, id: ClipId) -> EditResult<ClipId> {
        let mut next = self.clone();
        let audio = next.detach_audio_single(id)?;
        *self = next;
        Ok(audio)
    }

    fn detach_audio_single(&mut self, id: ClipId) -> EditResult<ClipId> {
        let r = self.find(id).ok_or(EditError::NotFound)?;
        if self.tracks[r.track].locked {
            return Err(EditError::Locked);
        }
        let clip = self.tracks[r.track].clips[r.index].clone();
        let ClipSource::Media {
            media,
            video_stream: Some(video),
            audio_stream: Some(audio),
        } = clip.source
        else {
            return Err(EditError::Nothing);
        };
        let target = (0..self.tracks.len())
            .rev()
            .filter(|i| *i < r.track)
            .chain((r.track + 1)..self.tracks.len())
            .find(|i| {
                let t = &self.tracks[*i];
                !t.locked && !t.magnetic && t.is_free(clip.start, clip.end(), &[])
            });
        let target = match target {
            Some(t) => t,
            None => {
                self.add_track(r.track);
                r.track
            }
        };
        // The video clip's track index may have shifted after inserting a track.
        let video_ref = self.find(id).expect("clip still exists");
        let group = match clip.sync_group {
            Some(group) => Some(group),
            // They play on one clock with the same link, as parts of one recording.
            None if clip.link.is_some() && clip.edit_link.is_none() && !clip.auto_sync_disabled => {
                Some(self.new_sync_group_id())
            }
            None => None,
        };
        let video_clip = &mut self.tracks[video_ref.track].clips[video_ref.index];
        video_clip.source = ClipSource::Media {
            media,
            video_stream: Some(video),
            audio_stream: None,
        };
        video_clip.sync_group = group;
        let mut audio_clip = clip;
        audio_clip.sync_group = group;
        // Detaching a stream does not create a second chapter occurrence.
        audio_clip.markers.clear();
        audio_clip.id = self.new_clip_id();
        // Transitions are visual.
        audio_clip.transitions = EdgeTransitions::default();
        audio_clip.effects.motion_blur = None;
        audio_clip.source = ClipSource::Media {
            media,
            video_stream: None,
            audio_stream: Some(audio),
        };
        self.insert_clip(target, audio_clip)
    }

    /// Sets (or with `None` removes) the transition at one edge of a visual clip. When
    /// that edge touches a neighbouring visual clip, the neighbour's edge gets the same
    /// transition so the two form a transition between the clips. Durations are
    /// limited to what the clips can hold besides their other transitions; when that
    /// is nothing, the edges stay as they are.
    pub fn set_transition(
        &mut self,
        id: ClipId,
        edge: Edge,
        transition: Option<Transition>,
    ) -> EditResult<()> {
        let r = self.find(id).ok_or(EditError::NotFound)?;
        let track = &mut self.tracks[r.track];
        if track.locked {
            return Err(EditError::Locked);
        }
        if transition.is_some() && !track.clips[r.index].source.has_video() {
            // Transitions are visual.
            return Err(EditError::Nothing);
        }
        let neighbour = match edge {
            Edge::Start => r
                .index
                .checked_sub(1)
                .filter(|&i| can_pair(&track.clips[i], &track.clips[r.index])),
            Edge::End => Some(r.index + 1).filter(|&i| {
                track
                    .clips
                    .get(i)
                    .is_some_and(|n| can_pair(&track.clips[r.index], n))
            }),
        };
        let limit =
            |clip: &Clip, other_edge: Option<Transition>| clip.duration - edge_length(other_edge);
        let transition = transition.map(|mut t| {
            let clip = &track.clips[r.index];
            let other = match edge {
                Edge::Start => clip.transitions.end,
                Edge::End => clip.transitions.start,
            };
            let mut max = limit(clip, other);
            if let Some(n) = neighbour {
                let n_clip = &track.clips[n];
                let n_other = match edge {
                    Edge::Start => n_clip.transitions.start,
                    Edge::End => n_clip.transitions.end,
                };
                max = max.min(limit(n_clip, n_other));
            }
            t.duration = fit_into(t.duration, max)?;
            Some(t)
        });
        let transition = match transition {
            // No room left: the edges stay as they are.
            Some(None) => return Ok(()),
            fitted => fitted.flatten(),
        };
        let clip = &mut track.clips[r.index];
        match edge {
            Edge::Start => clip.transitions.start = transition,
            Edge::End => clip.transitions.end = transition,
        }
        if let Some(n) = neighbour {
            let n_clip = &mut track.clips[n];
            match edge {
                Edge::Start => n_clip.transitions.end = transition,
                Edge::End => n_clip.transitions.start = transition,
            }
        }
        Ok(())
    }

    /// Renames a clip (empty name resets to the media name).
    pub fn rename_clip(&mut self, id: ClipId, name: Option<String>) -> EditResult<()> {
        let clip = self.clip_mut(id).ok_or(EditError::NotFound)?;
        clip.name = name.filter(|n| !n.trim().is_empty());
        Ok(())
    }

    /// Removes every clip that references `media`.
    pub fn remove_media_clips(&mut self, media: MediaId) -> usize {
        let mut count = 0;
        for track in &mut self.tracks {
            let before = track.clips.len();
            track.clips.retain(|c| c.source.media_id() != Some(media));
            count += before - track.clips.len();
            track.normalize();
        }
        // A group may be left with one member.
        self.settle_sync_groups();
        count
    }

    // ---------------------------------------------------------------- markers

    pub fn add_marker(&mut self, time: Time, label: impl Into<String>) -> MarkerId {
        let id = MarkerId(self.next_id());
        self.markers.push(Marker {
            id,
            time,
            label: label.into(),
        });
        self.markers.sort_by_key(|m| m.time);
        id
    }

    pub fn remove_marker(&mut self, id: MarkerId) -> EditResult<()> {
        let before = self.markers.len();
        self.markers.retain(|m| m.id != id);
        if self.markers.len() == before {
            Err(EditError::NotFound)
        } else {
            Ok(())
        }
    }

    pub fn move_marker(&mut self, id: MarkerId, time: Time) -> EditResult<()> {
        let marker = self
            .markers
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(EditError::NotFound)?;
        marker.time = time.clamp_min(Time::ZERO);
        self.markers.sort_by_key(|m| m.time);
        Ok(())
    }

    /// Checks the structural invariants (used by tests and after loading files).
    pub fn validate(&self) -> Result<(), String> {
        self.validate_depth(0)
    }

    fn validate_depth(&self, depth: usize) -> Result<(), String> {
        if depth > MAX_GROUP_DEPTH {
            return Err(format!("group nesting exceeds {MAX_GROUP_DEPTH} levels"));
        }
        self.validate_local_audio_sources()?;
        self.captions.validate()?;
        if let Some(camera) = &self.camera {
            camera.validate().map_err(|error| error.to_string())?;
        }
        let mut ids = std::collections::HashSet::new();
        // The members of a sync group play on one clock.
        let mut clocks = std::collections::HashMap::new();
        for (ti, track) in self.tracks.iter().enumerate() {
            for clip in &track.clips {
                loading::validate_clocks(clip)?;
            }
            for pair in track.clips.windows(2) {
                if pair[1].start < pair[0].end() {
                    return Err(format!(
                        "track {ti}: clips {:?} and {:?} overlap",
                        pair[0].id, pair[1].id
                    ));
                }
            }
            for clip in &track.clips {
                if let ClipSource::Group(group) = &clip.source {
                    if group
                        .canvas
                        .is_some_and(|c| c.into_iter().any(|n| n == 0 || n > 16384))
                    {
                        return Err(format!("group {:?} has invalid canvas dimensions", clip.id));
                    }
                    group.timeline.validate_depth(depth + 1)?;
                    if clip.source_in < Time::ZERO || clip.source_len.is_none() {
                        return Err(format!("group {:?} has invalid source timing", clip.id));
                    }
                }
                if clip.duration < MIN_CLIP_DURATION || clip.start < Time::ZERO {
                    return Err(format!("clip {:?} has invalid timing", clip.id));
                }
                if let ClipSource::Annotation(annotation) = &clip.source {
                    annotation
                        .validate_audio_level_dimensions()
                        .map_err(str::to_owned)?;
                    annotation.validate_freehand().map_err(str::to_owned)?;
                }
                if let ClipSource::Svg(artwork) = &clip.source {
                    artwork.validate().map_err(|err| err.to_string())?;
                }
                clip.validate_lottie()?;
                if let Some(effect) = &clip.effects.custom_color {
                    effect
                        .validate_for_source(&clip.source)
                        .map_err(|error| error.to_string())?;
                }
                clip.validate_motion_blur().map_err(str::to_owned)?;
                clip.validate_timed_layout().map_err(str::to_owned)?;
                clip.cursor.path.validate().map_err(str::to_owned)?;
                clip.cursor.validate_click_sound()?;
                if clip.transform.crop.is_animated() {
                    crate::animation::crop::validate(&clip.transform.crop)
                        .map_err(str::to_owned)?;
                }
                clip.validate_markers()?;
                if let Some(replacement) = &clip.cursor.replacement {
                    replacement.validate().map_err(str::to_owned)?;
                }
                if !ids.insert(clip.id.0) {
                    return Err(format!("duplicate clip id {:?}", clip.id));
                }
                if let Some(group) = clip.sync_group {
                    let clock = (clip.start, clip.source_in, clip.speed);
                    if *clocks.entry(group).or_insert(clock) != clock {
                        return Err(format!(
                            "sync group {} plays on more than one clock",
                            group.0
                        ));
                    }
                }
                if clip.is_still()
                    && matches!(
                        clip.source,
                        ClipSource::Media {
                            audio_stream: Some(_),
                            ..
                        }
                    )
                {
                    return Err(format!("still {:?} has an audio stream", clip.id));
                }
                let speed_allowed = if clip.is_still() {
                    clip.can_be_still()
                } else {
                    clip.speed.is_normal() || clip.can_change_speed()
                };
                if !speed_allowed {
                    return Err(format!("clip {:?} cannot play at its speed", clip.id));
                }
                if let Some(len) = clip.source_len
                    && matches!(clip.source, ClipSource::Media { .. })
                    && !clip.is_still()
                    && clip.source_out() > len
                {
                    return Err(format!("clip {:?} reads past its media", clip.id));
                }
            }
            if track.magnetic {
                let mut t = Time::ZERO;
                for clip in &track.clips {
                    if clip.start != t {
                        return Err(format!(
                            "magnetic track {ti} has a gap before {:?}",
                            clip.id
                        ));
                    }
                    t = clip.end();
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod speed_tests;
#[cfg(test)]
mod tests;
