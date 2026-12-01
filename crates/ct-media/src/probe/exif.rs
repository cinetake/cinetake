//! Bounded EXIF orientation of one JPEG picture packet. Only IFD0 is read;
//! thumbnail directories and referenced values are never followed.

/// Metadata segments before the scan data; real files use a handful.
const MAX_SEGMENTS: usize = 64;

/// Clockwise display rotation from the EXIF orientation tag of a JPEG picture.
/// `None` when there is no tag, the tag is malformed, or it mirrors the picture:
/// media streams carry no flip, so mirrored pictures keep their stored layout.
pub(super) fn jpeg_rotation(jpeg: &[u8]) -> Option<i32> {
    match orientation(exif_payload(jpeg)?)? {
        1 => Some(0),
        3 => Some(180),
        6 => Some(90),
        8 => Some(270),
        _ => None,
    }
}

/// The TIFF payload of the first EXIF APP1 segment before the scan data.
fn exif_payload(jpeg: &[u8]) -> Option<&[u8]> {
    let mut rest = jpeg.strip_prefix(&[0xFF, 0xD8])?;
    for _ in 0..MAX_SEGMENTS {
        // Any number of fill bytes may precede a marker code.
        let fill = rest.iter().take_while(|&&byte| byte == 0xFF).count();
        if fill == 0 {
            return None;
        }
        let marker = *rest.get(fill)?;
        rest = &rest[fill + 1..];
        match marker {
            // Standalone markers carry no length.
            0x01 | 0xD0..=0xD7 => continue,
            // Start of scan, end of image or a nested start: no metadata follows.
            0x00 | 0xD8 | 0xD9 | 0xDA => return None,
            _ => {}
        }
        let length = usize::from(u16::from_be_bytes(rest.get(..2)?.try_into().ok()?));
        let payload = rest.get(2..length)?;
        if marker == 0xE1
            && let Some(tiff) = payload.strip_prefix(b"Exif\0\0")
        {
            return Some(tiff);
        }
        rest = &rest[length..];
    }
    None
}

/// The orientation value of IFD0; `None` for absent, duplicate or malformed tags.
fn orientation(tiff: &[u8]) -> Option<u16> {
    let little = match tiff.get(..4)? {
        b"II\x2a\0" => true,
        b"MM\0\x2a" => false,
        _ => return None,
    };
    let short = |bytes: &[u8]| {
        let bytes: [u8; 2] = bytes.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    };
    let long = |bytes: &[u8]| {
        let bytes: [u8; 4] = bytes.try_into().ok()?;
        Some(if little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    };
    let offset = usize::try_from(long(tiff.get(4..8)?)?).ok()?;
    if offset < 8 {
        return None;
    }
    let directory = tiff.get(offset..)?;
    let count = usize::from(short(directory.get(..2)?)?);
    let end = count.checked_mul(12)?.checked_add(2)?;
    let entries = directory.get(2..end)?;
    let mut value = None;
    for entry in entries.as_chunks::<12>().0 {
        if short(&entry[..2])? != 0x0112 {
            continue;
        }
        // One inline SHORT; a second tag would be ambiguous.
        if value.is_some() || short(&entry[2..4])? != 3 || long(&entry[4..8])? != 1 {
            return None;
        }
        value = Some(short(&entry[8..10])?);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal JPEG prefix: SOI, an unrelated APP0, an EXIF APP1, then SOS.
    fn jpeg(little: bool, tag: u16) -> Vec<u8> {
        let short = |v: u16| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let long = |v: u32| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let mut tiff = Vec::new();
        tiff.extend(if little { *b"II" } else { *b"MM" });
        tiff.extend(short(42));
        tiff.extend(long(8));
        tiff.extend(short(1));
        tiff.extend(short(0x0112));
        tiff.extend(short(3));
        tiff.extend(long(1));
        tiff.extend(short(tag));
        tiff.extend([0; 2]);
        tiff.extend(long(0));
        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend(tiff);
        let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0xAB, 0xCD, 0xFF, 0xFF, 0xE1];
        bytes.extend(((app1.len() + 2) as u16).to_be_bytes());
        bytes.extend(app1);
        bytes.extend([0xFF, 0xDA, 0, 2, 0x12, 0x34]);
        bytes
    }

    #[test]
    fn quarter_turns_in_both_byte_orders() {
        for little in [true, false] {
            for (tag, degrees) in [(1, 0), (3, 180), (6, 90), (8, 270)] {
                assert_eq!(jpeg_rotation(&jpeg(little, tag)), Some(degrees));
            }
        }
    }

    #[test]
    fn mirrored_invalid_and_absent_orientations_keep_the_stored_layout() {
        for tag in [0, 2, 4, 5, 7, 9] {
            assert_eq!(jpeg_rotation(&jpeg(true, tag)), None, "tag {tag}");
        }
        let mut other = jpeg(true, 6);
        // Make IFD0's only entry an unrelated tag.
        other[29..31].copy_from_slice(&0x010e_u16.to_le_bytes());
        assert_eq!(jpeg_rotation(&other), None);
        assert_eq!(jpeg_rotation(b"\xFF\xD8\xFF\xDA\0\x02"), None);
        assert_eq!(jpeg_rotation(b"not a jpeg"), None);
    }

    #[test]
    fn truncated_segments_never_read_out_of_bounds() {
        let full = jpeg(false, 6);
        for length in 0..full.len() {
            let result = jpeg_rotation(&full[..length]);
            assert!(result.is_none() || length >= full.len() - 6, "{length}");
        }
    }
}
