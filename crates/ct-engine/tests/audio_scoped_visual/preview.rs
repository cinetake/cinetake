//! Actual nonblocking worker observations enter the same recursive scene as exports.
use super::{Case, expected, same};
use ct_engine::audio_levels::scopes::{
    ScopeLimits, ScopeManifest, ScopedLookup, ScopedRequest, ScopedWorker, SourceKey,
};
use ct_engine::audio_levels::{AudioFrame, VisualRequest, VisualSignals};
use ct_engine::composition::{SceneOptions, build_scene_with_options};
use ct_engine::scene_cache::SceneCache;
use ct_model::{ClipId, Time};
use ct_render::{Compositor, LayerContent, RenderTarget, Scene};
use std::cell::{Cell, RefCell};
use std::sync::Arc;

#[path = "../audio_scoped_worker_routing/driver.rs"]
mod driver;

#[derive(Clone)]
struct Observation {
    path: Vec<ClipId>,
    clip: ClipId,
    outer: Time,
}

fn image_count(scene: &Scene) -> usize {
    scene
        .layers
        .iter()
        .map(|layer| match &layer.content {
            LayerContent::PremultipliedImage(_) => 1,
            LayerContent::Composition(child) => image_count(child),
            _ => 0,
        })
        .sum()
}

#[test]
fn actual_worker_preview_routes_each_local_source_and_never_uses_legacy_fallback() {
    let case = Case::new(false);
    let at = Time::from_millis(1_300);
    let manifest = Arc::new(
        ScopeManifest::new(Arc::new(case.project.clone()), ScopeLimits::default()).unwrap(),
    );
    let running = driver::Running::new(manifest.clone());
    let observations = RefCell::new(Vec::<Observation>::new());
    let pending = Cell::new(false);
    let lookup = |request: VisualRequest<'_>| {
        observations.borrow_mut().push(Observation {
            path: request.path.to_vec(),
            clip: request.clip,
            outer: request.outer,
        });
        assert_eq!(
            request.outer, at,
            "nested traversal keeps the outer request time"
        );
        let source = request.source.expect("every fixture source is admitted");
        if request.path.is_empty() {
            assert_eq!(source.source().key, SourceKey::Composition);
            assert_eq!(source.time(), at);
        } else {
            let index = case
                .groups
                .iter()
                .position(|id| request.path == [*id])
                .expect("complete sibling path");
            assert_eq!(source.time(), case.local_time(index, at));
            assert!(
                matches!(&source.source().key, SourceKey::LocalTrack { scope, .. } if scope == request.path)
            );
        }
        match running.worker().lookup_spectrum(&source) {
            ScopedLookup::Ready(snapshot) => Some(VisualSignals::spectrum(&snapshot)),
            ScopedLookup::Pending => {
                pending.set(true);
                None
            }
            ScopedLookup::Failed(error) => {
                panic!("unexpected generated preview failure: {error:?}")
            }
        }
    };
    let frame = AudioFrame::new(&manifest, &case.project, &lookup).unwrap();
    let wrong_window = [ct_draw::WaveformBucket {
        min: [-1.0; 2],
        max: [1.0; 2],
    }; 100];
    let wrong_spectrum = [[1.0; 32]; 2];
    let options = SceneOptions {
        audio_levels: Some([1.0; 2]),
        audio_waveform: Some(&wrong_window),
        audio_spectrum: Some(&wrong_spectrum),
        audio_frame: Some(&frame),
        ..Default::default()
    };
    let mut cache = SceneCache::new();
    let initial = build_scene_with_options(&case.project, at, 1.0, &mut cache, |_| None, options);
    assert_eq!(
        observations.borrow().len(),
        9,
        "all three visualizers in each source column must request data"
    );
    assert_eq!(
        image_count(&initial),
        0,
        "an accepted but pending frame cannot fall back to unscoped globals"
    );
    let recorded = observations.borrow().clone();
    for path in [vec![], vec![case.groups[0]], vec![case.groups[1]]] {
        assert_eq!(recorded.iter().filter(|r| r.path == path).count(), 3);
    }
    let requests: Vec<_> = recorded
        .iter()
        .map(|request| {
            let ScopedRequest::Source(source) = manifest
                .request(&request.path, request.clip, request.outer)
                .unwrap()
            else {
                panic!("fixture never declares Unbound")
            };
            source
        })
        .collect();
    running
        .worker()
        .request_frame(&manifest, &requests, 0)
        .unwrap();
    for request in &requests {
        running.ready(|| running.worker().lookup_spectrum(request));
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let scene = loop {
        observations.borrow_mut().clear();
        pending.set(false);
        let scene = build_scene_with_options(&case.project, at, 1.0, &mut cache, |_| None, options);
        if !pending.get() {
            break scene;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "completed preview lookups remain contended"
        );
        std::thread::yield_now();
    };
    assert_eq!(observations.borrow().len(), 9);
    assert_eq!(image_count(&scene), 9);
    let gpu = ct_render::headless_device().unwrap();
    let target = RenderTarget::new(&gpu.device, Case::SIZE);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    compositor.render(&scene, &target);
    let actual = target.read_rgba(&gpu.device, &gpu.queue);
    same(&actual, &expected(&case, at, &gpu), "actual worker preview");
    same(
        &actual,
        &ct_engine::export::render_frame(&case.project, at, Case::SIZE, Some(&gpu)).unwrap(),
        "preview and export",
    );
    running.finish();
    case.finish();
}

#[test]
fn an_audio_frame_for_a_different_raster_owner_cannot_supply_equal_id_visuals() {
    let case = Case::new(false);
    let other = case.project.clone();
    let manifest =
        ScopeManifest::new(Arc::new(case.project.clone()), ScopeLimits::default()).unwrap();
    let rejected = RefCell::new(Vec::new());
    let lookup = |request: VisualRequest<'_>| {
        assert!(
            request.source.is_err(),
            "a different raster owner must not receive accepted source data"
        );
        rejected
            .borrow_mut()
            .push((request.path.to_vec(), request.clip));
        // Even a callback supplying data cannot authorize a rejected owner.
        Some(VisualSignals::peak(ct_engine::audio_levels::StereoPeak(
            [1.0; 2],
        )))
    };
    let frame = AudioFrame::new(&manifest, &case.project, &lookup).unwrap();
    let wrong_window = [ct_draw::WaveformBucket {
        min: [-1.0; 2],
        max: [1.0; 2],
    }; 100];
    let wrong_spectrum = [[1.0; 32]; 2];
    let mut cache = SceneCache::new();
    let scene = build_scene_with_options(
        &other,
        Time::from_millis(1_300),
        1.0,
        &mut cache,
        |_| None,
        SceneOptions {
            audio_frame: Some(&frame),
            audio_levels: Some([1.0; 2]),
            audio_waveform: Some(&wrong_window),
            audio_spectrum: Some(&wrong_spectrum),
            ..Default::default()
        },
    );
    assert_eq!(
        rejected.borrow().len(),
        9,
        "every real visual observes the invalid owner"
    );
    assert_eq!(image_count(&scene), 0);
    case.finish();
}
