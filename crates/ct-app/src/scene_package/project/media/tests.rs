use super::super::{Format, Manifest, fixtures, validate};
use super::{AudioStream, Bounds, Container, Measured, VideoStream, bounds, judge};
use std::collections::BTreeMap;

const FLICKS: i64 = 705_600_000;
const FRAME: i64 = FLICKS / 30;

fn example() -> Manifest {
    validate(&fixtures::bytes(
        "examples/manifests/valid/project-cut.json",
    ))
    .unwrap()
}

/// What a faithful measurement of the example's media says: exactly the manifest.
fn faithful(manifest: &Manifest) -> BTreeMap<String, Measured> {
    manifest
        .media
        .iter()
        .map(|medium| {
            let duration = medium.duration.ticks();
            let mut measured = Measured {
                container: Container::IsoMedia,
                external_reference: false,
                failure: None,
                over_length: false,
                streams: 1,
                video: Vec::new(),
                audio: Vec::new(),
            };
            match &medium.format {
                Format::Video {
                    width,
                    height,
                    frame_rate,
                    ..
                } => {
                    let frame = FLICKS * i64::from(frame_rate.den) / i64::from(frame_rate.num);
                    measured.video.push(VideoStream {
                        codec: "h264".into(),
                        width: *width,
                        height: *height,
                        frames: (duration / frame) as u64,
                        start: 0,
                        last_frame: duration - frame,
                        off_grid: 0,
                        primaries: 1,
                        transfer: 1,
                        matrix: 1,
                    });
                }
                Format::Audio(format) => {
                    measured.container = Container::Wav;
                    measured.audio.push(AudioStream {
                        codec: "pcm_s16le".into(),
                        sample_rate: format.sample_rate,
                        channels: u16::from(format.channels),
                        samples: (duration * i64::from(format.sample_rate) / FLICKS) as u64,
                        start: 0,
                    });
                }
            }
            (medium.id.clone(), measured)
        })
        .collect()
}

/// The error codes of one change to the faithful measurement of one medium, and the
/// pointers they are reported at.
fn errors(id: &str, change: impl FnOnce(&mut Measured)) -> Vec<String> {
    let manifest = example();
    let mut measured = faithful(&manifest);
    change(measured.get_mut(id).unwrap());
    let report = judge(&manifest, &measured);
    let index = manifest
        .media
        .iter()
        .position(|medium| medium.id == id)
        .unwrap();
    assert!(
        report
            .issues
            .iter()
            .all(|issue| issue.pointer == format!("/media/{index}"))
    );
    assert_eq!(
        report.valid,
        !report
            .issues
            .iter()
            .any(|issue| issue.severity == super::super::Severity::Error)
    );
    report
        .issues
        .iter()
        .filter(|issue| issue.severity == super::super::Severity::Error)
        .map(|issue| issue.code.clone())
        .collect()
}

#[test]
fn media_verdict_accepts_what_matches_the_manifest() {
    let manifest = example();
    let report = judge(&manifest, &faithful(&manifest));
    assert!(
        report.valid && report.accepted && report.issues.is_empty(),
        "{report:#?}"
    );
}

#[test]
fn media_verdict_names_each_rule_by_its_code() {
    let video = "vid_scene_2";
    let audio = "aud_n1";
    // MED-001: not the kind of file the manifest says.
    assert_eq!(
        errors(video, |m| m.container = Container::Other),
        ["MED-001"]
    );
    assert_eq!(errors(video, |m| m.container = Container::Wav), ["MED-001"]);
    assert_eq!(
        errors(audio, |m| m.container = Container::Other),
        ["MED-001"]
    );
    // MED-002: the picture is not as large as declared.
    assert_eq!(errors(video, |m| m.video[0].width = 320), ["MED-002"]);
    // MED-004: one frame of tolerance for a clip, none for PCM.
    assert_eq!(
        errors(video, |m| m.video[0].last_frame += FRAME),
        [] as [&str; 0]
    );
    assert_eq!(
        errors(video, |m| m.video[0].last_frame -= FRAME),
        [] as [&str; 0]
    );
    assert_eq!(
        errors(video, |m| m.video[0].last_frame += FRAME + 1),
        ["MED-004"]
    );
    assert_eq!(errors(video, |m| m.video[0].start = 2 * FRAME), ["MED-004"]);
    assert_eq!(errors(audio, |m| m.audio[0].samples -= 1), ["MED-004"]);
    assert_eq!(errors(audio, |m| m.audio[0].start = 1), ["MED-004"]);
    // AAC pads its frames: a millisecond, as the reference allows.
    let aac = |samples: i64| {
        move |m: &mut Measured| {
            m.container = Container::IsoMedia;
            m.audio[0].codec = "aac".into();
            m.audio[0].samples = (m.audio[0].samples as i64 + samples) as u64;
        }
    };
    assert_eq!(errors(audio, aac(24)), [] as [&str; 0]);
    assert_eq!(errors(audio, aac(25)), ["MED-004"]);
    // MED-005: rate or channels differ from the declaration.
    assert_eq!(
        errors(audio, |m| {
            m.audio[0].sample_rate = 48000;
            m.audio[0].samples *= 2;
        }),
        ["MED-005"]
    );
    assert_eq!(errors(audio, |m| m.audio[0].channels = 2), ["MED-005"]);
    // MED-006: a codec the format does not allow, also in an allowed container.
    assert_eq!(
        errors(video, |m| m.video[0].codec = "mpeg4".into()),
        ["MED-006"]
    );
    assert_eq!(
        errors(audio, |m| m.audio[0].codec = "pcm_f32le".into()),
        ["MED-006"]
    );
    assert_eq!(
        errors(audio, |m| m.audio[0].codec = "flac".into()),
        ["MED-006"]
    );
    // MED-007: data outside the file; nothing else is said about such a file.
    assert_eq!(
        errors(video, |m| {
            m.external_reference = true;
            m.video.clear();
        }),
        ["MED-007"]
    );
    // MED-008: BT.2020 primaries or matrix, PQ or HLG transfer.
    for change in [
        (|m: &mut Measured| m.video[0].primaries = 9) as fn(&mut Measured),
        |m| m.video[0].transfer = 16,
        |m| m.video[0].transfer = 18,
        |m| m.video[0].matrix = 9,
    ] {
        assert_eq!(errors(video, change), ["MED-008"]);
    }
    // MED-009: the limits of spec 13.2.
    assert_eq!(errors(video, |m| m.streams = 9), ["MED-009"]);
    assert_eq!(
        errors(audio, |m| m.audio[0].channels = 3),
        ["MED-005", "MED-009"]
    );
    assert_eq!(errors(video, |m| m.video[0].frames *= 5), ["MED-009"]);
    // MED-010: one video stream, and the audio streams the manifest declares.
    assert_eq!(
        errors(video, |m| m.video.push(m.video[0].clone())),
        ["MED-010"]
    );
    assert_eq!(errors(video, |m| m.video.clear()), ["MED-010"]);
    assert_eq!(
        errors(video, |m| m.audio.push(AudioStream {
            codec: "aac".into(),
            sample_rate: 48000,
            channels: 2,
            samples: 1,
            start: 0
        })),
        ["MED-010"]
    );
    assert_eq!(
        errors(audio, |m| m.audio.push(m.audio[0].clone())),
        ["MED-010"]
    );
    // MED-012: not readable to its end, or without a single picture.
    assert_eq!(
        errors(video, |m| m.failure = Some("truncated".into())),
        ["MED-012"]
    );
    assert_eq!(
        errors(video, |m| {
            m.video[0].frames = 0;
            m.video[0].last_frame = 0;
        }),
        ["MED-012"]
    );
}

#[test]
fn media_verdict_reports_without_refusing() {
    let manifest = example();
    let mut measured = faithful(&manifest);
    // A third fewer frames over the same time: MED-013 is a warning.
    let picture = &mut measured.get_mut("vid_scene_1").unwrap().video[0];
    picture.frames = picture.frames * 2 / 3;
    // No colour description at all: BT.709 is assumed, and said.
    let picture = &mut measured.get_mut("vid_scene_3").unwrap().video[0];
    (picture.primaries, picture.transfer, picture.matrix) = (2, 2, 2);
    let report = judge(&manifest, &measured);
    assert!(report.valid && report.accepted);
    let said: Vec<_> = report
        .issues
        .iter()
        .map(|issue| (issue.code.as_str(), issue.pointer.as_str(), &issue.severity))
        .collect();
    use super::super::Severity::{Info, Warning};
    assert_eq!(
        said,
        [
            ("MED-013", "/media/0", &Warning),
            ("MED-008", "/media/2", &Info)
        ]
    );
}

#[test]
fn media_verdict_fails_a_medium_that_was_not_measured() {
    let manifest = example();
    let mut measured = faithful(&manifest);
    measured.remove("aud_music");
    let report = judge(&manifest, &measured);
    assert!(!report.valid);
    assert_eq!(report.issues.len(), 1);
    assert_eq!(
        (
            report.issues[0].code.as_str(),
            report.issues[0].pointer.as_str()
        ),
        ("MED-012", "/media/5")
    );
}

#[test]
fn media_verdict_fails_a_medium_longer_than_its_bounds() {
    // The confined process stopped reading: more than the declaration allows.
    assert_eq!(errors("vid_scene_2", |m| m.over_length = true), ["MED-004"]);
    assert_eq!(errors("aud_n1", |m| m.over_length = true), ["MED-004"]);
    // The bounds it was given: the declared length, the tolerance of MED-004 (a
    // frame for a clip, an MP3 frame for sound) and one more.
    let manifest = example();
    let of = |id: &str| bounds(manifest.media.iter().find(|m| m.id == id).unwrap());
    let picture = |frames| Bounds {
        frames,
        samples: Vec::new(),
    };
    let sound = |samples| Bounds {
        frames: 0,
        samples: vec![samples],
    };
    assert_eq!(of("vid_scene_1"), picture(60 + 2));
    assert_eq!(of("vid_scene_2"), picture(75 + 2));
    assert_eq!(of("aud_n1"), sound(48_000 + 1152 + 2));
    assert_eq!(of("aud_music"), sound(48_000 + 1152 + 2));
    assert_eq!(of("aud_fx"), sound(8_000 + 1152 + 2));
}

#[test]
fn media_verdict_refuses_frames_off_the_declared_grid() {
    let manifest = example();
    let judged = |off: i64| {
        let mut measured = faithful(&manifest);
        measured.get_mut("vid_scene_2").unwrap().video[0].off_grid = off;
        judge(&manifest, &measured)
    };
    // Half a frame from its place, a frame is still shown at its own time.
    let report = judged(FRAME / 2);
    assert!(
        report.valid && report.accepted && report.issues.is_empty(),
        "{report:#?}"
    );
    // One flick more: the package is valid, and the profile cannot show it.
    let report = judged(FRAME / 2 + 1);
    assert!(report.valid && !report.accepted);
    let [issue] = report.issues.as_slice() else {
        panic!("{report:#?}");
    };
    use super::super::Severity::Refusal;
    assert_eq!(
        (issue.code.as_str(), issue.pointer.as_str(), &issue.severity),
        ("PRF-002", "/media/1", &Refusal)
    );
    assert!(
        issue.message.starts_with("project-cut-1: "),
        "{}",
        issue.message
    );
}
