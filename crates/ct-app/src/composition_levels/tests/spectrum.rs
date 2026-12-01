//! Real generated tones through the shared preview owner, without audio devices.
use super::*;
use ct_engine::audio_levels::{
    MAX_BUCKETS, MAX_ENVELOPE_BUCKETS, MAX_SPECTRUM_BUCKETS, PayloadMode,
};
use ct_model::annotation::AnnotationKind;

pub(super) fn add_spectrum(project: &mut Project) -> ClipId {
    let id = add_bars(project);
    set_kind(project, id, AnnotationKind::AudioSpectrum);
    id
}

fn set_kind(project: &mut Project, id: ClipId, kind: AnnotationKind) {
    let at = project.timeline.find(id).unwrap();
    let ClipSource::Annotation(annotation) =
        &mut project.timeline.tracks[at.track].clips[at.index].source
    else {
        panic!()
    };
    annotation.kind = kind;
}

pub(super) fn ready(owner: &mut Running, at: Time) -> Status {
    let ctx = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        owner.0.begin_frame();
        match owner.0.status_at(&ctx, at, false) {
            ready @ Status::ReadySpectrum { .. } => return ready,
            Status::Pending if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(2));
            }
            other => panic!("spectrum owner did not become ready: {other:?}"),
        }
    }
}

fn dominant(channel: &[f32; 32]) -> usize {
    channel
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .unwrap()
        .0
}

#[test]
fn spectrum_owner_has_exact_stereo_time_coherent_projections_and_known_warmup() {
    let fixture = spectrum_fixture::ToneFixture::new(2, false);
    let mut project = fixture.project();
    add_spectrum(&mut project);
    // The shared helper inserts at track 1; each concurrent visualizer needs a lane.
    project.timeline.add_track(1);
    add_bars(&mut project);
    project.timeline.add_track(1);
    let waveform = add_bars(&mut project);
    set_kind(&mut project, waveform, AnnotationKind::AudioWaveform);
    let mut owner = Running::new(&project);
    assert_eq!(owner.0.config.mode, PayloadMode::Spectrum);
    let ctx = egui::Context::default();
    for (count, expected) in [(20, [16, 20]), (120, [24, 31]), (20, [16, 20])] {
        let at = support::at_bucket_end(count);
        let current = ready(&mut owner, at);
        let Status::ReadySpectrum {
            levels,
            window,
            spectrum: Some(spectrum),
        } = &current
        else {
            panic!("complete FFT is available after warm-up");
        };
        assert_eq!(spectrum.map(|channel| dominant(&channel)), expected);
        for (channel, amplitude) in [0.25_f32, 0.0625].into_iter().enumerate() {
            let expected_height = (20.0 * amplitude.log10() + 96.0) / 120.0;
            assert!((spectrum[channel][expected[channel]] - expected_height).abs() < 0.0001);
        }
        let last = window.last().unwrap();
        assert_eq!(
            *levels,
            std::array::from_fn(|c| last.min[c].abs().max(last.max[c].abs()))
        );
        assert!(last.min[0] < -0.24 && last.max[0] > 0.24);
        assert_eq!(current.levels(), Some(*levels));
        assert_eq!(current.waveform(), Some(window.as_ref()));
        assert_eq!(current.spectrum(), Some(spectrum.as_ref()));
        assert_eq!(current.label_id(), None);
        let Status::ReadySpectrum {
            window: again,
            spectrum: Some(again_spectrum),
            ..
        } = owner.0.status_at(&ctx, at, true)
        else {
            panic!()
        };
        assert!(Arc::ptr_eq(window, &again));
        assert!(Arc::ptr_eq(spectrum, &again_spectrum));
    }
    for count in [0, 1, 4] {
        let warmup = ready(&mut owner, support::at_bucket_end(count));
        assert!(matches!(
            warmup,
            Status::ReadySpectrum { spectrum: None, .. }
        ));
        assert!(warmup.waveform().is_some() && warmup.levels().is_some());
        assert_eq!(warmup.spectrum(), None);
        assert_eq!(warmup.label_id(), None);
        assert!(
            !owner.0.is_waiting(),
            "known startup is not Pending even after prefetch"
        );
    }
    assert!(
        ready(&mut owner, support::at_bucket_end(5))
            .spectrum()
            .is_some()
    );
}

#[test]
fn spectrum_capability_upgrades_one_owner_and_candidates_require_their_actual_signal() {
    let fixture = spectrum_fixture::ToneFixture::new(2, false);
    let mut project = fixture.project();
    let id = add_bars(&mut project);
    let mut owner = Running::new(&project);
    let at = support::at_bucket_end(20);
    owner.peak(at);
    let address = owner.0.worker.as_ref().unwrap() as *const ScopedWorker;
    let first = owner.0.stamp();
    let ctx = egui::Context::default();
    assert_eq!(
        owner
            .0
            .candidate_status_with_mode(&ctx, first, at, PayloadMode::Spectrum),
        Status::Stale
    );
    set_kind(&mut project, id, AnnotationKind::AudioWaveform);
    owner.0.sync(&project, scope(), 2);
    super::waveform::window(&mut owner, at);
    let signed = owner.0.stamp();
    assert_ne!(signed, first);
    assert_eq!(owner.0.config.max_buckets, MAX_ENVELOPE_BUCKETS);
    assert_eq!(
        owner
            .0
            .candidate_status_with_mode(&ctx, signed, at, PayloadMode::Spectrum),
        Status::Stale
    );
    set_kind(&mut project, id, AnnotationKind::AudioSpectrum);
    owner.0.sync(&project, scope(), 3);
    ready(&mut owner, at);
    let spectrum = owner.0.stamp();
    assert_ne!(spectrum, signed);
    assert_eq!(owner.0.config.max_buckets, MAX_SPECTRUM_BUCKETS);
    for required in [
        PayloadMode::Peaks,
        PayloadMode::Waveform,
        PayloadMode::Spectrum,
    ] {
        assert!(matches!(
            owner
                .0
                .candidate_status_with_mode(&ctx, spectrum, at, required),
            Status::ReadySpectrum { .. }
        ));
    }
    assert!(matches!(
        owner
            .0
            .candidate_status_with_waveform(&ctx, spectrum, at, true),
        Status::ReadySpectrum { .. }
    ));
    assert_eq!(
        owner
            .0
            .candidate_status_with_mode(&ctx, signed, at, PayloadMode::Spectrum),
        Status::Stale
    );
    assert_eq!(
        address,
        owner.0.worker.as_ref().unwrap() as *const ScopedWorker
    );
    set_kind(&mut project, id, AnnotationKind::AudioLevelBars);
    owner.0.sync(&project, scope(), 4);
    owner.peak(at);
    assert_eq!(owner.0.config.max_buckets, MAX_BUCKETS);
    assert_eq!(
        address,
        owner.0.worker.as_ref().unwrap() as *const ScopedWorker
    );
    let stamp = owner.0.stamp();
    assert_eq!(
        owner
            .0
            .candidate_status_with_mode(&ctx, stamp, at, PayloadMode::Spectrum),
        Status::Stale
    );
}

#[test]
fn spectrum_visual_edits_reuse_history_but_source_refresh_makes_captured_candidates_stale() {
    let fixture = spectrum_fixture::ToneFixture::new(2, false);
    let mut project = fixture.project();
    let id = add_spectrum(&mut project);
    let mut owner = Running::new(&project);
    let at = support::at_bucket_end(20);
    let first = ready(&mut owner, at);
    let stamp = owner.0.stamp();
    let pos = project.timeline.find(id).unwrap();
    let ClipSource::Annotation(annotation) =
        &mut project.timeline.tracks[pos.track].clips[pos.index].source
    else {
        panic!()
    };
    annotation.size = [500.0, 200.0];
    annotation.style.fill = Some([20, 200, 80, 255]);
    owner.0.sync(&project, scope(), 2);
    assert_eq!(owner.0.stamp(), stamp);
    assert_eq!(ready(&mut owner, at), first);
    project.media[0].name.push_str(" updated source metadata");
    owner.0.sync(&project, scope(), 3);
    assert_ne!(owner.0.stamp(), stamp);
    let ctx = egui::Context::default();
    assert_eq!(
        owner
            .0
            .candidate_status_with_mode(&ctx, stamp, at, PayloadMode::Spectrum),
        Status::Stale
    );
    assert_eq!(ready(&mut owner, at), first);
    let refreshed = owner.0.stamp();
    owner.0.refresh();
    assert_ne!(owner.0.stamp(), refreshed);
    assert_eq!(
        owner
            .0
            .candidate_status_with_mode(&ctx, refreshed, at, PayloadMode::Spectrum),
        Status::Stale
    );
    assert_eq!(ready(&mut owner, at), first);
}
