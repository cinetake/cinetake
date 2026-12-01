//! Reusable entry, ongoing and exit animations driven by an editable local clock.

use crate::{Animatable, Easing, Time};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BehaviorKind {
    Fade,
    Pop,
    Slide,
    Typewriter,
    Pulse,
    Shake,
}

impl BehaviorKind {
    pub const ALL: [Self; 6] = [
        Self::Fade,
        Self::Pop,
        Self::Slide,
        Self::Typewriter,
        Self::Pulse,
        Self::Shake,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Fade => "behavior-fade",
            Self::Pop => "behavior-pop",
            Self::Slide => "behavior-slide",
            Self::Typewriter => "behavior-typewriter",
            Self::Pulse => "behavior-pulse",
            Self::Shake => "behavior-shake",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BehaviorPhase {
    Entry,
    During,
    Exit,
}

impl BehaviorPhase {
    pub const ALL: [Self; 3] = [Self::Entry, Self::During, Self::Exit];
    pub fn label(self) -> &'static str {
        match self {
            Self::Entry => "behavior-entry",
            Self::During => "behavior-during",
            Self::Exit => "behavior-exit",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Behavior {
    pub kind: BehaviorKind,
    pub phase: BehaviorPhase,
    /// Progress keyframes preserve phases across trims, cuts and speed changes.
    pub progress: Animatable<f32>,
    /// Scale/opacity fraction, or canvas pixels for slide and shake.
    pub amount: f32,
    pub cycles: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BehaviorSample {
    pub offset: [f32; 2],
    pub scale: f32,
    pub opacity: f32,
    /// Visible share of Unicode text; ignored by non-text sources.
    pub text: f32,
}

impl Default for BehaviorSample {
    fn default() -> Self {
        Self {
            offset: [0.0; 2],
            scale: 1.0,
            opacity: 1.0,
            text: 1.0,
        }
    }
}

impl Behavior {
    pub fn new(kind: BehaviorKind, phase: BehaviorPhase, clip_duration: Time) -> Self {
        let length = clip_duration.min(Time::from_millis(600));
        let (start, end) = match phase {
            BehaviorPhase::Entry => (Time::ZERO, length),
            BehaviorPhase::During => (Time::ZERO, clip_duration),
            BehaviorPhase::Exit => (clip_duration - length, clip_duration),
        };
        let mut progress = Animatable::constant(0.0);
        progress.set_at(start, 0.0, true);
        progress.set_at(end.max(start + Time(1)), 1.0, true);
        for key in &mut progress.keyframes {
            key.easing = Easing::Linear;
        }
        Self {
            kind,
            phase,
            progress,
            amount: match kind {
                BehaviorKind::Slide => 160.0,
                BehaviorKind::Shake => 12.0,
                _ => 0.2,
            },
            cycles: 3.0,
        }
    }

    pub fn sample(&self, local: Time) -> BehaviorSample {
        let p = self.progress.at(local).clamp(0.0, 1.0);
        if self.phase == BehaviorPhase::During && (p <= 0.0 || p >= 1.0) {
            return BehaviorSample::default();
        }
        let q = if self.phase == BehaviorPhase::Exit {
            1.0 - p
        } else {
            p
        };
        let wave = if p <= 0.0 || p >= 1.0 {
            0.0
        } else {
            (p * std::f32::consts::TAU * self.cycles).sin()
        };
        let ongoing = self.phase == BehaviorPhase::During;
        let mut out = BehaviorSample::default();
        match self.kind {
            BehaviorKind::Fade => {
                out.opacity = if ongoing {
                    (1.0 - self.amount * (0.5 + wave * 0.5)).clamp(0.0, 1.0)
                } else {
                    q
                }
            }
            BehaviorKind::Pop => {
                out.scale = if ongoing {
                    1.0 + self.amount * wave
                } else {
                    (q + self.amount * (q * std::f32::consts::PI).sin()).max(0.0)
                }
            }
            BehaviorKind::Slide => {
                out.offset[0] = if ongoing {
                    self.amount * wave
                } else {
                    -(1.0 - q) * self.amount
                }
            }
            BehaviorKind::Typewriter => out.text = q,
            BehaviorKind::Pulse => {
                out.scale =
                    1.0 + self.amount * wave * if ongoing { 1.0 } else { (1.0 - q).max(0.0) }
            }
            BehaviorKind::Shake => {
                let envelope = if ongoing { 1.0 } else { 1.0 - q };
                out.offset = [
                    self.amount * wave * envelope,
                    if p <= 0.0 || p >= 1.0 {
                        0.0
                    } else {
                        self.amount
                            * 0.5
                            * (p * std::f32::consts::TAU * self.cycles * 1.7).sin()
                            * envelope
                    },
                ];
            }
        }
        out
    }
}

pub fn sample(behaviors: &[Behavior], local: Time) -> BehaviorSample {
    let mut result = BehaviorSample::default();
    for behavior in behaviors {
        let b = behavior.sample(local);
        result.offset[0] += b.offset[0];
        result.offset[1] += b.offset[1];
        result.scale *= b.scale;
        result.opacity *= b.opacity;
        result.text *= b.text;
    }
    result
}
