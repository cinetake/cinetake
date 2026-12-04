use super::*;
use ct_engine::{TimelinePlayer, mixer::OfflineMixer};
use ct_media::{AudioDecoder, AudioSettings, MediaWriter, VideoSettings};
use ct_model::{ClipSource, MediaId, MediaItem, Speed};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

fn media_project(directory: &Path) -> Project {
    let source = directory.join("generated-center.mkv");
    let video = VideoSettings {
        encoder: "ffv1".into(),
        width: SIZE[0],
        height: SIZE[1],
        frame_rate: FrameRate::new(10, 1),
        rate: RateControl::Quality(0),
        preset: None,
        keyframe_interval: Some(1),
    };
    let audio = AudioSettings {
        encoder: "pcm_f32le".into(),
        sample_rate: 48000,
        channels: 2,
        bitrate: None,
    };
    let mut writer = MediaWriter::create_with_options(
        &source,
        Some(&video),
        Some(&audio),
        &[],
        None,
        &ct_media::WriterOptions {
            preserve_alpha: true,
            ..Default::default()
        },
    )
    .unwrap();
    for index in 0..50 {
        let gray = if index < 13 { 252 } else { 126 };
        writer
            .write_video(
                &[gray, gray, gray, 255].repeat((SIZE[0] * SIZE[1]) as usize),
                SIZE[0],
                SIZE[1],
            )
            .unwrap();
        let value = if index < 13 { 0.125 } else { 0.25 };
        writer.write_audio(&[value, -value].repeat(4800)).unwrap();
    }
    writer.finish().unwrap();
    // Positive source prerequisite before any exposure assertion: this generated
    // file really contains distinct, exact center pictures at the expected PTS.
    let mut decoder = VideoDecoder::open(&source, None).unwrap();
    for (at, gray) in [(1200, 252), (1400, 126)] {
        let frame = decoder.frame_at(ms(at)).unwrap().unwrap();
        assert_eq!(frame.pts, ms(at));
        assert!(
            frame
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| *pixel == [gray, gray, gray, 255])
        );
    }
    drop(decoder);
    let info = ct_media::probe(&source).unwrap();
    assert_eq!(info.video.len(), 1);
    assert_eq!(info.audio.len(), 1);
    let mut project = color_project();
    project.timeline = ct_model::Timeline::with_tracks(1);
    let mut clip = moving_clip(ClipSource::Media {
        media: MediaId(1),
        video_stream: Some(info.video[0].index),
        audio_stream: Some(info.audio[0].index),
    });
    clip.source_in = ms(200);
    clip.source_len = Some(ms(5000));
    clip.speed = Speed::from_factor(2.0);
    project.timeline.insert_clip(0, clip).unwrap();
    project.media.push(MediaItem {
        id: MediaId(1),
        path: source,
        name: "Generated center".into(),
        info,
        cursor: None,
        provenance: None,
    });
    project.timeline.validate().unwrap();
    project
}

#[test]
fn generated_media_preview_and_export_keep_center_picture_and_original_audio_once() {
    let directory = tempfile::tempdir().unwrap();
    let project = media_project(directory.path());
    let before = project.clone();
    let id = project.timeline.tracks[0].clips[0].id;
    let gpu = ct_render::headless_device().unwrap();
    let references = [expected(0, [28, 28, 28]), expected(12, [14, 14, 14])];
    let mut player = TimelinePlayer::new(Arc::new(project.clone()), None, || {});
    for (index, expected) in references.iter().enumerate() {
        let at = ms(1000 + index as i64 * 100);
        player.seek(at);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            player.update();
            if player.frames_ready() && player.frame(id).is_some() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "generated video preview must settle"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(player.position(), at);
        assert!(!player.is_playing());
        assert_eq!(player.frame_time(id), Some(ms(1200 + index as i64 * 200)));
        let scene = build_scene(&project, at, 1.0, &mut SceneCache::new(), |clip| {
            player.frame(clip)
        });
        let target = RenderTarget::new(&gpu.device, SIZE);
        Compositor::new(&gpu.device, &gpu.queue).render(&scene, &target);
        same(
            &target.read_rgba(&gpu.device, &gpu.queue),
            expected,
            "actual decoder/player center-picture trail",
        );
        same(
            &render_frame(&project, at, SIZE, Some(&gpu)).unwrap(),
            expected,
            "offline center-picture trail",
        );
    }
    drop(player);
    let mut job = lossless_job(
        &directory.path().join("video-audio.mkv"),
        (ms(1000), ms(1200)),
        10,
    );
    let ExportKind::Video { audio, .. } = &mut job.kind else {
        unreachable!()
    };
    *audio = Some(AudioSettings {
        encoder: "pcm_f32le".into(),
        sample_rate: 48000,
        channels: 2,
        bitrate: None,
    });
    export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    let frames = decoded(&job.path);
    assert_eq!(frames.len(), 2);
    for (index, frame) in frames.iter().enumerate() {
        assert_eq!(frame.pts, ms(index as i64 * 100));
        same(
            &frame.rgba,
            &references[index],
            "encoded center-picture trail",
        );
    }

    let mut plain = project.clone();
    plain.timeline.tracks[0].clips[0].effects.motion_blur = None;
    let mut unblurred_pcm = vec![0.0; 9600 * 2];
    OfflineMixer::new(Arc::new(plain), 48000).render(ms(1000), &mut unblurred_pcm);
    let mut blurred_pcm = vec![0.0; unblurred_pcm.len()];
    OfflineMixer::new(Arc::new(project.clone()), 48000).render(ms(1000), &mut blurred_pcm);
    assert_eq!(
        blurred_pcm, unblurred_pcm,
        "visual exposure does not resample/mix audio nine times"
    );
    assert!(
        unblurred_pcm.iter().any(|value| value.abs() > 0.1),
        "generated audio is nonempty"
    );
    let mut decoded_pcm = Vec::new();
    let mut decoder = AudioDecoder::open(&job.path, None, 48000, 2).unwrap();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        decoded_pcm.extend(chunk.samples);
    }
    assert_eq!(decoded_pcm.len(), unblurred_pcm.len());
    assert!(
        decoded_pcm
            .iter()
            .zip(&unblurred_pcm)
            .all(|(a, b)| (a - b).abs() < 1e-6),
        "actual PCM export preserves the unblurred original mix"
    );
    drop(decoder);
    assert_eq!(project, before);
    directory.close().unwrap();
}

/// The same generated decoder, player and export routes with content sampling:
/// the clip is re-evaluated at every sample, yet each sample shows the one decoded
/// center picture. A changing source would otherwise blend both grays.
#[test]
fn generated_media_content_exposure_keeps_the_decoded_center_picture() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = media_project(directory.path());
    project.timeline.tracks[0].clips[0]
        .effects
        .motion_blur
        .as_mut()
        .unwrap()
        .include_content = true;
    let id = project.timeline.tracks[0].clips[0].id;
    let gpu = ct_render::headless_device().unwrap();
    let references = [expected(0, [28, 28, 28]), expected(12, [14, 14, 14])];
    let mut player = TimelinePlayer::new(Arc::new(project.clone()), None, || {});
    for (index, expected) in references.iter().enumerate() {
        let at = ms(1000 + index as i64 * 100);
        player.seek(at);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            player.update();
            if player.frames_ready() && player.frame(id).is_some() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "generated video preview must settle"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(player.frame_time(id), Some(ms(1200 + index as i64 * 200)));
        let scene = build_scene(&project, at, 1.0, &mut SceneCache::new(), |clip| {
            player.frame(clip)
        });
        let target = RenderTarget::new(&gpu.device, SIZE);
        Compositor::new(&gpu.device, &gpu.queue).render(&scene, &target);
        same(
            &target.read_rgba(&gpu.device, &gpu.queue),
            expected,
            "player preview content trail of the center picture",
        );
        same(
            &render_frame(&project, at, SIZE, Some(&gpu)).unwrap(),
            expected,
            "offline content trail of the center picture",
        );
    }
    drop(player);
    let job = lossless_job(
        &directory.path().join("content.mkv"),
        (ms(1000), ms(1200)),
        10,
    );
    export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    let frames = decoded(&job.path);
    assert_eq!(frames.len(), 2);
    for (frame, expected) in frames.iter().zip(&references) {
        same(&frame.rgba, expected, "encoded content trail");
    }
    directory.close().unwrap();
}
