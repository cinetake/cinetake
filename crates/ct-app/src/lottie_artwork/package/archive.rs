//! ZIP32 metadata admission precedes zip's constructor. The accepted profile has
//! contiguous local entries, no descriptors/extras/comments and no extracted paths.
use std::{
    collections::BTreeSet,
    io::{Cursor, Read},
};

use flate2::{Decompress, FlushDecompress, Status};

use super::{MAX_ANIMATION, MAX_ARCHIVE, MAX_MANIFEST, Result, invalid, safe_id, unsupported};

#[derive(Debug)]
pub(super) struct Entry {
    pub name: String,
    header: usize,
    central: usize,
    data: usize,
    end: usize,
    method: u16,
    size: usize,
    compressed: usize,
    crc: u32,
}

fn span(bytes: &[u8], at: usize, len: usize) -> Result<&[u8]> {
    let end = at
        .checked_add(len)
        .ok_or_else(|| invalid("ZIP offset overflow"))?;
    bytes
        .get(at..end)
        .ok_or_else(|| invalid("truncated ZIP metadata or data"))
}
fn u16_at(bytes: &[u8], at: usize) -> Result<u16> {
    let mut value = [0; 2];
    value.copy_from_slice(span(bytes, at, 2)?);
    Ok(u16::from_le_bytes(value))
}
fn u32_at(bytes: &[u8], at: usize) -> Result<u32> {
    let mut value = [0; 4];
    value.copy_from_slice(span(bytes, at, 4)?);
    Ok(u32::from_le_bytes(value))
}

pub(super) fn preflight(bytes: &[u8]) -> Result<Vec<Entry>> {
    if !(22..=MAX_ARCHIVE).contains(&bytes.len()) {
        return Err(unsupported("archive must be 22 bytes..8 MiB"));
    }
    let tail_start = bytes.len().saturating_sub(22 + usize::from(u16::MAX));
    let end = (tail_start..=bytes.len() - 22)
        .rev()
        .find(|&at| {
            bytes[at..at + 4] == [0x50, 0x4b, 5, 6]
                && u16_at(bytes, at + 20)
                    .is_ok_and(|comment| at + 22 + usize::from(comment) == bytes.len())
        })
        .ok_or_else(|| invalid("missing ZIP end record or trailing input"))?;
    let record = span(bytes, end, 22)?;
    if u16_at(record, 20)? != 0 {
        return Err(unsupported("archive comments are not supported"));
    }
    if u16_at(record, 4)? != 0
        || u16_at(record, 6)? != 0
        || u16_at(record, 8)? != u16_at(record, 10)?
    {
        return Err(unsupported("multi-disk archives are not supported"));
    }
    if end >= 20 && bytes[end - 20..end - 16] == [0x50, 0x4b, 6, 7] {
        return Err(unsupported("ZIP64 is not supported"));
    }
    let count = usize::from(u16_at(record, 10)?);
    let directory_size = u32_at(record, 12)? as usize;
    let directory = u32_at(record, 16)? as usize;
    if !(2..=3).contains(&count) || directory_size > 1024 {
        return Err(unsupported(
            "requires two files and at most one empty directory entry",
        ));
    }
    if directory.checked_add(directory_size) != Some(end) {
        return Err(invalid("central directory bounds or extra ZIP records"));
    }
    let mut at = directory;
    let mut entries = Vec::with_capacity(count);
    let mut names = BTreeSet::new();
    let mut total = 0usize;
    for _ in 0..count {
        let central = span(bytes, at, 46)?;
        if central[..4] != [0x50, 0x4b, 1, 2] {
            return Err(invalid("invalid central entry signature"));
        }
        let name_len = usize::from(u16_at(central, 28)?);
        if name_len == 0 || name_len > 80 {
            return Err(unsupported("entry name exceeds supported bounds"));
        }
        if u16_at(central, 30)? != 0 || u16_at(central, 32)? != 0 {
            return Err(unsupported(
                "ZIP entry extras and comments are not supported",
            ));
        }
        let name_at = at
            .checked_add(46)
            .ok_or_else(|| invalid("ZIP offset overflow"))?;
        let name = std::str::from_utf8(span(bytes, name_at, name_len)?)
            .map_err(|_| unsupported("entry names must be ASCII UTF-8"))?;
        at = name_at + name_len;
        if at > end {
            return Err(invalid("central entry crosses directory boundary"));
        }
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(unsupported("duplicate or case-colliding entry names"));
        }
        let animation_name = name
            .strip_prefix("a/")
            .and_then(|name| name.strip_suffix(".json"))
            .is_some_and(safe_id);
        if name != "manifest.json" && name != "a/" && !animation_name {
            return Err(unsupported(
                "additional resources/metadata or unsafe entry names are not supported",
            ));
        }
        let is_dir = name == "a/";
        let flags = u16_at(central, 8)?;
        let method = u16_at(central, 10)?;
        // Only UTF-8 and the two standard Deflate compression-level hints are
        // admitted. Encryption, data descriptors and all other flags refuse.
        let allowed_flags = if is_dir { 0x0800 } else { 0x0806 };
        if flags & !allowed_flags != 0
            || method != if is_dir { 0 } else { 8 }
            || if is_dir {
                !matches!(u16_at(central, 6)?, 10 | 20)
            } else {
                u16_at(central, 6)? != 20
            }
            || u16_at(central, 34)? != 0
        {
            return Err(unsupported(
                "requires unencrypted single-disk Deflate files without descriptors or unsupported flags",
            ));
        }
        let system = u16_at(central, 4)? >> 8;
        let attributes = u32_at(central, 38)?;
        let kind = (attributes >> 16) & 0o170000;
        let dos_attributes = attributes & 0xffff;
        if !matches!(system, 0 | 3)
            || (system == 3 && kind != if is_dir { 0o040000 } else { 0o100000 })
            || (system == 0 && kind != 0 && kind != if is_dir { 0o040000 } else { 0o100000 })
            || dos_attributes & !(if is_dir { 0x31 } else { 0x21 }) != 0
            || (!is_dir && dos_attributes & 0x10 != 0)
        {
            return Err(unsupported(
                "symlink, nonregular or unsupported ZIP entry type",
            ));
        }
        let size = u32_at(central, 24)? as usize;
        let compressed = u32_at(central, 20)? as usize;
        let crc = u32_at(central, 16)?;
        let maximum = if name == "manifest.json" {
            MAX_MANIFEST
        } else {
            MAX_ANIMATION
        };
        if (is_dir && (size != 0 || compressed != 0 || crc != 0))
            || (!is_dir && (size == 0 || size > maximum || compressed == 0))
            || compressed > MAX_ARCHIVE
        {
            return Err(unsupported(
                "entry exceeds 16 KiB manifest/2 MiB animation limits",
            ));
        }
        total = total
            .checked_add(size)
            .filter(|total| *total <= MAX_MANIFEST + MAX_ANIMATION)
            .ok_or_else(|| unsupported("total decompressed input exceeds limits"))?;
        let header = u32_at(central, 42)? as usize;
        let local = span(bytes, header, 30)?;
        if local[..4] != [0x50, 0x4b, 3, 4]
            || u16_at(local, 4)? != u16_at(central, 6)?
            || u16_at(local, 6)? != flags
            || u16_at(local, 8)? != method
            || local[10..14] != central[12..16]
            || u32_at(local, 14)? != crc
            || u32_at(local, 18)? as usize != compressed
            || u32_at(local, 22)? as usize != size
            || usize::from(u16_at(local, 26)?) != name_len
        {
            return Err(invalid("local and central entry headers disagree"));
        }
        if u16_at(local, 28)? != 0 {
            return Err(unsupported("local ZIP extras are not supported"));
        }
        let data = header
            .checked_add(30 + name_len)
            .ok_or_else(|| invalid("local entry offset overflow"))?;
        if span(bytes, header + 30, name_len)? != name.as_bytes() {
            return Err(invalid("local and central names disagree"));
        }
        let data_end = data
            .checked_add(compressed)
            .filter(|end| *end <= directory)
            .ok_or_else(|| invalid("entry overlaps central metadata"))?;
        entries.push(Entry {
            name: name.to_owned(),
            header,
            central: name_at - 46,
            data,
            end: data_end,
            method,
            size,
            compressed,
            crc,
        });
    }
    if at != end {
        return Err(invalid("central directory count/length mismatch"));
    }
    let mut spans: Vec<_> = entries
        .iter()
        .map(|entry| (entry.header, entry.end))
        .collect();
    spans.sort_unstable();
    let mut next = 0;
    for (start, end) in spans {
        if start != next {
            return Err(unsupported(
                "prefixed, overlapping, padded or extra local entries",
            ));
        }
        next = end;
    }
    if next != directory {
        return Err(unsupported("extra data before the central directory"));
    }
    Ok(entries)
}

fn exact_deflate(bytes: &[u8], entry: &Entry) -> Result<()> {
    let compressed = span(bytes, entry.data, entry.compressed)?;
    let mut decoder = Decompress::new(false);
    let mut scratch = [0; 8192];
    loop {
        let before = (decoder.total_in(), decoder.total_out());
        let consumed = usize::try_from(before.0).map_err(invalid)?;
        let input = compressed
            .get(consumed..)
            .ok_or_else(|| invalid("Deflate input overflow"))?;
        // None permits bounded output chunks. Finish's first-call contract
        // assumes enough output space for the entire stream.
        let status = decoder
            .decompress(input, &mut scratch, FlushDecompress::None)
            .map_err(invalid)?;
        if decoder.total_out() > entry.size as u64 {
            return Err(invalid("Deflate output exceeds declared length"));
        }
        if status == Status::StreamEnd {
            return if decoder.total_in() == entry.compressed as u64
                && decoder.total_out() == entry.size as u64
            {
                Ok(())
            } else {
                Err(invalid(
                    "Deflate length mismatch or trailing compressed data",
                ))
            };
        }
        if before == (decoder.total_in(), decoder.total_out()) {
            return Err(invalid("Deflate did not reach a complete stream end"));
        }
    }
}

pub(super) fn read_entry(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    bytes: &[u8],
    entry: &Entry,
    index: usize,
) -> Result<Vec<u8>> {
    let mut file = archive.by_index(index).map_err(invalid)?;
    if file.name_raw() != entry.name.as_bytes()
        || file.header_start() != entry.header as u64
        || file.central_header_start() != entry.central as u64
        || file.data_start() != Some(entry.data as u64)
        || file.compressed_size() != entry.compressed as u64
        || file.size() != entry.size as u64
        || file.crc32() != entry.crc
        || file.encrypted()
        || (entry.name == "a/") != file.is_dir()
        || (entry.name != "a/" && !file.is_file())
    {
        return Err(invalid("ZIP reader metadata differs from preflight"));
    }
    if entry.method == 8 {
        // ZipFile does not expose the raw stream's consumed-input/StreamEnd
        // status. One extra bounded inflate discards output to reject compressed
        // tails or truncated end markers; zip remains responsible for CRC.
        exact_deflate(bytes, entry)?;
    }
    let mut output = vec![0; entry.size];
    file.read_exact(&mut output).map_err(invalid)?;
    let mut extra = [0; 1];
    if file.read(&mut extra).map_err(invalid)? != 0 {
        return Err(invalid("entry exceeds declared decompressed length"));
    }
    // The nonempty EOF read above also executes zip's CRC verification.
    Ok(output)
}
