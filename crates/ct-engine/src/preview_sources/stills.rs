use super::PreviewProxy;
use crate::freeze_region::{StillPatch, Stills, apply_still};
use ct_media::VideoFrame;
use ct_media::proxy::ProxyDecoder;
use ct_model::Time;
use std::path::PathBuf;

pub(crate) enum PreviewStills {
    Original(Stills),
    Proxy {
        source: PreviewProxy,
        cached: Option<Cached>,
    },
}

pub(crate) struct Cached {
    time: Time,
    size: Option<(u32, u32)>,
    frame: VideoFrame,
}

impl PreviewStills {
    pub(crate) fn new(path: PathBuf, stream: Option<usize>, proxy: Option<PreviewProxy>) -> Self {
        match proxy {
            Some(source) => Self::Proxy {
                source,
                cached: None,
            },
            None => Self::Original(Stills::new(path, stream)),
        }
    }

    pub(crate) fn apply(
        &mut self,
        frame: &mut VideoFrame,
        patch: &StillPatch,
        size: Option<(u32, u32)>,
    ) -> Result<(), String> {
        let Self::Proxy { source, cached } = self else {
            if let Self::Original(stills) = self {
                stills.apply(frame, patch, size);
            }
            return Ok(());
        };
        if cached
            .as_ref()
            .is_none_or(|c| (c.time, c.size) != (patch.frame, size))
        {
            let mut decoder = ProxyDecoder::open(source.proxy_path(), source.index())
                .map_err(|e| e.to_string())?;
            decoder.set_premultiplied(true);
            decoder.set_max_output_size(size);
            let still = decoder
                .frame_at(patch.frame)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "the proxy has no frozen frame".to_owned())?;
            *cached = Some(Cached {
                time: patch.frame,
                size,
                frame: still,
            });
        }
        let still = &cached.as_ref().expect("created above").frame;
        if (frame.width, frame.height) != (still.width, still.height) {
            return Err("the proxy frozen frame has a different size".to_owned());
        }
        apply_still(
            &mut frame.rgba,
            [frame.width, frame.height],
            &still.rgba,
            patch,
        );
        Ok(())
    }
}
