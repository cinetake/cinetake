//! Independent atom reader for short, nonfragmented, millisecond writer fixtures.
//! Include from integration tests; this deliberately rejects unsupported shapes.

#[derive(Debug, PartialEq, Eq)]
pub struct ChapterClock {
    pub movie_ms: u32,
    pub track_ms: u32,
    pub media_ms: u32,
    pub gap_ms: u32,
    pub selected_media_ms: u32,
    pub samples_ms: Vec<(u32, u32)>,
    pub presentation_ms: Vec<(u32, u32)>,
}

#[derive(Clone, Copy)]
struct Atom<'a> {
    tag: [u8; 4],
    body: &'a [u8],
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(
        bytes
            .get(at..at + 4)
            .expect("truncated field")
            .try_into()
            .unwrap(),
    )
}

fn atoms(mut bytes: &[u8]) -> Vec<Atom<'_>> {
    let mut result = Vec::new();
    while !bytes.is_empty() {
        assert!(bytes.len() >= 8, "truncated atom header");
        let tag = bytes[4..8].try_into().unwrap();
        let (size, header) = match u32_at(bytes, 0) {
            0 => (bytes.len(), 8),
            1 => (
                usize::try_from(u64::from_be_bytes(
                    bytes
                        .get(8..16)
                        .expect("truncated extended header")
                        .try_into()
                        .unwrap(),
                ))
                .unwrap(),
                16,
            ),
            size => (usize::try_from(size).unwrap(), 8),
        };
        assert!(size >= header && size <= bytes.len(), "invalid atom extent");
        result.push(Atom {
            tag,
            body: &bytes[header..size],
        });
        bytes = &bytes[size..];
    }
    result
}

fn optional<'a>(bytes: &'a [u8], tag: &[u8; 4]) -> Option<Atom<'a>> {
    let mut matching = atoms(bytes).into_iter().filter(|atom| &atom.tag == tag);
    let found = matching.next();
    assert!(matching.next().is_none(), "duplicate fixture atom: {tag:?}");
    found
}

fn one<'a>(bytes: &'a [u8], tag: &[u8; 4]) -> Atom<'a> {
    optional(bytes, tag).unwrap_or_else(|| panic!("missing fixture atom: {tag:?}"))
}

fn version_zero(atom: Atom<'_>) {
    assert_eq!(
        atom.body.first(),
        Some(&0),
        "expected version-0 {:?}",
        atom.tag
    );
    assert!(atom.body.len() >= 4, "truncated full box");
}

fn media(track: Atom<'_>) -> Atom<'_> {
    one(track.body, b"mdia")
}

fn is_text(track: Atom<'_>) -> bool {
    let handler = one(media(track).body, b"hdlr");
    version_zero(handler);
    handler.body.get(8..12) == Some(b"text".as_slice())
}

fn chapter_track(movie: Atom<'_>) -> Atom<'_> {
    let mut tracks = Vec::new();
    let mut references = std::collections::BTreeSet::new();
    for track in atoms(movie.body)
        .into_iter()
        .filter(|atom| atom.tag == *b"trak")
    {
        let header = one(track.body, b"tkhd");
        version_zero(header);
        let id = u32_at(header.body, 12);
        assert!(
            id != 0 && !tracks.iter().any(|(known, _)| *known == id),
            "invalid track ID"
        );
        tracks.push((id, track));
        if let Some(reference) = optional(track.body, b"tref")
            && let Some(chapters) = optional(reference.body, b"chap")
        {
            assert!(!chapters.body.is_empty() && chapters.body.len().is_multiple_of(4));
            for target in chapters.body.as_chunks::<4>().0 {
                let target = u32_at(target, 0);
                assert_ne!(target, id, "self-referencing chapter track");
                references.insert(target);
            }
        }
    }
    assert_eq!(references.len(), 1, "expected one chapter target");
    let (_, track) = tracks
        .into_iter()
        .find(|(id, _)| references.contains(id))
        .expect("chapter reference must name an existing track");
    assert!(is_text(track), "chapter reference must name a text track");
    track
}

fn edit_clock(track: Atom<'_>) -> (u32, u32) {
    let list = one(one(track.body, b"edts").body, b"elst");
    version_zero(list);
    assert_eq!(u32_at(list.body, 4), 2, "leading gap and one media edit");
    assert_eq!(list.body.len(), 32);
    let gap = u32_at(list.body, 8);
    assert!(gap > 0);
    assert_eq!(u32_at(list.body, 12), u32::MAX, "empty leading edit");
    assert_eq!(u32_at(list.body, 16), 1 << 16, "unit leading edit rate");
    assert_eq!(
        u32_at(list.body, 24),
        0,
        "media edit starts at sample origin"
    );
    assert_eq!(u32_at(list.body, 28), 1 << 16, "unit media edit rate");
    (gap, u32_at(list.body, 20))
}

/// Read actual presentation intervals, independently of FFmpeg's chapter API.
/// Every returned clock is in milliseconds; both file timescales are checked.
pub fn read(bytes: &[u8]) -> ChapterClock {
    assert!(
        optional(bytes, b"moof").is_none(),
        "nonfragmented fixture required"
    );
    let movie = one(bytes, b"moov");
    assert!(
        optional(movie.body, b"mvex").is_none(),
        "nonfragmented fixture required"
    );
    let movie_header = one(movie.body, b"mvhd");
    version_zero(movie_header);
    assert_eq!(u32_at(movie_header.body, 12), 1000, "movie timescale");
    let movie_ms = u32_at(movie_header.body, 16);
    let track = chapter_track(movie);
    let header = one(track.body, b"tkhd");
    let track_ms = u32_at(header.body, 20);
    let media = media(track);
    let media_header = one(media.body, b"mdhd");
    version_zero(media_header);
    assert_eq!(u32_at(media_header.body, 12), 1000, "media timescale");
    let media_ms = u32_at(media_header.body, 16);
    let table = one(one(media.body, b"minf").body, b"stbl");
    assert!(
        optional(table.body, b"ctts").is_none(),
        "no composition offset in chapter fixture"
    );
    let times = one(table.body, b"stts");
    version_zero(times);
    let entries = usize::try_from(u32_at(times.body, 4)).unwrap();
    assert_eq!(times.body.len(), 8 + entries.checked_mul(8).unwrap());
    let mut samples_ms = Vec::new();
    let mut end = 0_u32;
    for entry in times.body[8..].as_chunks::<8>().0 {
        let count = usize::try_from(u32_at(entry, 0)).unwrap();
        let delta = u32_at(entry, 4);
        assert!(count > 0 && delta > 0, "nonempty chapter samples");
        assert!(
            count <= 1_000_000 - samples_ms.len(),
            "short generated fixture required"
        );
        for _ in 0..count {
            let next = end.checked_add(delta).expect("sample clock overflow");
            samples_ms.push((end, next));
            end = next;
        }
    }
    assert!(!samples_ms.is_empty());
    let sizes = one(table.body, b"stsz");
    version_zero(sizes);
    assert_eq!(u32_at(sizes.body, 8) as usize, samples_ms.len());
    assert_eq!(end, media_ms, "physical stts duration must equal mdhd");
    let (gap_ms, selected_media_ms) = edit_clock(track);
    assert!(
        selected_media_ms > 0 && selected_media_ms <= media_ms,
        "edit exceeds physical media"
    );
    assert_eq!(
        gap_ms.checked_add(selected_media_ms),
        Some(track_ms),
        "edits must span tkhd"
    );
    assert!(track_ms <= movie_ms, "chapter presentation exceeds movie");
    let presentation_ms = samples_ms
        .iter()
        .filter_map(|&(start, end)| {
            let end = end.min(selected_media_ms);
            (start < end).then(|| {
                (
                    gap_ms.checked_add(start).unwrap(),
                    gap_ms.checked_add(end).unwrap(),
                )
            })
        })
        .collect();
    ChapterClock {
        movie_ms,
        track_ms,
        media_ms,
        gap_ms,
        selected_media_ms,
        samples_ms,
        presentation_ms,
    }
}
