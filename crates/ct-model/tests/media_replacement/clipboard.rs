use super::*;
use ct_model::matte::{Matte, MatteSource};
use ct_model::{ClipboardContent, EditError, Editor};

fn copy(p: &Project) -> ClipboardContent {
    let mut content = p.timeline.copy_range(Time::ZERO, t(6.0));
    content.retain_media(p).unwrap();
    content
}

fn add_camera(p: &mut Project) {
    let mut camera = p.media[0].info.video[0].clone();
    camera.title = Some("Webcam".into());
    camera.index = 3;
    p.media[0].info.video.push(camera);
}

#[test]
fn a_missing_or_ambiguous_clipboard_source_cannot_bind_to_an_unrelated_entry() {
    let mut p = project();
    let media = p.media.pop().unwrap();
    let mut content = p.timeline.copy_range(Time::ZERO, t(6.0));
    assert_eq!(content.retain_media(&p), Err(EditError::ClipboardMedia));
    p.media = vec![media.clone(), media.clone()];
    assert_eq!(content.retain_media(&p), Err(EditError::ClipboardMedia));
    p.media = vec![MediaItem {
        path: "other.mkv".into(),
        ..media
    }];
    let before = p.clone();
    assert_eq!(
        content.paste_into(&mut p, t(8.0), 0),
        Err(EditError::ClipboardMedia)
    );
    assert_eq!(p, before);
}

#[test]
fn a_restored_clip_cannot_capture_a_previously_unresolved_mask_or_a_pending_id() {
    let content = copy(&project());
    for pending in [false, true] {
        let mut dst = Project::default();
        if pending {
            assert_eq!(dst.new_media_id(), MediaId(1));
        } else {
            let mut color = Clip::new(
                Time::ZERO,
                t(1.0),
                ClipSource::Color([255; 4]),
                Time::ZERO,
                None,
            );
            color.effects.matte = Some(Matte {
                source: MatteSource::Media(MediaId(1)),
                mode: Default::default(),
            });
            dst.timeline.insert_clip(1, color).unwrap();
        }
        let created = content.clone().paste_into(&mut dst, t(3.0), 0).unwrap();
        let target = dst
            .timeline
            .clip(created[0])
            .unwrap()
            .source
            .media_id()
            .unwrap();
        assert_ne!(target, MediaId(1));
        assert!(dst.media(MediaId(1)).is_none());
        let repeated = content.clone().paste_into(&mut dst, t(9.0), 0).unwrap();
        assert_eq!(
            dst.timeline.clip(repeated[0]).unwrap().source.media_id(),
            Some(target)
        );
        assert_eq!(dst.media.len(), 1);
    }
}

fn reordered(p: &Project) -> MediaInfo {
    let mut info = p.media[0].info.clone();
    info.video.swap(0, 1);
    info.video[0].index = 0;
    info.video[1].index = 5;
    info.audio.swap(0, 1);
    info.audio[0].index = 6;
    info.audio[1].index = 2;
    info.duration = t(18.0);
    info
}

#[test]
fn clipboard_remaps_nested_streams_and_lengths_after_an_in_place_replacement() {
    let mut p = project();
    add_camera(&mut p);
    let id = p.timeline.tracks[0].clips[0].id;
    p.timeline.group_clips(&[id]).unwrap();
    let content = copy(&p);
    let path = p.media[0].path.clone();
    p.replace_media(MediaId(1), path, reordered(&p), CursorPolicy::Remove)
        .unwrap();
    let pasted = content.paste_into(&mut p, t(8.0), 0).unwrap();
    let reopened = Project::from_json(&p.to_json(None).unwrap(), None).unwrap();
    let child = &reopened.timeline.at_path(&pasted).unwrap().tracks[0].clips[0];
    assert_eq!(
        child.source,
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(5),
            audio_stream: Some(6),
        }
    );
    assert_eq!(child.source_len, Some(t(18.0)));
    assert_eq!(reopened.media.len(), 1);
    assert!(reopened.media[0].cursor.is_none());
}

#[test]
fn clipboard_refuses_short_sources_and_missing_roles_without_partial_edits_then_retries() {
    let mut p = project();
    // The first source must be restored from the clipboard. A later one fails.
    let mut other = p.media[0].clone();
    other.id = MediaId(9);
    other.path = "additional.mkv".into();
    p.media.insert(0, other);
    let mut second = p.timeline.tracks[0].clips[0].clone();
    second.source = ClipSource::Media {
        media: MediaId(9),
        video_stream: Some(0),
        audio_stream: None,
    };
    p.timeline.insert_clip(1, second).unwrap();
    p.timeline.tracks[0].clips[0].effects.freeze = Some(ct_model::effects::FreezeRegion {
        frame: t(10.0),
        ..Default::default()
    });
    let content = copy(&p);
    assert_eq!(content.captions.len(), 1);
    assert_eq!(content.media.len(), 2);
    p.media.remove(0);
    for track in &mut p.timeline.tracks {
        track.clips.clear();
    }
    p.timeline.captions.cues.clear();
    let path = p.media[0].path.clone();
    let mut editor = Editor::new(p);
    for (replacement, error) in [
        (
            {
                let mut new = info();
                new.duration = t(7.0);
                new
            },
            MediaReplacementError::TooShort,
        ),
        (
            {
                let mut new = info();
                new.duration = t(9.0);
                new
            },
            MediaReplacementError::TooShort,
        ),
        (
            {
                let mut new = info();
                new.audio.truncate(1);
                new
            },
            MediaReplacementError::MissingStream,
        ),
    ] {
        editor
            .apply("Replace", |p| {
                p.replace_media(MediaId(1), path.clone(), replacement, CursorPolicy::Keep)
            })
            .unwrap();
        let before = editor.project().clone();
        let history = (editor.revision(), editor.undo_id(), editor.is_dirty());
        assert_eq!(
            editor.apply("Paste", |p| content.clone().paste_into(p, Time::ZERO, 0)),
            Err(EditError::ReplacedMedia(error))
        );
        assert_eq!(editor.project(), &before);
        assert_eq!(
            (editor.revision(), editor.undo_id(), editor.is_dirty()),
            history
        );
    }
    editor
        .apply("Replace", |p| {
            p.replace_media(MediaId(1), path, info(), CursorPolicy::Keep)
        })
        .unwrap();
    let before = editor.project().clone();
    let pasted = editor
        .apply("Paste", |p| content.paste_into(p, Time::ZERO, 0))
        .unwrap();
    assert_eq!(pasted.len(), 2);
    assert_eq!(editor.project().media.len(), 2);
    assert_eq!(editor.project().timeline.captions.cues.len(), 1);
    assert!(editor.undo());
    assert_eq!(editor.project(), &before);
}

#[test]
fn clipboard_keeps_the_matte_primary_and_reuses_its_binding_on_repeat_paste() {
    let mut p = project();
    add_camera(&mut p);
    let clip = &mut p.timeline.tracks[0].clips[0];
    clip.effects.matte = Some(Matte {
        source: MatteSource::Media(MediaId(1)),
        mode: Default::default(),
    });
    let content = copy(&p);
    p.timeline.tracks[0].clips.clear();
    let path = p.media[0].path.clone();
    p.replace_media(
        MediaId(1),
        path.clone(),
        reordered(&p),
        CursorPolicy::Remove,
    )
    .unwrap();
    let owner = p.media[0].clone();
    let mut binding = None;
    for at in [t(8.0), t(16.0)] {
        let pasted = content.clone().paste_into(&mut p, at, 0).unwrap();
        let clip = p.timeline.clip(pasted[0]).unwrap();
        let id = clip.source.media_id().unwrap();
        assert_ne!(id, owner.id);
        assert_eq!(*binding.get_or_insert(id), id);
        assert_eq!(clip.effects.matte.unwrap().source, MatteSource::Media(id));
        assert_eq!(p.media(id).unwrap().info.video[0].index, 5);
        assert_eq!(p.media[0], owner);
        assert_eq!(p.media.len(), 2);
    }
    // Another in-place reload must also validate clips that use the second binding.
    let mut replacement = owner.info.clone();
    replacement.duration = t(4.0);
    let before = p.clone();
    assert_eq!(
        p.replace_media(owner.id, path.clone(), replacement, CursorPolicy::Keep),
        Err(MediaReplacementError::TooShort)
    );
    assert_eq!(p, before);
    let mut replacement = owner.info.clone();
    replacement.video[1].index = 7;
    p.replace_media(owner.id, path, replacement, CursorPolicy::Keep)
        .unwrap();
    let reopened = Project::from_json(&p.to_json(None).unwrap(), None).unwrap();
    assert_eq!(reopened.media[0].info.video[0].index, 0);
    assert_eq!(
        reopened.media(binding.unwrap()).unwrap().info.video[0].index,
        7
    );
    for clip in &reopened.timeline.tracks[0].clips {
        assert!(matches!(
            clip.source,
            ClipSource::Media {
                video_stream: Some(7),
                ..
            }
        ));
    }
}

#[test]
fn distinct_clip_and_matte_roles_cannot_collapse_onto_one_video_stream() {
    let mut p = project();
    add_camera(&mut p);
    p.media[0].info.video[0].title = None;
    let clip = &mut p.timeline.tracks[0].clips[0];
    clip.source = ClipSource::Media {
        media: MediaId(1),
        video_stream: Some(3),
        audio_stream: None,
    };
    clip.effects.matte = Some(Matte {
        source: MatteSource::Media(MediaId(1)),
        mode: Default::default(),
    });
    let content = copy(&p);
    let before = p.clone();
    let replacement = reordered(&p);
    let path = p.media[0].path.clone();
    assert_eq!(
        p.replace_media(
            MediaId(1),
            path.clone(),
            replacement.clone(),
            CursorPolicy::Keep
        ),
        Err(MediaReplacementError::MissingStream)
    );
    assert_eq!(p, before);
    p.timeline.tracks[0].clips.clear();
    p.replace_media(MediaId(1), path, replacement, CursorPolicy::Keep)
        .unwrap();
    let before = p.clone();
    assert_eq!(
        content.paste_into(&mut p, Time::ZERO, 0),
        Err(EditError::ReplacedMedia(
            MediaReplacementError::MissingStream
        ))
    );
    assert_eq!(p, before);
}

#[test]
fn clipboard_copied_after_relink_recognizes_the_source_when_relink_is_undone() {
    let mut p = project();
    add_camera(&mut p);
    let info = reordered(&p);
    let mut editor = Editor::new(p);
    editor
        .apply("Relink", |p| {
            p.replace_media(
                MediaId(1),
                "relocated.mkv".into(),
                info,
                CursorPolicy::Remove,
            )
        })
        .unwrap();
    let content = copy(editor.project());
    assert!(editor.undo());
    let pasted = editor
        .apply("Paste", |p| content.paste_into(p, t(8.0), 0))
        .unwrap();
    let p = editor.project();
    assert_eq!(p.media.len(), 1);
    assert_eq!(
        p.timeline.clip(pasted[0]).unwrap().source,
        p.timeline.tracks[0].clips[0].source
    );
    assert_eq!(
        p.timeline.clip(pasted[0]).unwrap().source_len,
        Some(t(12.0))
    );
}

#[test]
fn a_second_relink_uses_container_order_when_stream_titles_disappear() {
    let mut p = project();
    add_camera(&mut p);
    p.timeline.tracks[0].clips[0].effects.matte = Some(Matte {
        source: MatteSource::Media(MediaId(1)),
        mode: Default::default(),
    });
    p.replace_media(
        MediaId(1),
        "first.mkv".into(),
        reordered(&p),
        CursorPolicy::Keep,
    )
    .unwrap();
    assert_eq!(p.media[0].info.video[0].index, 5);
    let mut unlabelled = p.media[0].info.clone();
    unlabelled.video.sort_by_key(|s| s.index);
    for (i, stream) in unlabelled.video.iter_mut().enumerate() {
        stream.index = i + 7;
        stream.title = None;
    }
    let mut p = Project::from_json(&p.to_json(None).unwrap(), None).unwrap();
    p.replace_media(
        MediaId(1),
        "second.mkv".into(),
        unlabelled,
        CursorPolicy::Keep,
    )
    .unwrap();
    assert_eq!(p.media[0].info.video[0].index, 8);
    assert!(matches!(
        p.timeline.tracks[0].clips[0].source,
        ClipSource::Media {
            video_stream: Some(8),
            ..
        }
    ));
}

#[test]
fn clipboard_reuses_a_reimport_at_its_new_id_and_accepts_paste_repeatedly() {
    let mut p = project();
    add_camera(&mut p);
    let content = copy(&p);
    p.timeline.tracks[0].clips.clear();
    p.media[0].info = reordered(&p);
    p.media[0].id = MediaId(90);
    for at in [Time::ZERO, t(8.0)] {
        let created = content.clone().paste_into(&mut p, at, 0).unwrap();
        let clip = p.timeline.clip(created[0]).unwrap();
        assert_eq!(
            clip.source,
            ClipSource::Media {
                media: MediaId(90),
                video_stream: Some(5),
                audio_stream: Some(6)
            }
        );
        assert_eq!(clip.source_len, Some(t(18.0)));
        assert_eq!(p.media.len(), 1);
    }
}
