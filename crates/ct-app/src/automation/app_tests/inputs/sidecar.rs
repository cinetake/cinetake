//! Explicit sidecar authority through the real grant -> pipe -> app route.
use super::*;
use ct_model::{MediaId, MediaInfo, MediaItem, cursor::CursorWriter, media::stream_title};
use std::process::Command as ProcessCommand;

/// Adopted document and resource paths use the ordinary canonical spelling.
fn ordinary(canonical: PathBuf) -> PathBuf {
    crate::automation::input_grants::ordinary_spelling(&canonical)
}

fn recording(f: &Fixture) -> (PathBuf, PathBuf, MediaInfo) {
    let video = f.path("screen.mkv");
    let output = ProcessCommand::new(crate::ffmpeg_tools::tool("ffmpeg"))
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=32x32:r=2:d=1",
            "-map",
            "0:v:0",
            "-c:v",
            "ffv1",
            "-metadata:s:v:0",
        ])
        .arg(format!("title={}", stream_title::SCREEN))
        .arg(&video)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "generated screen MKV: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let cursor = video.with_extension(ct_brand::CURSOR_EXT);
    let mut writer = CursorWriter::new(std::fs::File::create(&cursor).unwrap(), 32, 32).unwrap();
    writer.flush().unwrap();
    drop(writer);
    let info = ct_media::probe(&video).unwrap();
    assert!(!info.is_still_image);
    assert_eq!(info.video.len(), 1);
    assert!(info.audio.is_empty());
    assert_eq!(info.video[0].index, 0);
    assert_eq!([info.video[0].width, info.video[0].height], [32, 32]);
    assert_eq!(info.video[0].codec, "ffv1");
    assert_eq!(info.video[0].title.as_deref(), Some(stream_title::SCREEN));
    assert_eq!(
        crate::media_library::cursor_sidecar(&video, &info),
        Some(cursor.clone()),
        "ordinary recorded-video discovery really would adopt this valid sibling"
    );
    (video, cursor, info)
}

#[test]
fn granted_screen_mkv_import_does_not_adopt_detectable_unapproved_cursor() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let (video, cursor, info) = recording(&f);
    let video_bytes = std::fs::read(&video).unwrap();
    let cursor_bytes = std::fs::read(&cursor).unwrap();
    let canonical_video = ordinary(std::fs::canonicalize(&video).unwrap());
    let before = f.app.root_project().clone();
    let old_owner = f.app.doc.editor.owner();
    f.connect();
    crate::automation::choose_media(&mut f.app, vec![video.clone()]);
    let pending = f.app.automation.view().pending_input.unwrap();
    assert_eq!(pending.paths.len(), 1, "only the explicitly selected MKV");
    assert!(pending.paths[0].contains("screen.mkv"));
    assert!(!pending.paths[0].contains(ct_brand::CURSOR_EXT));
    assert_eq!(grants(&mut f, 1).1, None);
    crate::automation::approve_input(&mut f.app);
    let grant = grants(&mut f, 2).1.unwrap();
    let doc = inspect(&mut f, 3).document;
    let started = f.rpc(request(4, Some(doc), Command::MediaImport { grant }));
    let job = match started.result.unwrap() {
        Outcome::Import { job, .. } => job,
        other => panic!("{other:?}"),
    };
    let began = Instant::now();
    while f.app.automation.is_busy() {
        crate::automation::tick(&mut f.app, &f.ctx);
        assert!(began.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(2));
    }
    let doc = inspect(&mut f, 5).document;
    let result = f
        .rpc(request(6, Some(doc.clone()), Command::JobStatus { job }))
        .result
        .unwrap();
    let Outcome::Import { state, items, .. } = result else {
        panic!("unexpected import result")
    };
    assert_eq!(state, "completed");
    assert_eq!(items.len(), 1);
    assert_eq!(f.app.root_project().media.len(), 1);
    let item = &f.app.root_project().media[0];
    assert_eq!(Some(U64(item.id.0)), items[0].media);
    assert_eq!(item.path, canonical_video);
    assert_eq!(item.info, info);
    assert_eq!(item.cursor, None, "no implicit sibling authority");
    assert_eq!(f.app.root_project().timeline, before.timeline);
    assert_eq!(f.app.doc.editor.owner(), old_owner);
    assert!(f.app.doc.editor.can_undo());
    f.rpc(request(7, Some(doc), Command::Undo {}))
        .result
        .unwrap();
    assert_eq!(f.app.root_project(), &before);
    assert!(
        !f.app.doc.editor.can_undo(),
        "one accepted import is one Undo"
    );
    assert!(f.app.doc.editor.can_redo());
    assert_eq!(std::fs::read(&video).unwrap(), video_bytes);
    assert_eq!(std::fs::read(&cursor).unwrap(), cursor_bytes);
    finish_inputs(f);
}

#[test]
fn granted_project_open_inventories_explicit_screen_and_cursor_and_preserves_ids() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let mut f = Fixture::new();
    let (video, cursor, info) = recording(&f);
    let video_bytes = std::fs::read(&video).unwrap();
    let cursor_bytes = std::fs::read(&cursor).unwrap();
    let video = ordinary(std::fs::canonicalize(video).unwrap());
    let cursor = ordinary(std::fs::canonicalize(cursor).unwrap());
    let media = MediaId(73);
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(1);
    project.media.push(MediaItem {
        id: media,
        path: video.clone(),
        name: "Explicit screen and pointer".into(),
        info,
        cursor: Some(cursor.clone()),
        provenance: None,
    });
    let clip = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Media {
                    media,
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(Time::from_millis(1000)),
            ),
        )
        .unwrap();
    let path = f.path("explicit-resources.ctproj");
    project.save(&path).unwrap();
    let project_bytes = std::fs::read(&path).unwrap();
    let canonical_project = ordinary(std::fs::canonicalize(&path).unwrap());
    let expected = Project::from_json(
        std::str::from_utf8(&project_bytes).unwrap(),
        canonical_project.parent(),
    )
    .unwrap();
    assert_eq!(expected.media[0].id, media);
    assert_eq!(expected.timeline.tracks[0].clips[0].id, clip);
    assert_eq!(expected.media[0].path, video);
    assert_eq!(expected.media[0].cursor.as_ref(), Some(&cursor));
    let old_owner = f.app.doc.editor.owner();
    let settings = f.app.settings.clone();
    f.connect();
    crate::automation::choose_project(&mut f.app, path.clone());
    let pending = f.app.automation.view().pending_input.unwrap();
    assert_eq!(
        pending.paths.len(),
        3,
        "project plus its two explicit resources"
    );
    for approved_path in [&canonical_project, &video, &cursor] {
        let display = approved_path.display().to_string();
        assert_eq!(
            pending
                .paths
                .iter()
                .filter(|line| line.contains(&display))
                .count(),
            1
        );
    }
    assert_eq!(grants(&mut f, 1).0, None);
    crate::automation::approve_input(&mut f.app);
    let grant = grants(&mut f, 2).0.unwrap();
    let doc = inspect(&mut f, 3).document;
    assert_eq!(
        f.rpc(request(4, Some(doc), Command::ProjectOpen { grant }))
            .result,
        Ok(Outcome::Opened {
            session_revoked: true
        })
    );
    assert_eq!(f.app.root_project(), &expected);
    assert_ne!(f.app.doc.editor.owner(), old_owner);
    assert!(!f.app.doc.is_dirty());
    assert!(!f.app.doc.editor.can_undo());
    assert_eq!(f.app.settings, settings);
    assert!(!f.app.automation.view().enabled);
    assert_eq!(std::fs::read(&path).unwrap(), project_bytes);
    assert_eq!(std::fs::read(&video).unwrap(), video_bytes);
    assert_eq!(std::fs::read(&cursor).unwrap(), cursor_bytes);
    f.app.doc.save_as(&path).unwrap();
    assert_eq!(Document::open(&path).unwrap().root_project(), &expected);
    finish_inputs(f);
}
