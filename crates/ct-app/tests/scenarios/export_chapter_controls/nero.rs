//! Strict test-only reader for the generated FFmpeg8.1 Nero chapter box.
use std::{fs::File, io::Read, path::Path};

const MAX_FILE_BYTES: usize = 1024 * 1024;
const MAX_BOXES: usize = 256;
type Chapters = Vec<(u64, String)>;

pub(super) fn read(path: &Path) -> Option<Chapters> {
    let mut bytes = Vec::new();
    File::open(path)
        .unwrap()
        .take((MAX_FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .unwrap();
    assert!(bytes.len() <= MAX_FILE_BYTES, "generated MP4 size bound");
    let moov = payload(&bytes, b"moov").unwrap().expect("MP4 movie box");
    let udta = payload(moov, b"udta").unwrap()?;
    let chpl = payload(udta, b"chpl").unwrap()?;
    Some(parse_chapters(chpl).unwrap())
}

fn payload<'a>(mut bytes: &'a [u8], wanted: &[u8; 4]) -> Result<Option<&'a [u8]>, &'static str> {
    let mut found = None;
    let mut count = 0;
    while !bytes.is_empty() {
        count += 1;
        if count > MAX_BOXES || bytes.len() < 8 {
            return Err("box count or header bound");
        }
        let declared = u32::from_be_bytes(bytes[..4].try_into().unwrap());
        let (header, size) = match declared {
            0 => return Err("unbounded box is not expected in completed generated files"),
            1 if bytes.len() >= 16 => (
                16,
                usize::try_from(u64::from_be_bytes(bytes[8..16].try_into().unwrap()))
                    .map_err(|_| "box size does not fit memory index")?,
            ),
            1 => return Err("truncated extended header"),
            size => (8, size as usize),
        };
        if size < header || size > bytes.len() {
            return Err("box exceeds enclosing bytes");
        }
        if &bytes[4..8] == wanted {
            if found.is_some() {
                return Err("duplicate target box");
            }
            found = Some(&bytes[header..size]);
        }
        bytes = &bytes[size..];
    }
    Ok(found)
}

fn parse_chapters(bytes: &[u8]) -> Result<Chapters, &'static str> {
    if bytes.len() < 9 || bytes[..8] != [1, 0, 0, 0, 0, 0, 0, 0] {
        return Err("unsupported Nero full-box header");
    }
    let mut rest = &bytes[9..];
    let mut chapters = Vec::new();
    for _ in 0..bytes[8] {
        if rest.len() < 9 {
            return Err("truncated chapter entry");
        }
        let start_100ns = u64::from_be_bytes(rest[..8].try_into().unwrap());
        let length = usize::from(rest[8]);
        rest = &rest[9..];
        if length > rest.len() {
            return Err("title exceeds chapter box");
        }
        let title = std::str::from_utf8(&rest[..length]).map_err(|_| "title is not UTF-8")?;
        chapters.push((start_100ns, title.to_owned()));
        rest = &rest[length..];
    }
    if !rest.is_empty() {
        return Err("unclaimed chapter bytes");
    }
    Ok(chapters)
}

#[test]
fn box_reader_rejects_truncation_overrun_duplicates_and_unbounded_sizes() {
    for invalid in [
        &b"\0\0\0\x08moo"[..],
        &b"\0\0\0\x07moov"[..],
        &b"\0\0\0\x09moov"[..],
        &b"\0\0\0\0moov"[..],
        &b"\0\0\0\x01moov"[..],
        &b"\0\0\0\x08moov\0\0\0\x08moov"[..],
    ] {
        assert!(payload(invalid, b"moov").is_err());
    }
    let mut extended = Vec::from(&b"\0\0\0\x01moov"[..]);
    extended.extend_from_slice(&16u64.to_be_bytes());
    assert_eq!(payload(&extended, b"moov"), Ok(Some(&[][..])));
    let repeated = b"\0\0\0\x08free".repeat(MAX_BOXES + 1);
    assert!(payload(&repeated, b"moov").is_err());
}

#[test]
fn chapter_reader_preserves_literal_ticks_and_rejects_incomplete_titles() {
    let mut body = vec![1, 0, 0, 0, 0, 0, 0, 0, 1];
    body.extend_from_slice(&5_000_000u64.to_be_bytes());
    body.extend_from_slice(&[2, 0xce, 0xb1]);
    assert_eq!(
        parse_chapters(&body).unwrap(),
        vec![(5_000_000, "α".into())]
    );
    for length in 0..body.len() {
        assert!(parse_chapters(&body[..length]).is_err());
    }
    let mut trailing = body.clone();
    trailing.push(0);
    assert!(parse_chapters(&trailing).is_err());
    *body.last_mut().unwrap() = 0xff;
    assert!(parse_chapters(&body).is_err());
}
