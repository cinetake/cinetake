use super::*;
use ct_model::VideoStreamInfo;
use ct_model::cursor::{CursorRecord, CursorWriter, MouseButton};

#[test]
fn nested_generated_click_stays_in_composition_and_out_of_local_bus() {
    let fixture = Fixture::new(2);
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
    let mut local = fixture.project();
    local.media[0].cursor = Some(sidecar.0.clone());
    local.media[0].info.video.push(VideoStreamInfo {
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
    let clip = &mut local.timeline.tracks[0].clips[0];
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
    let track = local.timeline.tracks[0].id;
    let local_annotation = insert(
        &mut local,
        PayloadMode::Spectrum,
        AudioVisualizerSource::TrackPreMaster(track),
    );
    let mut root = support::wrap(local);
    let scope = vec![root.timeline.tracks[0].clips[0].id];
    let composition_annotation = insert(
        &mut root,
        PayloadMode::Peaks,
        AudioVisualizerSource::Composition,
    );
    let root = Arc::new(root);
    let expected = peaks(&reference_pcm(root.clone(), 0, 20 * BUCKET, 137));
    assert!(
        expected.iter().any(|peak| peak[0] > 0.05 || peak[1] > 0.05),
        "the nested generated click must be audible in the complete composition"
    );
    // Independent payload sizes: one spectrum and one peak source share 20 buckets.
    let manifest = Arc::new(ScopeManifest::new(root, limits(20 * (144 + 8))).unwrap());
    assert_eq!(manifest.sources().len(), 2);
    assert!(
        manifest
            .sources()
            .iter()
            .all(|source| source.config.max_buckets == 20)
    );
    let mut local = ScopedEvaluator::new(
        manifest.clone(),
        SourceKey::LocalTrack {
            scope: scope.clone(),
            track,
        },
    )
    .unwrap();
    let mut composition = ScopedEvaluator::new(manifest.clone(), SourceKey::Composition).unwrap();
    for count in 1..=20 {
        let local_request = request(&manifest, &scope, local_annotation, count);
        let signal = local.evaluate_spectrum(&local_request, || false).unwrap();
        assert_eq!(signal.window, [StereoEnvelope::default(); WINDOW_BUCKETS]);
        assert_eq!(signal.bands, (count >= 5).then_some(Default::default()));
        near(
            composition
                .evaluate(
                    &request(&manifest, &[], composition_annotation, count),
                    || false,
                )
                .unwrap()
                .0,
            expected[count - 1],
            "unchanged nested composition click routing",
        );
    }
    assert_eq!(local.completed_buckets(), 20);
    assert_eq!(composition.completed_buckets(), 20);
    drop((local, composition, manifest));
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
            "ct-scoped-context-{}-{nanos}-{serial}.ctcursor",
            std::process::id()
        ));
        // Ownership begins only after create_new succeeds, never on a foreign path.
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
