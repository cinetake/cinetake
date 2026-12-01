//! Whole-cue entrance motion (Pop, Grow, Bounce, Rise) with an optional matching
//! exit, driven by a linear progress curve on the caption's local clock.
//!
//! The progress curve is the same linear/held primitive as Fade, Typewriter and
//! Slide In, so split, trim, speed, ripple, freeze and group clocks keep its phase.
//! The style only maps that progress to a pose; the stacked layout of the cue and
//! of every other cue never changes.

use super::CaptionFade;
use crate::{Animatable, Easing, Time};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CaptionMotionStyle {
    /// Quick scale-up from nothing with a small overshoot.
    Pop,
    /// Smooth scale-up from nothing to full size.
    Grow,
    /// Drops in from one caption height above and settles with damped bounces.
    Bounce,
    /// Slides up from half a caption height below while fading in.
    Rise,
}

impl CaptionMotionStyle {
    pub const ALL: [Self; 4] = [Self::Pop, Self::Grow, Self::Bounce, Self::Rise];

    /// Message id of the style name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Pop => "cap-motion-pop",
            Self::Grow => "cap-motion-grow",
            Self::Bounce => "cap-motion-bounce",
            Self::Rise => "cap-motion-rise",
        }
    }

    /// Entrance length a newly chosen style starts with.
    pub fn default_duration(self) -> Time {
        Time::from_millis(match self {
            Self::Pop => 300,
            Self::Grow | Self::Rise => 400,
            Self::Bounce => 800,
        })
    }

    /// Pose at linear progress `progress` (0 = start pose, 1 = rest). Full progress
    /// is exactly [`CaptionMotionPose::REST`], so a finished entrance draws the cue
    /// bit for bit like a cue without motion. Every style is invisible at 0.
    pub fn pose(self, progress: f32) -> CaptionMotionPose {
        let p = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if p >= 1.0 {
            return CaptionMotionPose::REST;
        }
        let mut pose = CaptionMotionPose::REST;
        match self {
            Self::Pop => pose.scale = back_out(p).max(0.0),
            Self::Grow => pose.scale = Easing::EaseOut.apply(p),
            Self::Bounce => {
                pose.lift = -(1.0 - bounce_out(p));
                // A short fade keeps the cue from appearing abruptly in mid-air.
                pose.opacity = (p / BOUNCE_FADE).min(1.0);
            }
            Self::Rise => {
                pose.lift = RISE_TRAVEL * (1.0 - Easing::EaseOut.apply(p));
                pose.opacity = p;
            }
        }
        pose
    }
}

/// Share of the Bounce progress over which the cue fades in.
const BOUNCE_FADE: f32 = 0.2;
/// Rise travel in caption heights.
const RISE_TRAVEL: f32 = 0.5;

/// Ease-out with a small overshoot (about 10 %) before settling at 1:
/// `1 + (C + 1)(p - 1)^3 + C (p - 1)^2`, expanded so that 0 maps exactly to 0.
fn back_out(p: f32) -> f32 {
    const C: f32 = 1.70158;
    p * ((C + 3.0) + p * (-(2.0 * C + 3.0) + p * (C + 1.0)))
}

/// Falls from 0 to 1 and bounces back three times with decreasing height.
fn bounce_out(p: f32) -> f32 {
    const N: f32 = 7.5625;
    const D: f32 = 2.75;
    if p < 1.0 / D {
        N * p * p
    } else if p < 2.0 / D {
        let q = p - 1.5 / D;
        N * q * q + 0.75
    } else if p < 2.5 / D {
        let q = p - 2.25 / D;
        N * q * q + 0.9375
    } else {
        let q = p - 2.625 / D;
        N * q * q + 0.984375
    }
}

/// How a caption is drawn relative to its fixed stacked slot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaptionMotionPose {
    /// Uniform scale about the cue's centre.
    pub scale: f32,
    /// Vertical offset in caption heights; negative moves up.
    pub lift: f32,
    /// Multiplies the cue's other opacity (Fade).
    pub opacity: f32,
}

impl CaptionMotionPose {
    pub const REST: Self = Self {
        scale: 1.0,
        lift: 0.0,
        opacity: 1.0,
    };
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptionMotion {
    pub style: CaptionMotionStyle,
    /// Linear/held progress from the start pose (0) to rest (1); an exit returns
    /// to 0 before the cue ends.
    pub progress: CaptionFade,
}

impl CaptionMotion {
    /// Shortest authored entrance (and exit) length.
    pub const MIN_DURATION: Time = Time::from_millis(100);
    /// Longest authored entrance (and exit) length.
    pub const MAX_DURATION: Time = Time::from_millis(2000);

    /// Canonical motion: an entrance of `duration` (bounded to
    /// [`Self::MIN_DURATION`]..=[`Self::MAX_DURATION`]) and, with `exit`, the same
    /// motion in reverse at the end. Short cues shorten both edges to fit (half the
    /// cue each with an exit); a cue without positive length stays at rest.
    pub fn new(style: CaptionMotionStyle, cue_duration: Time, duration: Time, exit: bool) -> Self {
        let duration = duration.clamp(Self::MIN_DURATION, Self::MAX_DURATION);
        let fit = if exit {
            Time(cue_duration.ticks() / 2)
        } else {
            cue_duration
        };
        let edge = duration.min(fit);
        let progress = if edge > Time::ZERO {
            CaptionFade::with_durations(cue_duration, edge, if exit { edge } else { Time::ZERO })
        } else {
            None
        };
        Self {
            style,
            progress: progress.unwrap_or(CaptionFade {
                opacity: Animatable::constant(1.0),
            }),
        }
    }

    /// The style's default entrance without exit.
    pub fn preset(style: CaptionMotionStyle, cue_duration: Time) -> Self {
        Self::new(style, cue_duration, style.default_duration(), false)
    }

    /// Entrance length shown for editing: the curve's first rising run, bounded
    /// like authored values. Curves without one show the style default.
    pub fn duration(&self) -> Time {
        entrance_length(&self.progress).map_or(self.style.default_duration(), |length| {
            length.clamp(Self::MIN_DURATION, Self::MAX_DURATION)
        })
    }

    /// Whether the motion returns toward its start pose before the cue ends (exit).
    /// An exit that a trim left entirely after the cue's end does not count.
    pub fn has_exit(&self, cue_duration: Time) -> bool {
        let keys = &self.progress.opacity.keyframes;
        exit_peak(&self.progress).is_some_and(|peak| {
            // A held top starts to fall only at the next key.
            let falls = if keys[peak].easing == Easing::Hold {
                keys[peak + 1].time
            } else {
                keys[peak].time
            };
            falls < cue_duration
        })
    }

    /// Same motion with the matching exit added or removed on a cue of
    /// `cue_duration`. Only the exit edge changes: the entrance keys, and any phase
    /// that a split, trim or retime kept, stay as they are, so every sample before
    /// the exit is unchanged. The exit is as long as the entrance, shortened to the
    /// time left after the entrance has settled. A canonical curve (no kept phase)
    /// stays canonical: a short cue shares itself between both edges, half each,
    /// like [`Self::new`]. `None` when no exit fits (the cue ends before its
    /// entrance settles, or the cue is hidden there) or the cue has no positive
    /// length.
    pub fn with_exit(&self, cue_duration: Time, exit: bool) -> Option<Self> {
        if cue_duration <= Time::ZERO {
            return None;
        }
        if exit == self.has_exit(cue_duration) {
            return Some(self.clone());
        }
        let fallback = self.style.default_duration();
        let progress = match self.progress.durations(cue_duration) {
            Some((entry, _)) if !exit => {
                CaptionFade::with_durations(cue_duration, entry, Time::ZERO)
            }
            Some((entry, _)) => {
                let edge = if entry > Time::ZERO {
                    entry.min(Time(cue_duration.ticks() / 2))
                } else {
                    fallback.min(cue_duration)
                };
                (edge > Time::ZERO)
                    .then(|| CaptionFade::with_durations(cue_duration, entry.min(edge), edge))
                    .flatten()
            }
            None if !exit => Some(custom_without_exit(&self.progress, cue_duration)),
            None => custom_with_exit(&self.progress, cue_duration, fallback),
        }?;
        Some(Self {
            style: self.style,
            progress,
        })
    }

    /// Same motion with another style; the progress curve (and its phase) stays.
    pub fn with_style(&self, style: CaptionMotionStyle) -> Self {
        Self {
            style,
            progress: self.progress.clone(),
        }
    }

    pub fn progress_at(&self, local: Time) -> f32 {
        self.progress.opacity_at(local)
    }

    pub fn pose_at(&self, local: Time) -> CaptionMotionPose {
        self.style.pose(self.progress_at(local))
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        self.progress.validate()
    }
}

/// Unbounded length of the curve's first rising run: from the first key to the
/// first key at the run's top. Speed breaks and held stills inside the entrance
/// stay part of it. `None` when the curve does not start with a rise.
fn entrance_length(progress: &CaptionFade) -> Option<Time> {
    let keys = &progress.opacity.keyframes;
    let first = keys.first()?;
    let run = keys
        .windows(2)
        .take_while(|pair| pair[0].value <= pair[1].value)
        .count();
    let top = keys[..=run]
        .iter()
        .map(|key| key.value)
        .fold(first.value, f32::max);
    let end = keys[..=run].iter().find(|key| key.value == top)?;
    (top > first.value).then(|| Time(end.time.ticks().saturating_sub(first.time.ticks())))
}

/// Index of the key where the trailing exit leaves its top value: the last key of
/// the curve's final non-increasing run that still holds the run's first value.
/// `None` when the curve does not fall at its end.
fn exit_peak(progress: &CaptionFade) -> Option<usize> {
    let keys = &progress.opacity.keyframes;
    let last = keys.len().checked_sub(1)?;
    let mut start = last;
    while start > 0 && keys[start - 1].value >= keys[start].value {
        start -= 1;
    }
    let top = keys[start].value;
    if keys[last].value >= top {
        return None;
    }
    // The last key is below the top, so this stops before it.
    let mut peak = start;
    while keys[peak + 1].value == top {
        peak += 1;
    }
    Some(peak)
}

/// The curve without its trailing exit and without redundant trailing keys: it
/// ends with the key where it settles. Samples before the exit stay.
fn settled(progress: &CaptionFade) -> CaptionFade {
    let mut base = progress.clone();
    let keys = &mut base.opacity.keyframes;
    if let Some(peak) = exit_peak(progress) {
        keys.truncate(peak + 1);
    }
    while let [.., before, last] = keys.as_slice()
        && last.value == before.value
    {
        keys.pop();
    }
    if let [only] = keys.as_slice()
        && only.value.to_bits() == base.opacity.value.to_bits()
    {
        keys.clear();
    }
    base
}

/// Removes the exit of an edited curve. Like a canonical curve it then holds its
/// settled value with a key at the cue's end, so that adding and removing an exit
/// gives the same curve back.
fn custom_without_exit(progress: &CaptionFade, cue_duration: Time) -> CaptionFade {
    let mut base = settled(progress);
    if let Some(last) = base.opacity.keyframes.last()
        && last.time < cue_duration
    {
        let value = last.value;
        base.opacity.set_at(cue_duration, value, true);
        if let Some(key) = base.opacity.keyframes.last_mut() {
            key.easing = Easing::Linear;
        }
    }
    base
}

/// Appends a matching exit to an edited curve after the point where its entrance
/// settles. `fallback` is the exit length when there is no entrance to match.
fn custom_with_exit(
    progress: &CaptionFade,
    cue_duration: Time,
    fallback: Time,
) -> Option<CaptionFade> {
    let mut base = settled(progress);
    let (settles, top) = base
        .opacity
        .keyframes
        .last()
        .map_or((0, base.opacity.value), |key| {
            (key.time.ticks().max(0), key.value)
        });
    if top.is_nan() || top <= 0.0 {
        return None;
    }
    let room = cue_duration.ticks() - settles;
    let edge = entrance_length(&base).unwrap_or(fallback).ticks().min(room);
    if edge <= 0 {
        return None;
    }
    let from = Time(cue_duration.ticks() - edge);
    base.opacity.set_at(from, top, true);
    base.opacity.set_at(cue_duration, 0.0, true);
    for key in &mut base.opacity.keyframes {
        if key.time >= from {
            key.easing = Easing::Linear;
        }
    }
    Some(base)
}

impl crate::Timeline {
    /// Whether any cue, also inside groups, has an entrance motion (format 47).
    pub fn uses_caption_motion(&self) -> bool {
        self.captions.cues.iter().any(|cue| cue.motion.is_some())
            || self.tracks.iter().flat_map(|track| &track.clips).any(|clip| {
                matches!(&clip.source, crate::ClipSource::Group(group) if group.timeline.uses_caption_motion())
            })
    }
}

#[cfg(test)]
mod tests;
