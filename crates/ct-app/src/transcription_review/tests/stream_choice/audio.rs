//! Native sample witnesses, independent of the caption-clock mapper.
use super::*;
use ct_engine::{
    export::{ExportJob, ExportKind, export},
    mixer::{CHUNK_FRAMES, OfflineMixer},
};
use ct_media::{AudioSettings, Container, MuxOptions};
use ct_model::FrameRate;
use std::path::Path;

fn wait(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub(super) fn paint(app: &mut EditorApp, ctx: &Context) {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    output.textures_delta.clear();
}

pub(super) fn wait_full(device: &mut ct_audio::ManualDevice) {
    wait("paused app manual audio must fill", || {
        device.pull(&mut []);
        device.ready_frames() + CHUNK_FRAMES > device.capacity_frames()
    });
}

pub(super) fn wait_replaced(device: &mut ct_audio::ManualDevice, previous_clear: u64) {
    wait(
        "app must retire the previous source queue after stream choice",
        || {
            device.pull(&mut []);
            device.cleared_at() > previous_clear
                && device.ready_frames() + CHUNK_FRAMES > device.capacity_frames()
        },
    );
}

pub(super) fn play(
    app: &mut EditorApp,
    device: &mut ct_audio::ManualDevice,
    frames: usize,
) -> Vec<f32> {
    assert!(!app.player.is_playing());
    assert_eq!(app.player.position(), Time::ZERO);
    app.player.play();
    let mut result = vec![0.0; frames * 2];
    for callback in result.chunks_mut(CHUNK_FRAMES * 2) {
        wait("manual callback must have complete queued frames", || {
            device.ready_frames() >= callback.len() / 2
        });
        device.pull(callback);
    }
    app.player.pause();
    assert!(!app.player.is_playing());
    assert_eq!(
        app.player.position(),
        Time::from_samples(frames as i64, 16_000)
    );
    result
}

pub(super) fn offline(project: &Project, frames: usize) -> Vec<f32> {
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), 16_000);
    let mut output = vec![0.0; frames * 2];
    for (block, samples) in output.chunks_mut(514).enumerate() {
        mixer.render(Time::from_samples((block * 257) as i64, 16_000), samples);
    }
    output
}

pub(super) fn paused_picture(app: &mut EditorApp, ctx: &Context, clip: ct_model::ClipId) {
    let previous = app.state.playhead;
    let at = Time(2_328_480_000); // 3.3 seconds; both speed variants have visible content.
    app.state.playhead = at;
    paint(app, ctx);
    wait("actual app paused video frame after audio choice", || {
        app.player.update();
        app.player.frames_ready() && app.player.frame(clip).is_some()
    });
    assert!(!app.player.is_playing());
    assert_eq!(app.player.position(), at);
    let frame = app.player.frame(clip).unwrap();
    assert_eq!((frame.width, frame.height), (16, 16));
    app.state.playhead = previous;
    paint(app, ctx);
}

pub(super) fn assert_b(samples: &[f32], speed: u32, name: &str) {
    if speed == 1 {
        assert_eq!(samples.len(), 96_000 * 2, "{name}");
        for frame in 0..96_000 {
            let expected = match frame {
                56_000..60_000 => 0.125,
                72_000..76_000 => -0.25,
                _ => 0.0,
            };
            assert_eq!(samples[frame * 2], expected, "{name} frame{frame} L");
            assert_eq!(samples[frame * 2 + 1], expected, "{name} frame{frame} R");
        }
    } else {
        assert_eq!(samples.len(), 72_000 * 2, "{name}");
        // Fixed 32-frame (2 ms) exclusions around literal pulse edges; this is
        // interior-value evidence, not a claim about the retiming filter shape.
        for (start, end, expected) in [
            (0, 51_968, 0.0),
            (52_032, 53_968, 0.125),
            (54_032, 59_968, 0.0),
            (60_032, 61_968, -0.25),
            (62_032, 72_000, 0.0),
        ] {
            for frame in start..end {
                for channel in 0..2 {
                    let actual = samples[frame * 2 + channel];
                    assert!(
                        (actual - expected).abs() <= 1e-6,
                        "{name} frame{frame} ch{channel}: {actual}, expected {expected}"
                    );
                }
            }
        }
    }
}

pub(super) fn export_pcm(project: &Project, path: &Path, end: Time) -> Vec<f32> {
    let job = ExportJob {
        path: path.into(),
        range: (Time::ZERO, end),
        size: [320, 180],
        frame_rate: FrameRate::new(25, 1),
        kind: ExportKind::Audio(AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: 16_000,
            channels: 2,
            bitrate: None,
        }),
        chapters: false,
        mux: MuxOptions {
            container: Container::Wav,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        mark_synthetic: true,
    };
    export(project, &job, None, &AtomicBool::new(false), |_| {}).unwrap();
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    let mut at = 12;
    let mut fmt = None;
    let mut data = None;
    while at + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let end = at + 8 + size;
        assert!(end <= bytes.len());
        match &bytes[at..at + 4] {
            b"fmt " => fmt = Some(&bytes[at + 8..end]),
            b"data" => data = Some(&bytes[at + 8..end]),
            _ => {}
        }
        at = end + size % 2;
    }
    let fmt = fmt.unwrap();
    let tag = u16::from_le_bytes(fmt[..2].try_into().unwrap());
    if tag == 0xfffe {
        assert_eq!(u16::from_le_bytes(fmt[24..26].try_into().unwrap()), 3);
    } else {
        assert_eq!(tag, 3);
    }
    assert_eq!(u16::from_le_bytes(fmt[2..4].try_into().unwrap()), 2);
    assert_eq!(u32::from_le_bytes(fmt[4..8].try_into().unwrap()), 16_000);
    assert_eq!(u16::from_le_bytes(fmt[14..16].try_into().unwrap()), 32);
    let (words, remainder) = data.unwrap().as_chunks::<4>();
    assert!(remainder.is_empty());
    words.iter().map(|word| f32::from_le_bytes(*word)).collect()
}
