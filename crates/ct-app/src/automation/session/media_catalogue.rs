//! Root saved-media pages only; never probes, exposes paths or grants placement.
use super::*;
use crate::media_library::EntryStatus;
use ct_model::MediaKind;

impl Session {
    pub(super) fn inspect_media(
        &self,
        app: &EditorApp,
        offset: u64,
        limit: u32,
    ) -> MediaInspection {
        let media = &app.root_project().media;
        let count = media.len() as u64;
        let slice = usize::try_from(offset)
            .ok()
            .and_then(|at| media.get(at..))
            .unwrap_or(&[]);
        let page: Vec<_> = slice
            .iter()
            .take(limit as usize)
            .map(|item| {
                let (name, name_truncated) = bounded_text(&item.name);
                MediaCatalogueItem {
                    id: U64(item.id.0),
                    name,
                    name_truncated,
                    duration: I64(item.info.duration.ticks()),
                    is_still_image: item.info.is_still_image,
                    kind: item
                        .info
                        .kind()
                        .map(|kind| match kind {
                            MediaKind::Video => MediaCatalogueKind::Video,
                            MediaKind::Audio => MediaCatalogueKind::Audio,
                            MediaKind::Image => MediaCatalogueKind::Image,
                        })
                        .into(),
                    video_count: U64(item.info.video.len() as u64),
                    audio_count: U64(item.info.audio.len() as u64),
                    first_video: item
                        .info
                        .video
                        .first()
                        .map(|video| MediaVideoSummary {
                            index: U64(video.index as u64),
                            width: U64(u64::from(video.width)),
                            height: U64(u64::from(video.height)),
                            rotation: video.rotation,
                            frame_rate: video
                                .frame_rate
                                .map(|rate| FrameRateInfo {
                                    num: U64(u64::from(rate.num)),
                                    den: U64(u64::from(rate.den)),
                                })
                                .into(),
                        })
                        .into(),
                    first_audio: item
                        .info
                        .audio
                        .first()
                        .map(|audio| MediaAudioSummary {
                            index: U64(audio.index as u64),
                            sample_rate: U64(u64::from(audio.sample_rate)),
                            channels: U64(u64::from(audio.channels)),
                        })
                        .into(),
                    ready: app
                        .media
                        .get(item.id)
                        .is_some_and(|entry| entry.status == EntryStatus::Ready),
                    current_import: self.inputs.current_import(app, item.id).is_some(),
                }
            })
            .collect();
        let next_offset = offset
            .checked_add(page.len() as u64)
            .filter(|next| *next < count)
            .map(U64);
        MediaInspection {
            document: self.document_ref(app),
            media_count: U64(count),
            media: page,
            next_offset,
        }
    }
}

#[cfg(test)]
#[path = "media_catalogue/tests.rs"]
mod tests;
