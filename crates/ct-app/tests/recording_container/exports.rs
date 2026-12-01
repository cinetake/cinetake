//! Generated common-container pictures and sound follow the same editor/export path.
use super::*;
use ct_engine::export::{ExportJob, ExportKind, export, render_frame};
use ct_media::{
    AudioSettings, AudioStream, Container, InputFormat, MediaWriter, MuxOptions, RateControl,
    VideoSettings, VideoStream,
};
use std::sync::{Arc, atomic::AtomicBool};

#[test]
fn common_container_preview_and_export_match_with_sparse_camera_seeks_and_mixed_sound() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("Common recording.mkv");
    let rate = FrameRate::new(20, 1);
    let video = |title: &str, size: [u32; 2], gop| VideoStream {
        settings: VideoSettings {
            encoder: "ffv1".into(),
            width: size[0],
            height: size[1],
            frame_rate: rate,
            rate: RateControl::Quality(0),
            keyframe_interval: Some(gop),
            preset: None,
        },
        title: Some(title.into()),
        input: InputFormat::Rgba,
    };
    let audio_settings = AudioSettings {
        encoder: "pcm_f32le".into(),
        sample_rate: 48000,
        channels: 2,
        bitrate: None,
    };
    let mut writer = MediaWriter::create_recording(
        &source,
        &[
            video(stream_title::SCREEN, [96, 64], 5),
            video(stream_title::WEBCAM, [32, 24], 20),
        ],
        &[
            AudioStream {
                settings: audio_settings.clone(),
                title: Some(stream_title::MICROPHONE.into()),
            },
            AudioStream {
                settings: audio_settings.clone(),
                title: Some(stream_title::SYSTEM_AUDIO.into()),
            },
        ],
    )
    .unwrap();
    writer
        .write_video_to(1, &[20, 30, 220, 255].repeat(32 * 24), 32, 24)
        .unwrap();
    for frame in 0..20 {
        writer
            .write_video_to(0, &[160 + frame * 3, 20, 30, 255].repeat(96 * 64), 96, 64)
            .unwrap();
        writer.write_audio_to(0, &vec![0.125; 2400 * 2]).unwrap();
        writer.write_audio_to(1, &vec![0.25; 2400 * 2]).unwrap();
    }
    // Only the initial camera packet is a keyframe. Its final picture is in a
    // different screen GOP, forcing seeks to use the selected camera's index.
    writer.skip_video_frames(1, 18);
    writer
        .write_video_to(1, &[20, 210, 30, 255].repeat(32 * 24), 32, 24)
        .unwrap();
    writer.finish().unwrap();

    let mut project = Project::default();
    project.settings.canvas = [96, 64];
    project.settings.frame_rate = rate;
    project.media.push(MediaItem {
        id: MediaId(1),
        path: source,
        name: "Common recording".into(),
        info: ct_media::probe(&directory.path().join("Common recording.mkv")).unwrap(),
        cursor: None,
        provenance: None,
    });
    let placed = place(&mut project, MediaId(1), None, &[], &labels()).unwrap();
    assert_eq!(placed.clips.len(), 4);
    assert_eq!(project.media.len(), 1);
    let camera = project.timeline.clip(placed.camera.unwrap()).unwrap();
    let center = [
        (48.0 + camera.transform.position.value[0]).round() as usize,
        (32.0 + camera.transform.position.value[1]).round() as usize,
    ];
    let output = directory.path().join("export.mkv");
    let reference_path = directory.path().join("preview-reference.mkv");
    let video = VideoSettings {
        encoder: "ffv1".into(),
        width: 96,
        height: 64,
        frame_rate: rate,
        rate: RateControl::Quality(0),
        keyframe_interval: Some(1),
        preset: None,
    };
    let job = ExportJob {
        path: output.clone(),
        range: (Time::from_millis(250), Time::from_seconds(1.0)),
        size: [96, 64],
        frame_rate: rate,
        chapters: false,
        captions: Default::default(),
        fit: Default::default(),
        mux: MuxOptions {
            container: Container::Matroska,
            fast_start: false,
        },
        kind: ExportKind::Video {
            encoder: "ffv1".into(),
            rate: RateControl::Quality(0),
            preset: None,
            keyframe_interval: Some(1),
            audio: Some(audio_settings),
            passes: Default::default(),
            software_fallback: None,
        },
        mark_synthetic: true,
    };
    let gpu = ct_render::headless_device().unwrap();
    let mut reference = MediaWriter::create(&reference_path, Some(&video), None, &[]).unwrap();
    for frame in 0..15 {
        let at = job.range.0 + rate.time_of_frame(frame);
        let pixels = render_frame(&project, at, job.size, Some(&gpu)).unwrap();
        let picture = &pixels[(5 * 96 + 5) * 4..][..4];
        assert!(picture[0] > 140 && picture[1] < 80 && picture[2] < 80);
        let camera = &pixels[(center[1] * 96 + center[0]) * 4..][..4];
        if frame < 14 {
            assert!(
                camera[2] > 150 && camera[1] < 80,
                "camera's earlier keyframe survives seek at {at:?}"
            );
        } else {
            assert!(
                camera[1] > 150 && camera[2] < 80,
                "last camera picture is green"
            );
        }
        // Account exactly for FFV1's negotiated YUV conversion, as in the other
        // renderer parity tests; do not mask a missing camera with mean pixel error.
        reference.write_video(&pixels, 96, 64).unwrap();
    }
    reference.finish().unwrap();
    export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    {
        let mut actual = ct_media::VideoDecoder::open(&output, None).unwrap();
        let mut expected = ct_media::VideoDecoder::open(&reference_path, None).unwrap();
        for frame in 0..15 {
            let actual = actual.next_frame().unwrap().unwrap();
            let expected = expected.next_frame().unwrap().unwrap();
            assert_eq!(actual.pts, expected.pts, "frame {frame}");
            assert!(actual.rgba == expected.rgba, "preview/export frame {frame}");
        }
        assert!(actual.next_frame().unwrap().is_none());
        assert!(expected.next_frame().unwrap().is_none());
    }
    let mut preview = vec![0.0; 36000 * 2];
    ct_engine::mixer::OfflineMixer::new(Arc::new(project), 48000).render(job.range.0, &mut preview);
    let mut decoded = Vec::new();
    {
        let mut audio = ct_media::AudioDecoder::open(&output, None, 48000, 2).unwrap();
        while let Some(chunk) = audio.next_chunk().unwrap() {
            decoded.extend(chunk.samples);
        }
    }
    assert_eq!(decoded.len(), preview.len());
    assert!(
        decoded
            .iter()
            .zip(&preview)
            .all(|(actual, expected)| (actual - expected).abs() < 1e-6)
    );
    assert!(
        decoded.iter().all(|sample| (*sample - 0.375).abs() < 1e-5),
        "both audio parts mix exactly once: min={}, max={}, first={:?}, last={:?}, mismatches={:?}",
        decoded.iter().copied().fold(f32::INFINITY, f32::min),
        decoded.iter().copied().fold(f32::NEG_INFINITY, f32::max),
        &decoded[..32],
        &decoded[decoded.len() - 32..],
        decoded
            .iter()
            .enumerate()
            .filter(|(_, value)| (**value - 0.375).abs() >= 1e-5)
            .take(24)
            .collect::<Vec<_>>()
    );
}
