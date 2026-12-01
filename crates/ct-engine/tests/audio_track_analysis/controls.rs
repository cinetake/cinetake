use super::*;
use ct_model::{ClipSource, VideoStreamInfo};

#[test]
fn selected_bus_retains_over_unity_samples_and_present_muted_tracks_are_silent() {
    let fixture = Fixture::new(2);
    let mut project = fixture.project();
    project.timeline.tracks[0].volume = 16.0;
    let track = project.timeline.tracks[0].id;
    let mut selected = LevelEvaluator::with_source(
        Arc::new(project.clone()),
        AnalysisSource::RootTrackPreMaster(track),
        config(PayloadMode::Waveform, 20),
    )
    .unwrap();
    let window = selected
        .evaluate_window(at_bucket_end(10), || false)
        .unwrap();
    near(window[99].min, [-2.0, -0.5], "pre-master negative samples");
    near(window[99].max, [2.0, 0.5], "pre-master positive samples");
    let mut composition = LevelEvaluator::new(Arc::new(project.clone()), 20).unwrap();
    near(
        composition.evaluate(at_bucket_end(10), || false).unwrap().0,
        [1.0, 0.25],
        "unchanged master limiter",
    );
    project.timeline.tracks[0].muted = true;
    let mut muted = LevelEvaluator::with_source(
        Arc::new(project),
        AnalysisSource::RootTrackPreMaster(track),
        config(PayloadMode::Spectrum, 20),
    )
    .unwrap();
    let silent = muted
        .evaluate_spectrum(at_bucket_end(10), || false)
        .unwrap();
    assert_eq!(silent.window, [StereoEnvelope::default(); WINDOW_BUCKETS]);
    assert_eq!(silent.bands, Some(Default::default()));
}

#[test]
fn generated_click_is_in_composition_but_not_selected_pre_master_bus() {
    use ct_model::cursor::{CursorRecord, CursorWriter, MouseButton};
    let fixture = Fixture::new(2);
    let mut project = fixture.project();
    // This clip has no selected audio stream, while its routed click is audible.
    let (sidecar, file) = Sidecar::new();
    let mut writer = CursorWriter::new(file, 320, 200).unwrap();
    writer
        .write(&CursorRecord::Click {
            t: Time::from_millis(10),
            x: 20.0,
            y: 20.0,
            button: MouseButton::Left,
            down: true,
        })
        .unwrap();
    writer.flush().unwrap();
    drop(writer);
    project.media[0].cursor = Some(sidecar.0.clone());
    project.media[0].info.video.push(VideoStreamInfo {
        index: 1,
        width: 320,
        height: 200,
        frame_rate: None,
        codec: "generated-metadata".into(),
        pixel_format: "rgba".into(),
        rotation: 0,
        bit_rate: None,
        title: None,
    });
    let clip = &mut project.timeline.tracks[0].clips[0];
    if let ClipSource::Media {
        video_stream,
        audio_stream,
        ..
    } = &mut clip.source
    {
        *video_stream = Some(1);
        *audio_stream = None;
    }
    clip.cursor.click_sound = Some(ct_model::cursor_effects::ClickSound { volume: 1.0 });
    let track = project.timeline.tracks[0].id;
    let project = Arc::new(project);
    let expected = peaks(&reference_pcm(project.clone(), 0, 20 * BUCKET, 137));
    assert!(
        expected.iter().any(|peak| peak[0] > 0.05 || peak[1] > 0.05),
        "click control must be active"
    );
    let mut selected = LevelEvaluator::with_source(
        project.clone(),
        AnalysisSource::RootTrackPreMaster(track),
        config(PayloadMode::Spectrum, 20),
    )
    .unwrap();
    let mut composition = LevelEvaluator::new(project, 20).unwrap();
    for count in 1..=20 {
        let signal = selected
            .evaluate_spectrum(at_bucket_end(count), || false)
            .unwrap();
        assert_eq!(signal.window, [StereoEnvelope::default(); WINDOW_BUCKETS]);
        if count >= 5 {
            assert_eq!(signal.bands, Some(Default::default()));
        }
        near(
            composition
                .evaluate(at_bucket_end(count), || false)
                .unwrap()
                .0,
            expected[count - 1],
            "click composition parity",
        );
    }
    drop((selected, composition));
    sidecar.remove();
}

struct Sidecar(std::path::PathBuf);
impl Sidecar {
    fn new() -> (Self, std::fs::File) {
        use std::time::{SystemTime, UNIX_EPOCH};
        static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let serial = SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ct-track-analysis-{}-{nanos}-{serial}.ctcursor",
            std::process::id()
        ));
        let file = std::fs::File::create_new(&path).unwrap();
        (Self(path), file)
    }
    fn remove(self) {
        std::fs::remove_file(&self.0).unwrap();
        assert!(!self.0.exists());
    }
}
impl Drop for Sidecar {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
