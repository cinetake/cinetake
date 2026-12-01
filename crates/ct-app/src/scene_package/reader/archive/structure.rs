use super::{MAX_MANIFEST, MAX_SAFE, MAX_TOTAL, Result, check_cancel, failure, io_error, require};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Read, Seek, SeekFrom},
    sync::atomic::AtomicBool,
};

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub directory: bool,
    pub size: u64,
    pub compressed: u64,
    pub crc: u32,
    pub method: u16,
    pub data: u64,
    pub(super) flags: u16,
    pub(super) offset: u64,
}

struct End {
    offset: u64,
    bytes: u64,
    count: u64,
    footer: u64,
}

pub fn read(file: &mut (impl Read + Seek), length: u64, cancel: &AtomicBool) -> Result<Vec<Entry>> {
    require(
        length <= MAX_SAFE,
        "ZIP-002",
        "",
        "Archive exceeds the exact integer domain",
    )?;
    let end = footer(file, length)?;
    require(end.count <= 10_000, "ZIP-005", "", "Too many ZIP entries")?;
    require(
        add(end.offset, end.bytes)? == end.footer,
        "ZIP-053",
        "",
        "Central directory and end records are not contiguous",
    )?;
    let mut entries = Vec::with_capacity(end.count as usize);
    let mut at = end.offset;
    let mut sum = 0u64;
    let mut paths = Paths::default();
    for _ in 0..end.count {
        check_cancel(cancel)?;
        let h = at_bytes(file, at, 46, end.footer)?;
        require(
            u32_at(&h, 0)? == 0x02014b50,
            "ZIP-002",
            "",
            "Invalid central header",
        )?;
        let name_len = usize::from(u16_at(&h, 28)?);
        let extra_len = usize::from(u16_at(&h, 30)?);
        let comment_len = usize::from(u16_at(&h, 32)?);
        let raw = at_bytes(
            file,
            add(at, 46)?,
            name_len + extra_len + comment_len,
            end.footer,
        )?;
        let name = canonical(&raw[..name_len])?;
        let directory = name.ends_with('/');
        paths.insert(&name, directory)?;
        let extra = extras(&raw[name_len..name_len + extra_len])?;
        let flags = u16_at(&h, 8)?;
        require(
            flags & ((1 << 0) | (1 << 6) | (1 << 13)) == 0,
            "ZIP-010",
            &name,
            "Encrypted ZIP entries are unsupported",
        )?;
        require(
            flags & !((1 << 1) | (1 << 2) | (1 << 3) | (1 << 11)) == 0,
            "ZIP-011",
            &name,
            "Unsupported ZIP flags",
        )?;
        let method = u16_at(&h, 10)?;
        require(
            matches!(method, 0 | 8),
            "ZIP-012",
            &name,
            "Only stored and deflated entries are admitted",
        )?;
        let fields = [u32_at(&h, 24)?, u32_at(&h, 20)?, u32_at(&h, 42)?];
        let disk = u16_at(&h, 34)?;
        let need = fields.iter().filter(|v| **v == u32::MAX).count() * 8
            + usize::from(disk == u16::MAX) * 4;
        let wide = extra.get(&1).copied();
        require(
            wide.is_some() == (need != 0) && wide.is_none_or(|v| v.len() == need),
            "ZIP-002",
            &name,
            "Central ZIP64 fields do not match their sentinels",
        )?;
        let mut cursor = 0;
        let mut resolved = [0u64; 3];
        for (i, value) in fields.into_iter().enumerate() {
            resolved[i] = if value == u32::MAX {
                let n = safe64(wide.unwrap(), cursor)?;
                cursor += 8;
                n
            } else {
                u64::from(value)
            };
        }
        let disk = if disk == u16::MAX {
            u32_at(wide.unwrap(), cursor)?
        } else {
            u32::from(disk)
        };
        require(
            disk == 0,
            "ZIP-004",
            &name,
            "Multi-disk ZIP entries are unsupported",
        )?;
        let [size, compressed, offset] = resolved;
        let external = u32_at(&h, 38)?;
        let host = h[5];
        let kind = (external >> 16) & 0xf000;
        require(
            external & 0x400 == 0
                && (!matches!(host, 3 | 19)
                    || kind == 0
                    || kind == 0x8000
                    || (directory && kind == 0x4000)),
            "ZIP-030",
            &name,
            "Entry is not a regular file/directory",
        )?;
        require(
            external & 0x10 == 0 || directory,
            "ZIP-031",
            &name,
            "File has a directory attribute",
        )?;
        require(
            !directory || (method == 0 && size == 0 && compressed == 0),
            "ZIP-032",
            &name,
            "Directory entry is not empty and stored",
        )?;
        require(
            method != 8 || size <= compressed.max(1) * 200,
            "ZIP-061",
            &name,
            "Declared compression ratio exceeds 200",
        )?;
        // Decided on the central directory, before any local header or payload is
        // read (spec 4.1).
        require(
            method != 0 || size == compressed,
            "ZIP-040",
            &name,
            "Stored entry has different compressed and uncompressed sizes",
        )?;
        sum = add(sum, size)?;
        require(
            sum <= MAX_TOTAL,
            "ZIP-060",
            "",
            "Uncompressed inventory exceeds the 20 GiB reader limit",
        )?;
        if name == "manifest.json" {
            require(
                size <= MAX_MANIFEST,
                "ZIP-062",
                &name,
                "Manifest exceeds 16 MiB",
            )?;
        }
        entries.push(Entry {
            name,
            directory,
            size,
            compressed,
            crc: u32_at(&h, 16)?,
            method,
            flags,
            offset,
            data: 0,
        });
        at = add(at, 46 + raw.len() as u64)?;
    }
    require(
        at == end.footer,
        "ZIP-002",
        "",
        "Central directory byte count differs from its records",
    )?;
    require(
        entries
            .iter()
            .filter(|e| e.name == "manifest.json" && !e.directory)
            .count()
            == 1,
        "ZIP-063",
        "",
        "Exactly one root manifest.json is required",
    )?;
    entries.sort_by_key(|e| e.offset);
    let mut next = 0u64;
    for index in 0..entries.len() {
        check_cancel(cancel)?;
        let last = index + 1 == entries.len();
        let boundary = entries.get(index + 1).map_or(end.offset, |e| e.offset);
        let entry = &mut entries[index];
        require(
            entry.offset == next,
            if index == 0 { "ZIP-050" } else { "ZIP-051" },
            &entry.name,
            "Local ZIP entries have a gap, overlap or prefix",
        )?;
        let h = at_bytes(file, entry.offset, 30, end.offset)?;
        require(
            u32_at(&h, 0)? == 0x04034b50,
            "ZIP-040",
            &entry.name,
            "Invalid local ZIP header",
        )?;
        require(
            u16_at(&h, 6)? == entry.flags && u16_at(&h, 8)? == entry.method,
            "ZIP-040",
            &entry.name,
            "Local flags/method differ from central entry",
        )?;
        let name_len = usize::from(u16_at(&h, 26)?);
        let extra_len = usize::from(u16_at(&h, 28)?);
        let raw = at_bytes(
            file,
            add(entry.offset, 30)?,
            name_len + extra_len,
            end.offset,
        )?;
        require(
            &raw[..name_len] == entry.name.as_bytes(),
            "ZIP-040",
            &entry.name,
            "Local and central names differ",
        )?;
        let extra = extras(&raw[name_len..])?;
        let wide = extra.get(&1).copied();
        let size = u32_at(&h, 22)?;
        let compressed = u32_at(&h, 18)?;
        let sentinel = size == u32::MAX;
        let descriptor = entry.flags & 8 != 0;
        // A streaming writer may add the ZIP64 field and still leave the size fields
        // as placeholders (spec 4.1, ZIP-041). `shotlist-meta-1` asks for the
        // sentinels there as well.
        let beside_placeholders = descriptor && wide.is_some();
        require(
            sentinel == (compressed == u32::MAX)
                && (wide.is_some() == sentinel || beside_placeholders)
                && wide.is_none_or(|v| v.len() == 16),
            "ZIP-040",
            &entry.name,
            "Invalid local ZIP64 size pair",
        )?;
        let fields = (u64::from(size), u64::from(compressed));
        let (size, compressed) = if let Some(wide) = wide {
            (safe64(wide, 0)?, safe64(wide, 8)?)
        } else {
            fields
        };
        let crc = u32_at(&h, 14)?;
        let matching = if descriptor {
            (crc == 0 || crc == entry.crc)
                && (size == 0 || size == entry.size)
                && (compressed == 0 || compressed == entry.compressed)
                && (sentinel
                    || (fields.0 == 0 || fields.0 == entry.size)
                        && (fields.1 == 0 || fields.1 == entry.compressed))
        } else {
            crc == entry.crc && size == entry.size && compressed == entry.compressed
        };
        require(
            matching,
            if descriptor { "ZIP-041" } else { "ZIP-040" },
            &entry.name,
            "Local sizes/CRC do not match central values",
        )?;
        entry.data = add(entry.offset, 30 + raw.len() as u64)?;
        next = add(entry.data, entry.compressed)?;
        require(
            next <= end.offset,
            "ZIP-051",
            &entry.name,
            "Entry data overlaps the central directory",
        )?;
        if descriptor {
            let width = if wide.is_some() { 20 } else { 12 };
            let length = boundary
                .checked_sub(next)
                .ok_or_else(|| failure("ZIP-051", &entry.name, "Entry overlaps its successor"))?;
            require(
                length == width || length == width + 4,
                "ZIP-041",
                &entry.name,
                "Invalid data descriptor length",
            )?;
            let data = at_bytes(file, next, length as usize, end.offset)?;
            let begin = if length == width + 4 {
                require(
                    u32_at(&data, 0)? == 0x08074b50,
                    "ZIP-041",
                    &entry.name,
                    "Invalid data descriptor signature",
                )?;
                4
            } else {
                0
            };
            let (c, s) = if wide.is_some() {
                (safe64(&data, begin + 4)?, safe64(&data, begin + 12)?)
            } else {
                (
                    u64::from(u32_at(&data, begin + 4)?),
                    u64::from(u32_at(&data, begin + 8)?),
                )
            };
            require(
                u32_at(&data, begin)? == entry.crc && c == entry.compressed && s == entry.size,
                "ZIP-041",
                &entry.name,
                "Data descriptor differs from central values",
            )?;
            next = add(next, length)?;
        }
        require(
            next == boundary,
            if last { "ZIP-052" } else { "ZIP-051" },
            &entry.name,
            "Local entries are not contiguous with their successor",
        )?;
    }
    Ok(entries)
}

fn footer(file: &mut (impl Read + Seek), length: u64) -> Result<End> {
    require(length >= 22, "ZIP-001", "", "ZIP end record absent")?;
    let tail_len = length.min(65_557) as usize;
    let tail = at_bytes(file, length - tail_len as u64, tail_len, length)?;
    let index = (0..=tail.len() - 22)
        .rev()
        .find(|i| tail[*i..*i + 4] == [0x50, 0x4b, 5, 6])
        .ok_or_else(|| failure("ZIP-001", "", "ZIP end record absent"))?;
    let h = &tail[index..index + 22];
    let at = length - tail_len as u64 + index as u64;
    require(
        u16_at(h, 20)? == 0 && add(at, 22)? == length,
        "ZIP-003",
        "",
        "ZIP comments or trailing bytes are forbidden",
    )?;
    require(
        u16_at(h, 4)? == 0 && u16_at(h, 6)? == 0,
        "ZIP-004",
        "",
        "Multi-disk archive is unsupported",
    )?;
    let old_count_disk = u16_at(h, 8)?;
    let old_count = u16_at(h, 10)?;
    let old_bytes = u32_at(h, 12)?;
    let old_offset = u32_at(h, 16)?;
    let locator = if at >= 20 {
        Some(at_bytes(file, at - 20, 20, length)?)
    } else {
        None
    };
    if let Some(locator) = locator.filter(|v| v[..4] == [0x50, 0x4b, 6, 7]) {
        require(
            u32_at(&locator, 4)? == 0 && u32_at(&locator, 16)? == 1,
            "ZIP-004",
            "",
            "Invalid ZIP64 disk layout",
        )?;
        let zoff = safe64(&locator, 8)?;
        let z = at_bytes(file, zoff, 56, at - 20)?;
        require(
            u32_at(&z, 0)? == 0x06064b50,
            "ZIP-002",
            "",
            "ZIP64 end signature absent",
        )?;
        let record_size = safe64(&z, 4)?;
        require(
            record_size >= 44 && add(zoff, add(record_size, 12)?)? == at - 20,
            "ZIP-053",
            "",
            "ZIP64 footer layout is not contiguous",
        )?;
        if record_size != 44 {
            return Err(super::Report::blocked(super::Issue::refusal(
                "LIMIT-002",
                "",
                "ZIP64 extensible end-record data is not supported by this reader",
            )));
        }
        require(
            u32_at(&z, 16)? == 0 && u32_at(&z, 20)? == 0,
            "ZIP-004",
            "",
            "Multi-disk ZIP64 is unsupported",
        )?;
        let count_disk = safe64(&z, 24)?;
        let count = safe64(&z, 32)?;
        let bytes = safe64(&z, 40)?;
        let offset = safe64(&z, 48)?;
        require(
            count == count_disk,
            "ZIP-004",
            "",
            "ZIP64 per-disk count differs",
        )?;
        require(
            (old_count == u16::MAX || u64::from(old_count) == count)
                && (old_count_disk == u16::MAX || u64::from(old_count_disk) == count)
                && (old_bytes == u32::MAX || u64::from(old_bytes) == bytes)
                && (old_offset == u32::MAX || u64::from(old_offset) == offset),
            "ZIP-002",
            "",
            "Legacy and ZIP64 end records disagree",
        )?;
        Ok(End {
            offset,
            bytes,
            count,
            footer: zoff,
        })
    } else {
        require(
            old_count != u16::MAX
                && old_count_disk != u16::MAX
                && old_bytes != u32::MAX
                && old_offset != u32::MAX,
            "ZIP-002",
            "",
            "ZIP64 sentinel has no ZIP64 end records",
        )?;
        require(
            old_count == old_count_disk,
            "ZIP-004",
            "",
            "Per-disk entry count differs",
        )?;
        Ok(End {
            offset: u64::from(old_offset),
            bytes: u64::from(old_bytes),
            count: u64::from(old_count),
            footer: at,
        })
    }
}

fn extras(bytes: &[u8]) -> Result<BTreeMap<u16, &[u8]>> {
    let mut result = BTreeMap::new();
    let mut at = 0;
    while at < bytes.len() {
        let id = u16_at(bytes, at)?;
        let size = usize::from(u16_at(bytes, at + 2)?);
        let end = at
            .checked_add(4 + size)
            .ok_or_else(|| failure("ZIP-002", "", "Extra-field size overflow"))?;
        require(
            end <= bytes.len() && !result.contains_key(&id),
            "ZIP-002",
            "",
            "Truncated or duplicated ZIP extra field",
        )?;
        require(
            id != 0x7075,
            "ZIP-026",
            "",
            "Alternative Unicode path is forbidden",
        )?;
        result.insert(id, &bytes[at + 4..end]);
        at = end;
    }
    Ok(result)
}

fn canonical(bytes: &[u8]) -> Result<String> {
    require(
        bytes
            .iter()
            .all(|v| v.is_ascii_alphanumeric() || b"._-/".contains(v)),
        "ZIP-020",
        "",
        "ZIP path is not canonical ASCII",
    )?;
    let name = std::str::from_utf8(bytes)
        .map_err(|_| failure("ZIP-020", "", "Invalid ZIP name encoding"))?;
    let trimmed = name.strip_suffix('/').unwrap_or(name);
    let parts: Vec<_> = trimmed.split('/').collect();
    require(
        name.len() <= 255
            && (1..=8).contains(&parts.len())
            && parts
                .iter()
                .all(|p| (1..=64).contains(&p.len()) && !p.starts_with('.') && !p.ends_with('.')),
        "ZIP-021",
        name,
        "ZIP path segment/length is invalid",
    )?;
    for part in parts {
        let first = part.split('.').next().unwrap().to_ascii_uppercase();
        let numbered = first
            .strip_prefix("COM")
            .or_else(|| first.strip_prefix("LPT"))
            .is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"));
        require(
            !numbered && !matches!(first.as_str(), "CON" | "PRN" | "AUX" | "NUL"),
            "ZIP-022",
            name,
            "Reserved Windows device name",
        )?;
    }
    Ok(name.into())
}

#[derive(Default)]
struct Paths {
    entries: BTreeSet<String>,
    nodes: BTreeMap<String, (String, bool)>,
}
impl Paths {
    fn insert(&mut self, name: &str, directory: bool) -> Result<()> {
        require(
            self.entries.insert(name.into()),
            "ZIP-023",
            name,
            "Duplicate entry name",
        )?;
        let parts: Vec<_> = name.trim_end_matches('/').split('/').collect();
        for count in 1..=parts.len() {
            let value = parts[..count].join("/");
            let folder = count < parts.len() || directory;
            let lower = value.to_ascii_lowercase();
            if let Some((existing, existing_folder)) = self.nodes.get(&lower) {
                require(
                    *existing == value,
                    "ZIP-024",
                    name,
                    "Case-alias path or directory",
                )?;
                require(
                    *existing_folder == folder,
                    "ZIP-025",
                    name,
                    "Path is both file and directory",
                )?;
            } else {
                self.nodes.insert(lower, (value, folder));
            }
        }
        Ok(())
    }
}

fn at_bytes(file: &mut (impl Read + Seek), at: u64, count: usize, bound: u64) -> Result<Vec<u8>> {
    require(
        add(at, count as u64)? <= bound,
        "ZIP-002",
        "",
        "ZIP record escapes its containing area",
    )?;
    file.seek(SeekFrom::Start(at)).map_err(io_error)?;
    let mut bytes = vec![0; count];
    file.read_exact(&mut bytes).map_err(io_error)?;
    Ok(bytes)
}
fn add(a: u64, b: u64) -> Result<u64> {
    a.checked_add(b)
        .filter(|v| *v <= MAX_SAFE)
        .ok_or_else(|| failure("ZIP-002", "", "ZIP offset/size overflow"))
}
fn data<const N: usize>(bytes: &[u8], at: usize) -> Result<[u8; N]> {
    bytes
        .get(
            at..at
                .checked_add(N)
                .ok_or_else(|| failure("ZIP-002", "", "Record offset overflow"))?,
        )
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| failure("ZIP-002", "", "Truncated ZIP record"))
}
fn u16_at(bytes: &[u8], at: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(data(bytes, at)?))
}
fn u32_at(bytes: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(data(bytes, at)?))
}
fn safe64(bytes: &[u8], at: usize) -> Result<u64> {
    let n = u64::from_le_bytes(data(bytes, at)?);
    require(
        n <= MAX_SAFE,
        "ZIP-002",
        "",
        "ZIP64 value exceeds the exact integer domain",
    )?;
    Ok(n)
}
