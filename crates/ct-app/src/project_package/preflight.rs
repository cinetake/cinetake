//! Bound metadata before ZipArchive allocates it, and reject duplicate raw names
//! before its name index could coalesce them. ZIP decoding and CRC remain zip's
//! responsibility. Only single-disk archives starting at byte zero are supported.

use std::collections::HashSet;
use std::io::{Seek, SeekFrom};

use super::*;

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}
fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

pub(super) fn check(file: &mut File, cancel: &AtomicBool) -> Result<usize> {
    let size = file.metadata()?.len();
    if !(22..=MAX_TOTAL_BYTES + MAX_DIRECTORY_BYTES + 1024 * 1024).contains(&size) {
        return Err(invalid("archive size outside limits"));
    }
    let tail_size = size.min(22 + u16::MAX as u64);
    let mut tail = vec![0; tail_size as usize];
    file.seek(SeekFrom::Start(size - tail_size))?;
    file.read_exact(&mut tail)?;
    let end = (0..=tail.len() - 22)
        .rev()
        .find(|&i| {
            tail[i..i + 4] == [0x50, 0x4b, 5, 6]
                && i + 22 + u16_at(&tail, i + 20) as usize == tail.len()
        })
        .ok_or_else(|| invalid("missing ZIP end record"))?;
    let record = &tail[end..];
    if u16_at(record, 4) != 0 || u16_at(record, 6) != 0 || u16_at(record, 8) != u16_at(record, 10) {
        return Err(invalid("multi-disk ZIP is unsupported"));
    }
    let mut count = u16_at(record, 10) as u64;
    let mut directory_size = u32_at(record, 12) as u64;
    let mut offset = u32_at(record, 16) as u64;
    let mut boundary = size - tail_size + end as u64;
    // ZIP64 end records may be present even when the values also fit ZIP32.
    let mut locator = [0; 20];
    if boundary >= 20 {
        file.seek(SeekFrom::Start(boundary - 20))?;
        file.read_exact(&mut locator)?;
    }
    if locator[..4] == [0x50, 0x4b, 6, 7] {
        if u32_at(&locator, 4) != 0 || u32_at(&locator, 16) != 1 {
            return Err(invalid("multi-disk ZIP64"));
        }
        let zip64_at = u64_at(&locator, 8);
        if zip64_at
            .checked_add(56)
            .is_none_or(|end| end > boundary - 20)
        {
            return Err(invalid("invalid ZIP64 location"));
        }
        file.seek(SeekFrom::Start(zip64_at))?;
        let mut zip64 = [0; 56];
        file.read_exact(&mut zip64)?;
        if zip64[..4] != [0x50, 0x4b, 6, 6]
            || u64_at(&zip64, 4) != 44
            || zip64_at + 56 != boundary - 20
            || u32_at(&zip64, 16) != 0
            || u32_at(&zip64, 20) != 0
            || u64_at(&zip64, 24) != u64_at(&zip64, 32)
        {
            return Err(invalid("invalid ZIP64 end record"));
        }
        count = u64_at(&zip64, 32);
        directory_size = u64_at(&zip64, 40);
        offset = u64_at(&zip64, 48);
        boundary = zip64_at;
    }
    if count == 0
        || count > MAX_FILES as u64
        || directory_size > MAX_DIRECTORY_BYTES
        || offset.checked_add(directory_size) != Some(boundary)
    {
        return Err(invalid("central directory outside limits"));
    }
    file.seek(SeekFrom::Start(offset))?;
    let mut names = HashSet::new();
    for _ in 0..count {
        check_cancel(cancel)?;
        let position = file.stream_position()?;
        if position.checked_add(46).is_none_or(|end| end > boundary) {
            return Err(invalid("truncated central directory"));
        }
        let mut header = [0; 46];
        file.read_exact(&mut header)?;
        if header[..4] != [0x50, 0x4b, 1, 2] {
            return Err(invalid("invalid central directory entry"));
        }
        let name_len = u16_at(&header, 28) as usize;
        let extra_len = u16_at(&header, 30) as u64;
        let comment_len = u16_at(&header, 32) as u64;
        let end = position + 46 + name_len as u64 + extra_len + comment_len;
        if end > boundary || name_len > 64 {
            return Err(invalid("entry metadata outside limits"));
        }
        let mut name = vec![0; name_len];
        file.read_exact(&mut name)?;
        let name = std::str::from_utf8(&name).map_err(|_| invalid("non-UTF8 entry name"))?;
        if (name != project_file() && !dependencies::valid_asset_name(name))
            || !names.insert(name.to_owned())
        {
            return Err(invalid("unsafe or duplicate entry name"));
        }
        // No compression or encryption is needed for already compressed media.
        if u16_at(&header, 10) != 0 || u16_at(&header, 8) & 1 != 0 || u16_at(&header, 34) != 0 {
            return Err(invalid("unsupported ZIP compression, encryption or disk"));
        }
        file.seek(SeekFrom::Start(end))?;
    }
    if file.stream_position()? != boundary {
        return Err(invalid("central directory count mismatch"));
    }
    Ok(count as usize)
}
