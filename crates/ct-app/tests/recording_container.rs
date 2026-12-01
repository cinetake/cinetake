//! A common recording container keeps each stream's role, geometry and input data.
use ct_app::recording_placement::{RecordingLabels, place};
use ct_engine::composition::visual_source;
use ct_model::media::stream_title;
use ct_model::{
    AudioStreamInfo, Clip, ClipSource, FrameRate, MediaId, MediaInfo, MediaItem, Project, Time,
    VideoStreamInfo,
};

#[path = "recording_container/exports.rs"]
mod exports;

fn project() -> Project {
    let video = |index, title: &str, width, height, rotation| VideoStreamInfo {
        index,
        width,
        height,
        frame_rate: Some(FrameRate::FPS_30),
        codec: "ffv1".into(),
        pixel_format: "rgba".into(),
        rotation,
        bit_rate: None,
        title: Some(title.into()),
    };
    let audio = |index, title: &str| AudioStreamInfo {
        index,
        sample_rate: 48_000,
        channels: 2,
        codec: "pcm_f32le".into(),
        bit_rate: None,
        title: Some(title.into()),
    };
    let mut project = Project::default();
    project.media.push(MediaItem {
        id: MediaId(1),
        path: "common-recording.mkv".into(),
        name: "common-recording.mkv".into(),
        cursor: None,
        info: MediaInfo {
            duration: Time::from_seconds(4.0),
            container: "matroska".into(),
            video: vec![
                video(0, stream_title::SCREEN, 1920, 1080, 0),
                video(7, stream_title::WEBCAM, 640, 480, 90),
            ],
            audio: vec![
                audio(4, stream_title::MICROPHONE),
                audio(9, stream_title::SYSTEM_AUDIO),
            ],
            file_size: 0,
            is_still_image: false,
        },
        provenance: None,
    });
    project
}

fn labels() -> RecordingLabels {
    RecordingLabels {
        screen: "Screen".into(),
        camera: "Camera".into(),
        microphone: "Microphone".into(),
        system_audio: "System audio".into(),
        audio: "Audio".into(),
    }
}

fn picture(stream: usize) -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_seconds(4.0),
        ClipSource::Media {
            media: MediaId(1),
            video_stream: Some(stream),
            audio_stream: None,
        },
        Time::ZERO,
        Some(Time::from_seconds(4.0)),
    )
}

#[test]
fn common_file_places_camera_once_without_an_extra_media_item_or_argument() {
    let mut project = project();
    let placed = place(&mut project, MediaId(1), None, &[], &labels()).unwrap();
    assert_eq!(placed.clips.len(), 4, "two pictures and two sounds");
    let camera = project.timeline.clip(placed.camera.unwrap()).unwrap();
    assert_eq!(camera.source, picture(7).source);
    let screen = project.timeline.clip(placed.screen).unwrap();
    for id in &placed.clips {
        let clip = project.timeline.clip(*id).unwrap();
        assert_eq!(clip.source.media_id(), Some(MediaId(1)));
        assert_eq!(clip.link, screen.link);
        assert_eq!(clip.sync_group, screen.sync_group);
        assert_eq!(clip.start, placed.start);
    }
    assert!(screen.link.is_some() && screen.sync_group.is_some());
    assert_eq!(project.media.len(), 1);
    project.timeline.validate().unwrap();
}

#[test]
fn an_explicit_same_file_camera_does_not_place_the_audio_twice() {
    let mut project = project();
    let placed = place(&mut project, MediaId(1), Some(MediaId(1)), &[], &labels()).unwrap();
    assert_eq!(placed.clips.len(), 4);
    let audio: Vec<_> = placed
        .clips
        .iter()
        .filter_map(|id| match project.timeline.clip(*id).unwrap().source {
            ClipSource::Media { audio_stream, .. } => audio_stream,
            _ => None,
        })
        .collect();
    assert_eq!(audio, [4, 9]);
}

#[test]
fn selected_video_uses_its_own_dimensions_and_display_rotation() {
    let project = project();
    assert_eq!(
        visual_source(&project, &picture(0)),
        Some(([1920, 1080], 0))
    );
    assert_eq!(visual_source(&project, &picture(7)), Some(([480, 640], 90)));
    assert_eq!(visual_source(&project, &picture(99)), None);
}

#[test]
fn reversed_metadata_keeps_a_sparse_nonzero_named_screen_and_camera_roles() {
    let mut project = project();
    project.media[0].info.video[0].index = 3;
    project.media[0].info.video.reverse();
    let cursor = std::path::PathBuf::from("screen-only.ctcursor");
    project.media[0].cursor = Some(cursor.clone());
    assert_eq!(
        project.media[0]
            .info
            .video
            .iter()
            .map(|video| video.index)
            .collect::<Vec<_>>(),
        [7, 3]
    );
    let placed = place(&mut project, MediaId(1), None, &[], &labels()).unwrap();
    let screen = project.timeline.clip(placed.screen).unwrap();
    let camera = project.timeline.clip(placed.camera.unwrap()).unwrap();
    assert_eq!(placed.clips.len(), 4);
    assert_eq!(screen.source, picture(3).source);
    assert_eq!(camera.source, picture(7).source);
    assert_eq!(visual_source(&project, screen), Some(([1920, 1080], 0)));
    assert_eq!(visual_source(&project, camera), Some(([480, 640], 90)));
    assert_eq!(project.cursor_path(screen), Some(cursor.as_path()));
    assert_eq!(project.cursor_path(camera), None);
    assert_eq!(camera.link, screen.link);
    assert_eq!(camera.sync_group, screen.sync_group);
    assert_eq!(project.media[0].info.video_stream(3).unwrap().width, 1920);
    assert!(project.media[0].info.video_stream(0).is_none());
}

#[test]
fn an_untitled_legacy_primary_keeps_its_input_log_but_a_named_camera_only_file_does_not() {
    let mut project = project();
    let cursor = std::path::PathBuf::from("legacy.ctcursor");
    project.media[0].cursor = Some(cursor.clone());
    project.media[0].info.video.truncate(1);
    project.media[0].info.video[0].index = 17;
    project.media[0].info.video[0].title = None;
    assert_eq!(project.media[0].info.screen_stream().unwrap().index, 17);
    assert_eq!(project.cursor_path(&picture(17)), Some(cursor.as_path()));
    assert_eq!(
        visual_source(&project, &picture(17)),
        Some(([1920, 1080], 0))
    );
    project.media[0].info.video[0].title = Some(stream_title::WEBCAM.into());
    assert!(project.media[0].info.screen_stream().is_none());
    assert!(project.cursor_path(&picture(17)).is_none());
}

#[test]
fn a_legacy_untitled_separate_camera_retains_its_own_geometry_and_audio() {
    let mut project = project();
    let mut camera = project.media[0].clone();
    camera.id = MediaId(2);
    camera.path = "legacy.webcam.mkv".into();
    camera.name = "legacy.webcam.mkv".into();
    camera.info.video.remove(0);
    camera.info.video[0].title = None;
    camera.info.video[0].index = 11;
    camera.info.audio.truncate(1);
    camera.info.audio[0].index = 12;
    project.media[0].info.video.truncate(1);
    project.media.push(camera);
    let placed = place(&mut project, MediaId(1), Some(MediaId(2)), &[], &labels()).unwrap();
    assert_eq!(
        placed.clips.len(),
        5,
        "screen, its two sounds, legacy camera and its one sound"
    );
    let camera = project.timeline.clip(placed.camera.unwrap()).unwrap();
    assert_eq!(
        camera.source,
        ClipSource::Media {
            media: MediaId(2),
            video_stream: Some(11),
            audio_stream: None,
        }
    );
    assert_eq!(visual_source(&project, camera), Some(([480, 640], 90)));
    assert_eq!(
        placed
            .clips
            .iter()
            .filter(|id| matches!(
                project.timeline.clip(**id).unwrap().source,
                ClipSource::Media {
                    media: MediaId(2),
                    audio_stream: Some(12),
                    ..
                }
            ))
            .count(),
        1
    );
}

fn cursor_project(stream: usize) -> (tempfile::TempDir, Project, ct_model::ClipId) {
    use ct_model::cursor::{CursorRecord, CursorWriter, MouseButton};
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("input.ctcursor");
    let mut writer = CursorWriter::new(std::fs::File::create(&path).unwrap(), 1920, 1080).unwrap();
    for record in [
        CursorRecord::Move {
            t: Time::ZERO,
            x: 960.0,
            y: 540.0,
            image: 0,
            visible: true,
        },
        CursorRecord::Click {
            t: Time::from_millis(250),
            x: 960.0,
            y: 540.0,
            button: MouseButton::Left,
            down: true,
        },
        CursorRecord::Key {
            t: Time::from_millis(250),
            keys: "A".into(),
        },
    ] {
        writer.write(&record).unwrap();
    }
    writer.flush().unwrap();
    drop(writer);
    let mut project = project();
    project.media[0].cursor = Some(path);
    let mut clip = picture(stream);
    clip.cursor.clicks = Some(Default::default());
    clip.cursor.click_sound = Some(Default::default());
    let id = project.timeline.insert_clip(0, clip).unwrap();
    (directory, project, id)
}

#[test]
fn shared_camera_picture_does_not_draw_the_screen_input_log() {
    for (stream, expected_layers) in [(0, 2), (7, 1)] {
        let (_directory, project, _) = cursor_project(stream);
        let scene = ct_engine::composition::build_scene(
            &project,
            Time::from_millis(300),
            1.0,
            &mut ct_engine::scene_cache::SceneCache::new(),
            |_| {
                Some(ct_render::ImageData {
                    key: 1,
                    serial: 1,
                    width: 1,
                    height: 1,
                    rgba: std::sync::Arc::new(vec![0, 0, 0, 255]),
                })
            },
        );
        assert_eq!(scene.layers.len(), expected_layers, "stream {stream}");
    }
}

#[test]
fn shared_camera_cannot_duplicate_the_screen_click_sound() {
    for (stream, audible) in [(0, true), (7, false)] {
        let (_directory, project, _) = cursor_project(stream);
        let mut mixer = ct_engine::mixer::OfflineMixer::new(std::sync::Arc::new(project), 48_000);
        let mut samples = vec![0.0; 4800];
        mixer.render(Time::from_millis(250), &mut samples);
        assert_eq!(
            samples.iter().any(|sample| sample.abs() > 1e-5),
            audible,
            "stream {stream}"
        );
    }
}

#[test]
fn shared_camera_disables_cursor_tools_and_cannot_generate_screen_keystrokes() {
    for (stream, enabled) in [(0, true), (7, false)] {
        let (_directory, project, id) = cursor_project(stream);
        let mut app = ct_app::EditorApp::new(
            &egui::Context::default(),
            ct_app::settings::Settings::default(),
            None,
            None,
        );
        app.edit("Fixture", |current| {
            *current = project;
            Ok(())
        })
        .unwrap();
        app.state.selection = vec![id];
        assert_eq!(
            ct_app::ui::cursor_effects::has_cursor_data(
                &app,
                app.project().timeline.clip(id).unwrap()
            ),
            enabled,
            "stream {stream}",
        );
        let before = app.project().timeline.clips_recursive().len();
        ct_app::ui::annotations::keystrokes::generate(&mut app);
        assert_eq!(
            app.project().timeline.clips_recursive().len() > before,
            enabled
        );
    }
}
