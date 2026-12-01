//! Deterministic native-owner stand-ins; no devices or decoded media are used.
use super::*;

use std::collections::VecDeque;
use std::sync::Weak;
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use ct_model::annotation::{Annotation, AudioVisualizerSource as Binding};
use ct_model::{Clip, ClipId, ClipSource, Group, Project, Time, Timeline};

use crate::audio_levels::scopes::{ScopeLimits, ScopedRequest};
use crate::audio_levels::{BUCKET_FRAMES, LevelError, SAMPLE_RATE};

#[path = "ownership/fixture.rs"]
mod fixture;
#[path = "ownership/held.rs"]
mod held;
#[path = "ownership/lifecycle.rs"]
mod lifecycle;
#[path = "ownership/panics.rs"]
mod panics;
#[path = "ownership/sharing.rs"]
mod sharing;
