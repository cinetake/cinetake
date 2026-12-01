//! Actual accepted app edit drives player, offline mixer and float-WAV export.
use super::*;
use ct_engine::{
    TimelinePlayer,
    export::{ExportJob, ExportKind, export},
    mixer::{CHUNK_FRAMES, OfflineMixer},
};
use ct_media::{AudioDecodePolicy, AudioDecoder, AudioSettings, Container, MuxOptions};
use ct_model::FrameRate;
use std::sync::atomic::AtomicBool;

fn wait(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn decode(path: &std::path::Path) -> Vec<f32> {
    let mut decoder = AudioDecoder::open_with_policy(
        path,
        Some(0),
        16_000,
        2,
        AudioDecodePolicy::RequireContinuousTiming,
    )
    .unwrap();
    let mut samples = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        assert_eq!(
            chunk.pts,
            Time::from_samples((samples.len() / 2) as i64, 16_000)
        );
        assert!(chunk.samples.iter().all(|value| value.is_finite()));
        samples.extend(chunk.samples);
    }
    assert!(decoder.next_chunk().unwrap().is_none());
    assert_eq!(samples.len(), 192_000);
    samples
}

fn fill(device: &mut ct_audio::ManualDevice) {
    wait("owned paused player fills its manual sink", || {
        device.pull(&mut []);
        device.ready_frames() + CHUNK_FRAMES > device.capacity_frames()
    });
}

fn listen(app: &mut EditorApp, device: &mut ct_audio::ManualDevice) -> Vec<f32> {
    assert!(!app.player.is_playing());
    assert_eq!(app.player.position(), Time::ZERO);
    app.player.play();
    let mut samples = vec![0.0; 192_000];
    for chunk in samples.chunks_mut(CHUNK_FRAMES * 2) {
        wait("each manual callback has complete player output", || {
            device.ready_frames() >= chunk.len() / 2
        });
        device.pull(chunk);
    }
    app.player.pause();
    assert_eq!(app.player.position(), Time::from_millis(6000));
    samples
}

fn offline(project: &Project) -> Vec<f32> {
    let mut mixer = OfflineMixer::new(Arc::new(project.clone()), 16_000);
    let mut samples = vec![0.0; 192_000];
    for (block, output) in samples.chunks_mut(514).enumerate() {
        mixer.render(Time::from_samples((block * 257) as i64, 16_000), output);
    }
    samples
}

fn exported(project: &Project, path: &std::path::Path) -> Vec<f32> {
    let job = ExportJob {
        path: path.into(),
        range: (Time::ZERO, Time::from_millis(6000)),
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
    let mut format = None;
    let mut payload = None;
    while at + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let end = at + 8 + size;
        assert!(end <= bytes.len());
        match &bytes[at..at + 4] {
            b"fmt " => format = Some(&bytes[at + 8..end]),
            b"data" => payload = Some(&bytes[at + 8..end]),
            _ => {}
        }
        at = end + size % 2;
    }
    let format = format.unwrap();
    let tag = u16::from_le_bytes(format[..2].try_into().unwrap());
    if tag == 0xfffe {
        assert_eq!(u16::from_le_bytes(format[24..26].try_into().unwrap()), 3);
    } else {
        assert_eq!(tag, 3);
    }
    assert_eq!(u16::from_le_bytes(format[2..4].try_into().unwrap()), 2);
    assert_eq!(u32::from_le_bytes(format[4..8].try_into().unwrap()), 16_000);
    assert_eq!(u16::from_le_bytes(format[14..16].try_into().unwrap()), 32);
    let (words, remainder) = payload.unwrap().as_chunks::<4>();
    assert!(remainder.is_empty());
    words.iter().map(|word| f32::from_le_bytes(*word)).collect()
}

#[test]
fn actual_accepted_alignment_reaches_player_offline_and_float_export_exactly() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new(4800);
    // Decoder observation is the independent channel-projection oracle, not an
    // assumed mono-to-stereo matrix or a call to the mixer being checked.
    let source = decode(&fixture.paths[0]);
    let target = decode(&fixture.paths[1]);
    assert!(target[..9600].iter().all(|sample| *sample == 0.0));
    assert_eq!(target[9600..], source[..182_400]);
    let mut before_pcm = vec![0.0; 192_000];
    let mut after_pcm = vec![0.0; 192_000];
    for frame in 0..96_000 {
        for channel in 0..2 {
            if frame >= 16_000 {
                before_pcm[frame * 2 + channel] += source[(frame - 16_000) * 2 + channel];
                let value = source[(frame - 16_000) * 2 + channel];
                after_pcm[frame * 2 + channel] = value + value;
            }
            if frame >= 32_000 {
                before_pcm[frame * 2 + channel] += target[(frame - 32_000) * 2 + channel];
            }
        }
    }
    assert_ne!(before_pcm, after_pcm);
    let (ctx, mut app, roles) = fixture.app([1000, 2000]);
    let before = app.root_project().clone();
    let (output, sink, mut device) = ct_audio::manual_output(16_000);
    // The app's real TimelinePlayer owns this output; no draft player is used.
    app.player = TimelinePlayer::new(Arc::new(before.clone()), Some((output, sink)), || {});
    app.state.playhead = Time::ZERO;
    paint(&mut app, &ctx);
    fill(&mut device);
    assert_eq!(listen(&mut app, &mut device), before_pcm);
    assert_eq!(offline(&before), before_pcm);
    assert_eq!(
        exported(&before, &fixture.directory.path().join("before.wav")),
        before_pcm
    );
    let previous_clear = device.cleared_at();
    app.state.playhead = Time::ZERO;
    paint(&mut app, &ctx);
    wait("app seeks the actual player back before analysis", || {
        device.pull(&mut []);
        device.cleared_at() > previous_clear
            && device.ready_frames() + CHUNK_FRAMES > device.capacity_frames()
    });
    assert!(start(&mut app, &ctx));
    retire(&mut app, &ctx);
    assert_eq!(
        app.alignment_review.phase,
        Phase::Ready,
        "{:?}",
        app.alignment_review.error
    );
    assert_eq!(
        app.alignment_review.draft.as_ref().unwrap().reports[0]
            .estimate
            .lag_samples,
        4800
    );
    let previous_clear = device.cleared_at();
    assert!(apply(&mut app, &ctx));
    let after = app.root_project().clone();
    let mut expected = before.clone();
    let at = expected.timeline.find(roles.target).unwrap();
    expected.timeline.tracks[at.track].clips[at.index].start = Time::from_millis(700);
    assert_eq!(after, expected);
    for id in [roles.reference, roles.target] {
        assert_eq!(
            after.timeline.clip(id).unwrap().source,
            before.timeline.clip(id).unwrap().source
        );
        assert!(matches!(
            after.timeline.clip(id).unwrap().source,
            ct_model::ClipSource::Media {
                audio_stream: Some(0),
                ..
            }
        ));
    }
    paint(&mut app, &ctx);
    wait("accepted live edit remixes the paused app player", || {
        device.pull(&mut []);
        device.cleared_at() > previous_clear
            && device.ready_frames() + CHUNK_FRAMES > device.capacity_frames()
    });
    assert_eq!(listen(&mut app, &mut device), after_pcm);
    assert_eq!(offline(&after), after_pcm);
    assert_eq!(
        exported(&after, &fixture.directory.path().join("after.wav")),
        after_pcm
    );
    assert_eq!(app.root_project(), &after);
    fixture.unchanged();
    drop(app);
}
