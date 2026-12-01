//! Transitions at clip edges.
//!
//! A transition on a single edge fades (slides, wipes, …) the clip in or out. When the
//! end of one visual clip touches the start of the next on the same track and both
//! edges have a transition, they form one transition between the clips: it is centred
//! on the cut and shows both clips at once, using media beyond the cut where available.
//! Timeline edits keep the transitions of a clip within its length, so neither clip of
//! such a pair is shown after its neighbour has ended.

use serde::{Deserialize, Serialize};

use crate::animation::Easing;
use crate::time::Time;
mod picture;
pub use picture::PictureFrame;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub const ALL: [Direction; 4] = [
        Direction::Left,
        Direction::Right,
        Direction::Up,
        Direction::Down,
    ];

    /// Unit vector of the movement on screen (y down).
    pub fn vector(self) -> [f32; 2] {
        match self {
            Direction::Left => [-1.0, 0.0],
            Direction::Right => [1.0, 0.0],
            Direction::Up => [0.0, -1.0],
            Direction::Down => [0.0, 1.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitionKind {
    /// Cross-dissolve (or fade from/to transparent at a single edge).
    Fade,
    FadeThroughBlack,
    FadeThroughWhite,
    /// The incoming clip slides in over the outgoing one.
    Slide(Direction),
    /// The incoming clip pushes the outgoing one out.
    Push(Direction),
    /// The incoming clip is revealed by a moving edge.
    Wipe(Direction),
    /// The outgoing clip grows and fades while the incoming one settles in.
    Zoom,
    /// A circular reveal from the canvas centre.
    Iris,
    /// An isolated picture blur combined with a dissolve.
    Blur,
    /// Two adjoining perspective faces turn across the canvas.
    Cube(Direction),
    /// A shaded planar page folds towards its hinge.
    PageFlip(Direction),
}

impl TransitionKind {
    /// One entry per kind (directional kinds with their default direction).
    pub const ALL: [TransitionKind; 11] = [
        TransitionKind::Fade,
        TransitionKind::FadeThroughBlack,
        TransitionKind::FadeThroughWhite,
        TransitionKind::Slide(Direction::Left),
        TransitionKind::Push(Direction::Left),
        TransitionKind::Wipe(Direction::Right),
        TransitionKind::Zoom,
        TransitionKind::Iris,
        TransitionKind::Blur,
        TransitionKind::Cube(Direction::Left),
        TransitionKind::PageFlip(Direction::Left),
    ];

    pub fn direction(self) -> Option<Direction> {
        match self {
            TransitionKind::Slide(d)
            | TransitionKind::Push(d)
            | TransitionKind::Wipe(d)
            | TransitionKind::Cube(d)
            | TransitionKind::PageFlip(d) => Some(d),
            _ => None,
        }
    }

    /// The same kind moving in `direction` (kinds without direction are unchanged).
    pub fn with_direction(self, direction: Direction) -> Self {
        match self {
            TransitionKind::Slide(_) => TransitionKind::Slide(direction),
            TransitionKind::Push(_) => TransitionKind::Push(direction),
            TransitionKind::Wipe(_) => TransitionKind::Wipe(direction),
            TransitionKind::Cube(_) => TransitionKind::Cube(direction),
            TransitionKind::PageFlip(_) => TransitionKind::PageFlip(direction),
            other => other,
        }
    }

    /// Whether two kinds are the same apart from their direction.
    pub fn same_family(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    pub fn outgoing_on_top(self) -> bool {
        matches!(self, Self::Zoom | Self::PageFlip(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    pub kind: TransitionKind,
    pub duration: Time,
    /// Missing easing retains the historical smoothstep (including two-stage fades).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub easing: Option<Easing>,
}

impl Transition {
    pub fn requires_version_10(self) -> bool {
        self.easing.is_some()
            || matches!(
                self.kind,
                TransitionKind::Iris
                    | TransitionKind::Blur
                    | TransitionKind::Cube(_)
                    | TransitionKind::PageFlip(_)
            )
    }

    pub fn effect(self, role: Role, progress: f32, paired: bool) -> TransitionEffect {
        match self.easing {
            None => self.kind.effect(role, progress, paired),
            Some(easing) => {
                let p = if progress >= 1.0 {
                    1.0
                } else {
                    easing.apply(progress.clamp(0.0, 1.0))
                };
                self.kind.effect_progress(role, p, p, paired)
            }
        }
    }
}

/// Default length of a new transition.
pub const DEFAULT_TRANSITION: Time = Time::from_millis(1_000);

/// Transitions at the two edges of a clip.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct EdgeTransitions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<Transition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Transition>,
}

impl EdgeTransitions {
    pub fn is_empty(&self) -> bool {
        self.start.is_none() && self.end.is_none()
    }
}

/// How a transition changes a clip at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionEffect {
    /// Multiplies the clip's opacity.
    pub opacity: f32,
    /// Offset as a fraction of the canvas size.
    pub offset: [f32; 2],
    /// Multiplies the clip's scale.
    pub scale: f32,
    /// Extra crop (left, top, right, bottom) as fractions of the clip.
    pub crop: [f32; 4],
    /// Mix towards a color: RGB in 0..=1 and the amount.
    pub fade: [f32; 4],
    /// Applied to the complete clip picture after its matte, cursor and frame.
    pub picture: Option<PictureTransition>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PictureTransition {
    pub kind: TransitionKind,
    pub role: Role,
    pub progress: f32,
    pub paired: bool,
}

impl Default for TransitionEffect {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            offset: [0.0; 2],
            scale: 1.0,
            crop: [0.0; 4],
            fade: [0.0; 4],
            picture: None,
        }
    }
}

/// Which side of a transition a clip is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The clip appears (start edge).
    Incoming,
    /// The clip disappears (end edge).
    Outgoing,
}

impl TransitionKind {
    /// Effect on a clip at progress `p` (0 = transition starts, 1 = it ends).
    /// `paired` is true for a transition between two clips (both are visible).
    pub fn effect(self, role: Role, p: f32, paired: bool) -> TransitionEffect {
        let p = p.clamp(0.0, 1.0);
        let smooth = p * p * (3.0 - 2.0 * p);
        self.effect_progress(role, p, smooth, paired)
    }

    fn effect_progress(self, role: Role, p: f32, smooth: f32, paired: bool) -> TransitionEffect {
        // Progress towards "fully shown" for this clip.
        let shown = match role {
            Role::Incoming => smooth,
            Role::Outgoing => 1.0 - smooth,
        };
        let mut fx = TransitionEffect::default();
        match self {
            TransitionKind::Fade => {
                // Between clips the outgoing one stays opaque under the incoming one.
                if !(paired && role == Role::Outgoing) {
                    fx.opacity = shown;
                }
            }
            TransitionKind::FadeThroughBlack | TransitionKind::FadeThroughWhite => {
                let rgb = if self == TransitionKind::FadeThroughBlack {
                    0.0
                } else {
                    1.0
                };
                // Between clips each one uses half of the time.
                let k = if paired {
                    match role {
                        Role::Outgoing => (p * 2.0).min(1.0),
                        Role::Incoming => (2.0 - p * 2.0).min(1.0),
                    }
                } else {
                    1.0 - shown
                };
                let hidden = paired
                    && match role {
                        Role::Outgoing => p >= 0.5,
                        Role::Incoming => p < 0.5,
                    };
                if hidden {
                    fx.opacity = 0.0;
                }
                fx.fade = [rgb, rgb, rgb, k];
            }
            TransitionKind::Slide(d) | TransitionKind::Push(d) => {
                let v = d.vector();
                let moves = matches!(self, TransitionKind::Push(_)) || role == Role::Incoming;
                if moves || !paired {
                    // Incoming: from the opposite side towards the centre; outgoing:
                    // from the centre out in the movement direction.
                    let distance = match role {
                        Role::Incoming => -(1.0 - smooth),
                        Role::Outgoing => smooth,
                    };
                    fx.offset = [v[0] * distance, v[1] * distance];
                }
            }
            TransitionKind::Wipe(d) => {
                // The visible part grows (incoming) or shrinks (outgoing) along `d`.
                let hidden = 1.0 - shown;
                let side = match (d, role) {
                    // Incoming: the edge moves in `d`, so the hidden part is ahead of it.
                    (Direction::Right, Role::Incoming) | (Direction::Left, Role::Outgoing) => 2,
                    (Direction::Left, Role::Incoming) | (Direction::Right, Role::Outgoing) => 0,
                    (Direction::Down, Role::Incoming) | (Direction::Up, Role::Outgoing) => 3,
                    (Direction::Up, Role::Incoming) | (Direction::Down, Role::Outgoing) => 1,
                };
                // Between clips only the incoming one is wiped in.
                if !(paired && role == Role::Outgoing) {
                    fx.crop[side] = hidden;
                }
            }
            TransitionKind::Zoom => match role {
                Role::Outgoing => {
                    fx.scale = 1.0 + 0.6 * smooth;
                    fx.opacity = 1.0 - smooth;
                }
                Role::Incoming => {
                    fx.scale = 0.7 + 0.3 * smooth;
                    if !paired {
                        fx.opacity = smooth;
                    }
                }
            },
            TransitionKind::Iris
            | TransitionKind::Blur
            | TransitionKind::Cube(_)
            | TransitionKind::PageFlip(_) => {
                fx.picture = Some(PictureTransition {
                    kind: self,
                    role,
                    progress: smooth,
                    paired,
                });
            }
        }
        fx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_edge_fades() {
        let fade = TransitionKind::Fade;
        assert_eq!(fade.effect(Role::Incoming, 0.0, false).opacity, 0.0);
        assert_eq!(fade.effect(Role::Incoming, 1.0, false).opacity, 1.0);
        assert_eq!(fade.effect(Role::Outgoing, 1.0, false).opacity, 0.0);
        assert_eq!(
            fade.effect(Role::Outgoing, 0.5, true).opacity,
            1.0,
            "under the dissolve"
        );
    }

    #[test]
    fn fade_through_black_between_clips() {
        let k = TransitionKind::FadeThroughBlack;
        let out = k.effect(Role::Outgoing, 0.25, true);
        assert_eq!(out.fade, [0.0, 0.0, 0.0, 0.5]);
        assert_eq!(out.opacity, 1.0);
        assert_eq!(k.effect(Role::Outgoing, 0.75, true).opacity, 0.0);
        assert_eq!(k.effect(Role::Incoming, 0.25, true).opacity, 0.0);
        assert_eq!(k.effect(Role::Incoming, 0.75, true).fade[3], 0.5);
        assert_eq!(k.effect(Role::Incoming, 1.0, true).fade[3], 0.0);
    }

    #[test]
    fn push_moves_both_clips_slide_only_the_incoming_one() {
        let push = TransitionKind::Push(Direction::Left);
        assert_eq!(push.effect(Role::Incoming, 0.0, true).offset, [1.0, 0.0]);
        assert_eq!(push.effect(Role::Outgoing, 1.0, true).offset, [-1.0, 0.0]);
        assert_eq!(push.effect(Role::Incoming, 1.0, true).offset, [0.0, 0.0]);
        let slide = TransitionKind::Slide(Direction::Up);
        assert_eq!(slide.effect(Role::Incoming, 0.0, true).offset, [0.0, 1.0]);
        assert_eq!(slide.effect(Role::Outgoing, 0.5, true).offset, [0.0, 0.0]);
    }

    #[test]
    fn wipe_reveals_along_the_direction() {
        let wipe = TransitionKind::Wipe(Direction::Right);
        assert_eq!(
            wipe.effect(Role::Incoming, 0.0, false).crop,
            [0.0, 0.0, 1.0, 0.0]
        );
        assert_eq!(
            wipe.effect(Role::Incoming, 0.5, false).crop,
            [0.0, 0.0, 0.5, 0.0]
        );
        // Alone, the outgoing clip disappears from the left; between clips it stays.
        assert_eq!(
            wipe.effect(Role::Outgoing, 0.5, false).crop,
            [0.5, 0.0, 0.0, 0.0]
        );
        assert_eq!(wipe.effect(Role::Outgoing, 1.0, false).crop[0], 1.0);
        assert_eq!(wipe.effect(Role::Outgoing, 0.5, true).crop, [0.0; 4]);
    }

    #[test]
    fn json_roundtrip() {
        let t = EdgeTransitions {
            start: Some(Transition {
                easing: None,
                kind: TransitionKind::Wipe(Direction::Down),
                duration: DEFAULT_TRANSITION,
            }),
            end: None,
        };
        let json = serde_json::to_string(&t).unwrap();
        assert_eq!(serde_json::from_str::<EdgeTransitions>(&json).unwrap(), t);
        assert!(!json.contains("end"), "empty edges are omitted: {json}");
    }
}
