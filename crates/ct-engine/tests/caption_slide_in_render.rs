use ct_engine::{annotations::AnnotationCache, captions};
use ct_media::SubtitleCodec;
use ct_model::{Project, Time, captions::CaptionSlideIn};
use ct_render::LayerContent;

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

#[test]
fn caption_slide_in_stays_in_its_slot_and_static_output_retains_text() {
    let mut project = Project::default();
    project.settings.canvas = [640, 360];
    let track = &mut project.timeline.captions;
    let slide = track.add(ms(100), ms(1100), "Sliding cue".into());
    track.add(ms(100), ms(1100), "Stationary neighbor".into());

    let mut cache = AnnotationCache::default();
    let normal = captions::layers(&project, ms(100), 1.0, &mut cache);
    assert_eq!(normal.len(), 2);
    project.timeline.captions.cue_mut(slide).unwrap().slide_in =
        Some(CaptionSlideIn::preset(ms(1000)));
    let start = captions::layers(&project, ms(100), 1.0, &mut cache);
    let half = captions::layers(&project, ms(225), 1.0, &mut cache);
    let done = captions::layers(&project, ms(350), 1.0, &mut cache);

    let original = normal[0].transform;
    let offset = original.tx - start[0].transform.tx;
    assert!(offset > 20.0 && offset < 23.0);
    assert!(start[0].transform.tx >= 0.0);
    assert!((original.tx - half[0].transform.tx - offset / 2.0).abs() < 0.0001);
    for frame in [&start, &half, &done] {
        let moved = frame[0].transform;
        assert_eq!(
            (moved.a, moved.b, moved.c, moved.d, moved.ty),
            (original.a, original.b, original.c, original.d, original.ty)
        );
        assert_eq!(frame[1].transform, normal[1].transform);
        let LayerContent::PremultipliedImage(moving_raster) = &frame[0].content else {
            panic!("caption should keep its raster");
        };
        let LayerContent::PremultipliedImage(normal_raster) = &normal[0].content else {
            panic!("expected a caption raster");
        };
        assert_eq!(moving_raster.serial, normal_raster.serial);
    }
    assert_eq!(done[0].transform, original);

    let active = (ms(100), ms(350));
    assert!(captions::static_output_omits_animation(&project, active));
    assert!(!captions::static_output_omits_animation(
        &project,
        (ms(1100), ms(1500))
    ));
    let subtitles = captions::subtitle_track(&project, active, SubtitleCodec::Srt);
    assert_eq!(subtitles.cues[0].text, "Sliding cue");
    assert_eq!(subtitles.cues[0].start, Time::ZERO);
    assert_eq!(subtitles.cues[0].end, ms(250));
}
