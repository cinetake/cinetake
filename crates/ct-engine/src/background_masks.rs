//! Background removal masks: precomputed coverage videos of original media streams.
//!
//! A mask video is a derived indexed video ([`ct_media::proxy::generate_derived`])
//! whose stored pictures hold a grey coverage value per pixel. Its index keeps the
//! source clock, so the mask shown with a clip is the one computed from the very
//! source picture shown, in the preview and in the export alike. Masks are runtime
//! data: the project only stores the effect's edge settings, and the owner of the
//! mask files (the application's cache) hands validated bindings to the renderer.
//!
//! A clip whose mask is not available is drawn without one; the first such clip of
//! a render is recorded so that an export can refuse instead of writing the clip with
//! its background.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ct_media::FrameAt;
use ct_media::proxy::{ProxyDecoder, ProxyIndex};
use ct_model::{Clip, ClipId, ClipSource, Project, Time};
use ct_render::{AlphaMaskStyle, Layer, MaskData};

/// Invalid binding metadata; construction never opens files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MaskBindingError {
    #[error("the mask index describes another source stream")]
    MismatchedStream,
    #[error("more than one mask describes the same source span")]
    Duplicate,
    #[error("the mask covers no source time")]
    EmptySpan,
}

struct Binding {
    original_path: PathBuf,
    original_stream: usize,
    mask_path: PathBuf,
    index: Arc<ProxyIndex>,
    /// Source times whose pictures the mask holds.
    span: Range<Time>,
    // Keeps the mask files from being reclaimed while a decoder may read them; it
    // must not do cleanup I/O when dropped.
    _lease: Arc<dyn Send + Sync>,
}

/// One validated mask video of one original video stream.
#[derive(Clone)]
pub struct MaskBinding(Arc<Binding>);

impl std::fmt::Debug for MaskBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MaskBinding")
            .field("original_path", &self.0.original_path)
            .field("original_stream", &self.0.original_stream)
            .field("mask_path", &self.0.mask_path)
            .field("span", &self.0.span)
            .finish_non_exhaustive()
    }
}

impl MaskBinding {
    /// A mask of the pictures of `original_stream` shown during `span`.
    pub fn new(
        original_path: PathBuf,
        original_stream: usize,
        mask_path: PathBuf,
        index: Arc<ProxyIndex>,
        span: Range<Time>,
        lease: Arc<dyn Send + Sync>,
    ) -> Result<Self, MaskBindingError> {
        if index.original_stream_index() != original_stream {
            return Err(MaskBindingError::MismatchedStream);
        }
        if span.is_empty() {
            return Err(MaskBindingError::EmptySpan);
        }
        Ok(Self(Arc::new(Binding {
            original_path,
            original_stream,
            mask_path,
            index,
            span,
            _lease: lease,
        })))
    }

    pub fn span(&self) -> Range<Time> {
        self.0.span.clone()
    }

    pub fn original_path(&self) -> &Path {
        &self.0.original_path
    }

    pub fn original_stream(&self) -> usize {
        self.0.original_stream
    }

    pub fn mask_path(&self) -> &Path {
        &self.0.mask_path
    }
}

/// Why a clip that removes its background was drawn without a mask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaskUnavailableReason {
    /// No mask was computed for the clip's source stream (or the clip shows none).
    Missing,
    /// The mask video could not be opened or decoded.
    Unreadable(String),
}

/// The first clip of a render whose mask was needed but not available.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaskUnavailable {
    /// The clip's runtime id (clips inside groups have their own).
    pub clip: ClipId,
    pub source: PathBuf,
    pub reason: MaskUnavailableReason,
}

struct Decoder {
    binding: MaskBinding,
    decoder: ProxyDecoder,
    shown: Option<Time>,
    mask: Option<MaskData>,
}

#[derive(Default)]
struct State {
    /// By runtime clip id: each clip reads its own position of its source.
    decoders: HashMap<ClipId, Decoder>,
    used: HashSet<ClipId>,
    /// Clips whose mask could not be opened stay unmasked until the bindings change.
    failed: HashMap<ClipId, String>,
    unavailable: Option<MaskUnavailable>,
}

/// The masks a render may use, with the decoders reading them. Shared by every
/// nesting level of a scene (see [`crate::composition::SceneOptions`]).
#[derive(Default)]
pub struct BackgroundMasks {
    bindings: HashMap<(PathBuf, usize), Vec<MaskBinding>>,
    state: Mutex<State>,
}

impl std::fmt::Debug for BackgroundMasks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BackgroundMasks")
            .field("bindings", &self.bindings.len())
            .finish_non_exhaustive()
    }
}

impl BackgroundMasks {
    /// No masks: every clip that removes its background is unavailable.
    pub fn none() -> Self {
        Self::default()
    }

    pub fn new(bindings: impl IntoIterator<Item = MaskBinding>) -> Result<Self, MaskBindingError> {
        let mut map: HashMap<(PathBuf, usize), Vec<MaskBinding>> = HashMap::new();
        for binding in bindings {
            let key = (binding.0.original_path.clone(), binding.0.original_stream);
            let spans = map.entry(key).or_default();
            if spans.iter().any(|known| known.0.span == binding.0.span) {
                return Err(MaskBindingError::Duplicate);
            }
            spans.push(binding);
        }
        Ok(Self {
            bindings: map,
            state: Mutex::default(),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    /// Every mask, for another render: a set built from them on another thread (an
    /// export next to the preview) has decoders of its own.
    pub fn bindings(&self) -> Vec<MaskBinding> {
        self.bindings.values().flatten().cloned().collect()
    }

    /// A mask of an original stream that holds the picture shown at `source_time`.
    /// Of several, the one added last wins.
    pub fn binding(
        &self,
        original_path: &Path,
        stream: usize,
        source_time: Time,
    ) -> Option<&MaskBinding> {
        self.bindings
            .get(&(original_path.to_path_buf(), stream))?
            .iter()
            .rev()
            .find(|binding| binding.0.span.contains(&source_time))
    }

    /// The first clip since the last call whose mask was needed but not available.
    pub fn take_unavailable(&self) -> Option<MaskUnavailable> {
        self.lock().unavailable.take()
    }

    /// Closes the decoders of clips not drawn since the last call. Call it once per
    /// rendered frame (it keeps working without, holding one decoder per clip).
    pub fn finish_frame(&self) {
        let mut state = self.lock();
        let used = std::mem::take(&mut state.used);
        state.decoders.retain(|id, _| used.contains(id));
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        // A panic while decoding leaves only caches behind; keep using them.
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Puts the mask of `clip` (drawn as `runtime_id` at time `t` of `project`, the
    /// timeline that holds it) into the style of its picture layer. Clips without
    /// background removal are left unchanged.
    pub(crate) fn apply(
        &self,
        project: &Project,
        clip: &Clip,
        runtime_id: ClipId,
        t: Time,
        layer: &mut Layer,
    ) {
        let Some(removal) = clip.effects.background_removal else {
            return;
        };
        match self.mask(project, clip, runtime_id, t) {
            Ok(mask) => {
                let (low, high) = removal.ramp();
                layer.style.get_or_insert_default().alpha_mask =
                    Some(AlphaMaskStyle { mask, low, high });
            }
            Err((source, reason)) => {
                self.lock().unavailable.get_or_insert(MaskUnavailable {
                    clip: runtime_id,
                    source,
                    reason,
                });
            }
        }
    }

    fn mask(
        &self,
        project: &Project,
        clip: &Clip,
        runtime_id: ClipId,
        t: Time,
    ) -> Result<MaskData, (PathBuf, MaskUnavailableReason)> {
        let ClipSource::Media {
            media,
            video_stream,
            ..
        } = &clip.source
        else {
            return Err((PathBuf::new(), MaskUnavailableReason::Missing));
        };
        let Some(item) = project.media(*media) else {
            return Err((PathBuf::new(), MaskUnavailableReason::Missing));
        };
        let missing = || (item.path.clone(), MaskUnavailableReason::Missing);
        // The decoder of the picture takes the first video stream when none is set.
        let stream = video_stream
            .or_else(|| item.info.video.first().map(|video| video.index))
            .ok_or_else(missing)?;
        let source_time = crate::composition::source_time(project, clip, t);
        let binding = self
            .binding(&item.path, stream, source_time)
            .ok_or_else(missing)?
            .clone();
        let mut state = self.lock();
        state.used.insert(runtime_id);
        if let Some(error) = state.failed.get(&runtime_id) {
            return Err((
                item.path.clone(),
                MaskUnavailableReason::Unreadable(error.clone()),
            ));
        }
        let unreadable = |state: &mut State, error: String| {
            state.decoders.remove(&runtime_id);
            state.failed.insert(runtime_id, error.clone());
            (item.path.clone(), MaskUnavailableReason::Unreadable(error))
        };
        let reusable = state
            .decoders
            .get(&runtime_id)
            .is_some_and(|entry| Arc::ptr_eq(&entry.binding.0, &binding.0));
        if !reusable {
            match ProxyDecoder::open(&binding.0.mask_path, Arc::clone(&binding.0.index)) {
                Ok(mut decoder) => {
                    // Coverage is read from straight values.
                    decoder.set_premultiplied(false);
                    state.decoders.insert(
                        runtime_id,
                        Decoder {
                            binding,
                            decoder,
                            shown: None,
                            mask: None,
                        },
                    );
                }
                Err(error) => return Err(unreadable(&mut state, error.to_string())),
            }
        }
        let entry = state.decoders.get_mut(&runtime_id).expect("decoder opened");
        let outcome = match entry.decoder.frame_at_or_same(source_time, entry.shown) {
            Ok(Some(FrameAt::New(frame))) => {
                let coverage = frame.rgba.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
                entry.shown = Some(frame.pts);
                entry.mask = Some(MaskData {
                    // Masks have their own texture slots, one per drawn clip.
                    key: runtime_id.0,
                    serial: ct_render::ImageData::next_serial(),
                    width: frame.width,
                    height: frame.height,
                    coverage: Arc::new(coverage),
                });
                Ok(())
            }
            Ok(Some(FrameAt::Same) | None) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
        .and_then(|()| {
            entry
                .mask
                .clone()
                .ok_or_else(|| "the mask video holds no picture".to_owned())
        });
        outcome.map_err(|error| unreadable(&mut state, error))
    }
}

/// The source times `clip` of `project` shows, also beyond its cuts during its
/// transitions: what its mask must cover. `None` for clips without a moving picture.
pub fn source_span(project: &Project, clip: &Clip) -> Option<Range<Time>> {
    if !matches!(clip.source, ClipSource::Media { .. }) {
        return None;
    }
    let map = crate::composition::SourceMap::of(project, clip);
    if map.image {
        return None;
    }
    let before = clip.transitions.start.map_or(Time::ZERO, |t| t.duration);
    let after = clip.transitions.end.map_or(Time::ZERO, |t| t.duration);
    let first = map.at(clip.start - before);
    let last = map.at(clip.end() + after - Time(1));
    Some(first.min(last)..first.max(last) + Time(1))
}

#[cfg(test)]
mod tests;
