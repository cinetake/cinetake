use super::PreviewProxy;
use ct_media::proxy::ProxyDecoder;
use ct_media::{FrameAt, Skip, VideoDecoder, VideoFrame};
use ct_model::Time;
use std::path::Path;

/// Only preview workers use this adapter. Exports still construct VideoDecoder.
pub(crate) enum Decoder {
    Original(VideoDecoder),
    Proxy(ProxyDecoder),
}

impl Decoder {
    pub(crate) fn open(
        path: &Path,
        stream: Option<usize>,
        proxy: Option<&PreviewProxy>,
    ) -> Result<Self, String> {
        match proxy {
            Some(proxy) => ProxyDecoder::open(proxy.proxy_path(), proxy.index())
                .map(Self::Proxy)
                .map_err(|e| e.to_string()),
            None => VideoDecoder::open(path, stream)
                .map(Self::Original)
                .map_err(|e| e.to_string()),
        }
    }

    pub(crate) fn frame_at(&mut self, at: Time) -> Result<Option<VideoFrame>, String> {
        match self {
            Self::Original(d) => d.frame_at(at).map_err(|e| e.to_string()),
            Self::Proxy(d) => d.frame_at(at).map_err(|e| e.to_string()),
        }
    }
    pub(crate) fn frame_at_or_same(
        &mut self,
        at: Time,
        shown: Option<Time>,
    ) -> Result<Option<FrameAt>, String> {
        match self {
            Self::Original(d) => d.frame_at_or_same(at, shown).map_err(|e| e.to_string()),
            Self::Proxy(d) => d.frame_at_or_same(at, shown).map_err(|e| e.to_string()),
        }
    }
    pub(crate) fn next_frame(&mut self) -> Result<Option<VideoFrame>, String> {
        match self {
            Self::Original(d) => d.next_frame().map_err(|e| e.to_string()),
            Self::Proxy(d) => d.next_frame().map_err(|e| e.to_string()),
        }
    }
    pub(crate) fn set_max_output_size(&mut self, size: Option<(u32, u32)>) {
        match self {
            Self::Original(d) => d.set_max_output_size(size),
            Self::Proxy(d) => d.set_max_output_size(size),
        }
    }
    pub(crate) fn set_premultiplied(&mut self, value: bool) {
        match self {
            Self::Original(d) => d.set_premultiplied(value),
            Self::Proxy(d) => d.set_premultiplied(value),
        }
    }
    pub(crate) fn set_skip(&mut self, skip: Skip) {
        match self {
            Self::Original(d) => d.set_skip(skip),
            Self::Proxy(d) => d.set_skip(skip),
        }
    }
    pub(crate) fn skip(&self) -> Skip {
        match self {
            Self::Original(d) => d.skip(),
            Self::Proxy(d) => d.skip(),
        }
    }
    pub(crate) fn is_exhausted(&self) -> bool {
        match self {
            Self::Original(d) => d.is_exhausted(),
            Self::Proxy(d) => d.is_exhausted(),
        }
    }
}
