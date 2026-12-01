//! Repairs only the reserved, nonfragmented MP4 chapter shape emitted by FFmpeg 8.1.
//!
//! The caller must exclusively own this unpublished output, close the muxer's AVIO
//! first, and discard the output on any error. This is not a general MP4 editor.
//! The rebuilt `moov` has exactly its original size: no media or chunk offset moves.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::Range;

pub(super) const RESERVE: &str = concat!(
    "ct-private-mp4-chapter-clock-reserve-v1-",
    "0000000000000000000000000000000000000000000000000000000000000000"
);

/// The key the reserve is written under when the file has free-form metadata keys
/// (`use_metadata_tags`): its comment is then the file's own.
pub(super) const RESERVE_KEY: &str = "ct-private-mp4-chapter-clock-reserve";

const MAX_MOOV: u64 = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 100_000;

#[derive(Clone, Copy)]
struct Atom {
    start: usize,
    end: usize,
    header: usize,
    tag: [u8; 4],
}

impl Atom {
    fn payload(self) -> usize {
        self.start + self.header
    }

    fn bytes(self, data: &[u8]) -> &[u8] {
        &data[self.start..self.end]
    }
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "unsupported reserved MP4 chapter structure",
    )
}

fn require(value: bool) -> io::Result<()> {
    if value { Ok(()) } else { Err(invalid()) }
}

fn u32_at(data: &[u8], at: usize) -> io::Result<u32> {
    let bytes = data
        .get(at..at.checked_add(4).ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    Ok(u32::from_be_bytes(bytes.try_into().map_err(|_| invalid())?))
}

fn u64_at(data: &[u8], at: usize) -> io::Result<u64> {
    let bytes = data
        .get(at..at.checked_add(8).ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    Ok(u64::from_be_bytes(bytes.try_into().map_err(|_| invalid())?))
}

fn atoms(data: &[u8], range: Range<usize>) -> io::Result<Vec<Atom>> {
    require(range.start <= range.end && range.end <= data.len())?;
    let mut result = Vec::new();
    let mut at = range.start;
    while at < range.end {
        require(result.len() < MAX_ENTRIES && range.end - at >= 8)?;
        let short = u32_at(data, at)?;
        let (length, header) = if short == 1 {
            require(range.end - at >= 16)?;
            (
                usize::try_from(u64_at(data, at + 8)?).map_err(|_| invalid())?,
                16,
            )
        } else {
            (short as usize, 8)
        };
        require(length >= header && length <= range.end - at)?;
        result.push(Atom {
            start: at,
            end: at + length,
            header,
            tag: data[at + 4..at + 8].try_into().map_err(|_| invalid())?,
        });
        at += length;
    }
    Ok(result)
}

fn children(data: &[u8], parent: Atom, prefix: usize) -> io::Result<Vec<Atom>> {
    let begin = parent.payload().checked_add(prefix).ok_or_else(invalid)?;
    atoms(data, begin..parent.end)
}

fn one(items: &[Atom], tag: [u8; 4]) -> io::Result<Atom> {
    let mut matches = items.iter().copied().filter(|item| item.tag == tag);
    let result = matches.next().ok_or_else(invalid)?;
    require(matches.next().is_none())?;
    Ok(result)
}

fn child(data: &[u8], parent: Atom, tag: [u8; 4]) -> io::Result<Atom> {
    one(&children(data, parent, 0)?, tag)
}

fn box_bytes(tag: [u8; 4], payload: &[u8]) -> io::Result<Vec<u8>> {
    let length = payload.len().checked_add(8).ok_or_else(invalid)?;
    require(length <= MAX_MOOV as usize)?;
    let mut result = Vec::with_capacity(length);
    result.extend_from_slice(&(length as u32).to_be_bytes());
    result.extend_from_slice(&tag);
    result.extend_from_slice(payload);
    Ok(result)
}

/// Replacements are identified by their original offsets, never track ordinal.
fn replace_children(
    data: &[u8],
    parent: Atom,
    prefix: usize,
    changes: &[(usize, Vec<u8>)],
) -> io::Result<Vec<u8>> {
    require(parent.header == 8)?;
    let items = children(data, parent, prefix)?;
    for (at, _) in changes {
        require(items.iter().filter(|item| item.start == *at).count() == 1)?;
        require(changes.iter().filter(|(other, _)| other == at).count() == 1)?;
    }
    let mut payload = data[parent.payload()..parent.payload() + prefix].to_vec();
    for item in items {
        if let Some((_, replacement)) = changes.iter().find(|(at, _)| *at == item.start) {
            payload.extend_from_slice(replacement);
        } else {
            payload.extend_from_slice(item.bytes(data));
        }
        require(payload.len() <= MAX_MOOV as usize - 8)?;
    }
    box_bytes(parent.tag, &payload)
}

fn version(data: &[u8], atom: Atom) -> io::Result<u8> {
    let value = *data.get(atom.payload()).ok_or_else(invalid)?;
    require(value <= 1)?;
    Ok(value)
}

fn track_id(data: &[u8], track: Atom) -> io::Result<u32> {
    let header = child(data, track, *b"tkhd")?;
    let offset = if version(data, header)? == 0 { 12 } else { 20 };
    require(header.end - header.payload() >= offset + 4)?;
    let id = u32_at(data, header.payload() + offset)?;
    require(id != 0)?;
    Ok(id)
}

fn duration(data: &[u8], atom: Atom, short: usize, long: usize) -> io::Result<u64> {
    if version(data, atom)? == 0 {
        require(atom.end - atom.payload() >= short + 4)?;
        Ok(u64::from(u32_at(data, atom.payload() + short)?))
    } else {
        require(atom.end - atom.payload() >= long + 8)?;
        u64_at(data, atom.payload() + long)
    }
}

fn with_duration(
    data: &[u8],
    atom: Atom,
    short: usize,
    long: usize,
    end: u32,
) -> io::Result<Vec<u8>> {
    let mut result = atom.bytes(data).to_vec();
    if version(data, atom)? == 0 {
        result[atom.header + short..atom.header + short + 4].copy_from_slice(&end.to_be_bytes());
    } else {
        result[atom.header + long..atom.header + long + 8]
            .copy_from_slice(&u64::from(end).to_be_bytes());
    }
    Ok(result)
}

fn require_timescale(data: &[u8], atom: Atom) -> io::Result<()> {
    let offset = if version(data, atom)? == 0 { 12 } else { 20 };
    require(atom.end - atom.payload() >= offset + 4)?;
    require(u32_at(data, atom.payload() + offset)? == 1000)
}

fn chapter_track(data: &[u8], movie: Atom) -> io::Result<Atom> {
    let items = children(data, movie, 0)?;
    require(!items.iter().any(|item| item.tag == *b"mvex"))?;
    let tracks: Vec<_> = items
        .iter()
        .copied()
        .filter(|item| item.tag == *b"trak")
        .collect();
    require(!tracks.is_empty() && tracks.len() <= 256)?;
    let mut ids = Vec::with_capacity(tracks.len());
    let mut chapter_id = None;
    for &track in &tracks {
        let id = track_id(data, track)?;
        require(!ids.contains(&id))?;
        ids.push(id);
        for tref in children(data, track, 0)?
            .into_iter()
            .filter(|item| item.tag == *b"tref")
        {
            for reference in children(data, tref, 0)?
                .into_iter()
                .filter(|item| item.tag == *b"chap")
            {
                require(reference.end - reference.payload() == 4)?;
                let target = u32_at(data, reference.payload())?;
                require(target != id && chapter_id.is_none_or(|known| known == target))?;
                chapter_id = Some(target);
            }
        }
    }
    let wanted = chapter_id.ok_or_else(invalid)?;
    let index = ids
        .iter()
        .position(|id| *id == wanted)
        .ok_or_else(invalid)?;
    Ok(tracks[index])
}

fn sample_table(data: &[u8], table: Atom, starts: &[u32], end: u32) -> io::Result<Vec<u8>> {
    let items = children(data, table, 0)?;
    require(
        !items
            .iter()
            .any(|item| matches!(&item.tag, b"ctts" | b"cslg" | b"stz2")),
    )?;
    let description = one(&items, *b"stsd")?;
    require(description.end - description.payload() >= 8)?;
    require(
        u32_at(data, description.payload())? == 0 && u32_at(data, description.payload() + 4)? == 1,
    )?;
    let entries = children(data, description, 8)?;
    require(entries.len() == 1 && entries[0].tag == *b"text")?;
    let sizes = one(&items, *b"stsz")?;
    require(sizes.end - sizes.payload() >= 12 && u32_at(data, sizes.payload())? == 0)?;
    require(u32_at(data, sizes.payload() + 8)? as usize == starts.len())?;
    let size_entries = if u32_at(data, sizes.payload() + 4)? == 0 {
        starts.len() * 4
    } else {
        0
    };
    require(sizes.end - sizes.payload() == 12 + size_entries)?;
    let times = one(&items, *b"stts")?;
    require(times.end - times.payload() >= 8 && u32_at(data, times.payload())? == 0)?;
    let run_count = u32_at(data, times.payload() + 4)? as usize;
    require(run_count != 0 && run_count <= starts.len())?;
    require(times.end - times.payload() == 8 + run_count * 8)?;
    let mut sample = 0;
    for run in 0..run_count {
        let at = times.payload() + 8 + run * 8;
        let count = u32_at(data, at)? as usize;
        let delta = u32_at(data, at + 4)?;
        require(count != 0 && count <= starts.len() - sample)?;
        for _ in 0..count {
            let previous = if sample == 0 { 0 } else { starts[sample] };
            let next = starts.get(sample + 1).copied().unwrap_or(end);
            require(delta == next - previous)?;
            sample += 1;
        }
    }
    require(sample == starts.len())?;
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for (index, start) in starts.iter().copied().enumerate() {
        let next = starts.get(index + 1).copied().unwrap_or(end);
        let delta = next - start;
        if let Some((count, _)) = runs.last_mut().filter(|(_, previous)| *previous == delta) {
            *count += 1;
        } else {
            runs.push((1, delta));
        }
    }
    let mut payload = vec![0; 4];
    payload.extend_from_slice(&(runs.len() as u32).to_be_bytes());
    for (count, delta) in runs {
        payload.extend_from_slice(&count.to_be_bytes());
        payload.extend_from_slice(&delta.to_be_bytes());
    }
    replace_children(
        data,
        table,
        0,
        &[(times.start, box_bytes(*b"stts", &payload)?)],
    )
}

fn edited_track(data: &[u8], track: Atom, starts: &[u32], end: u32) -> io::Result<Vec<u8>> {
    let lead = starts[0];
    let media_duration = end - lead;
    let original_end = if starts.len() == 1 {
        media_duration
    } else {
        end
    };
    let header = child(data, track, *b"tkhd")?;
    require(duration(data, header, 20, 28)? == u64::from(original_end))?;
    let media = child(data, track, *b"mdia")?;
    let media_header = child(data, media, *b"mdhd")?;
    require_timescale(data, media_header)?;
    require(duration(data, media_header, 16, 24)? == u64::from(original_end))?;
    let handler = child(data, media, *b"hdlr")?;
    require(handler.end - handler.payload() >= 12)?;
    require(&data[handler.payload() + 8..handler.payload() + 12] == b"text")?;
    let info = child(data, media, *b"minf")?;
    let table = child(data, info, *b"stbl")?;
    let table_bytes = sample_table(data, table, starts, end)?;
    let info_bytes = replace_children(data, info, 0, &[(table.start, table_bytes)])?;
    let media_bytes = replace_children(
        data,
        media,
        0,
        &[
            (
                media_header.start,
                with_duration(data, media_header, 16, 24, media_duration)?,
            ),
            (info.start, info_bytes),
        ],
    )?;
    let edits = child(data, track, *b"edts")?;
    let edit = child(data, edits, *b"elst")?;
    require(edit.end - edit.payload() == 20)?;
    require(u32_at(data, edit.payload())? == 0 && u32_at(data, edit.payload() + 4)? == 1)?;
    require(u32_at(data, edit.payload() + 8)? == original_end)?;
    require(
        u32_at(data, edit.payload() + 12)? == 0 && u32_at(data, edit.payload() + 16)? == 65536,
    )?;
    let mut payload = Vec::with_capacity(32);
    for value in [0, 2, lead, u32::MAX, 65536, media_duration, 0, 65536] {
        payload.extend_from_slice(&value.to_be_bytes());
    }
    let edit_bytes = replace_children(
        data,
        edits,
        0,
        &[(edit.start, box_bytes(*b"elst", &payload)?)],
    )?;
    replace_children(
        data,
        track,
        0,
        &[
            (header.start, with_duration(data, header, 20, 28, end)?),
            (media.start, media_bytes),
            (edits.start, edit_bytes),
        ],
    )
}

/// Whether `item` of a metadata list holds exactly the reserve as its one value.
fn holds_reserve(data: &[u8], item: Atom) -> io::Result<bool> {
    let values = children(data, item, 0)?;
    require(values.len() == 1 && values[0].tag == *b"data")?;
    let value = values[0];
    require(value.end - value.payload() >= 8)?;
    Ok(value.end - value.payload() == 8 + RESERVE.len()
        && u32_at(data, value.payload())? == 1
        && u32_at(data, value.payload() + 4)? == 0
        && &data[value.payload() + 8..value.end] == RESERVE.as_bytes())
}

fn remove_reserve(data: &[u8], user_data: Atom) -> io::Result<Vec<u8>> {
    let meta = child(data, user_data, *b"meta")?;
    require(meta.end - meta.payload() >= 4 && u32_at(data, meta.payload())? == 0)?;
    let parts = children(data, meta, 4)?;
    let list = one(&parts, *b"ilst")?;
    if parts.iter().any(|part| part.tag == *b"keys") {
        return remove_keyed_reserve(data, user_data, meta, one(&parts, *b"keys")?, list);
    }
    let comment = child(data, list, [0xa9, b'c', b'm', b't'])?;
    require(holds_reserve(data, comment)?)?;
    let list_bytes = replace_children(data, list, 0, &[(comment.start, Vec::new())])?;
    let meta_bytes = replace_children(data, meta, 4, &[(list.start, list_bytes)])?;
    replace_children(data, user_data, 0, &[(meta.start, meta_bytes)])
}

/// The same for metadata with free-form keys: `keys` lists the names, and every item
/// of the list is tagged with the one-based number of its key. The reserve leaves
/// with its key, and the items after it move up by one.
fn remove_keyed_reserve(
    data: &[u8],
    user_data: Atom,
    meta: Atom,
    keys: Atom,
    list: Atom,
) -> io::Result<Vec<u8>> {
    require(keys.end - keys.payload() >= 8 && u32_at(data, keys.payload())? == 0)?;
    let names = children(data, keys, 8)?;
    require(u32_at(data, keys.payload() + 4)? as usize == names.len())?;
    let reserved = |name: &Atom| &data[name.payload()..name.end] == RESERVE_KEY.as_bytes();
    require(names.iter().filter(|name| reserved(name)).count() == 1)?;
    let at = names.iter().position(reserved).ok_or_else(invalid)?;
    let number = u32::try_from(at + 1).map_err(|_| invalid())?;
    let mut keys_bytes = replace_children(data, keys, 8, &[(names[at].start, Vec::new())])?;
    let count = u32::try_from(names.len() - 1).map_err(|_| invalid())?;
    keys_bytes[12..16].copy_from_slice(&count.to_be_bytes());

    let items = children(data, list, 0)?;
    let numbered = |item: &Atom| u32::from_be_bytes(item.tag);
    require(items.iter().filter(|item| numbered(item) == number).count() == 1)?;
    let mut payload = Vec::new();
    for item in &items {
        let own = numbered(item);
        if own == number {
            require(holds_reserve(data, *item)?)?;
            continue;
        }
        require(item.header == 8 && own >= 1 && own as usize <= names.len())?;
        let mut bytes = item.bytes(data).to_vec();
        if own > number {
            bytes[4..8].copy_from_slice(&(own - 1).to_be_bytes());
        }
        payload.extend_from_slice(&bytes);
    }
    let list_bytes = box_bytes(*b"ilst", &payload)?;
    let meta_bytes = replace_children(
        data,
        meta,
        4,
        &[(keys.start, keys_bytes), (list.start, list_bytes)],
    )?;
    replace_children(data, user_data, 0, &[(meta.start, meta_bytes)])
}

fn rebuild(data: &[u8], starts: &[u32], end: u32) -> io::Result<Vec<u8>> {
    let roots = atoms(data, 0..data.len())?;
    require(roots.len() == 1 && roots[0].tag == *b"moov")?;
    let movie = roots[0];
    let movie_header = child(data, movie, *b"mvhd")?;
    require_timescale(data, movie_header)?;
    require(duration(data, movie_header, 16, 24)? >= u64::from(end))?;
    let chapter = chapter_track(data, movie)?;
    let user_data = child(data, movie, *b"udta")?;
    let mut result = replace_children(
        data,
        movie,
        0,
        &[
            (chapter.start, edited_track(data, chapter, starts, end)?),
            (user_data.start, remove_reserve(data, user_data)?),
        ],
    )?;
    let remaining = data.len().checked_sub(result.len()).ok_or_else(invalid)?;
    require(remaining >= 8)?;
    result.extend_from_slice(&(remaining as u32).to_be_bytes());
    result.extend_from_slice(b"free");
    result.resize(data.len(), 0);
    result[..4].copy_from_slice(&(data.len() as u32).to_be_bytes());
    // Parse the final outer structure before any file write, including padding.
    require(
        atoms(&result, 8..result.len())?
            .last()
            .is_some_and(|atom| atom.tag == *b"free"),
    )?;
    Ok(result)
}

/// Corrects strictly increasing, contiguous millisecond chapter intervals with
/// a positive initial gap. An empty edit places the chapter samples on the
/// movie clock. The gap is outside the chapter media duration.
pub(super) fn correct(file: &mut File, starts: &[u32], end: u32) -> io::Result<()> {
    require(!starts.is_empty() && starts.len() <= MAX_ENTRIES && end < i32::MAX as u32)?;
    require(starts[0] > 0 && starts.last().is_some_and(|last| *last < end))?;
    require(starts.windows(2).all(|pair| pair[0] < pair[1]))?;
    let metadata = file.metadata()?;
    require(metadata.is_file())?;
    let length = metadata.len();
    let mut at = 0_u64;
    let mut movie = None;
    let mut count = 0_usize;
    let mut media_count = 0_usize;
    while at < length {
        require(count < MAX_ENTRIES && length - at >= 8)?;
        count += 1;
        file.seek(SeekFrom::Start(at))?;
        let mut header = [0_u8; 16];
        file.read_exact(&mut header[..8])?;
        let short = u32::from_be_bytes(header[..4].try_into().map_err(|_| invalid())?);
        let (size, header_size) = match short {
            0 => (length - at, 8),
            1 => {
                require(length - at >= 16)?;
                file.read_exact(&mut header[8..])?;
                (
                    u64::from_be_bytes(header[8..].try_into().map_err(|_| invalid())?),
                    16,
                )
            }
            _ => (u64::from(short), 8),
        };
        require(size >= header_size && size <= length - at)?;
        match &header[4..8] {
            b"moof" | b"mfra" => return Err(invalid()),
            b"mdat" => media_count += 1,
            b"moov" => {
                require(movie.is_none() && header_size == 8 && short != 0 && size <= MAX_MOOV)?;
                movie = Some((at, size));
            }
            _ => {}
        }
        at += size;
    }
    require(media_count != 0)?;
    let (position, size) = movie.ok_or_else(invalid)?;
    file.seek(SeekFrom::Start(position))?;
    let mut original = vec![0_u8; size as usize];
    file.read_exact(&mut original)?;
    let corrected = rebuild(&original, starts, end)?;
    require(corrected.len() == original.len() && file.metadata()?.len() == length)?;
    // All structural validation and allocation finish before this sole write.
    // I/O failure can still partially write: unpublished-output ownership is
    // essential, and publication/sync remain the caller's responsibility.
    file.seek(SeekFrom::Start(position))?;
    file.write_all(&corrected)
}
