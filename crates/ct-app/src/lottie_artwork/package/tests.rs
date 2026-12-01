use super::*;
use std::io::{Cursor, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const MANIFEST: &[u8] = br#"{"version":"2","generator":"generated control","initial":{"animation":"one"},"animations":[{"id":"one"}]}"#;
const ANIMATION: &[u8] = br#"{"owned":"exact animation input"}"#;

fn build(manifest: &[u8], extra: Option<&str>) -> Vec<u8> {
    build_animation(manifest, ANIMATION, extra)
}
fn build_animation(manifest: &[u8], animation: &[u8], extra: Option<&str>) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.start_file("manifest.json", options).unwrap();
    writer.write_all(manifest).unwrap();
    if let Some(name) = extra {
        if name == "a/" {
            writer
                .add_directory(
                    name,
                    SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
                )
                .unwrap();
        } else {
            writer.start_file(name, options).unwrap();
            writer.write_all(b"extra package metadata").unwrap();
        }
    }
    writer.start_file("a/one.json", options).unwrap();
    writer.write_all(animation).unwrap();
    writer.finish().unwrap().into_inner()
}
fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}
fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn put32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

#[test]
fn exact_v2_animation_and_optional_directory_pass_while_manifest_metadata_refuses() {
    assert_eq!(parse(&build(MANIFEST, None)).unwrap(), ANIMATION);
    assert_eq!(parse(&build(MANIFEST, Some("a/"))).unwrap(), ANIMATION);
    let chunked = format!(r#"{{"owned":"{}"}}"#, "x".repeat(20_000));
    assert_eq!(
        parse(&build_animation(MANIFEST, chunked.as_bytes(), None)).unwrap(),
        chunked.as_bytes()
    );
    let mut hinted = build(MANIFEST, None);
    let central = u32_at(&hinted, hinted.len() - 22 + 16) as usize;
    let local = u32_at(&hinted, central + 42) as usize;
    for at in [central + 8, local + 6] {
        hinted[at..at + 2].copy_from_slice(&0x0806u16.to_le_bytes());
    }
    assert_eq!(
        parse(&hinted).unwrap(),
        ANIMATION,
        "known UTF-8/Deflate level flags"
    );
    for manifest in [
        br#"{"version":"1","animations":[{"id":"one"}]}"#.as_slice(),
        br#"{"version":"2","custom":{"license":"retained in original"},"animations":[{"id":"one"}]}"#,
        br#"{"version":"2","animations":[{"id":"one"},{"id":"two"}]}"#,
        br#"{"version":"2","initial":{"animation":"two"},"animations":[{"id":"one"}]}"#,
        br#"{"version":"2","version":"2","animations":[{"id":"one"}]}"#,
    ] {
        assert!(
            parse(&build(manifest, None)).unwrap_err().contains("Unsupported .lottie profile"),
            "manifest {manifest:?}"
        );
    }
    assert!(
        parse(&build(MANIFEST, Some("LICENSE")))
            .unwrap_err()
            .contains("resources/metadata")
    );
    assert!(
        parse(&build(MANIFEST, Some("a/One.json")))
            .unwrap_err()
            .contains("case-colliding")
    );
    for json in [
        br#"{"meta":null}"#.as_slice(),
        br#"{"meta":{}}"#,
        br#"{"fr":10,"fr":10}"#,
    ] {
        assert!(animation_profile(json).is_err(), "{json:?}");
    }
}

#[test]
fn preflight_bounds_inventory_flags_links_names_and_declared_output_before_zip_allocation() {
    let original = build(MANIFEST, None);
    let end = original.len() - 22;
    let central = u32_at(&original, end + 16) as usize;
    for variant in 0..5 {
        let mut bytes = original.clone();
        match variant {
            0 => {
                bytes[end + 8..end + 12].fill(255);
            }
            1 => bytes[central + 8..central + 10].copy_from_slice(&1u16.to_le_bytes()),
            2 => {
                bytes[central + 4..central + 6].copy_from_slice(&0x0314u16.to_le_bytes());
                put32(&mut bytes, central + 38, 0o120777 << 16);
            }
            3 => bytes[central + 30..central + 32].copy_from_slice(&1u16.to_le_bytes()),
            _ => put32(&mut bytes, central + 24, MAX_MANIFEST as u32 + 1),
        }
        assert!(archive::preflight(&bytes).is_err(), "variant {variant}");
    }
    let mut bytes = original.clone();
    bytes[30] = b'n';
    assert!(
        archive::preflight(&bytes)
            .unwrap_err()
            .contains("names disagree")
    );
    let mut oversized = vec![0; MAX_ARCHIVE + 1];
    oversized[..original.len()].copy_from_slice(&original);
    assert!(archive::preflight(&oversized).is_err());
}

#[test]
fn crc_declared_output_and_deflate_trailing_input_are_all_refused() {
    let original = build(MANIFEST, None);
    let end = original.len() - 22;
    let directory = u32_at(&original, end + 16) as usize;
    let central = directory + 46 + usize::from(u16_at(&original, directory + 28));
    let local = u32_at(&original, central + 42) as usize;
    let compressed = u32_at(&original, central + 20);
    let data = local + 30 + usize::from(u16_at(&original, local + 26));

    let mut crc = original.clone();
    let wrong_crc = u32_at(&crc, central + 16) ^ 1;
    put32(&mut crc, central + 16, wrong_crc);
    put32(&mut crc, local + 14, wrong_crc);
    assert!(
        parse(&crc)
            .unwrap_err()
            .to_ascii_lowercase()
            .contains("checksum")
    );

    let mut length = original.clone();
    let wrong_size = u32_at(&length, central + 24) + 1;
    put32(&mut length, central + 24, wrong_size);
    put32(&mut length, local + 22, wrong_size);
    assert!(parse(&length).unwrap_err().contains("Deflate length"));

    let mut trailing = original.clone();
    trailing.insert(data + compressed as usize, 0);
    put32(&mut trailing, local + 18, compressed + 1);
    put32(&mut trailing, central + 1 + 20, compressed + 1);
    put32(&mut trailing, end + 1 + 16, directory as u32 + 1);
    assert!(
        parse(&trailing)
            .unwrap_err()
            .contains("trailing compressed data")
    );
}
