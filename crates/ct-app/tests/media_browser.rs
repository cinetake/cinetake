use ct_app::media_browser::{Filter, Sort, State, remove_unused_from};
use ct_app::scoped_editor::ScopedEditor;
use ct_model::{Clip, ClipSource, MediaId, MediaInfo, MediaItem, MediaKind, Project, Time};
use std::path::Path;

#[test]
fn filters_combine_unicode_search_kind_and_usage_without_hiding_failed_imports_by_default() {
    let mut state = State::default();
    assert!(state.matches("Bad file", Path::new("broken.bin"), None, None));
    state.query = "ДЕМО".into();
    assert!(state.matches(
        "Моё демо",
        Path::new("screen.mkv"),
        Some(MediaKind::Video),
        Some(true)
    ));
    assert!(!state.matches(
        "Music",
        Path::new("music.flac"),
        Some(MediaKind::Audio),
        Some(false)
    ));
    state.query.clear();
    state.filter = Filter::Unused;
    assert!(!state.matches("Bad file", Path::new("broken.bin"), None, None));
    assert!(state.matches(
        "Music",
        Path::new("music.flac"),
        Some(MediaKind::Audio),
        Some(false)
    ));
    state.filter = Filter::Images;
    assert!(state.matches(
        "Image",
        Path::new("picture.png"),
        Some(MediaKind::Image),
        Some(true)
    ));
    assert!(!state.matches(
        "Video",
        Path::new("video.mkv"),
        Some(MediaKind::Video),
        Some(false)
    ));
}

#[test]
fn sort_is_stable_and_respects_name_duration_type_and_reverse() {
    let items = [
        (
            "Zulu",
            Some(Time::from_seconds(1.0)),
            Some(MediaKind::Video),
        ),
        (
            "alpha",
            Some(Time::from_seconds(3.0)),
            Some(MediaKind::Audio),
        ),
        (
            "Beta",
            Some(Time::from_seconds(2.0)),
            Some(MediaKind::Image),
        ),
    ];
    let mut state = State::default();
    let order = |state: &State| {
        let mut indices = vec![0, 1, 2];
        indices.sort_by(|a, b| state.compare(items[*a], items[*b]));
        indices
    };
    assert_eq!(order(&state), [0, 1, 2]);
    state.sort = Sort::Name;
    assert_eq!(order(&state), [1, 2, 0]);
    state.sort = Sort::Duration;
    assert_eq!(order(&state), [0, 2, 1]);
    state.reverse = true;
    assert_eq!(order(&state), [1, 2, 0]);
    state.sort = Sort::Kind;
    state.reverse = false;
    assert_eq!(order(&state), [0, 1, 2]);
}

#[test]
fn cleanup_keeps_nested_and_matte_dependencies_and_is_one_undo_without_file_deletion() {
    let mut project = Project::default();
    project.media = (1..=3)
        .map(|id| MediaItem {
            id: MediaId(id),
            name: format!("Media {id}"),
            path: format!("source-{id}.mkv").into(),
            info: MediaInfo {
                duration: Time::from_seconds(2.0),
                container: "matroska".into(),
                video: Vec::new(),
                audio: Vec::new(),
                file_size: 0,
                is_still_image: false,
            },
            cursor: None,
            provenance: None,
        })
        .collect();
    if project.timeline.tracks.is_empty() {
        project.timeline.add_track(0);
    }
    let id = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
    let location = project.timeline.find(id).unwrap();
    project.timeline.tracks[location.track].clips[location.index]
        .effects
        .matte = Some(ct_model::matte::Matte {
        source: ct_model::matte::MatteSource::Media(MediaId(2)),
        mode: Default::default(),
    });
    project.timeline.group_clips(&[id]).unwrap();
    let mut editor = ScopedEditor::new(project.clone());
    let group = editor.project().timeline.all_clip_ids()[0];
    assert!(editor.focus(vec![group]));
    editor
        .apply_root_edit("Remove unused", |p| {
            assert_eq!(remove_unused_from(p), 1);
            Ok::<_, ct_model::EditError>(())
        })
        .unwrap();
    assert_eq!(
        editor
            .root_project()
            .media
            .iter()
            .map(|m| m.id)
            .collect::<Vec<_>>(),
        [MediaId(1), MediaId(2)]
    );
    assert!(editor.undo());
    assert_eq!(editor.root_project(), &project);
    assert!(!editor.can_undo());
}
