//! Fresh rendered SCORM 1.2 exports, with and without a quiz, validated offline by
//! `tools/scorm_acceptance/validate-controls.ps1` under Windows PowerShell.
//!
//! The generated stand-in schemas below were written for this test. They mirror
//! the manifest structure the exporter emits and are not IMS or ADL control
//! files; passing them establishes neither SCORM conformance nor permission to
//! ship anything. Once approved files fill `scorm_controls::INSTALLED`, the
//! second test validates fresh exports against those exact bytes.
use super::*;
use crate::html_export::scorm_controls::{self, Controls};
use ct_model::{
    Clip, ClipSource, FrameRate, Time,
    training::{Question, QuestionKind},
};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const STAND_IN_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- Generated Cinetake test stand-in; not a W3C or IMS control file. -->
<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"
  targetNamespace="http://www.w3.org/XML/1998/namespace">
  <xs:attribute name="base" type="xs:anyURI"/>
  <xs:attribute name="lang" type="xs:language"/>
</xs:schema>
"#;

const STAND_IN_CP: &str = r###"<?xml version="1.0" encoding="UTF-8"?>
<!-- Generated Cinetake test stand-in; not an IMS control file. -->
<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"
  targetNamespace="http://www.imsproject.org/xsd/imscp_rootv1p1p2"
  elementFormDefault="qualified">
  <xs:import namespace="http://www.w3.org/XML/1998/namespace" schemaLocation="ims_xml.xsd"/>
  <xs:element name="manifest">
    <xs:complexType>
      <xs:sequence>
        <xs:element name="metadata">
          <xs:complexType>
            <xs:sequence>
              <xs:element name="schema" type="xs:string" fixed="ADL SCORM"/>
              <xs:element name="schemaversion" type="xs:string" fixed="1.2"/>
            </xs:sequence>
          </xs:complexType>
        </xs:element>
        <xs:element name="organizations">
          <xs:complexType>
            <xs:sequence>
              <xs:element name="organization">
                <xs:complexType>
                  <xs:sequence>
                    <xs:element name="title" type="xs:string"/>
                    <xs:element name="item">
                      <xs:complexType>
                        <xs:sequence>
                          <xs:element name="title" type="xs:string"/>
                        </xs:sequence>
                        <xs:attribute name="identifier" type="xs:ID" use="required"/>
                        <xs:attribute name="identifierref" type="xs:IDREF" use="required"/>
                        <xs:attribute name="isvisible" type="xs:boolean"/>
                      </xs:complexType>
                    </xs:element>
                  </xs:sequence>
                  <xs:attribute name="identifier" type="xs:ID" use="required"/>
                  <xs:attribute name="structure" type="xs:string"/>
                </xs:complexType>
              </xs:element>
            </xs:sequence>
            <xs:attribute name="default" type="xs:IDREF" use="required"/>
          </xs:complexType>
        </xs:element>
        <xs:element name="resources">
          <xs:complexType>
            <xs:sequence>
              <xs:element name="resource">
                <xs:complexType>
                  <xs:sequence>
                    <xs:element name="file" maxOccurs="unbounded">
                      <xs:complexType>
                        <xs:attribute name="href" type="xs:anyURI" use="required"/>
                      </xs:complexType>
                    </xs:element>
                  </xs:sequence>
                  <xs:attribute name="identifier" type="xs:ID" use="required"/>
                  <xs:attribute name="type" type="xs:string" use="required"/>
                  <xs:attribute name="href" type="xs:anyURI" use="required"/>
                  <xs:anyAttribute namespace="##other" processContents="strict"/>
                </xs:complexType>
              </xs:element>
            </xs:sequence>
          </xs:complexType>
        </xs:element>
      </xs:sequence>
      <xs:attribute name="identifier" type="xs:ID" use="required"/>
      <xs:attribute name="version" type="xs:string"/>
      <xs:attribute ref="xml:base"/>
    </xs:complexType>
  </xs:element>
</xs:schema>
"###;

const STAND_IN_ADL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- Generated Cinetake test stand-in; not an ADL control file. -->
<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"
  targetNamespace="http://www.adlnet.org/xsd/adlcp_rootv1p2">
  <xs:import namespace="http://www.imsproject.org/xsd/imscp_rootv1p1p2"
    schemaLocation="imscp_rootv1p1p2.xsd"/>
  <xs:attribute name="scormtype">
    <xs:simpleType>
      <xs:restriction base="xs:string">
        <xs:enumeration value="sco"/>
        <xs:enumeration value="asset"/>
      </xs:restriction>
    </xs:simpleType>
  </xs:attribute>
</xs:schema>
"#;

fn stand_ins() -> Arc<Controls> {
    Controls::generated(STAND_IN_CP, STAND_IN_ADL, STAND_IN_XML)
}

fn project(quiz: bool) -> Project {
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    project.settings.frame_rate = FrameRate::new(10, 1);
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Color([32, 96, 160, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    if quiz {
        project.training.pass_percent = 50;
        project.training.questions = [(1, 0.5), (2, 1.0)]
            .map(|(id, at)| Question {
                id,
                time: Time::from_seconds(at),
                prompt: format!("Question {id} <&>"),
                choices: vec!["Wrong".into(), "Right".into()],
                correct: 1,
                correct_feedback: "Correct".into(),
                incorrect_feedback: "Incorrect".into(),
                kind: QuestionKind::SingleChoice,
                correct_choices: Vec::new(),
                weight: 1,
            })
            .to_vec();
    }
    project
}

/// Renders an actual SCORM package. `controls` replaces the installed slot.
fn export(
    project: &Project,
    destination: PathBuf,
    controls: Option<Option<Arc<Controls>>>,
) -> PathBuf {
    let mut options = ExportOptions {
        hardware: false,
        exact_size: Some([64, 48]),
        ..Default::default()
    };
    options.customize();
    options.custom.audio = None;
    let mut job = build_scorm12_job(
        project,
        &options,
        destination.clone(),
        "Schema check <lesson> & Ω",
        Language::English,
    )
    .unwrap();
    if let Some(controls) = controls {
        job.scorm_controls = controls;
    }
    export_new_file(project, &job, &AtomicBool::new(false), |_| {}).unwrap();
    destination
}

fn members(archive: &Path) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(fs::File::open(archive).unwrap()).unwrap();
    (0..zip.len())
        .map(|index| {
            let mut entry = zip.by_index(index).unwrap();
            let name = entry.name().unwrap().to_string();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            (name, bytes)
        })
        .collect()
}

/// Checks the packaged control inventory and the manifest's schema declaration.
fn assert_packaged(archive: &Path, controls: &Controls, quiz: bool) {
    let members = members(archive);
    let names: Vec<&str> = members.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names.len(), 12);
    assert_eq!(names[0], "imsmanifest.xml");
    assert_eq!(&names[1..4], &scorm_controls::NAMES);
    for ((_, actual), (_, expected)) in members[1..4].iter().zip(controls.entries()) {
        assert_eq!(actual.as_slice(), expected);
    }
    assert_eq!(names[4], "index.html");
    assert_eq!(names[11], "video.mp4");
    let manifest = std::str::from_utf8(&members[0].1).unwrap();
    assert!(manifest.contains(&format!(
        "xsi:schemaLocation=\"{} {} {} {}\"",
        scorm_controls::CP_NAMESPACE,
        scorm_controls::CP_NAME,
        scorm_controls::ADL_NAMESPACE,
        scorm_controls::ADL_NAME
    )));
    for name in scorm_controls::NAMES {
        assert!(!manifest.contains(&format!("<file href=\"{name}\"")));
    }
    let html = std::str::from_utf8(&members[4].1).unwrap();
    // SCORM always carries the training state; only the quiz adds questions.
    assert!(html.contains("id=\"training-data\""));
    assert_eq!(html.contains("Question 1"), quiz);
    assert_eq!(html.contains("Question 2"), quiz);
    assert!(members[11].1.len() > 100, "rendered MP4 payload");
}

/// Runs the offline validator; returns success and its combined output.
fn validate(archive: &Path, digests: &[String; 3]) -> (bool, String) {
    let tool = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/scorm_acceptance/validate-controls.ps1")
        .canonicalize()
        .unwrap();
    let before = Sha256::digest(fs::read(archive).unwrap());
    let output = Command::new("powershell.exe")
        .args(["-NoLogo", "-NoProfile", "-NonInteractive"])
        .args(["-ExecutionPolicy", "Bypass", "-File"])
        .arg(&tool)
        .arg("-ArchivePath")
        .arg(archive)
        .args(["-CpSha256", &digests[0]])
        .args(["-AdlSha256", &digests[1]])
        .args(["-XmlSha256", &digests[2]])
        .output()
        .expect("Windows PowerShell runs the offline validator");
    assert_eq!(
        Sha256::digest(fs::read(archive).unwrap()),
        before,
        "the validator leaves the package unchanged"
    );
    let log = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    (output.status.success(), log)
}

fn assert_passes(archive: &Path, digests: &[String; 3]) {
    let (success, log) = validate(archive, digests);
    assert!(
        success && log.contains("PASS: manifest validates"),
        "{}: {log}",
        archive.display()
    );
}

fn assert_refused(archive: &Path, digests: &[String; 3], reason: &str) {
    let (success, log) = validate(archive, digests);
    assert!(!success && log.contains(reason), "{reason}: {log}");
}

/// Copies a package with one manifest substitution, keeping the stored ZIP32 shape.
fn with_manifest_change(source: &Path, target: &Path, from: &str, to: &str) {
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .large_file(false);
    let mut writer = ZipWriter::new(fs::File::create_new(target).unwrap());
    for (name, mut bytes) in members(source) {
        if name == "imsmanifest.xml" {
            let text = String::from_utf8(bytes).unwrap();
            assert_eq!(text.matches(from).count(), 1);
            bytes = text.replace(from, to).into_bytes();
        }
        writer.start_file(name, options).unwrap();
        writer.write_all(&bytes).unwrap();
    }
    writer.finish().unwrap();
}

#[test]
fn generated_controls_validate_fresh_quiz_and_no_quiz_exports() {
    let directory = tempfile::tempdir().unwrap();
    let controls = stand_ins();
    let digests = controls.sha256();
    for quiz in [true, false] {
        let archive = export(
            &project(quiz),
            directory.path().join(format!("quiz-{quiz}.zip")),
            Some(Some(controls.clone())),
        );
        assert_packaged(&archive, &controls, quiz);
        assert_passes(&archive, &digests);
    }
    let quiz = directory.path().join("quiz-true.zip");

    // The validator checks the exact supplied control bytes.
    let mut wrong = digests.clone();
    wrong[0] = format!("{:x}", Sha256::digest(b"another control set"));
    assert_refused(&quiz, &wrong, "Unapproved control-file bytes");

    // The manifest itself is validated, not only the control closure.
    let invalid = directory.path().join("invalid-scormtype.zip");
    with_manifest_change(
        &quiz,
        &invalid,
        "adlcp:scormtype=\"sco\"",
        "adlcp:scormtype=\"lesson\"",
    );
    assert_refused(&invalid, &digests, "Manifest schema validation failed");

    // The empty Preview slot packages no controls, which the check refuses.
    let preview = export(
        &project(false),
        directory.path().join("preview.zip"),
        Some(None),
    );
    let names: Vec<String> = members(&preview)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names.len(), 9);
    assert!(
        scorm_controls::NAMES
            .iter()
            .all(|name| !names.iter().any(|n| n == name))
    );
    assert!(
        !String::from_utf8(members(&preview)[0].1.clone())
            .unwrap()
            .contains("schemaLocation")
    );
    assert_refused(&preview, &digests, "Expected one root package member");
    directory.close().unwrap();
}

#[test]
fn installed_controls_validate_fresh_quiz_and_no_quiz_exports() {
    let Some(approved) = scorm_controls::INSTALLED else {
        // Preview: the default job carries no controls until approved files exist.
        let job = build_scorm12_job(
            &project(false),
            &fixture::options(),
            PathBuf::from("unused.zip"),
            "Preview",
            Language::English,
        )
        .unwrap();
        assert!(job.scorm_controls.is_none());
        return;
    };
    approved.check().unwrap();
    let controls = scorm_controls::installed().unwrap();
    let digests = approved.sha256.map(str::to_owned);
    let directory = tempfile::tempdir().unwrap();
    for quiz in [true, false] {
        let archive = export(
            &project(quiz),
            directory.path().join(format!("installed-{quiz}.zip")),
            None,
        );
        assert_packaged(&archive, &controls, quiz);
        assert_passes(&archive, &digests);
    }
    directory.close().unwrap();
}
