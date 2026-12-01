use super::*;

fn rejected(root: &Path, bytes: &[u8], suffix: &str) {
    let package = root.join(format!("{suffix}.ctpack"));
    fs::write(&package, bytes).unwrap();
    let target = root.join(format!("result-{suffix}"));
    assert!(
        project_package::unpack(&package, &target, &AtomicBool::new(false), |_| {}).is_err(),
        "{suffix}"
    );
    assert!(!target.exists());
    assert!(!fs::read_dir(root).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".ct-package-")
    }));
}

#[test]
fn duplicate_headers_crc_damage_and_unsupported_compression_are_rejected() {
    let root = Directory::new();
    let package = root.0.join("base.ctpack");
    let json = Project::default().to_json(None).unwrap();
    archive(
        &package,
        &[
            ("project.ctproj", json.as_bytes()),
            ("files/00000000.bin", b"zero"),
            ("files/00000001.bin", b"one"),
        ],
    );
    let mut bytes = fs::read(&package).unwrap();
    let needle = b"files/00000001.bin";
    for index in 0..=bytes.len() - needle.len() {
        if &bytes[index..index + needle.len()] == needle {
            bytes[index + 13] = b'0';
        }
    }
    rejected(&root.0, &bytes, "duplicate");
    archive(&package, &[("project.ctproj", json.as_bytes())]);
    let base = fs::read(&package).unwrap();
    let mut zip = ZipArchive::new(fs::File::open(&package).unwrap()).unwrap();
    let file = zip.by_index(0).unwrap();
    let data = file.data_start().unwrap() as usize;
    let central = file.central_header_start() as usize;
    let mut bytes = base.clone();
    bytes[data + 5] ^= 1;
    rejected(&root.0, &bytes, "crc");
    let mut bytes = base.clone();
    bytes[8] = 8;
    bytes[central + 10] = 8;
    rejected(&root.0, &bytes, "deflated");
    let mut bytes = base.clone();
    bytes[central + 8] |= 1;
    rejected(&root.0, &bytes, "encrypted");
    let mut bytes = base;
    bytes[central + 24..central + 28]
        .copy_from_slice(&(project_package::MAX_PROJECT_BYTES as u32 + 1).to_le_bytes());
    rejected(&root.0, &bytes, "large-project");
}

#[test]
fn zip64_entries_work_but_oversized_metadata_is_rejected_before_allocation() {
    let root = Directory::new();
    let package = root.0.join("zip64.ctpack");
    let mut writer = ZipWriter::new(fs::File::create(&package).unwrap());
    writer
        .start_file(
            "project.ctproj",
            SimpleFileOptions::default()
                .compression_method(CompressionMethod::Stored)
                .large_file(true),
        )
        .unwrap();
    writer
        .write_all(Project::default().to_json(None).unwrap().as_bytes())
        .unwrap();
    writer.finish().unwrap();
    let project = project_package::unpack(
        &package,
        &root.0.join("valid64"),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    Project::load(&project).unwrap();

    let bytes = fs::read(&package).unwrap();
    let end = bytes.len() - 22;
    let central_size = u32::from_le_bytes(bytes[end + 12..end + 16].try_into().unwrap());
    let central_at = u32::from_le_bytes(bytes[end + 16..end + 20].try_into().unwrap());
    let mut malicious = bytes[..end].to_vec();
    malicious.extend_from_slice(&0x06064b50u32.to_le_bytes());
    malicious.extend_from_slice(&44u64.to_le_bytes());
    malicious.extend_from_slice(&45u16.to_le_bytes());
    malicious.extend_from_slice(&45u16.to_le_bytes());
    malicious.extend_from_slice(&0u64.to_le_bytes()); // Single disk.
    malicious.extend_from_slice(&u64::MAX.to_le_bytes()); // Claimed entry counts.
    malicious.extend_from_slice(&u64::MAX.to_le_bytes());
    malicious.extend_from_slice(&(central_size as u64).to_le_bytes());
    malicious.extend_from_slice(&(central_at as u64).to_le_bytes());
    malicious.extend_from_slice(&0x07064b50u32.to_le_bytes());
    malicious.extend_from_slice(&0u32.to_le_bytes());
    malicious.extend_from_slice(&(end as u64).to_le_bytes());
    malicious.extend_from_slice(&1u32.to_le_bytes());
    malicious.extend_from_slice(&bytes[end..]);
    rejected(&root.0, &malicious, "count-bomb");
    let mut bytes = bytes;
    bytes[end + 12..end + 16].copy_from_slice(&u32::MAX.to_le_bytes());
    rejected(&root.0, &bytes, "directory-bomb");
}

#[test]
fn a_concurrently_created_destination_is_not_overwritten() {
    let root = Directory::new();
    let project = fixture(&root.0);
    let package = root.0.join("raced.ctpack");
    let cancel = AtomicBool::new(false);
    assert!(
        project_package::pack(&project, &package, &cancel, |state| {
            if state.completed_files == state.total_files {
                fs::write(&package, b"concurrent file").unwrap();
            }
        })
        .is_err()
    );
    assert_eq!(fs::read(&package).unwrap(), b"concurrent file");
    fs::remove_file(&package).unwrap();
    project_package::pack(&project, &package, &cancel, |_| {}).unwrap();
    let destination = root.0.join("raced-output");
    assert!(
        project_package::unpack(&package, &destination, &cancel, |state| {
            if state.completed_files == state.total_files {
                fs::create_dir(&destination).unwrap();
                fs::write(destination.join("sentinel"), b"preserved").unwrap();
            }
        })
        .is_err()
    );
    assert_eq!(
        fs::read(destination.join("sentinel")).unwrap(),
        b"preserved"
    );
}

#[test]
fn changed_source_sizes_abort_and_initial_cancellation_does_no_work() {
    let root = Directory::new();
    let project = fixture(&root.0);
    let package = root.0.join("changed.ctpack");
    assert!(
        project_package::pack(&project, &package, &AtomicBool::new(false), |state| {
            if state.completed_bytes == 0 {
                fs::write(
                    &project.media[0].path,
                    b"now longer than its original metadata",
                )
                .unwrap();
            }
        })
        .is_err()
    );
    assert!(!package.exists());
    let cancel = AtomicBool::new(true);
    assert!(matches!(
        project_package::pack(&project, &package, &cancel, |_| panic!("no work")),
        Err(PackageError::Cancelled)
    ));
    assert!(matches!(
        project_package::unpack(&package, &root.0.join("never"), &cancel, |_| panic!(
            "no work"
        )),
        Err(PackageError::Cancelled)
    ));
}

#[test]
fn unicode_path_extra_fields_cannot_override_safe_names() {
    let root = Directory::new();
    let package = root.0.join("unicode-extra.ctpack");
    // ZIP's Unicode Path extra field checks the CRC of its legacy filename.
    let name = b"files/00000000.bin";
    let mut crc = !0u32;
    for byte in name {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320u32 & 0u32.wrapping_sub(crc & 1));
        }
    }
    let mut extra = vec![1];
    extra.extend_from_slice(&(!crc).to_le_bytes());
    extra.extend_from_slice(b"../outside");
    archive(&package, &[("files/00000000.bin", b"do not escape")]);
    let mut bytes = fs::read(&package).unwrap();
    let end = bytes.len() - 22;
    let central = u32::from_le_bytes(bytes[end + 16..end + 20].try_into().unwrap()) as usize;
    let mut field = Vec::new();
    field.extend_from_slice(&0x7075u16.to_le_bytes());
    field.extend_from_slice(&(extra.len() as u16).to_le_bytes());
    field.extend_from_slice(&extra);
    bytes[central + 30..central + 32].copy_from_slice(&(field.len() as u16).to_le_bytes());
    let insert = central + 46 + name.len();
    bytes.splice(insert..insert, field.iter().copied());
    let end = bytes.len() - 22;
    let size = u32::from_le_bytes(bytes[end + 12..end + 16].try_into().unwrap());
    bytes[end + 12..end + 16].copy_from_slice(&(size + field.len() as u32).to_le_bytes());
    fs::write(&package, bytes).unwrap();
    let mut zip = ZipArchive::new(fs::File::open(&package).unwrap()).unwrap();
    assert_eq!(
        zip.by_index(0).unwrap().name().unwrap(),
        "../outside",
        "fixture exercises the decoded name override"
    );
    rejected(&root.0, &fs::read(&package).unwrap(), "unicode-path");
    assert!(!root.0.join("outside").exists());
}

#[cfg(unix)]
#[test]
fn unix_source_names_that_are_invalid_on_windows_become_portable() {
    let root = Directory::new();
    let mut project = Project::default();
    let source = root.0.join("CON:recording\\name ?.PNG");
    fs::write(&source, b"pixels").unwrap();
    project.settings.watermark = Some(ct_model::project::Watermark {
        path: source,
        ..Default::default()
    });
    let package = root.0.join("portable.ctpack");
    project_package::pack(&project, &package, &AtomicBool::new(false), |_| {}).unwrap();
    let path = project_package::unpack(
        &package,
        &root.0.join("unpacked"),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let loaded = Project::load(&path).unwrap();
    assert_eq!(
        loaded.settings.watermark.unwrap().path.file_name().unwrap(),
        "00000000.png"
    );
}
