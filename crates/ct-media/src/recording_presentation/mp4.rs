//! The nonfragmented movie/edit shape produced by our MP4 writer, not a general
//! ISO BMFF parser. No duration from `mvhd`, `tkhd` or `mdhd` is an AV endpoint.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::AtomicBool;

use super::{Result, check_cancel, clock::Clock, require, uncertain};

const MAX_MOOV: usize = 64 * 1024 * 1024;
const MAX_BOXES: usize = 100_000;

#[derive(Debug)]
pub(super) struct Movie {
    pub tracks: Vec<Track>,
}

#[derive(Debug)]
pub(super) struct Track {
    pub id: u32,
    pub kind: [u8; 4],
    pub scale: u32,
    pub edit: Option<Edit>,
    pub chapter_ids: Vec<u32>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Edit {
    pub first: Clock,
    pub end: Clock,
    pub media_time: i64,
}

#[derive(Clone, Copy)]
struct Atom<'a> {
    tag: [u8; 4],
    data: &'a [u8],
}

pub(super) fn read(file: &mut File, cancel: &AtomicBool) -> Result<Movie> {
    let length = file.metadata()?.len();
    file.seek(SeekFrom::Start(0))?;
    let mut at = 0u64;
    let mut moov = None;
    let mut ftyp = false;
    let mut mdat = false;
    let mut count = 0usize;
    while at < length {
        check_cancel(cancel)?;
        count += 1;
        require(
            count <= MAX_BOXES && length - at >= 8,
            "invalid MP4 top-level boxes",
        )?;
        let mut header = [0u8; 16];
        file.read_exact(&mut header[..8])?;
        let short = u32::from_be_bytes(header[..4].try_into().unwrap());
        let (size, head) = if short == 1 {
            file.read_exact(&mut header[8..])?;
            (u64::from_be_bytes(header[8..].try_into().unwrap()), 16u64)
        } else {
            (u64::from(short), 8u64)
        };
        require(
            size >= head && size <= length - at,
            "unbounded/truncated MP4 box",
        )?;
        match &header[4..8] {
            b"ftyp" => {
                require(
                    !ftyp && (8..=4096).contains(&(size - head)),
                    "invalid MP4 file type",
                )?;
                let mut bytes = vec![0; (size - head) as usize];
                file.read_exact(&mut bytes)?;
                require(
                    matches!(&bytes[..4], b"isom" | b"mp42" | b"mp41"),
                    "not an own-output MP4 brand",
                )?;
                ftyp = true;
            }
            b"moov" => {
                require(
                    moov.is_none() && size - head <= MAX_MOOV as u64,
                    "missing/bounded single movie box required",
                )?;
                let mut bytes = vec![0; (size - head) as usize];
                for block in bytes.chunks_mut(64 * 1024) {
                    check_cancel(cancel)?;
                    file.read_exact(block)?;
                }
                moov = Some(bytes);
            }
            b"mdat" => mdat = true,
            b"free" | b"skip" | b"wide" => {}
            _ => {
                return Err(uncertain(
                    "unsupported MP4 top-level box (including fragmentation)",
                ));
            }
        }
        at = at
            .checked_add(size)
            .ok_or_else(|| uncertain("MP4 file offset overflow"))?;
        file.seek(SeekFrom::Start(at))?;
    }
    require(ftyp && mdat, "MP4 file type/media data absent")?;
    parse(
        &moov.ok_or_else(|| uncertain("MP4 movie box absent"))?,
        cancel,
    )
}

fn parse(bytes: &[u8], cancel: &AtomicBool) -> Result<Movie> {
    let children = atoms(bytes)?;
    require(
        !children.iter().any(|a| a.tag == *b"mvex"),
        "fragmented MP4 is outside the recording profile",
    )?;
    let movie_scale = scale(one(&children, *b"mvhd")?.data)?;
    let mut tracks = Vec::new();
    for track in children.iter().filter(|a| a.tag == *b"trak") {
        check_cancel(cancel)?;
        require(tracks.len() < 3, "unexpected extra MP4 tracks")?;
        let fields = atoms(track.data)?;
        let tkhd = one(&fields, *b"tkhd")?.data;
        let offset = match version(tkhd)? {
            0 => 12,
            1 => 20,
            _ => unreachable!(),
        };
        let id = u32_at(tkhd, offset)?;
        require(
            id != 0 && !tracks.iter().any(|t: &Track| t.id == id),
            "duplicate/zero track ID",
        )?;
        let media = atoms(one(&fields, *b"mdia")?.data)?;
        let track_scale = scale(one(&media, *b"mdhd")?.data)?;
        let handler = one(&media, *b"hdlr")?.data;
        let kind: [u8; 4] = slice(handler, 8, 4)?.try_into().unwrap();
        let mut chapter_ids = Vec::new();
        if let Some(tref) = optional(&fields, *b"tref")? {
            for reference in atoms(tref.data)? {
                require(reference.tag == *b"chap", "unexpected track reference")?;
                require(
                    reference.data.len() % 4 == 0 && reference.data.len() <= 12,
                    "invalid chapter references",
                )?;
                for bytes in reference.data.as_chunks::<4>().0 {
                    chapter_ids.push(u32::from_be_bytes(*bytes));
                }
            }
        }
        let edit = optional(&fields, *b"edts")?
            .map(|a| parse_edit(one(&atoms(a.data)?, *b"elst")?.data, movie_scale))
            .transpose()?;
        if matches!(&kind, b"vide" | b"soun") {
            require(edit.is_some(), "explicit AV edit mapping required")?;
        }
        tracks.push(Track {
            id,
            kind,
            scale: track_scale,
            edit,
            chapter_ids,
        });
    }
    require(
        (2..=3).contains(&tracks.len()),
        "exactly two AV tracks and optional chapter track required",
    )?;
    Ok(Movie { tracks })
}

fn parse_edit(data: &[u8], movie_scale: u32) -> Result<Edit> {
    let version = version(data)?;
    let count = u32_at(data, 4)?;
    require(
        (1..=2).contains(&count),
        "only one nonempty edit with optional leading empty edit is supported",
    )?;
    let width = if version == 0 { 12 } else { 20 };
    require(
        data.len() == 8 + count as usize * width,
        "invalid edit-list size",
    )?;
    let mut leading = 0u64;
    let mut result = None;
    for i in 0..count as usize {
        let at = 8 + i * width;
        let (duration, media_time, rate_at) = if version == 0 {
            (
                u64::from(u32_at(data, at)?),
                i64::from(i32::from_be_bytes(
                    slice(data, at + 4, 4)?.try_into().unwrap(),
                )),
                at + 8,
            )
        } else {
            (
                u64_at(data, at)?,
                i64::from_be_bytes(slice(data, at + 8, 8)?.try_into().unwrap()),
                at + 16,
            )
        };
        require(
            duration > 0 && slice(data, rate_at, 4)? == [0, 1, 0, 0],
            "zero/non-rate-one edit",
        )?;
        if media_time == -1 {
            require(
                i == 0 && count == 2,
                "only a leading empty edit is supported",
            )?;
            leading = duration;
        } else {
            require(
                media_time >= 0 && result.is_none() && i + 1 == count as usize,
                "unsupported edit media time/order",
            )?;
            let end = leading
                .checked_add(duration)
                .ok_or_else(|| uncertain("edit duration overflow"))?;
            let first = Clock::new(i128::from(leading), i128::from(movie_scale))?;
            let end = Clock::new(i128::from(end), i128::from(movie_scale))?;
            require(
                end.sub(first)?.compare(Clock::new(86_400, 1)?)? != std::cmp::Ordering::Greater,
                "recording edit exceeds 24 hours",
            )?;
            result = Some(Edit {
                first,
                end,
                media_time,
            });
        }
    }
    result.ok_or_else(|| uncertain("nonempty edit absent"))
}

fn atoms(bytes: &[u8]) -> Result<Vec<Atom<'_>>> {
    let mut result = Vec::new();
    let mut at = 0usize;
    while at < bytes.len() {
        require(result.len() < MAX_BOXES, "too many MP4 boxes")?;
        let short = u32_at(bytes, at)?;
        let tag = slice(bytes, at + 4, 4)?.try_into().unwrap();
        let (size, head) = if short == 1 {
            (
                usize::try_from(u64_at(bytes, at + 8)?).map_err(|_| uncertain("box too large"))?,
                16,
            )
        } else {
            (short as usize, 8)
        };
        require(
            size >= head && size <= bytes.len() - at,
            "invalid bounded MP4 box",
        )?;
        result.push(Atom {
            tag,
            data: &bytes[at + head..at + size],
        });
        at += size;
    }
    Ok(result)
}

fn one<'a>(atoms: &[Atom<'a>], tag: [u8; 4]) -> Result<Atom<'a>> {
    optional(atoms, tag)?.ok_or_else(|| uncertain("required MP4 box absent"))
}

fn optional<'a>(atoms: &[Atom<'a>], tag: [u8; 4]) -> Result<Option<Atom<'a>>> {
    let mut matches = atoms.iter().filter(|a| a.tag == tag);
    let result = matches.next().copied();
    require(matches.next().is_none(), "duplicate MP4 box")?;
    Ok(result)
}

fn version(bytes: &[u8]) -> Result<u8> {
    let v = *bytes
        .first()
        .ok_or_else(|| uncertain("missing box version"))?;
    require(v <= 1, "unsupported box version")?;
    Ok(v)
}

fn scale(bytes: &[u8]) -> Result<u32> {
    let at = if version(bytes)? == 0 { 12 } else { 20 };
    let value = u32_at(bytes, at)?;
    require(
        value > 0 && value <= i32::MAX as u32,
        "invalid media/movie timescale",
    )?;
    Ok(value)
}

fn slice(bytes: &[u8], at: usize, len: usize) -> Result<&[u8]> {
    bytes
        .get(
            at..at
                .checked_add(len)
                .ok_or_else(|| uncertain("box offset overflow"))?,
        )
        .ok_or_else(|| uncertain("truncated MP4 box"))
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(slice(bytes, at, 4)?.try_into().unwrap()))
}

fn u64_at(bytes: &[u8], at: usize) -> Result<u64> {
    Ok(u64::from_be_bytes(slice(bytes, at, 8)?.try_into().unwrap()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_edit_retains_leading_origin_and_refuses_multiple_media_edits() {
        let mut data = vec![0, 0, 0, 0];
        data.extend(2u32.to_be_bytes());
        for (duration, media) in [(125u32, -1i32), (2000, 1024)] {
            data.extend(duration.to_be_bytes());
            data.extend(media.to_be_bytes());
            data.extend([0, 1, 0, 0]);
        }
        let edit = parse_edit(&data, 1000).unwrap();
        assert_eq!(edit.first.exact_samples(48_000).unwrap(), 6000);
        assert_eq!(edit.end.exact_samples(48_000).unwrap(), 102_000);
        assert_eq!(edit.media_time, 1024);
        data[12..16].copy_from_slice(&0i32.to_be_bytes());
        assert!(parse_edit(&data, 1000).is_err());
        assert!(atoms(&[0; 8]).is_err());

        // Flick-scale edits exceed u32 duration after only six seconds. Version
        // one retains this exact duration rather than reducing it to milliseconds.
        let mut wide = vec![1, 0, 0, 0];
        wide.extend(1u32.to_be_bytes());
        wide.extend(5_475_456_000u64.to_be_bytes());
        wide.extend(1024i64.to_be_bytes());
        wide.extend([0, 1, 0, 0]);
        let wide = parse_edit(&wide, 705_600_000).unwrap();
        assert_eq!(wide.end.exact_samples(48_000).unwrap(), 372_480);
        assert_eq!(wide.end.ticks().unwrap(), ct_model::Time(5_475_456_000));
    }
}
