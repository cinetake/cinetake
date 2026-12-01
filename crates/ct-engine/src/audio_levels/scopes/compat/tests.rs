use super::*;
use ct_model::annotation::{AnnotationKind, AudioVisualizerSource as Binding, ShapeKind};
use ct_model::media::{AudioStreamInfo, MediaInfo, MediaItem};
use ct_model::{
    Annotation, Clip, ClipId, ClipSource, FrameRate, Group, MediaId, Speed, Time, Timeline,
};

mod fixture;
mod invalidation;
mod visual;
use fixture::*;
