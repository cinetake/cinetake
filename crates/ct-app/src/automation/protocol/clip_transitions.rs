//! Stable closed transition metadata; write-duration validation is separate.
use super::I64;
use ct_model::{
    animation::Easing,
    transition::{Direction, Transition, TransitionKind},
};
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipTransition {
    pub kind: ClipTransitionKind,
    pub duration: I64,
    #[serde(deserialize_with = "required_nullable")]
    pub easing: Option<TransitionEasing>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipTransitions {
    #[serde(deserialize_with = "required_nullable")]
    pub start: Option<ClipTransition>,
    #[serde(deserialize_with = "required_nullable")]
    pub end: Option<ClipTransition>,
}

fn required_nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(deserializer)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipTransitionKind {
    Fade {},
    FadeThroughBlack {},
    FadeThroughWhite {},
    Slide { direction: TransitionDirection },
    Push { direction: TransitionDirection },
    Wipe { direction: TransitionDirection },
    Zoom {},
    Iris {},
    Blur {},
    Cube { direction: TransitionDirection },
    PageFlip { direction: TransitionDirection },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionDirection {
    Left,
    Right,
    Up,
    Down,
}
impl<'de> Deserialize<'de> for TransitionDirection {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.as_str() {
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            "up" => Ok(Self::Up),
            "down" => Ok(Self::Down),
            v => Err(de::Error::unknown_variant(
                v,
                &["left", "right", "up", "down"],
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionEasing {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    Hold,
}
impl<'de> Deserialize<'de> for TransitionEasing {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.as_str() {
            "linear" => Ok(Self::Linear),
            "ease_in" => Ok(Self::EaseIn),
            "ease_out" => Ok(Self::EaseOut),
            "ease_in_out" => Ok(Self::EaseInOut),
            "hold" => Ok(Self::Hold),
            v => Err(de::Error::unknown_variant(
                v,
                &["linear", "ease_in", "ease_out", "ease_in_out", "hold"],
            )),
        }
    }
}

impl ClipTransition {
    /// Exact representation conversion, including legacy nonpositive durations.
    /// Callers must perform their separate write/adoption admission first.
    pub fn to_model(self) -> Transition {
        Transition {
            kind: self.kind.to_model(),
            duration: ct_model::Time(self.duration.0),
            easing: self.easing.map(TransitionEasing::to_model),
        }
    }
}
impl From<Transition> for ClipTransition {
    fn from(value: Transition) -> Self {
        Self {
            kind: value.kind.into(),
            duration: I64(value.duration.ticks()),
            easing: value.easing.map(Into::into),
        }
    }
}
impl ClipTransitionKind {
    fn to_model(self) -> TransitionKind {
        match self {
            Self::Fade {} => TransitionKind::Fade,
            Self::FadeThroughBlack {} => TransitionKind::FadeThroughBlack,
            Self::FadeThroughWhite {} => TransitionKind::FadeThroughWhite,
            Self::Slide { direction } => TransitionKind::Slide(direction.to_model()),
            Self::Push { direction } => TransitionKind::Push(direction.to_model()),
            Self::Wipe { direction } => TransitionKind::Wipe(direction.to_model()),
            Self::Zoom {} => TransitionKind::Zoom,
            Self::Iris {} => TransitionKind::Iris,
            Self::Blur {} => TransitionKind::Blur,
            Self::Cube { direction } => TransitionKind::Cube(direction.to_model()),
            Self::PageFlip { direction } => TransitionKind::PageFlip(direction.to_model()),
        }
    }
}
impl From<TransitionKind> for ClipTransitionKind {
    fn from(value: TransitionKind) -> Self {
        match value {
            TransitionKind::Fade => Self::Fade {},
            TransitionKind::FadeThroughBlack => Self::FadeThroughBlack {},
            TransitionKind::FadeThroughWhite => Self::FadeThroughWhite {},
            TransitionKind::Slide(direction) => Self::Slide {
                direction: direction.into(),
            },
            TransitionKind::Push(direction) => Self::Push {
                direction: direction.into(),
            },
            TransitionKind::Wipe(direction) => Self::Wipe {
                direction: direction.into(),
            },
            TransitionKind::Zoom => Self::Zoom {},
            TransitionKind::Iris => Self::Iris {},
            TransitionKind::Blur => Self::Blur {},
            TransitionKind::Cube(direction) => Self::Cube {
                direction: direction.into(),
            },
            TransitionKind::PageFlip(direction) => Self::PageFlip {
                direction: direction.into(),
            },
        }
    }
}
impl TransitionDirection {
    fn to_model(self) -> Direction {
        match self {
            Self::Left => Direction::Left,
            Self::Right => Direction::Right,
            Self::Up => Direction::Up,
            Self::Down => Direction::Down,
        }
    }
}
impl From<Direction> for TransitionDirection {
    fn from(value: Direction) -> Self {
        match value {
            Direction::Left => Self::Left,
            Direction::Right => Self::Right,
            Direction::Up => Self::Up,
            Direction::Down => Self::Down,
        }
    }
}
impl TransitionEasing {
    fn to_model(self) -> Easing {
        match self {
            Self::Linear => Easing::Linear,
            Self::EaseIn => Easing::EaseIn,
            Self::EaseOut => Easing::EaseOut,
            Self::EaseInOut => Easing::EaseInOut,
            Self::Hold => Easing::Hold,
        }
    }
}
impl From<Easing> for TransitionEasing {
    fn from(value: Easing) -> Self {
        match value {
            Easing::Linear => Self::Linear,
            Easing::EaseIn => Self::EaseIn,
            Easing::EaseOut => Self::EaseOut,
            Easing::EaseInOut => Self::EaseInOut,
            Easing::Hold => Self::Hold,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::*;
    use serde_json::json;
    fn request(transition: ClipTransition) -> Request {
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![Edit::SetClipTransition {
                    clip: U64(1),
                    edge: ClipTrimEdge::Start,
                    transition,
                }],
            },
        }
    }
    #[test]
    fn transition_wire_requires_nullable_members_closed_kinds_and_separate_write_clock_bounds() {
        let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
        let absent: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(absent.transitions, None);
        assert_eq!(serde_json::to_value(absent).unwrap(), old);
        let empty = json!({"start":null,"end":null});
        let edges: ClipTransitions = serde_json::from_value(empty.clone()).unwrap();
        assert_eq!(serde_json::to_value(edges).unwrap(), empty);
        let valid = json!({"kind":{"kind":"fade"},"duration":"1","easing":null});
        let fade: ClipTransition = serde_json::from_value(valid.clone()).unwrap();
        assert_eq!(serde_json::to_value(fade).unwrap(), valid);
        for duration in [1, MAX_CLIP_TRANSITION_TICKS] {
            assert!(
                request(ClipTransition {
                    duration: I64(duration),
                    ..fade
                })
                .validate()
                .is_ok()
            );
        }
        for duration in [i64::MIN, -1, 0, MAX_CLIP_TRANSITION_TICKS + 1] {
            assert_eq!(
                request(ClipTransition {
                    duration: I64(duration),
                    ..fade
                })
                .validate()
                .unwrap_err()
                .code,
                Code::InvalidEdit
            );
        }
        for invalid in [
            json!({"kind":{"kind":"fade"},"duration":"1"}),
            json!({"kind":{"kind":"fade","direction":"left"},"duration":"1","easing":null}),
            json!({"kind":{"kind":"slide"},"duration":"1","easing":null}),
            json!({"kind":{"kind":"slide","direction":"Left"},"duration":"1","easing":null}),
            json!({"kind":{"kind":"slide","direction":{"left":null}},"duration":"1","easing":null}),
            json!({"kind":{"kind":"unknown"},"duration":"1","easing":null}),
            json!({"kind":{"kind":"fade"},"duration":1,"easing":null}),
            json!({"kind":{"kind":"fade"},"duration":"01","easing":null}),
            json!({"kind":{"kind":"fade"},"duration":"1","easing":"EaseIn"}),
        ] {
            assert!(serde_json::from_value::<ClipTransition>(invalid).is_err());
        }
        for invalid in [
            json!({"start":null}),
            json!({"end":null}),
            json!({"start":null,"end":null,"path":[]}),
        ] {
            assert!(serde_json::from_value::<ClipTransitions>(invalid).is_err());
        }
        for kind in TransitionKind::ALL {
            let model = Transition {
                kind,
                duration: ct_model::Time(-7),
                easing: None,
            };
            let dto = ClipTransition::from(model);
            assert_eq!(dto.to_model(), model);
            assert_eq!(
                serde_json::from_value::<ClipTransition>(serde_json::to_value(dto).unwrap())
                    .unwrap(),
                dto
            );
        }
        for easing in Easing::ALL {
            let model = Transition {
                kind: TransitionKind::Fade,
                duration: ct_model::Time(i64::MAX),
                easing: Some(easing),
            };
            assert_eq!(ClipTransition::from(model).to_model(), model);
        }
        for (edit, result) in [
            (
                Edit::SetClipTransition {
                    clip: U64(1),
                    edge: ClipTrimEdge::End,
                    transition: fade,
                },
                EditResult::SetClipTransition {
                    clip: U64(1),
                    edge: ClipTrimEdge::End,
                },
            ),
            (
                Edit::ClearClipTransition {
                    clip: U64(1),
                    edge: ClipTrimEdge::Start,
                },
                EditResult::ClearClipTransition {
                    clip: U64(1),
                    edge: ClipTrimEdge::Start,
                },
            ),
        ] {
            assert_eq!(
                serde_json::from_value::<Edit>(serde_json::to_value(&edit).unwrap()).unwrap(),
                edit
            );
            assert_eq!(
                serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap())
                    .unwrap(),
                result
            );
        }
        for tag in ["set_clip_transition", "clear_clip_transition"] {
            assert!(
                Capabilities::default()
                    .batch_edits
                    .iter()
                    .any(|edit| edit == tag)
            );
        }
    }
}
