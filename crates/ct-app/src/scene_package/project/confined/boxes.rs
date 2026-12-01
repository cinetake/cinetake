//! What the first bytes of a staged file say it is, whether an MP4 or MOV keeps
//! track data in another file, and which sample format a WAV file declares. Plain
//! bounded byte reading, run inside the confined process before any demuxer sees
//! the file.

use super::media::Container;
use std::io::{self, Read, Seek, SeekFrom};

/// The kind of file by its signature, as the reference validator sniffs it.
pub(super) fn sniff(head: &[u8]) -> Container {
    let at = |range: std::ops::Range<usize>| head.get(range);
    // An ISO media file starts with a box; `ftyp` for MP4, and older MOV files with
    // the movie, the media data or padding.
    let iso = [b"ftyp", b"moov", b"mdat", b"free", b"wide", b"skip"];
    if at(4..8).is_some_and(|kind| iso.iter().any(|known| kind == &known[..])) {
        Container::IsoMedia
    } else if at(0..4) == Some(b"RIFF") && at(8..12) == Some(b"WAVE") {
        Container::Wav
    } else if at(0..4) == Some(b"fLaC") {
        Container::Flac
    } else if at(0..3) == Some(b"ID3")
        || matches!(head, [0xff, second, ..] if second & 0xe0 == 0xe0)
    {
        Container::Mp3
    } else {
        Container::Other
    }
}

/// Boxes looked at before the walk gives up; a real file has a few per track.
const MAX_BOXES: u32 = 100_000;

/// Whether any track's data reference points outside the file (MED-007): a `dref`
/// entry without the self-contained flag. Walks `moov/trak/mdia/minf/dinf/dref`
/// with seeks and small reads; a box that overruns its parent is an error.
pub(super) fn external_reference(file: &mut (impl Read + Seek)) -> io::Result<bool> {
    let length = file.seek(SeekFrom::End(0))?;
    let mut budget = MAX_BOXES;
    descend(
        file,
        0,
        length,
        &[b"moov", b"trak", b"mdia", b"minf", b"dinf", b"dref"],
        &mut budget,
    )
}

fn descend(
    file: &mut (impl Read + Seek),
    start: u64,
    end: u64,
    path: &[&[u8; 4]],
    budget: &mut u32,
) -> io::Result<bool> {
    let malformed = || io::Error::new(io::ErrorKind::InvalidData, "malformed box structure");
    let mut at = start;
    while at + 8 <= end {
        *budget = budget.checked_sub(1).ok_or_else(malformed)?;
        let mut header = [0u8; 16];
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut header[..8])?;
        let mut size = u64::from(u32::from_be_bytes(header[..4].try_into().unwrap()));
        let mut body = at + 8;
        if size == 1 {
            file.read_exact(&mut header[8..])?;
            size = u64::from_be_bytes(header[8..].try_into().unwrap());
            body = at + 16;
        } else if size == 0 {
            size = end - at;
        }
        let next = at
            .checked_add(size)
            .filter(|next| *next <= end && *next >= body)
            .ok_or_else(malformed)?;
        if &header[4..8] == path[0] {
            let found = if path.len() == 1 {
                references(file, body, next)?
            } else {
                descend(file, body, next, &path[1..], budget)?
            };
            if found {
                return Ok(true);
            }
        }
        at = next;
    }
    Ok(false)
}

/// The entries of one `dref` box: version and flags, a count, then one box each
/// whose own flags say whether the data is in this file.
fn references(file: &mut (impl Read + Seek), start: u64, end: u64) -> io::Result<bool> {
    let malformed = || io::Error::new(io::ErrorKind::InvalidData, "malformed data reference");
    let mut head = [0u8; 8];
    file.seek(SeekFrom::Start(start))?;
    file.read_exact(&mut head)?;
    let count = u32::from_be_bytes(head[4..].try_into().unwrap());
    let mut at = start + 8;
    for _ in 0..count.min(MAX_BOXES) {
        let mut entry = [0u8; 12];
        if at + 12 > end {
            return Err(malformed());
        }
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut entry)?;
        let size = u64::from(u32::from_be_bytes(entry[..4].try_into().unwrap()));
        if size < 12 || at + size > end {
            return Err(malformed());
        }
        // Flag bit 0 of the entry: the media data is in the same file.
        if entry[11] & 1 == 0 {
            return Ok(true);
        }
        at += size;
    }
    Ok(false)
}

/// What the `fmt ` chunk of a WAV file declares.
pub(super) struct WavFormat {
    /// The format tag, 1 for PCM and 0xfffe for the extensible form.
    pub tag: u16,
    /// Integer PCM, plainly or as the sub-format of the extensible form.
    pub pcm: bool,
    pub channels: u16,
    pub sample_rate: u32,
    pub bits: u16,
}

/// Reads the `fmt ` chunk of a RIFF/WAVE file as the reference validator does, or
/// `None` when the file has none. The format allows integer PCM of 16 or 24 bits
/// (spec 8.2); anything else is reported from here and never handed to a decoder.
pub(super) fn wav_format(file: &mut (impl Read + Seek)) -> io::Result<Option<WavFormat>> {
    let malformed = || io::Error::new(io::ErrorKind::InvalidData, "malformed chunk structure");
    let length = file.seek(SeekFrom::End(0))?;
    let mut budget = MAX_BOXES;
    let mut at = 12u64;
    while at + 8 <= length {
        budget = budget.checked_sub(1).ok_or_else(malformed)?;
        let mut header = [0u8; 8];
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut header)?;
        let size = u64::from(u32::from_le_bytes(header[4..].try_into().unwrap()));
        if &header[..4] == b"fmt " {
            if size < 16 || at + 8 + size > length {
                return Err(malformed());
            }
            let mut body = [0u8; 40];
            file.read_exact(&mut body[..size.min(40) as usize])?;
            let word = |at: usize| u16::from_le_bytes([body[at], body[at + 1]]);
            let tag = word(0);
            return Ok(Some(WavFormat {
                tag,
                pcm: tag == 1 || tag == 0xfffe && size >= 40 && word(24) == 1,
                channels: word(2),
                sample_rate: u32::from_le_bytes(body[4..8].try_into().unwrap()),
                bits: word(14),
            }));
        }
        at += 8 + size + (size & 1);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::super::super::fixtures;
    use super::{Container, external_reference, sniff, wav_format};
    use std::io::Cursor;

    fn clip() -> Vec<u8> {
        let package = fixtures::bytes("examples/packages/project-cut.scenepkg");
        let files = fixtures::payloads(&package);
        let found = files
            .into_iter()
            .find(|(name, _)| name == "media/scene-2.mp4");
        found.expect("a clip of the example").1
    }

    #[test]
    fn signature_names_the_kind_of_file() {
        assert_eq!(sniff(&clip()[..16]), Container::IsoMedia);
        assert_eq!(sniff(b"RIFF\x24\0\0\0WAVEfmt "), Container::Wav);
        assert_eq!(sniff(b"fLaC\0\0\0\x22"), Container::Flac);
        assert_eq!(sniff(b"ID3\x04\0\0\0\0\0\0"), Container::Mp3);
        assert_eq!(sniff(&[0xff, 0xfb, 0x90, 0x00]), Container::Mp3);
        // Text is no medium, whatever its name says: a playlist, a script, nothing.
        assert_eq!(sniff(b"#EXTM3U\n#EXTINF:2,\n"), Container::Other);
        assert_eq!(sniff(b"ffconcat version 1.0\n"), Container::Other);
        assert_eq!(sniff(b"RIFF\x24\0\0\0AVI LIST"), Container::Other);
        assert_eq!(sniff(b""), Container::Other);
    }

    #[test]
    fn data_reference_outside_the_file_is_found_by_its_flag() {
        let mut bytes = clip();
        assert!(!external_reference(&mut Cursor::new(&bytes)).unwrap());
        let entry = bytes
            .windows(4)
            .position(|window| window == b"url ")
            .unwrap();
        assert_eq!(bytes[entry + 7], 1, "self-contained");
        bytes[entry + 7] = 0;
        assert!(external_reference(&mut Cursor::new(&bytes)).unwrap());
    }

    #[test]
    fn wav_format_is_read_from_its_chunk() {
        let package = fixtures::bytes("examples/packages/project-cut.scenepkg");
        let files = fixtures::payloads(&package);
        let narration = &files
            .iter()
            .find(|(name, _)| name == "media/narration-1.wav")
            .unwrap()
            .1;
        let format = wav_format(&mut Cursor::new(narration)).unwrap().unwrap();
        assert!(format.pcm);
        assert_eq!(
            (format.tag, format.channels, format.sample_rate, format.bits),
            (1, 1, 24000, 16)
        );
        // Float samples, and the extensible form with a PCM and with a float sub-format.
        let mut float = narration.clone();
        float[20] = 3;
        assert!(!wav_format(&mut Cursor::new(&float)).unwrap().unwrap().pcm);
        let extensible = |sub_format: u8| {
            let mut bytes = b"RIFF\0\0\0\0WAVEfmt \x28\0\0\0".to_vec();
            bytes.extend([
                0xfe, 0xff, 2, 0, 0x80, 0xbb, 0, 0, 0, 0x65, 4, 0, 6, 0, 24, 0,
            ]);
            bytes.extend([22, 0, 24, 0, 3, 0, 0, 0, sub_format, 0]);
            bytes.extend([0u8; 14]);
            bytes.extend(b"data\0\0\0\0");
            wav_format(&mut Cursor::new(bytes)).unwrap().unwrap()
        };
        let format = extensible(1);
        assert!(format.pcm);
        assert_eq!(
            (format.tag, format.channels, format.sample_rate, format.bits),
            (0xfffe, 2, 48000, 24)
        );
        assert!(!extensible(3).pcm);
        // No such chunk, and one that claims more bytes than the file has.
        assert!(
            wav_format(&mut Cursor::new(b"RIFF\x04\0\0\0WAVE"))
                .unwrap()
                .is_none()
        );
        let mut overrun = narration.clone();
        overrun[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(wav_format(&mut Cursor::new(&overrun)).is_err());
    }

    #[test]
    fn box_structure_that_overruns_is_an_error() {
        let mut bytes = clip();
        let moov = bytes
            .windows(4)
            .position(|window| window == b"moov")
            .unwrap();
        // The movie box claims more bytes than the file has.
        bytes[moov - 4..moov].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(external_reference(&mut Cursor::new(&bytes)).is_err());
        // A file that ends inside a box header is read as far as it goes.
        assert!(!external_reference(&mut Cursor::new(&clip()[..moov + 2])).unwrap_or(true));
    }
}
