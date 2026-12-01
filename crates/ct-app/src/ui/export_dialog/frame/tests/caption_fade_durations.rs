//! Real command dispatch, PNG staging, encoding and decoding at fixed source times.

use super::*;
use ct_engine::composition::build_scene;
use ct_engine::scene_cache::SceneCache;
use ct_model::captions::CaptionFade;
use ct_model::{Clip, ClipSource, Group, Speed};
use ct_render::{Compositor, GpuContext, LayerContent, RenderTarget};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn project(animated: bool) -> Project {
    let mut child = Project::default();
    child.settings.canvas = [160, 120];
    child.settings.background = [16, 24, 32, 255];
    child
        .timeline
        .captions
        .add(Time::ZERO, ms(1000), "Edges".into());
    let cue = &mut child.timeline.captions.cues[0];
    cue.style.text.size = 20.0;
    cue.style.text.color = [255, 255, 255, 220];
    cue.style.background = Some([64, 192, 96, 160]);
    cue.style.margin = 8.0;
    cue.fade = animated.then(|| CaptionFade::with_durations(ms(1000), ms(500), ms(100)).unwrap());
    let mut root = child.clone();
    root.timeline = Project::default().timeline;
    let mut wrapper = Clip::new(
        ms(2000),
        ms(425),
        ClipSource::Group(Box::new(Group::new(child.timeline))),
        ms(125),
        Some(ms(1000)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    wrapper.transform.opacity.value = 0.6;
    root.timeline.insert_clip(0, wrapper).unwrap();
    root.timeline.validate().unwrap();
    root
}

fn expected(time: Time, alpha: f32, gpu: &GpuContext) -> Vec<u8> {
    let mut scene = build_scene(&project(false), time, 1.0, &mut SceneCache::new(), |_| None);
    assert_eq!(scene.layers.len(), 1);
    assert_eq!(scene.layers[0].opacity, 0.6);
    let LayerContent::Composition(child) = &mut scene.layers[0].content else {
        panic!("group")
    };
    assert_eq!(child.layers.len(), 1);
    child.layers[0].opacity = alpha;
    let target = RenderTarget::new(&gpu.device, [160, 120]);
    Compositor::new(&gpu.device, &gpu.queue).render(&scene, &target);
    target.read_rgba(&gpu.device, &gpu.queue)
}

#[test]
fn frame_command_encodes_asymmetric_caption_entry_and_exit_from_fixed_nested_time() {
    let directory = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let gpu = ct_render::headless_device().unwrap();
    // Child time = 125 + 2 * (root - 2000) ms. The expected alpha is
    // independent piecewise arithmetic: entry 325/500 and exit (1000-925)/100.
    for (name, time, alpha) in [("entry", ms(2100), 0.65), ("exit", ms(2400), 0.75)] {
        let reference = expected(time, alpha, &gpu);
        assert!(
            reference != expected(time, 0.0, &gpu),
            "reference contains visible ink"
        );
        assert!(
            reference != expected(time, 1.0, &gpu),
            "reference has partial opacity"
        );
        let mut app = ui_fixture::app(&ctx);
        app.doc = crate::document::Document::new(project(true), None);
        app.state.playhead = time;
        let path = directory.path().join(format!("asymmetric-{name}.png"));
        assert!(start_frame(&ctx, &mut app, path.clone()));
        // The accepted frame command must not read a later document/playhead.
        app.doc = crate::document::Document::new(Project::default(), None);
        app.state.playhead = Time::ZERO;
        let result = app
            .state
            .export_run
            .as_ref()
            .unwrap()
            .done
            .recv_timeout(Duration::from_secs(30))
            .expect("actual PNG worker finished");
        assert_eq!(result, Ok(()));
        let png = image::open(&path).unwrap().into_rgba8();
        assert_eq!(png.dimensions(), (160, 120));
        assert_eq!(png.as_raw().len(), reference.len());
        let different = png
            .as_raw()
            .iter()
            .zip(&reference)
            .position(|(actual, expected)| actual != expected);
        assert!(
            different.is_none(),
            "{name} PNG: first differing byte {different:?}"
        );
    }
    assert_eq!(
        std::fs::read_dir(directory.path()).unwrap().count(),
        2,
        "completed commands leave exactly their two PNG files, no staging files"
    );
}
