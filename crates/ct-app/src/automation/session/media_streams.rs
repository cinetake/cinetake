//! Pages the saved root metadata only, without source discovery or probing.
use super::*;
use ct_model::media::{AudioStreamInfo, VideoStreamInfo};

fn title(value: Option<&str>) -> (MediaNullable<String>, bool) {
    value.map_or((MediaNullable::None, false), |value| {
        let (text, truncated) = bounded_text(value);
        (MediaNullable::Value(text), truncated)
    })
}
fn video(value: &VideoStreamInfo) -> MediaStreamInfo {
    let (title, title_truncated) = title(value.title.as_deref());
    MediaStreamInfo::Video {
        index: U64(value.index as u64),
        width: U64(u64::from(value.width)),
        height: U64(u64::from(value.height)),
        rotation: value.rotation,
        frame_rate: value
            .frame_rate
            .map(|rate| FrameRateInfo {
                num: U64(u64::from(rate.num)),
                den: U64(u64::from(rate.den)),
            })
            .into(),
        title,
        title_truncated,
    }
}
fn audio(value: &AudioStreamInfo) -> MediaStreamInfo {
    let (title, title_truncated) = title(value.title.as_deref());
    MediaStreamInfo::Audio {
        index: U64(value.index as u64),
        sample_rate: U64(u64::from(value.sample_rate)),
        channels: U64(u64::from(value.channels)),
        title,
        title_truncated,
    }
}

impl Session {
    pub(super) fn inspect_media_streams(
        &self,
        app: &EditorApp,
        media: U64,
        offset: u64,
        limit: u32,
    ) -> Result<MediaStreamsInspection, Failure> {
        let mut matching = app
            .root_project()
            .media
            .iter()
            .filter(|item| item.id.0 == media.0);
        let item = matching.next().ok_or_else(|| {
            Failure::new(Code::NotFound, "media is absent from the root catalogue")
        })?;
        if matching.next().is_some() {
            return Err(Failure::new(
                Code::InvalidEdit,
                "root media identity is ambiguous",
            ));
        }
        let info = &item.info;
        let count = info
            .video
            .len()
            .checked_add(info.audio.len())
            .ok_or_else(|| {
                Failure::new(Code::InvalidEdit, "saved stream count is unrepresentable")
            })?;
        let mut streams = Vec::new();
        // Index into at most limit saved rows; a large offset never walks or formats
        // discarded titles/streams. No source lookup or metadata validation occurs.
        for step in 0..limit.min(MAX_PAGE) {
            let Some(index) = offset
                .checked_add(u64::from(step))
                .and_then(|value| usize::try_from(value).ok())
            else {
                break;
            };
            let row = if let Some(value) = info.video.get(index) {
                Some(video(value))
            } else {
                index
                    .checked_sub(info.video.len())
                    .and_then(|at| info.audio.get(at))
                    .map(audio)
            };
            let Some(row) = row else {
                break;
            };
            streams.push(row);
        }
        let next_offset = offset
            .checked_add(streams.len() as u64)
            .filter(|next| *next < count as u64)
            .map(U64);
        Ok(MediaStreamsInspection {
            document: self.document_ref(app),
            media,
            stream_count: U64(count as u64),
            streams,
            next_offset,
        })
    }
}

#[cfg(test)]
#[path = "media_streams/tests.rs"]
mod tests;
