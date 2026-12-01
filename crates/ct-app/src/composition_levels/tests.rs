//! Real generated-media analysis, without opening playback or capture devices.
use super::*;
use ct_model::{Annotation, Clip, ClipSource, FrameRate};
use std::time::Instant;

mod controls;
mod scoped_draw;
mod scoped_identity;
mod spectrum;
use crate::spectrum_test_fixture as spectrum_fixture;
mod spectrum_pending;
#[path = "../../../ct-engine/tests/audio_levels_integration/support.rs"]
mod support;
mod waveform;
mod waveform_pending;

struct Running(CompositionLevels);

impl Running {
    fn new(project: &Project) -> Self {
        let mut owner = CompositionLevels::with_repaint(Arc::new(|| {}));
        owner.sync(project, scope(), 1);
        Self(owner)
    }

    fn peak(&mut self, at: Time) -> [f32; 2] {
        let ctx = egui::Context::default();
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            self.0.begin_frame();
            match self.0.status_at(&ctx, at, false) {
                Status::Ready(peak) => return peak,
                Status::Pending if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(2));
                }
                other => panic!("preview level did not become ready: {other:?}"),
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(worker) = &self.0.worker {
            worker.stop();
            let deadline = Instant::now() + Duration::from_secs(30);
            while !worker.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(2));
            }
            // Tests wait before their generated media fixture is removed. The
            // production owner deliberately never joins a worker on the UI.
            if !std::thread::panicking() {
                assert!(worker.is_finished());
            }
        }
    }
}

fn scope() -> Scope {
    Scope {
        document: 1,
        epoch: 0,
        path: vec![],
    }
}

fn add_bars(project: &mut Project) -> ClipId {
    project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Annotation(Box::new(Annotation::audio_level_bars())),
                Time::ZERO,
                None,
            ),
        )
        .unwrap()
}

#[test]
fn exact_forward_backward_levels_use_the_focused_mix_without_a_device() {
    let fixture = support::Fixture::new(2);
    let mut project = support::wrap(fixture.project());
    project.timeline.tracks[0].volume = 0.5;
    add_bars(&mut project);
    let reference = support::peaks(&support::reference_pcm(
        Arc::new(project.clone()),
        0,
        support::RATE as usize,
        137,
    ));
    let mut owner = Running::new(&project);
    for bucket in [100, 10, 70] {
        support::near(
            owner.peak(support::at_bucket_end(bucket)),
            reference[bucket - 1],
            "owner follows exact composition time",
        );
    }
    support::near(
        owner.peak(support::at_bucket_end(10)),
        [0.0625, 0.015625],
        "independent generated amplitude and parent gain",
    );
    assert_eq!(owner.peak(Time::ZERO), [0.0; 2]);
}

#[test]
fn visual_edits_reuse_levels_but_audio_fps_scope_and_source_identity_replace_them() {
    let fixture = support::Fixture::new(2);
    let mut project = fixture.project();
    let bar = add_bars(&mut project);
    let mut owner = Running::new(&project);
    let at = support::at_bucket_end(10);
    support::near(owner.peak(at), [0.125, 0.03125], "original");
    let first = owner.0.stamp();
    let place = project.timeline.find(bar).unwrap();
    let ClipSource::Annotation(annotation) =
        &mut project.timeline.tracks[place.track].clips[place.index].source
    else {
        panic!()
    };
    annotation.style.fill = Some([10, 20, 30, 255]);
    annotation.size = [100.0, 200.0];
    owner.0.sync(&project, scope(), 2);
    assert_eq!(
        owner.0.stamp(),
        first,
        "root visual style preserves audio identity"
    );
    support::near(owner.peak(at), [0.125, 0.03125], "visual edit");

    project.timeline.tracks[0].volume = 0.5;
    owner.0.sync(&project, scope(), 3);
    assert_ne!(owner.0.stamp(), first);
    support::near(
        owner.peak(at),
        [0.0625, 0.015625],
        "audio change invalidates prefix",
    );

    let before = owner.0.stamp();
    project.settings.frame_rate = FrameRate::FPS_60;
    owner.0.sync(&project, scope(), 4);
    assert_ne!(
        owner.0.stamp(),
        before,
        "FPS needs independent invalidation"
    );
    let mut current_scope = scope();
    for next in [
        Scope {
            document: 2,
            ..scope()
        },
        Scope {
            document: 2,
            epoch: 1,
            path: vec![],
        },
        Scope {
            document: 2,
            epoch: 1,
            path: vec![ClipId(1)],
        },
    ] {
        let before = owner.0.stamp();
        owner.0.sync(&project, next.clone(), 4);
        assert_ne!(
            owner.0.stamp(),
            before,
            "scope invalidation ignores equal edit revisions"
        );
        current_scope = next;
    }
    let before = owner.0.stamp();
    project.media[0].name.push_str(" changed metadata");
    owner.0.sync(&project, current_scope, 5);
    assert_ne!(
        owner.0.stamp(),
        before,
        "source table conservatively invalidates"
    );
    support::near(owner.peak(at), [0.0625, 0.015625], "current replacement");
}

#[test]
fn removing_bars_idles_existing_worker_and_retry_preserves_candidate_identity() {
    let fixture = support::Fixture::new(2);
    let mut project = fixture.project();
    let bar = add_bars(&mut project);
    let mut owner = Running::new(&project);
    let at = support::at_bucket_end(10);
    let ctx = egui::Context::default();
    support::near(owner.peak(at), [0.125, 0.03125], "initial");
    project.timeline.delete_clips(&[bar]).unwrap();
    owner.0.sync(&project, scope(), 2);
    assert_eq!(owner.0.status_at(&ctx, at, false), Status::Inactive);
    assert!(
        owner.0.worker.is_some(),
        "feature toggles retain the long-lived owner"
    );
    let idle_stamp = owner.0.stamp();
    // Same-path media replacement calls Refresh even while the visualizer is
    // absent. The previously retained cache must not survive that boundary.
    owner.0.refresh();
    assert_ne!(owner.0.stamp(), idle_stamp);
    assert_eq!(owner.0.last_request, Some((Time::ZERO, 0)));
    add_bars(&mut project);
    owner.0.sync(&project, scope(), 3);
    support::near(owner.peak(at), [0.125, 0.03125], "reactivated");
    let stamp = owner.0.stamp();
    owner.0.startup_error = Some(WorkerError::WorkerFailed);
    owner.0.retry();
    assert!(!owner.0.can_retry());
    assert_eq!(
        owner.0.stamp(),
        stamp,
        "retry retains immutable source identity"
    );
    support::near(owner.peak(at), [0.125, 0.03125], "retry");
    owner.0.refresh();
    assert_ne!(owner.0.stamp(), stamp);
    assert_eq!(owner.0.candidate_status(&ctx, stamp, at), Status::Stale);
    support::near(owner.peak(at), [0.125, 0.03125], "explicit refresh");
}
