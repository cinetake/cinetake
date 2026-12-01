use super::{Result, check_cancel, failure, io_error, require, structure::Entry};
use flate2::{Decompress, FlushDecompress, Status};
use std::{
    io::{Read, Seek, SeekFrom},
    sync::atomic::AtomicBool,
};

pub struct Evidence {
    produced: u64,
    crc: u32,
}
impl Evidence {
    pub fn verify(self, entry: &Entry) -> Result<()> {
        require(
            self.produced == entry.size,
            "ZIP-064",
            &entry.name,
            "Produced size differs from the declared size",
        )?;
        require(
            self.crc == entry.crc,
            "ZIP-065",
            &entry.name,
            "CRC32 differs from the central directory",
        )
    }
}

pub fn consume(
    file: &mut (impl Read + Seek),
    entry: &Entry,
    cancel: &AtomicBool,
    accept: impl FnMut(&[u8]),
) -> Result<()> {
    decode(file, entry, cancel, accept)?.verify(entry)
}

/// Read bounded bytes first; final size/CRC comparison is a distinct stage so
/// invalid manifest kinds are refused before those payload diagnostics.
pub fn decode(
    file: &mut (impl Read + Seek),
    entry: &Entry,
    cancel: &AtomicBool,
    mut accept: impl FnMut(&[u8]),
) -> Result<Evidence> {
    file.seek(SeekFrom::Start(entry.data)).map_err(io_error)?;
    let mut input = [0u8; 64 * 1024];
    let mut output = [0u8; 64 * 1024];
    let mut remaining = entry.compressed;
    let mut produced = 0u64;
    let mut crc = Crc32::new();
    if entry.method == 0 {
        while remaining != 0 {
            check_cancel(cancel)?;
            let count = remaining
                .min(input.len() as u64)
                .min(entry.size - produced + 1) as usize;
            file.read_exact(&mut input[..count]).map_err(io_error)?;
            remaining -= count as u64;
            produced += count as u64;
            accept(&input[..count]);
            require(
                produced <= entry.size,
                "ZIP-064",
                &entry.name,
                "Stored entry exceeds its declared size",
            )?;
            crc.update(&input[..count]);
        }
    } else {
        let mut decoder = Decompress::new(false);
        let (mut begin, mut end) = (0usize, 0usize);
        loop {
            check_cancel(cancel)?;
            if begin == end && remaining != 0 {
                end = remaining.min(input.len() as u64) as usize;
                file.read_exact(&mut input[..end]).map_err(io_error)?;
                remaining -= end as u64;
                begin = 0;
            }
            let capacity = (entry.size - produced + 1).min(output.len() as u64) as usize;
            let before_in = decoder.total_in();
            let before_out = decoder.total_out();
            let flush = if remaining == 0 && begin == end {
                FlushDecompress::Finish
            } else {
                FlushDecompress::None
            };
            let status = decoder
                .decompress(&input[begin..end], &mut output[..capacity], flush)
                .map_err(|_| failure("ZIP-066", &entry.name, "Invalid Deflate stream"))?;
            let read = (decoder.total_in() - before_in) as usize;
            let written = (decoder.total_out() - before_out) as usize;
            begin += read;
            produced += written as u64;
            accept(&output[..written]);
            require(
                produced <= entry.size,
                "ZIP-064",
                &entry.name,
                "Inflation exceeds its declared size",
            )?;
            crc.update(&output[..written]);
            if status == Status::StreamEnd {
                require(
                    decoder.total_in() == entry.compressed,
                    "ZIP-066",
                    &entry.name,
                    "Bytes remain after the Deflate stream",
                )?;
                break;
            }
            require(
                read != 0 || written != 0,
                "ZIP-066",
                &entry.name,
                "Truncated or stalled Deflate stream",
            )?;
        }
    }
    check_cancel(cancel)?;
    Ok(Evidence {
        produced,
        crc: crc.finish(),
    })
}

pub struct Crc32(u32);
impl Crc32 {
    pub fn new() -> Self {
        Self(u32::MAX)
    }
    pub fn update(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = TABLE[((self.0 ^ u32::from(byte)) & 255) as usize] ^ (self.0 >> 8);
        }
    }
    pub fn finish(self) -> u32 {
        !self.0
    }
}
const TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut n = 0;
    while n < 256 {
        let mut crc = n as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = (crc >> 1) ^ if crc & 1 != 0 { 0xedb8_8320 } else { 0 };
            bit += 1;
        }
        table[n] = crc;
        n += 1;
    }
    table
};
