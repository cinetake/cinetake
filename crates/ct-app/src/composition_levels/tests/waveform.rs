//! Real canonical mixer data through the preview owner; no audio output device.
use super::*;
use ct_engine::audio_levels::{AnalysisConfig, MAX_BUCKETS, MAX_ENVELOPE_BUCKETS, PayloadMode};
use ct_model::annotation::AnnotationKind;

pub(super) fn change_kind(project: &mut Project, id: ClipId, waveform: bool) {
    let at = project.timeline.find(id).unwrap();
    let ClipSource::Annotation(annotation) =
        &mut project.timeline.tracks[at.track].clips[at.index].source
    else {
        panic!()
    };
    annotation.kind = if waveform {
        AnnotationKind::AudioWaveform
    } else {
        AnnotationKind::AudioLevelBars
    };
}

pub(super) fn window(owner: &mut Running, at: Time) -> (Arc<ct_draw::WaveformWindow>, [f32; 2]) {
    let ctx = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        owner.0.begin_frame();
        match owner.0.status_at(&ctx, at, false) {
            Status::ReadyWaveform { levels, window } => return (window, levels),
            Status::Pending if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(2))
            }
            other => panic!("waveform owner did not provide signed history: {other:?}"),
        }
    }
}

#[test]
fn waveform_owner_preserves_signed_history_exact_time_and_one_pass_snapshot() {
    let fixture = support::Fixture::new(2);
    let mut project = fixture.project();
    let id = add_bars(&mut project);
    change_kind(&mut project, id, true);
    let pcm = support::reference_pcm(Arc::new(project.clone()), 0, support::RATE as usize, 137);
    let expected: Vec<_> = pcm
        .as_chunks::<{ 480 * 2 }>()
        .0
        .iter()
        .map(|block| {
            let mut min = [f32::INFINITY; 2];
            let mut max = [f32::NEG_INFINITY; 2];
            for pair in block.as_chunks::<2>().0 {
                for channel in 0..2 {
                    min[channel] = min[channel].min(pair[channel]);
                    max[channel] = max[channel].max(pair[channel]);
                }
            }
            ct_draw::WaveformBucket { min, max }
        })
        .collect();
    let mut owner = Running::new(&project);
    let ctx = egui::Context::default();
    for count in [100, 10, 70, 0] {
        let at = support::at_bucket_end(count);
        let (got, levels) = window(&mut owner, at);
        for (index, bucket) in got.iter().enumerate() {
            let source = count as isize - 100 + index as isize;
            let want = if source < 0 {
                ct_draw::WaveformBucket::default()
            } else {
                expected[source as usize]
            };
            assert_eq!(*bucket, want, "window {count}, column {index}");
        }
        let last = got.last().unwrap();
        assert_eq!(
            levels,
            std::array::from_fn(|c| last.min[c].abs().max(last.max[c].abs()))
        );
        let repeated = owner.0.status_at(&ctx, at, true);
        let Status::ReadyWaveform { window: cached, .. } = repeated else {
            panic!()
        };
        assert!(
            Arc::ptr_eq(&got, &cached),
            "all renderers borrow one same-pass snapshot"
        );
        assert!(owner.0.frame_results[0].1.label_id().is_none());
    }
}

#[test]
fn waveform_capability_alone_replaces_prefix_and_restores_peak_budget() {
    let fixture = support::Fixture::new(2);
    let mut project = fixture.project();
    let id = add_bars(&mut project);
    let mut owner = Running::new(&project);
    let at = support::at_bucket_end(10);
    assert_eq!(owner.peak(at), [0.125, 0.03125]);
    let initial = owner.0.stamp();
    let address = owner.0.worker.as_ref().unwrap() as *const ScopedWorker;
    let before = project.clone();
    change_kind(&mut project, id, true);
    assert_eq!(
        audio_change(&before, &project),
        AudioChange::None,
        "capability is independent of audible changes"
    );
    owner.0.sync(&project, scope(), 2);
    assert_ne!(owner.0.stamp(), initial);
    assert_eq!(
        owner.0.config,
        AnalysisConfig {
            mode: PayloadMode::Waveform,
            max_buckets: MAX_ENVELOPE_BUCKETS
        }
    );
    assert_eq!(
        address,
        owner.0.worker.as_ref().unwrap() as *const ScopedWorker,
        "one long-lived worker owner"
    );
    let (signed, _) = window(&mut owner, at);
    assert!(signed[99].min[0] < 0.0 && signed[99].max[0] > 0.0);
    let signed_stamp = owner.0.stamp();
    change_kind(&mut project, id, false);
    owner.0.sync(&project, scope(), 3);
    assert_ne!(owner.0.stamp(), signed_stamp);
    assert_eq!(owner.0.config.mode, PayloadMode::Peaks);
    assert_eq!(owner.0.config.max_buckets, MAX_BUCKETS);
    assert_eq!(owner.peak(at), [0.125, 0.03125]);
    assert_eq!(
        address,
        owner.0.worker.as_ref().unwrap() as *const ScopedWorker
    );
    let ctx = egui::Context::default();
    assert_eq!(
        owner
            .0
            .candidate_status_with_waveform(&ctx, owner.0.stamp(), at, true),
        Status::Stale,
        "even a matching captured stamp cannot supply absent signed capability"
    );
}

#[test]
fn waveform_visual_edits_reuse_history_but_refresh_invalidates_candidate() {
    let fixture = support::Fixture::new(2);
    let mut project = fixture.project();
    let id = add_bars(&mut project);
    change_kind(&mut project, id, true);
    let mut owner = Running::new(&project);
    let at = support::at_bucket_end(10);
    let (first, _) = window(&mut owner, at);
    let stamp = owner.0.stamp();
    let at_clip = project.timeline.find(id).unwrap();
    let ClipSource::Annotation(annotation) =
        &mut project.timeline.tracks[at_clip.track].clips[at_clip.index].source
    else {
        panic!()
    };
    annotation.size = [400.0, 300.0];
    annotation.style.fill = Some([20, 200, 80, 255]);
    owner.0.sync(&project, scope(), 2);
    assert_eq!(owner.0.stamp(), stamp);
    assert_eq!(window(&mut owner, at).0, first);
    owner.0.refresh();
    assert_ne!(owner.0.stamp(), stamp);
    let ctx = egui::Context::default();
    assert_eq!(
        owner
            .0
            .candidate_status_with_waveform(&ctx, stamp, at, true),
        Status::Stale
    );
    assert_eq!(window(&mut owner, at).0, first);
}
