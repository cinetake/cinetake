use super::*;
use ct_engine::export::{ExportJob, ExportKind, export, render_frame};
use ct_model::FrameRate;
use std::sync::atomic::AtomicBool;

#[test]
fn caption_follow_changes_burn_in_but_not_soft_subtitle_timing() {
    let mut original = project(1);
    original
        .timeline
        .captions
        .add(Time::ZERO, Time::from_seconds(3.0), "Camera caption".into());
    let cue = &mut original.timeline.captions.cues[0];
    cue.style.text.size = 12.0;
    cue.style.text.padding = 0.0;
    cue.style.margin = 8.0;
    let fixed = with_camera(&original, camera_json([0.5, 0.5], 0.5), &[]);
    let before = build_scene(&original, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None);
    let after = build_scene(&fixed, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None);
    assert_render_matches(&after, &before, "captions fixed by default");
    let mut following = fixed.clone();
    following.timeline.captions.camera_follow = true;
    let after = build_scene(&following, Time::ZERO, 1.0, &mut SceneCache::new(), |_| {
        None
    });
    assert_ne!(after.layers[0].transform, before.layers[0].transform);
    let range = (Time::ZERO, Time::from_seconds(3.0));
    let fixed = ct_engine::captions::subtitle_track(&fixed, range, ct_media::SubtitleCodec::Srt);
    let following =
        ct_engine::captions::subtitle_track(&following, range, ct_media::SubtitleCodec::Srt);
    assert_eq!(fixed.cues.len(), following.cues.len());
    for (a, b) in fixed.cues.iter().zip(&following.cues) {
        assert_eq!((a.start, a.end, &a.text), (b.start, b.end, &b.text));
    }
}

#[test]
fn animated_camera_preview_matches_actual_encoded_export() {
    let mut original = project(3);
    original
        .timeline
        .insert_clip(0, box_clip(RED, [48.0, 48.0], 0.5))
        .unwrap();
    original
        .timeline
        .insert_clip(1, box_clip(GREEN, [64.0, 48.0], 0.25))
        .unwrap();
    original
        .timeline
        .insert_clip(2, box_clip(BLUE, [72.0, 48.0], 0.125))
        .unwrap();
    let mut project = with_camera(
        &original,
        json!({"view": {
            "value":{"center":[0.5,0.5],"extent":1.0}, "keyframes":[
                {"time":Time::ZERO,"value":{"center":[0.5,0.5],"extent":1.0},"easing":"EaseInOut"},
                {"time":Time::from_seconds(1.0),"value":{"center":[0.375,0.5],"extent":0.5},"easing":"Linear"}
            ]
        }}),
        &[1],
    );
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("camera-parity-{}-{unique}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let logo = dir.join("original-test-logo.ppm");
    let mut bytes = b"P6\n4 4\n255\n".to_vec();
    bytes.extend((0..16).flat_map(|_| [32, 240, 240]));
    std::fs::write(&logo, bytes).unwrap();
    project.settings.watermark = Some(ct_model::project::Watermark {
        enabled: true,
        path: logo.clone(),
        anchor: ct_model::project::Anchor::TopRight,
        size: 0.125,
        opacity: 1.0,
        margin: 4.0,
    });
    let path = dir.join("camera.mkv");
    let reference_path = dir.join("preview-reference.mkv");
    let fps = FrameRate::new(4, 1);
    let gpu = headless_device().unwrap();
    let settings = ct_media::VideoSettings {
        encoder: "ffv1".into(),
        width: SIZE[0],
        height: SIZE[1],
        frame_rate: fps,
        rate: ct_media::RateControl::Quality(0),
        preset: None,
        keyframe_interval: None,
    };
    // Use the same lossless encoder's pixel-format conversion on independent
    // preview frames, so subsampled chroma is not mistaken for geometry drift.
    let mut writer =
        ct_media::MediaWriter::create(&reference_path, Some(&settings), None, &[]).unwrap();
    let mut prior = None;
    for frame in 0..4 {
        let preview = render_frame(
            &project,
            Time::from_seconds(frame as f64 / 4.0),
            SIZE,
            Some(&gpu),
        )
        .unwrap();
        let logo_pixel = ((8 * SIZE[0] + SIZE[0] - 8) * 4) as usize;
        assert_eq!(
            &preview[logo_pixel..logo_pixel + 4],
            &[32, 240, 240, 255],
            "watermark stays fixed while camera moves"
        );
        if let Some(prior) = prior {
            assert_ne!(preview, prior);
        }
        writer.write_video(&preview, SIZE[0], SIZE[1]).unwrap();
        prior = Some(preview);
    }
    writer.finish().unwrap();
    let job = ExportJob {
        path: path.clone(),
        range: (Time::ZERO, Time::from_seconds(1.0)),
        size: SIZE,
        frame_rate: fps,
        mux: ct_media::MuxOptions {
            container: ct_media::Container::Matroska,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        chapters: false,
        kind: ExportKind::Video {
            encoder: "ffv1".into(),
            rate: ct_media::RateControl::Quality(0),
            preset: None,
            keyframe_interval: None,
            audio: None,
            passes: Default::default(),
            software_fallback: None,
        },
        mark_synthetic: true,
    };
    export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    let mut actual = ct_media::VideoDecoder::open(&path, None).unwrap();
    let mut reference = ct_media::VideoDecoder::open(&reference_path, None).unwrap();
    for frame in 0..4 {
        let at = Time::from_seconds(frame as f64 / 4.0);
        assert_eq!(
            actual.frame_at(at).unwrap().unwrap().rgba,
            reference.frame_at(at).unwrap().unwrap().rgba,
            "encoded frame {frame}"
        );
    }
    drop((actual, reference));
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(reference_path).unwrap();
    std::fs::remove_file(logo).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
