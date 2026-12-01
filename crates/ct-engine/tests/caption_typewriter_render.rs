//! Complete-layout grapheme reveal, shared source clocks and static text delivery.
use ct_engine::annotations::AnnotationCache;
use ct_engine::captions::{layers, plain_cues, static_output_omits_animation, subtitle_track};
use ct_engine::composition::build_scene;
use ct_engine::scene_cache::SceneCache;
use ct_model::captions::{CaptionFade, CaptionFormat, CaptionTypewriter};
use ct_model::{Animatable, Clip, ClipSource, Group, Project, Speed, Time};
use ct_render::{ImageData, Layer, LayerContent, Scene};

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn project() -> Project {
    let mut project = Project::default();
    project.settings.canvas = [240, 180];
    project.timeline.captions.add(
        ms(1000),
        ms(3000),
        "<i>Alpha beta gamma delta\nÁ 👩‍👩‍👧‍👦 🇩🇪 Z</i>".into(),
    );
    let cue = &mut project.timeline.captions.cues[0];
    cue.style.text.size = 18.0;
    cue.style.text.padding = 4.0;
    cue.style.margin = 4.0;
    cue.style.background = Some([15, 25, 35, 180]);
    cue.fade = Some(CaptionFade {
        opacity: Animatable::constant(0.4),
    });
    cue.typewriter = Some(CaptionTypewriter::preset(ms(2000)));
    project
}

fn image(layer: &Layer) -> &ImageData {
    let LayerContent::PremultipliedImage(image) = &layer.content else {
        panic!("caption raster")
    };
    image
}

#[test]
fn reveal_keeps_full_wrap_stack_background_fade_and_one_current_cache_entry() {
    let mut project = project();
    project
        .timeline
        .captions
        .add(ms(1000), ms(3000), "Other cue".into());
    let mut cache = AnnotationCache::new();
    let zero = layers(&project, ms(1000), 1.0, &mut cache);
    let partial = layers(&project, ms(1100), 1.0, &mut cache);
    let repeated = layers(&project, ms(1100) + Time(1), 1.0, &mut cache);
    let full = layers(&project, ms(1500), 1.0, &mut cache);
    for current in [&zero, &partial, &repeated, &full] {
        assert_eq!(current.len(), 2);
        assert_eq!(current[0].opacity, 0.4);
        assert_eq!(current[1].opacity, 1.0);
        for index in 0..2 {
            assert_eq!(
                current[index].transform, full[index].transform,
                "complete-cue layout/stack"
            );
            assert_eq!(
                (image(&current[index]).width, image(&current[index]).height),
                (image(&full[index]).width, image(&full[index]).height)
            );
        }
        assert_eq!(
            image(&current[1]).serial,
            image(&zero[1]).serial,
            "other cue does not rerasterize"
        );
    }
    assert_ne!(image(&zero[0]).rgba, image(&partial[0]).rgba);
    assert_ne!(image(&partial[0]).rgba, image(&full[0]).rgba);
    assert_ne!(image(&zero[0]).serial, image(&partial[0]).serial);
    assert_eq!(
        image(&partial[0]).serial,
        image(&repeated[0]).serial,
        "same boundary reuses its image"
    );
    assert_eq!(cache.len(), 2, "no growing progress-image list");
    let mut display_cue = project.timeline.captions.cues[0].clone();
    display_cue.text = "Alpha beta gamma delta\nÁ 👩‍👩‍👧‍👦 🇩🇪 Z".into();
    let mut background = display_cue.annotation(project.settings.canvas);
    background.text = None;
    assert_eq!(
        *image(&zero[0]).rgba,
        ct_draw::rasterize(&background, 1.0).unwrap().rgba,
        "zero reveal contains only the full unchanged background"
    );
    project.timeline.captions.cues[0].typewriter = None;
    let legacy = layers(&project, ms(1500), 1.0, &mut cache);
    assert_eq!(
        image(&legacy[0]).serial,
        image(&full[0]).serial,
        "full reveal is the exact legacy cached raster"
    );
    for scale in [0.75, 1.0, 2.0] {
        let plain = layers(&project, ms(1500), scale, &mut AnnotationCache::new());
        project.timeline.captions.cues[0].typewriter = Some(CaptionTypewriter::preset(ms(2000)));
        let complete = layers(&project, ms(1500), scale, &mut AnnotationCache::new());
        assert_eq!(image(&plain[0]).rgba, image(&complete[0]).rgba);
        assert_eq!(plain[0].transform, complete[0].transform);
        project.timeline.captions.cues[0].typewriter = None;
    }
    assert!(layers(&project, ms(3000), 1.0, &mut cache).is_empty());
}

fn nested_caption(scene: &Scene) -> &Layer {
    assert_eq!(scene.layers.len(), 1);
    assert_eq!(scene.layers[0].opacity, 0.5);
    let LayerContent::Composition(child) = &scene.layers[0].content else {
        panic!("nested scene")
    };
    assert_eq!(child.layers.len(), 1);
    &child.layers[0]
}

#[test]
fn nested_trimmed_double_speed_and_frozen_cues_reveal_on_the_original_source_clock() {
    let mut child = project();
    let cue = &mut child.timeline.captions.cues[0];
    cue.start = Time::ZERO;
    cue.end = ms(1000);
    cue.typewriter = Some(CaptionTypewriter::preset(ms(1000)));
    let mut outer = child.clone();
    outer.timeline = Project::default().timeline;
    let mut group = Clip::new(
        ms(3000),
        ms(400),
        ClipSource::Group(Box::new(Group::new(child.timeline.clone()))),
        ms(50),
        Some(ms(1000)),
    );
    group.speed = Speed::from_factor(2.0);
    group.transform.opacity.value = 0.5;
    outer.timeline.insert_clip(0, group).unwrap();
    let mut cache = SceneCache::new();
    for (root, source) in [(3000, 50), (3075, 200), (3175, 400)] {
        let expected = layers(&child, ms(source), 1.0, &mut AnnotationCache::new());
        let scene = build_scene(&outer, ms(root), 1.0, &mut cache, |_| None);
        let actual = nested_caption(&scene);
        assert_eq!(
            actual.opacity, 0.4,
            "cue fade remains independent of parent alpha"
        );
        assert_eq!(
            image(actual).rgba,
            image(&expected[0]).rgba,
            "root{root} -> source{source}"
        );
    }
    let wrapper = &mut outer.timeline.tracks[0].clips[0];
    wrapper.speed = Speed::STILL;
    wrapper.source_in = ms(200);
    let expected = layers(&child, ms(200), 1.0, &mut AnnotationCache::new());
    for root in [3000, 3200, 3399] {
        let scene = build_scene(&outer, ms(root), 1.0, &mut cache, |_| None);
        assert_eq!(
            image(nested_caption(&scene)).rgba,
            image(&expected[0]).rgba,
            "frozen source does not restart reveal"
        );
    }
}

#[test]
fn static_output_keeps_full_text_and_notice_respects_visible_nested_half_open_ranges() {
    let animated = project();
    let mut plain = animated.clone();
    plain.timeline.captions.cues[0].typewriter = None;
    for format in [CaptionFormat::Srt, CaptionFormat::WebVtt] {
        assert_eq!(
            animated.timeline.captions.export(format),
            plain.timeline.captions.export(format)
        );
    }
    let range = (ms(1000), ms(1200));
    assert_eq!(plain_cues(&animated, range), plain_cues(&plain, range));
    for codec in [
        ct_media::SubtitleCodec::Srt,
        ct_media::SubtitleCodec::MovText,
        ct_media::SubtitleCodec::Ass,
    ] {
        let actual = subtitle_track(&animated, range, codec);
        let expected = subtitle_track(&plain, range, codec);
        assert_eq!(actual.header, expected.header);
        assert_eq!(actual.cues.len(), 1);
        assert_eq!(
            (
                &actual.cues[0].text,
                actual.cues[0].start,
                actual.cues[0].end
            ),
            (
                &expected.cues[0].text,
                expected.cues[0].start,
                expected.cues[0].end
            )
        );
    }
    let mut child = animated.clone();
    child.timeline.captions.cues[0].fade = None;
    let mut outer = Project::default();
    outer
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ms(2000),
                ms(500),
                ClipSource::Group(Box::new(Group::new(child.timeline))),
                ms(1000),
                Some(ms(3000)),
            ),
        )
        .unwrap();
    assert!(!static_output_omits_animation(
        &outer,
        (Time::ZERO, ms(2000))
    ));
    assert!(static_output_omits_animation(&outer, (ms(2000), ms(2100))));
    assert!(!static_output_omits_animation(&outer, (ms(2500), ms(3000))));
    outer.timeline.tracks[0].hidden = true;
    assert!(!static_output_omits_animation(
        &outer,
        (Time::ZERO, ms(3000))
    ));
    outer.timeline.tracks[0].hidden = false;
    outer.timeline.tracks[0].clips[0].speed = Speed::STILL;
    assert!(static_output_omits_animation(&outer, (ms(2100), ms(2200))));
    outer.timeline.tracks[0].clips[0].source_in = ms(3000);
    assert!(!static_output_omits_animation(
        &outer,
        (Time::ZERO, ms(3000))
    ));
}
