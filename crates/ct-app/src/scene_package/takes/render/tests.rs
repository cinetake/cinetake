//! Focused source/policy and generated store checks. Actual native render/audit
//! acceptance belongs to the connected Root worker, not these literal payloads.
use super::*;
use ct_model::{Clip, ClipSource};
use std::fs;

fn project() -> Project {
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_ticks(2_187_360_001),
                ClipSource::Color([11, 22, 33, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
}

#[test]
fn new_take_job_uses_full_exact_extent_and_current_format_without_mutating_authored_state() {
    let project = project();
    let original = project.clone();
    for sample_rate in [44_100, 48_000] {
        let format = Format {
            size: [160, 90],
            frame_rate: FrameRate {
                num: 24_000,
                den: 1001,
            },
            sample_rate,
        };
        let job = full_job(&project, format).unwrap();
        assert_eq!(job.range, (Time::ZERO, Time::from_ticks(2_187_360_001)));
        assert_eq!(job.size, [160, 90]);
        assert_eq!(job.frame_rate, format.frame_rate);
        assert_eq!(job.fit, OutputFit::Contain);
        assert_eq!(job.captions, CaptionExport::BurnIn);
        assert!(!job.chapters);
        assert_eq!(
            job.mux,
            MuxOptions {
                container: Container::Mp4,
                fast_start: true
            }
        );
        assert!(job.path.as_os_str().is_empty());
        assert_eq!(
            job.kind,
            ExportKind::Video {
                encoder: "libx264".into(),
                rate: RateControl::Quality(18),
                preset: Some("veryfast".into()),
                keyframe_interval: None,
                audio: Some(AudioSettings {
                    encoder: "aac".into(),
                    sample_rate,
                    channels: 2,
                    bitrate: Some(192_000)
                }),
                passes: PassMode::Single,
                software_fallback: None,
            }
        );
    }
    assert_eq!(project, original);
    let format = Format {
        size: [160, 90],
        frame_rate: FrameRate::FPS_30,
        sample_rate: 48_000,
    };
    assert!(full_job(&Project::default(), format).is_err());
    assert!(
        full_job(
            &project,
            Format {
                size: [161, 90],
                ..format
            }
        )
        .is_err()
    );
    assert!(
        full_job(
            &project,
            Format {
                sample_rate: 96_000,
                ..format
            }
        )
        .is_err()
    );
    assert!(
        full_job(
            &project,
            Format {
                frame_rate: FrameRate { num: 30, den: 0 },
                ..format
            }
        )
        .is_err()
    );
}

#[test]
fn known_missing_changed_or_mismatched_store_entry_is_never_replaced() {
    let parent = tempfile::tempdir().unwrap();
    let path = parent.path().join("store");
    fs::create_dir(&path).unwrap();
    let store = Store::initialize(&path).unwrap();
    let source = parent.path().join("literal-not-a-native-fixture.mp4");
    let bytes = b"owned retained source bytes";
    fs::write(&source, bytes).unwrap();
    use sha2::{Digest, Sha256};
    let expected = Known {
        render_key: [5; 32],
        sha256: Sha256::digest(bytes).into(),
        bytes: bytes.len() as u64,
        metadata: crate::scene_package::manifest::tests::example().media,
    };
    let cancel = AtomicBool::new(false);
    assert!(lookup_known(&store, &expected, &cancel).is_err());
    assert_eq!(
        fs::read_dir(&path).unwrap().count(),
        1,
        "missing known entry creates no render or receipt"
    );
    let artifact = store
        .publish(
            &expected.render_key,
            &source,
            expected.metadata.clone(),
            &cancel,
        )
        .unwrap();
    let payload = artifact.path().to_path_buf();
    let retained = lookup_known(&store, &expected, &cancel).unwrap();
    assert_eq!(retained.sha256(), expected.sha256);
    assert_eq!(retained.metadata(), &expected.metadata);
    let mut mismatch = expected.clone();
    mismatch.metadata.width += 2;
    assert!(lookup_known(&store, &mismatch, &cancel).is_err());
    mismatch = expected.clone();
    mismatch.sha256[0] ^= 1;
    assert!(lookup_known(&store, &mismatch, &cancel).is_err());
    assert_eq!(fs::read(&payload).unwrap(), bytes);
    drop((retained, artifact));
    fs::write(&payload, b"changed retained bytes").unwrap();
    assert!(lookup_known(&store, &expected, &cancel).is_err());
    assert_eq!(fs::read(&payload).unwrap(), b"changed retained bytes");
    assert_eq!(fs::read(&source).unwrap(), bytes);
    assert_eq!(
        fs::read_dir(&path).unwrap().count(),
        4,
        "known journal, receipt and payload are not recreated"
    );
}
