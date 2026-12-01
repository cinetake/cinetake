use super::*;

fn token(bytes: &[u8], point: i64, id: u32) -> backend::RawTextToken {
    backend::RawTextToken {
        segment_index: 0,
        island_start_sample: 100,
        island_end_sample: 2000,
        token_id: id,
        native_point_cs: point,
        bytes: bytes.to_vec(),
    }
}
fn segment(text: &str) -> Vec<RawSegment> {
    vec![RawSegment {
        start_sample: 200,
        end_sample: 1500,
        text: text.into(),
    }]
}

#[test]
fn original_utf8_spans_keep_inner_punctuation_and_first_overlapping_native_point() {
    let cancel = AtomicBool::new(false);
    let text = "  «Grün», red-blue! ";
    let tokens = vec![
        token(b"  ", -1, 1),
        token("«Gr".as_bytes(), 0, 2),
        token(&[0xc3], 1, 3),
        token(&[0xbc], 2, 4),
        token("n»,".as_bytes(), 3, 5),
        token(b" red", 6, 6),
        token(b"-blue! ", 7, 7),
    ];
    let result = reconstruct(&segment(text), &tokens, 2000, &cancel)
        .unwrap()
        .unwrap();
    assert_eq!(result.anchors.len(), 2);
    let first = &result.anchors[0];
    assert_eq!(
        &text[first.byte_start as usize..first.byte_end as usize],
        "Grün"
    );
    assert_eq!((first.token_id, first.native_point_cs), (2, 0));
    assert_eq!(
        first.island_start_sample, 100,
        "point may precede segment timing; never clamped"
    );
    let second = &result.anchors[1];
    assert_eq!(
        &text[second.byte_start as usize..second.byte_end as usize],
        "red-blue"
    );
    assert_eq!((second.token_id, second.native_point_cs), (6, 6));
}

#[test]
fn reconstruction_ambiguity_unavailable_bounds_and_cancel_refuse_entire_result() {
    let cancel = AtomicBool::new(false);
    assert!(
        reconstruct(
            &segment("red blue"),
            &[token(b"red blue", 1, 1)],
            2000,
            &cancel
        )
        .is_err()
    );
    assert!(reconstruct(&segment("red"), &[token(b"red", -1, 1)], 2000, &cancel).is_err());
    assert!(reconstruct(&segment("red"), &[token(b"blue", 1, 1)], 2000, &cancel).is_err());
    assert!(reconstruct(&segment("red"), &[token(b"red", 12, 1)], 2000, &cancel).is_err());
    assert!(reconstruct(&segment("red"), &[token(b"red", -2, 1)], 2000, &cancel).is_err());
    assert!(reconstruct(&segment("red"), &[token(b"red", 1, 1)], 320_001, &cancel).is_err());
    assert!(reconstruct(&[], &[], 2000, &cancel).unwrap().is_none());
    cancel.store(true, Ordering::Release);
    assert_eq!(
        reconstruct(&[], &[], 2000, &cancel).unwrap_err(),
        "cancelled"
    );
}

#[test]
fn grouping_is_bounded_and_does_not_rewrite_numbers_or_punctuation() {
    let text = "25–30 Jahre. (2020) ---";
    let spans = word_spans(text).unwrap();
    assert_eq!(
        spans
            .iter()
            .map(|range| &text[range.clone()])
            .collect::<Vec<_>>(),
        ["25–30", "Jahre", "2020"]
    );
    assert!(word_spans(&"x ".repeat(512)).is_ok());
    assert!(word_spans(&"x ".repeat(513)).is_err());
}
