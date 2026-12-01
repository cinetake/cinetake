use super::*;
use crate::{FrameAt, Skip, VideoDecoder, VideoFrame};
use std::path::Path;
use std::sync::Arc;

/// A decoder for a validated, immutable proxy bundle. The caller must retain its
/// bundle lease until this decoder is dropped. Errors are terminal; fallback to
/// original video belongs to the playback owner, never to one isolated stream.
pub struct ProxyDecoder {
    decoder: VideoDecoder,
    index: Arc<ProxyIndex>,
    next: usize,
    failed: bool,
    skip: Skip,
}

impl ProxyDecoder {
    pub fn open(path: &Path, index: Arc<ProxyIndex>) -> Result<Self> {
        index.validate()?;
        if std::fs::metadata(path)?.len() != index.video_bytes {
            return Err(ProxyError::Index("video length"));
        }
        let info = crate::probe(path)?;
        if info.video.len() != 1
            || !info.audio.is_empty()
            || info.video[0].index != 0
            || info.video[0].codec != "ffv1"
            || [info.video[0].width, info.video[0].height] != index.proxy_size
        {
            return Err(ProxyError::Index("video profile"));
        }
        let mut decoder = VideoDecoder::open_observed(path, Some(0), false)?;
        if !index.alpha {
            // Enforce V1 on decoded native pixels before resize or retained-frame
            // short circuits can hide a tiny transparent source pixel.
            decoder.require_opaque_pixels();
        }
        Ok(Self {
            decoder,
            index,
            next: 0,
            failed: false,
            skip: Skip::None,
        })
    }

    pub fn source_size(&self) -> (u32, u32) {
        self.index.source_size()
    }
    pub fn stream_index(&self) -> usize {
        self.index.original_stream_index()
    }
    pub fn conversions(&self) -> u64 {
        self.decoder.conversions()
    }
    pub fn is_exhausted(&self) -> bool {
        self.next >= self.index.frame_count()
    }
    pub fn set_max_output_size(&mut self, maximum: Option<(u32, u32)>) {
        self.decoder.set_max_output_size(maximum);
    }
    pub fn set_premultiplied(&mut self, value: bool) {
        self.decoder.set_premultiplied(value);
    }
    /// Every stored frame is independent; keyframe-only mode still addresses the
    /// same source ordinal, without conforming the original clock.
    pub fn set_skip(&mut self, skip: Skip) {
        self.skip = skip;
    }
    pub fn skip(&self) -> Skip {
        self.skip
    }

    fn checked<T>(&mut self, operation: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.failed {
            return Err(ProxyError::DecoderFailed);
        }
        let result = operation(self);
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    pub fn seek(&mut self, time: Time) -> Result<()> {
        self.checked(|this| {
            let ordinal = this.index.ordinal(time);
            this.decoder.seek(storage_time(ordinal))?;
            this.next = ordinal;
            Ok(())
        })
    }

    pub fn next_frame(&mut self) -> Result<Option<VideoFrame>> {
        self.checked(|this| {
            if this.next == this.index.frame_count() {
                return Ok(None);
            }
            match this.at_ordinal(this.next, None)? {
                FrameAt::New(frame) => Ok(Some(frame)),
                FrameAt::Same => Err(ProxyError::Index("unexpected retained picture")),
            }
        })
    }

    pub fn frame_at(&mut self, time: Time) -> Result<Option<VideoFrame>> {
        Ok(match self.frame_at_or_same(time, None)? {
            Some(FrameAt::New(frame)) => Some(frame),
            Some(FrameAt::Same) | None => None,
        })
    }

    pub fn frame_at_or_same(&mut self, time: Time, shown: Option<Time>) -> Result<Option<FrameAt>> {
        self.checked(|this| this.at_ordinal(this.index.ordinal(time), shown).map(Some))
    }

    fn at_ordinal(&mut self, ordinal: usize, shown: Option<Time>) -> Result<FrameAt> {
        let stored = storage_time(ordinal);
        let original = self.index.pts[ordinal];
        let shown = shown.filter(|time| *time == original).map(|_| stored);
        let result = self
            .decoder
            .frame_at_or_same(stored, shown)?
            .ok_or(ProxyError::Index("missing stored picture"))?;
        let result = match result {
            FrameAt::New(mut frame) => {
                if frame.pts != stored
                    || (!self.index.alpha
                        && frame.rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 255))
                {
                    return Err(ProxyError::Index("wrong stored ordinal or alpha"));
                }
                frame.pts = original;
                FrameAt::New(frame)
            }
            FrameAt::Same => FrameAt::Same,
        };
        self.next = ordinal + 1;
        Ok(result)
    }
}
