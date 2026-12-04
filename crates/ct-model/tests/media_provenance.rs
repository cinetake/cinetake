//! What a media item says about where its content comes from: in the project file,
//! across versions of the file, through copy and paste, and when the item is pointed
//! at another file.

use ct_model::media_replacement::CursorPolicy;
use ct_model::project::PROJECT_VERSION;
use ct_model::provenance::{AssertedBy, Asserter, Provenance, ProvenanceStatus, Segment, Stream};
use ct_model::{
    AudioStreamInfo, Clip, ClipSource, MediaId, MediaInfo, MediaItem, Project, ProjectError, Time,
    VideoStreamInfo,
};

fn t(seconds: f64) -> Time {
    Time::from_seconds(seconds)
}

fn info() -> MediaInfo {
    MediaInfo {
        duration: t(12.0),
        container: "matroska".into(),
        file_size: 100,
        is_still_image: false,
        video: vec![VideoStreamInfo {
            index: 0,
            width: 640,
            height: 360,
            frame_rate: None,
            codec: "ffv1".into(),
            pixel_format: "yuv420p".into(),
            rotation: 0,
            bit_rate: None,
            title: None,
        }],
        audio: vec![AudioStreamInfo {
            index: 1,
            sample_rate: 48000,
            channels: 2,
            codec: "pcm_f32le".into(),
            bit_rate: None,
            title: None,
        }],
    }
}

fn synthetic() -> Provenance {
    Provenance {
        status: ProvenanceStatus::Synthetic,
        reasons: vec!["ai-image".into(), "ai-reason-of-a-later-version".into()],
        asserted_by: Some(AssertedBy {
            kind: Asserter::Generator,
            name: "Example 2.1".into(),
        }),
        segments: Some(vec![Segment {
            stream: Stream::Video,
            start: t(1.0),
            duration: t(2.0),
            reasons: vec!["ai-image".into()],
        }]),
        segments_complete: Some(true),
    }
}

/// A project with one clip of one medium that carries `statement`.
fn project(statement: Option<Provenance>) -> Project {
    let mut p = Project::default();
    p.media.push(MediaItem {
        id: MediaId(1),
        path: "clip.ctcopy".into(),
        name: "Clip".into(),
        info: info(),
        cursor: None,
        provenance: statement,
    });
    let clip = Clip::new(
        Time::ZERO,
        t(4.0),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(0),
            audio_stream: Some(1),
        },
        Time::ZERO,
        Some(t(12.0)),
    );
    p.timeline.insert_clip(0, clip).unwrap();
    p
}

fn version_of(json: &str) -> u64 {
    let value: serde_json::Value = serde_json::from_str(json).unwrap();
    value["version"].as_u64().unwrap()
}

#[test]
fn a_project_with_provenance_is_saved_as_format_50_and_reads_back_unchanged() {
    let stated = project(Some(synthetic()));
    assert!(stated.uses_media_provenance());
    assert_eq!(stated.required_version(), 50);
    // Later formats (51: content motion blur, 52: background removal) can still hold it.
    const { assert!(PROJECT_VERSION >= 50) };
    let json = stated.to_json(None).unwrap();
    assert_eq!(version_of(&json), 50);
    // The statement is written with the member names of the package, as it came.
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        value["media"][0]["provenance"],
        serde_json::json!({
            "status": "synthetic",
            "reasons": ["ai-image", "ai-reason-of-a-later-version"],
            "assertedBy": {"kind": "generator", "name": "Example 2.1"},
            "segments": [{
                "stream": "video",
                "start": t(1.0).ticks(),
                "duration": t(2.0).ticks(),
                "reasons": ["ai-image"]
            }],
            "segmentsComplete": true
        })
    );
    let reopened = Project::from_json(&json, None).unwrap();
    assert_eq!(reopened.media[0].provenance, Some(synthetic()));
    assert_eq!(reopened.media, stated.media);
    assert_eq!(reopened.to_json(None).unwrap(), json);

    // A statement that says "unknown" is a statement too, and is kept as one.
    let unknown = Provenance {
        status: ProvenanceStatus::Unknown,
        reasons: Vec::new(),
        asserted_by: None,
        segments: None,
        segments_complete: None,
    };
    let said = project(Some(unknown.clone()));
    let json = said.to_json(None).unwrap();
    assert_eq!(version_of(&json), 50);
    let reopened = Project::from_json(&json, None).unwrap();
    assert_eq!(reopened.media[0].provenance, Some(unknown));
}

#[test]
fn a_project_without_provenance_keeps_the_version_it_had() {
    let plain = project(None);
    assert!(!plain.uses_media_provenance());
    let version = plain.required_version();
    assert!(version < 50, "format {version}");
    let json = plain.to_json(None).unwrap();
    assert_eq!(u64::from(version), version_of(&json));
    assert!(!json.contains("provenance"));
    // Opened and saved again by this editor, the file is the same file.
    let reopened = Project::from_json(&json, None).unwrap();
    assert_eq!(reopened.media[0].provenance, None);
    assert_eq!(reopened.to_json(None).unwrap(), json);
    // The same project is one format higher only for the statement.
    let stated = project(Some(synthetic()));
    assert_eq!(version_of(&stated.to_json(None).unwrap()), 50);
}

#[test]
fn an_older_format_cannot_hold_provenance_and_a_newer_file_is_refused() {
    let json = project(Some(synthetic())).to_json(None).unwrap();
    // What an editor of format 49 would have to make of the file: it refuses the
    // version, so it cannot open the project and save it without the statement.
    assert!(version_of(&json) > 49);
    // A file that claims an older format and carries a statement is not valid.
    let older = json.replacen("\"version\": 50", "\"version\": 49", 1);
    assert_ne!(older, json);
    let refused = Project::from_json(&older, None).unwrap_err();
    assert!(
        matches!(&refused, ProjectError::Invalid(why) if why.contains("format 50")),
        "{refused}"
    );
    let future = PROJECT_VERSION + 1;
    let newer = json.replacen("\"version\": 50", &format!("\"version\": {future}"), 1);
    assert!(matches!(
        Project::from_json(&newer, None),
        Err(ProjectError::TooNew(version)) if version == future
    ));
    // A segment without a length is no statement a project file may hold.
    let empty = json.replacen(
        &format!("\"duration\": {}", t(2.0).ticks()),
        "\"duration\": 0",
        1,
    );
    assert_ne!(empty, json);
    assert!(matches!(
        Project::from_json(&empty, None),
        Err(ProjectError::Invalid(_))
    ));
}

#[test]
fn copied_clips_take_the_statement_of_their_medium_along() {
    let source = project(Some(synthetic()));
    let mut copied = source.timeline.copy_range(Time::ZERO, t(4.0));
    copied.retain_media(&source).unwrap();

    // Into a project that does not have the medium.
    let mut empty = Project::default();
    copied.clone().paste_into(&mut empty, t(1.0), 0).unwrap();
    assert_eq!(empty.media.len(), 1);
    assert_eq!(empty.media[0].provenance, Some(synthetic()));

    // Into a project where the same file was added by hand, which says nothing:
    // the pasted clips keep their own statement on a medium of their own, and the
    // item that says nothing is left as it is.
    let mut plain = project(None);
    let created = copied.clone().paste_into(&mut plain, t(6.0), 0).unwrap();
    assert_eq!(plain.media.len(), 2);
    assert_eq!(plain.media[0].provenance, None);
    let pasted = plain.timeline.clip(created[0]).unwrap();
    let medium = plain.media(pasted.source.media_id().unwrap()).unwrap();
    assert_eq!(medium.provenance, Some(synthetic()));
    assert_ne!(medium.id, MediaId(1));

    // Back into its own project: the one medium is used again.
    let mut same = source.clone();
    copied.paste_into(&mut same, t(6.0), 0).unwrap();
    assert_eq!(same.media.len(), 1);
    assert_eq!(same.media[0].provenance, Some(synthetic()));
}

#[test]
fn an_item_pointed_at_another_file_keeps_its_statement() {
    let mut p = project(Some(synthetic()));
    let mut other = info();
    other.codec_changed();
    p.replace_media(MediaId(1), "other.mp4".into(), other, CursorPolicy::Keep)
        .unwrap();
    assert_eq!(p.media[0].path, std::path::PathBuf::from("other.mp4"));
    assert_eq!(p.media[0].provenance, Some(synthetic()));
    // And an item that said nothing says nothing afterwards.
    let mut plain = project(None);
    plain
        .replace_media(MediaId(1), "other.mp4".into(), info(), CursorPolicy::Keep)
        .unwrap();
    assert_eq!(plain.media[0].provenance, None);
}

trait Changed {
    fn codec_changed(&mut self);
}
impl Changed for MediaInfo {
    /// Another file of the same kind and layout.
    fn codec_changed(&mut self) {
        self.container = "mov,mp4,m4a,3gp,3g2,mj2".into();
        self.video[0].codec = "h264".into();
        self.audio[0].codec = "aac".into();
        self.file_size = 7;
    }
}

#[test]
fn invalid_disclosure_cannot_be_saved_or_reopened() {
    let mut p = project(Some(synthetic()));
    let json = p.to_json(None).unwrap();
    p.media[0].provenance.as_mut().unwrap().reasons.clear();
    assert!(p.to_json(None).is_err());
    let mut stored: serde_json::Value = serde_json::from_str(&json).unwrap();
    stored["media"][0]["provenance"]["reasons"] = serde_json::json!([]);
    assert!(Project::from_json(&stored.to_string(), None).is_err());
}
