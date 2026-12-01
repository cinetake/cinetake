//! Saved source binding only: no media lookup, validation, path, probe or I/O.
use super::{ClipMediaBinding, ClipStreamIndex, U64};
use ct_model::ClipSource;

pub(super) fn inspect(source: &ClipSource) -> ClipMediaBinding {
    match source {
        ClipSource::Media {
            media,
            video_stream,
            audio_stream,
        } => {
            // Saved usize indices fit U64 on every supported 32/64-bit target.
            // They are global file indices, never positions in filtered metadata.
            let stream = |index: Option<usize>| {
                index.map_or(ClipStreamIndex::None, |index| {
                    ClipStreamIndex::Index(U64(index as u64))
                })
            };
            ClipMediaBinding::Media {
                media: U64(media.0),
                video_stream: stream(*video_stream),
                audio_stream: stream(*audio_stream),
            }
        }
        _ => ClipMediaBinding::NotMedia {},
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::ClipInfo;
    use serde_json::json;

    #[test]
    fn saved_media_binding_wire_requires_nullable_global_strings_and_reads_old_rows() {
        let old = json!({
            "id":"9007199254740993","track":"1","track_index":"0","locked":false,
            "name":null,"name_truncated":false,"start":"0","duration":"352800000"
        });
        let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(row.media_binding, None, "old omission means unavailable");
        assert_eq!(serde_json::to_value(row).unwrap(), old);
        for wire in [
            json!({"state":"not_media"}),
            json!({"state":"media","media":"18446744073709551615","video_stream":"9007199254740993","audio_stream":null}),
            json!({"state":"media","media":"7","video_stream":null,"audio_stream":"18446744073709551615"}),
            json!({"state":"media","media":"7","video_stream":null,"audio_stream":null}),
        ] {
            let value: ClipMediaBinding = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(value).unwrap(), wire);
            let mut current = old.clone();
            current["media_binding"] = wire;
            assert_eq!(
                serde_json::from_value::<ClipInfo>(current)
                    .unwrap()
                    .media_binding,
                Some(value)
            );
        }
        for wire in [
            json!({"state":"media","media":"7","audio_stream":null}),
            json!({"state":"media","media":"7","video_stream":null}),
            json!({"state":"media","media":"7","video_stream":1,"audio_stream":null}),
            json!({"state":"media","media":"7","video_stream":"01","audio_stream":null}),
            json!({"state":"media","media":7,"video_stream":null,"audio_stream":null}),
            json!({"state":"media","media":"7","video_stream":null,"audio_stream":null,"path":"hidden.mp4"}),
            json!({"state":"not_media","media":"7"}),
        ] {
            assert!(
                serde_json::from_value::<ClipMediaBinding>(wire.clone()).is_err(),
                "{wire}"
            );
        }
        assert_eq!(
            inspect(&ClipSource::Media {
                media: ct_model::MediaId(u64::MAX),
                video_stream: Some(usize::MAX),
                audio_stream: None,
            }),
            ClipMediaBinding::Media {
                media: U64(u64::MAX),
                video_stream: ClipStreamIndex::Index(U64(usize::MAX as u64)),
                audio_stream: ClipStreamIndex::None,
            }
        );
        assert_eq!(
            inspect(&ClipSource::Color([0; 4])),
            ClipMediaBinding::NotMedia {}
        );
    }
}
