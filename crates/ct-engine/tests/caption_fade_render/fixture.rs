use ct_model::captions::CaptionFade;
use ct_model::{Project, Time};
use ct_render::{ImageData, Layer, LayerContent};

pub fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

pub fn project() -> Project {
    let mut project = Project::default();
    project.settings.canvas = [160, 120];
    project.settings.background = [16, 24, 32, 255];
    project
        .timeline
        .captions
        .add(ms(1000), ms(2000), "Fade".into());
    let cue = &mut project.timeline.captions.cues[0];
    cue.style.text.size = 20.0;
    cue.style.text.padding = 4.0;
    cue.style.text.color = [255, 255, 255, 220];
    cue.style.background = Some([64, 192, 96, 160]);
    cue.style.margin = 8.0;
    cue.fade = Some(CaptionFade::preset(ms(1000)));
    project.timeline.validate().unwrap();
    project
}

pub fn image(layer: &Layer) -> &ImageData {
    match &layer.content {
        LayerContent::PremultipliedImage(image) => image,
        other => panic!("expected a complete premultiplied caption, got {other:?}"),
    }
}

pub fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.000_001,
        "opacity {actual}, expected {expected}"
    );
}

pub fn same_pixels(actual: &[u8], expected: &[u8], label: &str) {
    assert_eq!(actual.len(), expected.len(), "{label}: byte count");
    let first = actual.iter().zip(expected).position(|(a, b)| a != b);
    assert!(first.is_none(), "{label}: first differing byte {first:?}");
}
