use super::*;

/// The pinned zip writer tests the central offset with `>` rather than `>=`.
/// Force its ordinary ZIP64 footer at the sentinel itself too. Local headers are
/// fixed, stored, seekable, unencrypted and have no custom extras/alignment.
pub(super) fn configure<W: Write + Seek>(
    writer: &mut ZipWriter<W>,
    video: u64,
    json: u64,
    license: Option<u64>,
) -> io::Result<()> {
    let local = |name: &str, size: u64| -> u128 {
        30 + name.len() as u128
            + u128::from(size)
            + if size >= u64::from(u32::MAX) { 20 } else { 0 }
    };
    let end = local(manifest::MEDIA_PATH, video)
        + local("manifest.json", json)
        + license.map_or(0, |size| local(manifest::LICENSE_PATH, size));
    if end > u128::from(manifest::MAX_SAFE) {
        return Err(manifest::invalid("ZIP64 offset"));
    }
    if end >= u128::from(u32::MAX) {
        writer.set_raw_zip64_extensible_data_sector(Box::new([]));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// A sparse logical offset tests real ZIP footer generation, without writing
    /// gigabytes or claiming this empty-container control is a recording package.
    struct OffsetWriter {
        base: u64,
        bytes: Cursor<Vec<u8>>,
    }
    impl Write for OffsetWriter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.bytes.write(bytes)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl Seek for OffsetWriter {
        fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
            let from = match from {
                SeekFrom::Start(n) => SeekFrom::Start(
                    n.checked_sub(self.base)
                        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?,
                ),
                other => other,
            };
            Ok(self.base + self.bytes.seek(from)?)
        }
    }
    #[test]
    fn exact_zip32_offset_sentinel_has_a_resolving_zip64_footer() {
        let offset = u64::from(u32::MAX);
        let target = OffsetWriter {
            base: offset,
            bytes: Cursor::new(Vec::new()),
        };
        let mut writer = ZipWriter::new(target);
        let json = 2;
        let video = offset
            - (30 + manifest::MEDIA_PATH.len() as u64)
            - (30 + "manifest.json".len() as u64)
            - json;
        configure(&mut writer, video, json, None).unwrap();
        let finished = writer.finish().unwrap();
        let bytes = finished.bytes.into_inner();
        assert_eq!(&bytes[..4], b"PK\x06\x06");
        assert_eq!(
            u64::from_le_bytes(bytes[48..56].try_into().unwrap()),
            offset
        );
        assert_eq!(&bytes[56..60], b"PK\x06\x07");
        assert_eq!(&bytes[76..80], b"PK\x05\x06");
        assert_eq!(
            u32::from_le_bytes(bytes[92..96].try_into().unwrap()),
            u32::MAX
        );
        assert_eq!(bytes.len(), 98, "no trailing comment or payload");
    }
}
