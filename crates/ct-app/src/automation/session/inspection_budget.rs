//! Fit complete inspection rows into the unchanged framed reply budget.
use super::super::protocol::{Code, Failure, Inspection, Outcome, Reply, U64, encode_reply};

pub(super) fn fit(
    mut page: Inspection,
    sequence: U64,
    clip_offset: u64,
    marker_offset: u64,
) -> Result<Inspection, Failure> {
    loop {
        let reply = Reply {
            sequence,
            result: Ok(Outcome::Inspection(page.clone())),
        };
        match encode_reply(&reply) {
            Ok(_) => return Ok(page),
            Err(failure) if failure.code == Code::ResourceLimit => {}
            Err(failure) => return Err(failure),
        }
        // Keep progress in each requested nonempty list. Never shorten a row's
        // keys/text beyond its existing declared projection or lose an object.
        if page.clips.len() > 1 {
            page.clips.pop();
        } else if page.markers.len() > 1 {
            page.markers.pop();
        } else {
            return Err(Failure::new(
                Code::ResourceLimit,
                "inspection cannot fit one complete row per nonempty list",
            ));
        }
        let next_clip = clip_offset.saturating_add(page.clips.len() as u64);
        let next_marker = marker_offset.saturating_add(page.markers.len() as u64);
        page.next_clip_offset = (next_clip < page.clip_count.0).then_some(U64(next_clip));
        page.next_marker_offset = (next_marker < page.marker_count.0).then_some(U64(next_marker));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::protocol::{ClipInfo, ClipOpacityKeys, MAX_REPLY_BYTES, MarkerInfo};
    use ct_model::{Animatable, Time};
    use serde_json::json;

    fn inspection() -> Inspection {
        let mut curve = Animatable::constant(1.0_f32);
        for tick in 0..64 {
            curve.set_at(Time(tick), f32::from_bits(1), true);
        }
        let mut row: ClipInfo = serde_json::from_value(json!({
            "id":"1","track":"1","track_index":"0","locked":false,
            "name":null,"name_truncated":false,"start":"0","duration":"1000"
        }))
        .unwrap();
        row.name = Some("\0".repeat(1024));
        row.opacity_keys = Some(ClipOpacityKeys::from_saved(&curve));
        let mut page: Inspection = serde_json::from_value(json!({
            "document":{"token":"owned","instance":"1","epoch":"1","revision":"1","focus":[]},
            "name":"Owned inspection","dirty":false,"canvas":[32,32],
            "clip_count":"64","marker_count":"64","clips":[],"markers":[],
            "next_clip_offset":null,"next_marker_offset":null,
            "selected_clips":[],"selection_truncated":false,"scope_locked":false,
            "busy":false,"can_undo":false,"can_redo":false
        }))
        .unwrap();
        page.clips = (1..=64)
            .map(|id| {
                let mut row = row.clone();
                row.id = U64(id);
                row
            })
            .collect();
        page.markers = (1..=64)
            .map(|id| MarkerInfo {
                id: U64(id),
                time: crate::automation::protocol::I64(id as i64),
                label: "\0".repeat(1024),
                label_truncated: false,
            })
            .collect();
        page
    }

    #[test]
    fn inspection_budget_pages_whole_escaped_rows_without_losing_any_object() {
        let original = inspection();
        let raw = Reply {
            sequence: U64(u64::MAX),
            result: Ok(Outcome::Inspection(original.clone())),
        };
        assert!(
            serde_json::to_vec(&raw).unwrap().len() > MAX_REPLY_BYTES,
            "fixture reaches the actual byte limit"
        );
        let mut clip_offset = 0;
        let mut marker_offset = 0;
        let mut clips = Vec::new();
        let mut markers = Vec::new();
        let mut pages = 0;
        loop {
            let mut requested = original.clone();
            requested.clips = original
                .clips
                .iter()
                .skip(clip_offset as usize)
                .cloned()
                .collect();
            requested.markers = original
                .markers
                .iter()
                .skip(marker_offset as usize)
                .cloned()
                .collect();
            requested.next_clip_offset = None;
            requested.next_marker_offset = None;
            let page = fit(requested, U64(u64::MAX), clip_offset, marker_offset).unwrap();
            assert_eq!((page.clip_count, page.marker_count), (U64(64), U64(64)));
            assert_eq!(page.document, original.document);
            assert!(!page.clips.is_empty() || !page.markers.is_empty());
            assert!(
                encode_reply(&Reply {
                    sequence: U64(u64::MAX),
                    result: Ok(Outcome::Inspection(page.clone()))
                })
                .unwrap()
                .len()
                    <= MAX_REPLY_BYTES
            );
            clip_offset += page.clips.len() as u64;
            marker_offset += page.markers.len() as u64;
            assert_eq!(
                page.next_clip_offset,
                (clip_offset < 64).then_some(U64(clip_offset))
            );
            assert_eq!(
                page.next_marker_offset,
                (marker_offset < 64).then_some(U64(marker_offset))
            );
            clips.extend(page.clips);
            markers.extend(page.markers);
            pages += 1;
            if clip_offset == 64 && marker_offset == 64 {
                break;
            }
            assert!(pages < 65, "every returned page advances");
        }
        assert!(pages > 1);
        assert_eq!(clips, original.clips);
        assert_eq!(markers, original.markers);
    }

    #[test]
    fn inspection_budget_keeps_small_pages_and_refuses_an_unrepresentable_single_row() {
        let mut small = inspection();
        small.clips.truncate(1);
        small.markers.clear();
        small.next_clip_offset = None;
        assert_eq!(fit(small.clone(), U64(7), 63, u64::MAX).unwrap(), small);
        small.clips[0].name = Some("x".repeat(MAX_REPLY_BYTES));
        assert_eq!(
            fit(small, U64(7), 63, u64::MAX).unwrap_err().code,
            Code::ResourceLimit
        );
        let mut empty = inspection();
        empty.clips.clear();
        empty.markers.clear();
        assert_eq!(
            fit(empty.clone(), U64(7), u64::MAX, u64::MAX).unwrap(),
            empty
        );
    }
}
