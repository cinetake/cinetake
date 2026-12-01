//! Actual review/apply commands over generated source media, without playback.
use super::*;
use crate::actions::Action;
use crate::silence_review::{adjust, apply, current_cut};
use ct_model::{Animatable, ClipId, ClipSource, Easing, Keyframe, Project, Speed};

mod eligibility;
mod flow;
mod groups;
mod provenance;
mod stale;
mod support;

use support::*;
mod additional;
