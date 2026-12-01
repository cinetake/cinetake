//! Model admission/copy-on-success only; the service owns native grant/Ready proof.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{AudioStreamInfo, ClipSource, MediaInfo, Timeline, VideoStreamInfo};
use egui::Context;

fn item() -> MediaItem {
    MediaItem {
        id: MediaId(7),
        path: "declared-placement-only.media".into(),
        name: "Ordinary named media".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_millis(700000),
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
                title: Some("Ordinary title".into()),
            }],
            audio: vec![AudioStreamInfo {
                index: 3,
                sample_rate: 48000,
                channels: 2,
                codec: "declared".into(),
                bit_rate: None,
                title: None,
            }],
            file_size: 9,
            is_still_image: false,
        },
        provenance: None,
    }
}
#[test]
fn prepared_media_model_placement_is_exact_atomic_and_refuses_implicit_repacking_or_bad_metadata() {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let source = item();
    let mut project = Project::default();
    project.media.push(source.clone());
    project.timeline = Timeline::with_tracks(2);
    let track = project.timeline.tracks[1].id;
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([10, 30, 50, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.captions.add(
        Time::from_millis(100),
        Time::from_millis(500),
        "Retained manual caption".into(),
    );
    app.doc = Document::new(project, None);
    let at = Time::from_millis(1000) + Time(7);
    assert!(
        PreparedPlacement::prepare(&app, &source, track, at).is_err(),
        "saved metadata without Ready cache is insufficient"
    );
    let incoming = EditorApp::clip_for_media(&source, at);
    let prepared = PreparedPlacement {
        stamp: Stamp::capture(&app),
        media: source.clone(),
        generation: 0,
        track,
        incoming,
        audio_override: None,
    };
    assert!(
        !prepared.current(&app),
        "this pure model fixture has no Ready cache authority"
    );
    let original = app.root_project().clone();
    let id = app
        .doc
        .editor
        .apply_edit("Pure model placement", |project| prepared.insert(project))
        .unwrap();
    let actual = app.root_project();
    let placed = actual.timeline.clip(id).unwrap();
    assert_eq!(
        (
            placed.start,
            placed.duration,
            placed.source_in,
            placed.source_len
        ),
        (
            at,
            Time::from_millis(700000),
            Time::ZERO,
            Some(Time::from_millis(700000))
        )
    );
    assert_eq!(
        placed.source,
        ClipSource::Media {
            media: source.id,
            video_stream: Some(9),
            audio_stream: Some(3)
        }
    );
    assert!(placed.speed.is_normal());
    assert_eq!(actual.media, original.media);
    assert_eq!(actual.timeline.captions, original.timeline.captions);
    assert_eq!(actual.timeline.tracks[0], original.timeline.tracks[0]);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert!(app.doc.editor.redo());
    for reason in 0..7 {
        let mut project = original.clone();
        match reason {
            0 => project.timeline.tracks[1].locked = true,
            1 => project.timeline.tracks[1].magnetic = true,
            2 => {
                project
                    .timeline
                    .insert_clip(
                        1,
                        Clip::new(
                            at,
                            Time::from_millis(1000),
                            ClipSource::Color([1, 2, 3, 255]),
                            Time::ZERO,
                            None,
                        ),
                    )
                    .unwrap();
            }
            3 => {
                let mut bad = Clip::new(
                    Time::MAX,
                    Time::from_millis(1),
                    ClipSource::Color([1, 2, 3, 255]),
                    Time::ZERO,
                    None,
                );
                bad.id = ClipId(777);
                project.timeline.tracks[1].clips.push(bad);
            }
            4 => project.timeline.tracks[0].id = track,
            5 => {
                let mut a = Clip::new(
                    Time::from_millis(3000),
                    Time::from_millis(1),
                    ClipSource::Color([1, 2, 3, 255]),
                    Time::ZERO,
                    None,
                );
                a.id = ClipId(777);
                let mut b = a.clone();
                b.id = ClipId(778);
                b.start = Time::from_millis(2000);
                project.timeline.tracks[1].clips = vec![a, b];
            }
            _ => project.media[0].info.file_size += 1,
        }
        let before = project.clone();
        assert!(prepared.insert(&mut project).is_err(), "reason{reason}");
        assert_eq!(project, before, "no partial ID/content publication");
    }
    assert!(destination(&original, track, Time(-1), Time::from_millis(1)).is_err());
    assert!(destination(&original, track, Time::MAX, Time::from_millis(1)).is_err());
    for reason in 0..7 {
        let mut bad = source.clone();
        match reason {
            0 => bad.info.duration = Time::ZERO,
            1 => bad.info.video[0].width = 0,
            2 => bad.info.audio[0].index = bad.info.video[0].index,
            3 => bad.info.audio[0].channels = 6,
            4 => bad.info.video[0].title = Some(ct_model::media::stream_title::SCREEN.into()),
            5 => bad.cursor = Some("declared-cursor-log".into()),
            _ => bad.info.duration = Time(1),
        }
        assert!(ordinary(&bad).is_err(), "metadata reason{reason}");
    }
    let mut still = source;
    still.info.is_still_image = true;
    still.info.audio.clear();
    still.info.duration = Time::MAX;
    assert_eq!(ordinary(&still).unwrap(), Time::from_millis(5000));
    let picture = EditorApp::clip_for_media(&still, at);
    assert_eq!(picture.duration, Time::from_millis(5000));
    assert_eq!(picture.source_len, None);
}

#[path = "tests/audio_choice.rs"]
mod audio_choice;
