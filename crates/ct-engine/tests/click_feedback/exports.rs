use super::*;
use ct_engine::export::{ExportJob, ExportKind, export, render_frame};
use ct_media::{AudioSettings, Container, MediaWriter, MuxOptions, RateControl, VideoSettings};
use std::sync::atomic::AtomicBool;

struct Artifacts(Vec<std::path::PathBuf>);
impl Drop for Artifacts {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[test]
fn generated_video_and_audio_only_exports_match_preview_at_the_same_range() {
    let p = project("export");
    let source = &p.media[0].path;
    let output = source.with_file_name("feedback.mkv");
    let reference = source.with_file_name("preview-reference.mkv");
    let wave = source.with_file_name("feedback.wav");
    let artifacts = Artifacts(vec![
        source.clone(),
        p.media[0].cursor.clone().unwrap(),
        output.clone(),
        reference.clone(),
        wave.clone(),
    ]);
    let video = VideoSettings {
        encoder: "ffv1".into(),
        width: 100,
        height: 100,
        frame_rate: FrameRate::new(20, 1),
        rate: RateControl::Quality(0),
        keyframe_interval: Some(1),
        preset: None,
    };
    let mut writer = MediaWriter::create(source, Some(&video), None, &[]).unwrap();
    for _ in 0..20 {
        writer
            .write_video(&[0, 0, 0, 255].repeat(100 * 100), 100, 100)
            .unwrap();
    }
    writer.finish().unwrap();
    let audio_settings = AudioSettings {
        encoder: "pcm_f32le".into(),
        sample_rate: RATE,
        channels: 2,
        bitrate: None,
    };
    let mut job = ExportJob {
        path: output.clone(),
        range: (t(0.1), t(0.9)),
        size: [100, 100],
        frame_rate: FrameRate::new(20, 1),
        kind: ExportKind::Video {
            passes: Default::default(),
            software_fallback: None,
            encoder: "ffv1".into(),
            rate: RateControl::Quality(0),
            preset: None,
            keyframe_interval: Some(1),
            audio: Some(audio_settings.clone()),
        },
        chapters: false,
        mux: MuxOptions {
            container: Container::Matroska,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        mark_synthetic: true,
    };
    let gpu = ct_render::headless_device().unwrap();
    export(&p, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    // Encode preview pixels independently through the same FFV1 pixel conversion.
    // Exact decoded equality over the complete range cannot hide a missing small
    // target inside a whole-frame average error.
    let mut preview = MediaWriter::create(&reference, Some(&video), None, &[]).unwrap();
    for frame in 0..16 {
        let time = job.range.0 + video.frame_rate.time_of_frame(frame);
        let pixels = render_frame(&p, time, job.size, Some(&gpu)).unwrap();
        preview.write_video(&pixels, 100, 100).unwrap();
    }
    preview.finish().unwrap();
    {
        let mut actual = ct_media::VideoDecoder::open(&output, None).unwrap();
        let mut reference = ct_media::VideoDecoder::open(&reference, None).unwrap();
        for frame in 0..16 {
            let actual = actual.next_frame().unwrap().expect("exported frame");
            let expected = reference.next_frame().unwrap().expect("preview frame");
            assert_eq!(actual.pts, expected.pts, "frame {frame} timestamp");
            assert!(
                actual.rgba == expected.rgba,
                "frame {frame} preview/export pixels differ"
            );
        }
        assert!(actual.next_frame().unwrap().is_none());
        assert!(reference.next_frame().unwrap().is_none());
    }
    {
        let mut without_target = p.clone();
        without_target.timeline.tracks[0].clips[0].cursor.clicks = None;
        for (time, button) in [(0.3, MouseButton::Left), (0.7, MouseButton::Right)] {
            let expected = render_frame(&p, t(time), [100, 100], Some(&gpu)).unwrap();
            let baseline = render_frame(&without_target, t(time), [100, 100], Some(&gpu)).unwrap();
            assert!(
                baseline
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|pixel| pixel == &[0, 0, 0, 255])
            );
            // Coverage and colour establish a real target, without requiring an
            // alias-prone full-brightness sample from a thin minified stroke.
            let mut visible = 0;
            let mut signal = [0_u64; 3];
            for (index, (before, after)) in baseline
                .as_chunks::<4>()
                .0
                .iter()
                .zip(expected.as_chunks::<4>().0)
                .enumerate()
            {
                let delta = [0, 1, 2].map(|channel| after[channel].abs_diff(before[channel]));
                if !(35..65).contains(&(index % 100)) || !(35..65).contains(&(index / 100)) {
                    assert_eq!(delta, [0; 3], "target stays near its recorded click");
                }
                visible +=
                    usize::from(delta.iter().map(|value| u16::from(*value)).sum::<u16>() > 30);
                for channel in 0..3 {
                    signal[channel] += u64::from(delta[channel]);
                }
            }
            assert!(
                visible >= 20 && signal[0] > 1000,
                "visible target: {visible} pixels, {signal:?}"
            );
            match button {
                MouseButton::Left => assert_eq!(signal, [signal[0]; 3], "white left target"),
                MouseButton::Right => assert!(
                    signal[0] > signal[1] * 2 && signal[1] > signal[2] * 3 / 2,
                    "orange right target: {signal:?}"
                ),
                MouseButton::Middle => unreachable!(),
            }
        }
    }
    let expected = audio(&p, 0.1, 0.8, 137);
    for path in [&output, &wave] {
        if path.extension().is_some_and(|ext| ext == "wav") {
            job.path = path.clone();
            job.kind = ExportKind::Audio(audio_settings.clone());
            job.mux.container = Container::Wav;
            export(&p, &job, None, &AtomicBool::new(false), |_| {}).unwrap();
        }
        let mut decoded = Vec::new();
        {
            let mut decoder = ct_media::AudioDecoder::open(path, None, RATE, 2).unwrap();
            while let Some(chunk) = decoder.next_chunk().unwrap() {
                decoded.extend(chunk.samples);
            }
        }
        assert_eq!(decoded.len(), expected.len());
        assert!(
            difference(&decoded, &expected) < 1e-6,
            "audio-only and video exports share sample timing"
        );
    }
    for path in &artifacts.0 {
        std::fs::remove_file(path).unwrap();
    }
}
