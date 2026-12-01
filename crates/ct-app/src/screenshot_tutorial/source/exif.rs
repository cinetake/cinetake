//! Bounded IFD0 orientation from one already-admitted JPEG APP1 payload.
//! Thumbnail IFDs and referenced EXIF values are never followed.

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Invalid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Orientation {
    pub(super) rotation: i32,
    /// Reflect the upright display rectangle, after the clockwise rotation.
    pub(super) mirror_horizontal: bool,
}

/// None means an unrelated APP1 payload or an EXIF IFD0 without orientation.
pub(super) fn orientation(app1: &[u8]) -> Result<Option<Orientation>, Invalid> {
    let Some(tiff) = app1.strip_prefix(b"Exif\0\0") else {
        return Ok(None);
    };
    let little = match tiff.get(..4) {
        Some(b"II\x2a\0") => true,
        Some(b"MM\0\x2a") => false,
        _ => return Err(Invalid),
    };
    let short = |bytes: &[u8]| {
        let bytes: [u8; 2] = bytes.try_into().map_err(|_| Invalid)?;
        Ok::<_, Invalid>(if little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    };
    let long = |bytes: &[u8]| {
        let bytes: [u8; 4] = bytes.try_into().map_err(|_| Invalid)?;
        Ok::<_, Invalid>(if little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    };
    let offset = usize::try_from(long(tiff.get(4..8).ok_or(Invalid)?)?).map_err(|_| Invalid)?;
    if offset < 8 {
        return Err(Invalid);
    }
    let directory = tiff.get(offset..).ok_or(Invalid)?;
    let count = usize::from(short(directory.get(..2).ok_or(Invalid)?)?);
    let end = 2_usize
        .checked_add(count.checked_mul(12).ok_or(Invalid)?)
        .ok_or(Invalid)?;
    // Include the next-IFD slot in bounds checking, but never follow it.
    directory
        .get(end..end.checked_add(4).ok_or(Invalid)?)
        .ok_or(Invalid)?;
    let mut orientation = None;
    for entry in directory[2..end].as_chunks::<12>().0 {
        if short(&entry[..2])? != 0x0112 {
            continue;
        }
        if orientation.is_some() || short(&entry[2..4])? != 3 || long(&entry[4..8])? != 1 {
            return Err(Invalid);
        }
        let (rotation, mirror_horizontal) = match short(&entry[8..10])? {
            1 => (0, false),
            2 => (0, true),
            3 => (180, false),
            4 => (180, true),
            5 => (90, true),
            6 => (90, false),
            7 => (270, true),
            8 => (270, false),
            _ => return Err(Invalid),
        };
        orientation = Some(Orientation {
            rotation,
            mirror_horizontal,
        });
    }
    Ok(orientation)
}

#[cfg(test)]
mod tests {
    use super::{Orientation, orientation};

    fn exif(little: bool, orientation: u16) -> Vec<u8> {
        let short = |value: u16| {
            if little {
                value.to_le_bytes()
            } else {
                value.to_be_bytes()
            }
        };
        let long = |value: u32| {
            if little {
                value.to_le_bytes()
            } else {
                value.to_be_bytes()
            }
        };
        let mut bytes = b"Exif\0\0".to_vec();
        bytes.extend(if little { *b"II" } else { *b"MM" });
        bytes.extend(short(42));
        bytes.extend(long(16));
        bytes.extend([0; 8]); // IFD0 need not immediately follow the TIFF header.
        bytes.extend(short(1));
        bytes.extend(short(0x0112));
        bytes.extend(short(3));
        bytes.extend(long(1));
        bytes.extend(short(orientation));
        bytes.extend([0; 2]);
        bytes.extend(long(0));
        bytes
    }

    #[test]
    fn quarter_turns_use_clockwise_rotation_in_both_byte_orders() {
        for little in [false, true] {
            for (tag, degrees) in [(1, 0), (3, 180), (6, 90), (8, 270)] {
                assert_eq!(
                    orientation(&exif(little, tag)),
                    Ok(Some(Orientation {
                        rotation: degrees,
                        mirror_horizontal: false
                    }))
                );
            }
            for unsupported in [0, 9, u16::MAX] {
                assert!(orientation(&exif(little, unsupported)).is_err());
            }
        }
    }

    #[test]
    fn reflected_tags_mirror_the_display_after_rotation_in_both_byte_orders() {
        // Stored TL/TR/BL/BR = A/B/C/D. Display quadrants are respectively
        // B/A/D/C, C/D/A/B, A/C/B/D (transpose), D/B/C/A (antitranspose).
        for little in [false, true] {
            for (tag, degrees) in [(2, 0), (4, 180), (5, 90), (7, 270)] {
                assert_eq!(
                    orientation(&exif(little, tag)),
                    Ok(Some(Orientation {
                        rotation: degrees,
                        mirror_horizontal: true
                    }))
                );
            }
        }
    }

    #[test]
    fn unrelated_metadata_and_absent_orientation_do_not_set_rotation() {
        assert_eq!(orientation(b"Unrelated APP1 payload"), Ok(None));
        let mut bytes = exif(true, 6);
        bytes[24..26].copy_from_slice(&0x010e_u16.to_le_bytes());
        assert_eq!(orientation(&bytes), Ok(None));
        // The following thumbnail directory is irrelevant to the primary image.
        let length = bytes.len();
        bytes[length - 4..].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(orientation(&bytes), Ok(None));
    }

    #[test]
    fn malformed_orientation_cannot_escape_the_app1_bounds() {
        let original = exif(true, 6);
        for length in 6..original.len() {
            assert!(orientation(&original[..length]).is_err(), "length {length}");
        }
        for (at, value) in [(10, u32::MAX), (28, 2)] {
            let mut bytes = original.clone();
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
            assert!(orientation(&bytes).is_err());
        }
        let mut bytes = original.clone();
        bytes[26..28].copy_from_slice(&4_u16.to_le_bytes());
        assert!(
            orientation(&bytes).is_err(),
            "orientation must be one inline SHORT"
        );
        let mut bytes = original;
        bytes[22..24].copy_from_slice(&2_u16.to_le_bytes());
        let entry = bytes[24..36].to_vec();
        bytes.splice(36..36, entry);
        assert!(
            orientation(&bytes).is_err(),
            "duplicate orientation is ambiguous"
        );
    }
}
