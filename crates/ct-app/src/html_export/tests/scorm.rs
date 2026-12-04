use super::*;
use crate::html_export::scorm as package;
use sha2::{Digest, Sha256};

fn job(project: &Project, directory: &std::path::Path, title: &str) -> HtmlJob {
    build_scorm12_job(
        project,
        &fixture::options(),
        directory.join("lesson.zip"),
        title,
        Language::English,
    )
    .unwrap()
}

#[test]
fn scorm_package_has_exact_inventory_and_rendered_video_identity_without_questions() {
    let directory = tempfile::tempdir().unwrap();
    let project = fixture::project();
    let job = job(
        &project,
        directory.path(),
        "A & <B> 0000000000000000000000000000000000000000000000000000000000000000",
    );
    let before = document::build(&project, &job).unwrap();
    assert!(before.training);
    assert!(before.html.contains("id=\"training-data\""));
    let expected_video = vec![0x5a; archive::BUFFER_BYTES + 17];
    let expected = package::identity(Sha256::digest(&expected_video).into(), &before.html);
    fixture::run(&project, &job, &AtomicBool::new(false), &mut |_| {}).unwrap();
    let mut zip = zip::ZipArchive::new(fs::File::open(&job.destination).unwrap()).unwrap();
    let mut names = Vec::new();
    let mut html = String::new();
    let mut manifest = String::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).unwrap();
        let name = entry.name().unwrap().to_string();
        assert_eq!(entry.compression(), zip::CompressionMethod::Stored);
        match name.as_str() {
            "index.html" => {
                entry.read_to_string(&mut html).unwrap();
            }
            "imsmanifest.xml" => {
                entry.read_to_string(&mut manifest).unwrap();
            }
            "video.mp4" => {
                let mut actual = Vec::new();
                entry.read_to_end(&mut actual).unwrap();
                assert_eq!(actual, expected_video);
            }
            _ => {}
        }
        names.push(name);
    }
    // Installed control files follow the manifest; the Preview slot is empty.
    let controls: Vec<String> = job
        .scorm_controls
        .iter()
        .flat_map(|controls| controls.entries())
        .map(|(name, _)| name.to_owned())
        .collect();
    let count = 9 + controls.len();
    // Inspect actual record fields, not arbitrary signature occurrences in payloads.
    let raw = fs::read(&job.destination).unwrap();
    let end = &raw[raw.len() - 22..];
    assert_eq!(&end[..4], b"PK\x05\x06");
    assert_eq!(
        u16::from_le_bytes(end[10..12].try_into().unwrap()) as usize,
        count
    );
    let mut central = u32::from_le_bytes(end[16..20].try_into().unwrap()) as usize;
    for _ in 0..count {
        assert_eq!(&raw[central..central + 4], b"PK\x01\x02");
        assert!(u16::from_le_bytes(raw[central + 6..central + 8].try_into().unwrap()) <= 20);
        let name_len =
            u16::from_le_bytes(raw[central + 28..central + 30].try_into().unwrap()) as usize;
        let extra_len =
            u16::from_le_bytes(raw[central + 30..central + 32].try_into().unwrap()) as usize;
        let comment_len =
            u16::from_le_bytes(raw[central + 32..central + 34].try_into().unwrap()) as usize;
        assert_eq!(extra_len, 0);
        central += 46 + name_len + extra_len + comment_len;
    }
    assert_eq!(central, raw.len() - 22);
    assert_eq!(names.len(), count);
    assert_eq!(names[0], "imsmanifest.xml");
    assert_eq!(&names[1..1 + controls.len()], controls.as_slice());
    let payload = &names[1 + controls.len()..];
    assert_eq!(payload[0], "index.html");
    assert_eq!(
        &payload[1..7],
        &package::ASSETS.map(|(name, _)| name.to_owned())
    );
    assert_eq!(payload[7], "video.mp4");
    for name in payload {
        assert!(manifest.contains(&format!("<file href=\"{name}\"/>")));
    }
    assert_eq!(manifest.matches("<file ").count(), 8);
    assert!(manifest.contains("adlcp:scormtype=\"sco\" href=\"index.html\""));
    assert!(manifest.contains("A &amp; &lt;B&gt;"));
    assert_eq!(manifest.contains("schemaLocation"), !controls.is_empty());
    assert!(!manifest.contains("masteryscore"));
    assert!(html.contains(&format!("data-fingerprint=\"{expected}\"")));
    assert!(html.contains(&format!("A &amp; &lt;B&gt; {}", package::PLACEHOLDER)));
    assert!(html.contains("data-range-start-ticks=\"1058400000\""));
    assert!(html.find("src=\"training.js\"").unwrap() < html.find("src=\"scorm12.js\"").unwrap());
    assert!(
        html.find("src=\"scorm12.js\"").unwrap() < html.find("src=\"scorm-bootstrap.js\"").unwrap()
    );
}

#[test]
fn scorm_fingerprint_binds_bytes_range_and_language_and_rejects_late_video_change() {
    let directory = tempfile::tempdir().unwrap();
    let project = fixture::project();
    let job = job(&project, directory.path(), "Identity");
    let video = directory.path().join("owned.mp4");
    fs::write(&video, [1, 2, 3]).unwrap();
    let cancel = AtomicBool::new(false);
    let mut first = document::build(&project, &job).unwrap();
    package::finalize(&mut first, &video, &cancel).unwrap();
    let range = first.scorm.as_ref().unwrap().fingerprint.clone();
    let identity = first.html[range].to_owned();
    for change in 0..3 {
        let mut job = job.clone();
        fs::write(&video, [1, 2, 3]).unwrap();
        if change == 0 {
            fs::write(&video, [1, 2, 4]).unwrap();
        }
        if change == 1 {
            job.video.range.0 = ct_model::Time::from_seconds(1.6);
        }
        if change == 2 {
            job.language = Language::German;
        }
        let mut documents = document::build(&project, &job).unwrap();
        package::finalize(&mut documents, &video, &cancel).unwrap();
        let range = documents.scorm.as_ref().unwrap().fingerprint.clone();
        assert_ne!(&documents.html[range], identity);
    }
    fs::write(&video, [1, 2, 4]).unwrap();
    assert!(matches!(
        archive::write(
            &mut std::io::Cursor::new(Vec::new()),
            &first,
            &video,
            &cancel,
            &mut |_| {}
        ),
        Err(HtmlError::Io(_))
    ));
}

#[test]
fn scorm_xml_and_zip32_admission_and_publication_collision_preserve_destination() {
    let directory = tempfile::tempdir().unwrap();
    let project = fixture::project();
    assert!(matches!(
        build_scorm12_job(
            &project,
            &fixture::options(),
            directory.path().join("bad.zip"),
            "bad\0title",
            Language::English
        ),
        Err(HtmlError::ScormTitle)
    ));
    assert_eq!(
        package::zip32_size([("x", package::MAX_ZIP_BYTES - 100)]).unwrap(),
        package::MAX_ZIP_BYTES
    );
    assert!(matches!(
        package::zip32_size([("x", package::MAX_ZIP_BYTES - 99)]),
        Err(HtmlError::ScormSize)
    ));
    let job = job(&project, directory.path(), "Owned");
    let result = fixture::run(&project, &job, &AtomicBool::new(false), &mut |progress| {
        if progress == Progress::Publishing {
            fs::write(&job.destination, b"foreign destination").unwrap();
        }
    });
    assert!(matches!(
        result,
        Err(HtmlError::Validation(ValidationError::Exists(_)))
    ));
    assert_eq!(fs::read(&job.destination).unwrap(), b"foreign destination");
    assert_eq!(fixture::names(directory.path()), ["lesson.zip"]);
}
