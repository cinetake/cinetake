//! Pure scoped-demand admission: no decoder, device, worker or media fixture.

use std::sync::Arc;

use ct_engine::audio_levels::scopes::{
    ScopeError, ScopeLimits, ScopeManifest, ScopedRequest, SourceKey,
};
use ct_engine::audio_levels::{
    MAX_BUCKETS, MAX_CACHE_BYTES, MAX_ENVELOPE_BUCKETS, MAX_SPECTRUM_BUCKETS, PayloadMode,
};
use ct_model::annotation::AudioVisualizerSource;
use ct_model::{Annotation, Clip, ClipId, ClipSource, Project, Time, Timeline, TrackId};

#[path = "audio_scope_budget/admission.rs"]
mod admission;
#[path = "audio_scope_budget/fixture.rs"]
mod fixture;
#[path = "audio_scope_budget/requests.rs"]
mod requests;

use fixture::*;
