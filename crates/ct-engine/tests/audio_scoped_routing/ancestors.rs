use super::*;
use ct_model::audio::Compressor;

fn owner(fixture: &Fixture, descendant_gain: f32) -> (Project, TrackId, ClipId) {
    let mut owner = support::wrap(fixture.project());
    owner.timeline.tracks[0].volume = 32.0;
    owner.timeline.tracks[0].clips[0].audio.volume.value = descendant_gain;
    let target = owner.timeline.tracks[0].id;
    let annotation = add_visual(
        &mut owner.timeline,
        1,
        PayloadMode::Waveform,
        Binding::TrackPreMaster(target),
    );
    (owner, target, annotation)
}

#[test]
fn local_bus_excludes_ancestor_processing_and_freeze_but_includes_descendant_gain() {
    let fixture = Fixture::new(2);
    let file = fixture.project().media[0].path.clone();
    let (reference, target, _) = owner(&fixture, 0.5);
    let expected = oracle::expected(&bus_pcm(Arc::new(reference), target, 10));
    near(
        expected[9].window[99].max,
        [2.0, 0.5],
        "pre-master positive sentinel",
    );
    near(
        expected[9].window[99].min,
        [-2.0, -0.5],
        "pre-master negative sentinel",
    );
    for variant in 0..6 {
        let descendant_gain = if variant == 5 { 0.25 } else { 0.5 };
        let (owner, target, annotation) = owner(&fixture, descendant_gain);
        let mut middle = support::wrap(owner);
        let inner = middle.timeline.tracks[0].clips[0].id;
        // This is also ancestor processing, not a descendant of the bound owner.
        middle.timeline.tracks[0].clips[0].audio.volume.value =
            if variant == 1 { 0.125 } else { 1.0 };
        let mut root = support::wrap(middle);
        let outer = root.timeline.tracks[0].clips[0].id;
        let wrapper = &mut root.timeline.tracks[0].clips[0];
        let at = match variant {
            1 => {
                wrapper.audio.volume.value = 0.125;
                wrapper.audio.effects.compressor = Some(Compressor {
                    threshold_db: -18.0,
                    ratio: 10.0,
                    attack_ms: 1.0,
                    release_ms: 1_800.0,
                    makeup_db: 0.0,
                    knee_db: 0.0,
                });
                Time::from_millis(100)
            }
            2 => Time::from_millis(100),
            3 => {
                wrapper.start = Time::from_seconds(1.0);
                wrapper.source_in = Time::from_millis(50);
                wrapper.speed = Speed::from_factor(0.5);
                Time::from_millis(1_100)
            }
            4 => {
                wrapper.source_in = Time::from_millis(100);
                wrapper.speed = Speed::STILL;
                Time::from_millis(700)
            }
            _ => Time::from_millis(100),
        };
        root.timeline.tracks[0].muted = variant == 2;
        let root = Arc::new(root);
        root.timeline.validate().unwrap();
        let mut composition = LevelEvaluator::new(root.clone(), 120).unwrap();
        let ordinary = composition.evaluate(at, || false).unwrap().0;
        match variant {
            0 => near(
                ordinary,
                [1.0, 0.25],
                "ordinary composition is master-limited",
            ),
            3 => assert!(
                ordinary[0] > 0.2 && ordinary[0] <= 1.000_003 && ordinary[1] > 0.0,
                "retimed composition must remain audible and master-limited"
            ),
            1 => assert!(
                ordinary[0] < 0.1,
                "ancestor gain/effect control must be audible"
            ),
            2 | 4 => near(
                ordinary,
                [0.0; 2],
                "muted/frozen ancestor silences the root",
            ),
            _ => near(ordinary, [1.0, 0.25], "changed descendant reaches the root"),
        }
        let manifest = Arc::new(ScopeManifest::new(root, ScopeLimits::default()).unwrap());
        let scope = [outer, inner];
        let mut evaluator = ScopedEvaluator::new(manifest.clone(), local(&scope, target)).unwrap();
        let request = source(&manifest, &scope, annotation, at);
        assert_eq!(request.time(), Time::from_millis(100));
        let window = evaluator.evaluate_window(&request, || false).unwrap();
        if variant == 5 {
            near(
                window[99].max,
                [1.0, 0.25],
                "descendant gain is inside the bound bus",
            );
            near(
                window[99].min,
                [-1.0, -0.25],
                "descendant negative gain control",
            );
        } else {
            envelope_oracle::assert_window(
                &window,
                &expected[9].window,
                "ancestor processing stays outside the local bus",
            );
        }
        if variant == 4 {
            let held = source(&manifest, &scope, annotation, Time::from_millis(1_100));
            assert_eq!(held.time(), request.time());
            assert_eq!(evaluator.evaluate_window(&held, || false).unwrap(), window);
            assert_eq!(evaluator.completed_buckets(), 10);
        }
    }
    cleanup(fixture, &file);
}
