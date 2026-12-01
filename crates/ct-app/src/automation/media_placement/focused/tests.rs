//! Pure focused-model admission and merge; no granted import or Ready is claimed.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{AudioStreamInfo, Group, MediaInfo, VideoStreamInfo};
use egui::Context;

fn source() -> MediaItem {
    MediaItem {
        id: ct_model::MediaId(7),
        path: "declared-focused-placement-only.media".into(),
        name: "Ordinary source".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_millis(1000),
            container: "declared".into(),
            video: vec![VideoStreamInfo {
                index: 9,
                width: 32,
                height: 24,
                frame_rate: None,
                codec: "declared".into(),
                pixel_format: "rgba".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
            audio: vec![
                AudioStreamInfo {
                    index: 3,
                    sample_rate: 48000,
                    channels: 6,
                    codec: "declared".into(),
                    bit_rate: None,
                    title: None,
                },
                AudioStreamInfo {
                    index: 17,
                    sample_rate: 16000,
                    channels: 1,
                    codec: "declared".into(),
                    bit_rate: None,
                    title: None,
                },
            ],
            file_size: 9,
            is_still_image: false,
        },
        provenance: None,
    }
}
fn trusted_model_candidate(
    app: &EditorApp,
    item: &MediaItem,
    track: TrackId,
    at: Time,
) -> PreparedFocusedPlacement {
    let mut incoming = EditorApp::clip_for_media(item, at);
    let ClipSource::Media { audio_stream, .. } = &mut incoming.source else {
        panic!("ordinary media")
    };
    *audio_stream = Some(17);
    PreparedFocusedPlacement {
        placement: PreparedPlacement {
            stamp: Stamp::capture(app),
            media: item.clone(),
            generation: 0,
            track,
            incoming,
            audio_override: Some(17),
        },
        path: app.doc.editor.path().to_vec(),
        scope_end: scope_end(&app.project().timeline).unwrap(),
    }
}

#[test]
fn focused_placement_fits_existing_end_preserves_wrappers_and_refuses_stale_or_overflowing_local_state()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let source = source();
    let mut project = Project::default();
    project.media.push(source.clone());
    let picture = |duration| {
        Clip::new(
            Time::ZERO,
            duration,
            ClipSource::Color([13, 31, 53, 255]),
            Time::ZERO,
            None,
        )
    };
    project
        .timeline
        .insert_clip(0, picture(Time::from_millis(20000)))
        .unwrap();
    let mut child = Timeline::with_tracks(2);
    child
        .insert_clip(0, picture(Time::from_millis(10000)))
        .unwrap();
    let target = child.tracks[1].id;
    let cue = child.captions.add(
        Time::from_millis(100),
        Time::from_millis(800),
        "Retained manual caption".into(),
    );
    let caption = child.captions.cue_mut(cue).unwrap();
    caption.fade = Some(ct_model::captions::CaptionFade::preset(
        caption.end - caption.start,
    ));
    caption.typewriter = Some(ct_model::captions::CaptionTypewriter::preset(
        caption.end - caption.start,
    ));
    let mut group = Group::new(child);
    group.canvas = Some([64, 48]);
    let group_id = project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::from_millis(3000),
                Time::from_millis(10000),
                ClipSource::Group(Box::new(group)),
                Time::ZERO,
                Some(Time::from_millis(10000)),
            ),
        )
        .unwrap();
    app.doc = Document::new(project, None);
    assert!(app.doc.editor.focus(vec![group_id]));
    let at = Time::from_millis(1000) + Time(7);
    assert!(
        focused_scope::admit(
            &app.root_project().timeline,
            &[group_id],
            end(at, source.info.duration).unwrap()
        )
        .is_ok()
    );
    let failure = PreparedFocusedPlacement::prepare(&app, &source, target, at, Some(17))
        .err()
        .unwrap();
    assert_eq!(failure.code, Code::InvalidEdit);
    assert!(
        failure.message.contains("not ready"),
        "metadata is not Ready/import authority"
    );
    assert!(
        PreparedPlacement::prepare(&app, &source, target, at).is_err(),
        "old factory remains root-only"
    );
    let prepared = trusted_model_candidate(&app, &source, target, at);
    assert!(
        !prepared.current(&app),
        "this pure fixture has no Ready cache proof"
    );
    assert_eq!(
        scope_end(&app.project().timeline).unwrap(),
        Time::from_millis(10000)
    );
    let before = app.root_project().clone();
    let focused_before = app.project().clone();
    let before_revision = app.doc.editor.revision();
    let id = app
        .doc
        .editor
        .apply_edit("Pure focused placement", |project| prepared.insert(project))
        .unwrap();
    let mut expected = before.clone();
    let expected_child = expected.timeline.at_path_mut(&[group_id]).unwrap();
    assert_eq!(
        expected_child
            .insert_clip(1, prepared.placement.incoming.clone())
            .unwrap(),
        id
    );
    assert_eq!(
        app.root_project(),
        &expected,
        "normal merge preserves every ancestor and unrelated wrapper field"
    );
    assert_ne!(app.doc.editor.revision(), before_revision);
    let placed = app.project().timeline.clip(id).unwrap();
    assert_eq!(
        (
            placed.start,
            placed.duration,
            placed.source_in,
            placed.source_len
        ),
        (
            at,
            Time::from_millis(1000),
            Time::ZERO,
            Some(Time::from_millis(1000))
        )
    );
    assert_eq!(
        placed.source,
        ClipSource::Media {
            media: source.id,
            video_stream: Some(9),
            audio_stream: Some(17)
        }
    );
    assert_eq!(
        app.project().timeline.captions,
        focused_before.timeline.captions
    );
    assert_eq!(
        app.project().timeline.tracks[0],
        focused_before.timeline.tracks[0]
    );
    assert_eq!(
        scope_end(&app.project().timeline).unwrap(),
        Time::from_millis(10000)
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);

    for reason in 0..5 {
        let mut local = focused_before.clone();
        match reason {
            0 => local.timeline.tracks[1].locked = true,
            1 => local.timeline.tracks[0].clips[0].start = Time(1),
            2 => {
                local.timeline.tracks[0].clips[0].start = Time(1);
                local.timeline.tracks[0].clips[0].duration = Time::MAX;
            }
            3 => local.media[0].info.audio[1].index = 18,
            _ => local.timeline.tracks[1].magnetic = true,
        }
        let original = local.clone();
        assert!(
            prepared.insert(&mut local).is_err(),
            "local refusal{reason}"
        );
        assert_eq!(
            local, original,
            "no local counter/content publication on refusal{reason}"
        );
    }
    let mut late = trusted_model_candidate(&app, &source, target, Time::from_millis(9500));
    let mut local = focused_before.clone();
    assert!(late.insert(&mut local).is_err());
    assert_eq!(local, focused_before);
    late.placement.incoming.start = Time::MAX;
    assert!(late.insert(&mut local).is_err());
    assert_eq!(local, focused_before);
    let mut still = source.clone();
    still.info.is_still_image = true;
    still.info.audio.clear();
    assert_eq!(
        ordinary_with_audio(&still, None).unwrap(),
        DEFAULT_STILL_DURATION
    );
    assert!(ordinary_with_audio(&still, Some(17)).is_err());
    app.doc.editor.apply_root_untracked(|project| {
        let at = project.timeline.find(group_id).unwrap();
        project.timeline.tracks[at.track].locked = true;
    });
    let locked = app.root_project().clone();
    assert_eq!(
        PreparedFocusedPlacement::prepare(&app, &source, target, at, Some(17))
            .err()
            .unwrap()
            .code,
        Code::Locked
    );
    assert_eq!(
        app.root_project(),
        &locked,
        "ancestor lock refuses before any old mutation helper"
    );
    assert!(app.doc.editor.focus(Vec::new()));
    assert_eq!(
        PreparedFocusedPlacement::prepare(&app, &source, target, at, Some(17))
            .err()
            .unwrap()
            .code,
        Code::InvalidEdit,
        "new factory never silently places at Root"
    );
}
