use super::*;

/// A decoder/texture assertion alone cannot prove that the canvas paints an image.
/// Match independently decoded saturated source colors only in the central canvas,
/// away from the media-bin thumbnail, toolbar and timeline.
pub(super) fn check(h: &mut Harness<'static, Option<EditorApp>>) {
    let (path, at) = {
        let app = app(h);
        let preview = app.preview.as_ref().unwrap();
        (
            app.root_project()
                .media(preview.media)
                .unwrap()
                .path
                .clone(),
            preview.player().position(),
        )
    };
    let colors = {
        let mut decoder = ct_media::VideoDecoder::open(&path, Some(0)).unwrap();
        let source = decoder.frame_at(at).unwrap().unwrap();
        assert_eq!([source.width, source.height], [1600, 900]);
        let mut colors = Vec::new();
        for y in [100, 300] {
            for x in [100, 300, 500, 700, 900, 1100, 1300, 1500] {
                let color = source.pixel(x, y);
                let high = *color[..3].iter().max().unwrap();
                let low = *color[..3].iter().min().unwrap();
                if high > 160 && high - low > 100 && !colors.contains(&color) {
                    colors.push(color);
                }
            }
        }
        assert!(
            colors.len() >= 3,
            "the synthetic video must supply distinct saturated colors"
        );
        colors
    };
    let image = h.render().expect("actual proxy canvas GPU frame");
    let (width, height) = image.dimensions();
    // The flow fixes its window at 3200 x 2000 and pixels_per_point = 1. The region
    // stays inside the central picture, never over the left thumbnail or tracks.
    assert_eq!([width, height], [3200, 2000]);
    let mut matches = vec![0_usize; colors.len()];
    for (_, _, pixel) in image.enumerate_pixels().filter(|(x, y, _)| {
        (width / 2..width * 3 / 4).contains(x) && (height / 8..height / 2).contains(y)
    }) {
        if let Some(index) = colors.iter().position(|color| {
            pixel
                .0
                .iter()
                .zip(color)
                .all(|(actual, expected)| actual.abs_diff(*expected) <= 4)
        }) {
            matches[index] += 1;
        }
    }
    let total: usize = matches.iter().sum();
    assert!(
        total > 5_000,
        "the central canvas must paint generated proxy pixels: {total}"
    );
    assert!(
        matches.iter().filter(|count| **count > 1_000).count() >= 2,
        "two distinct source colors must cover the canvas: {matches:?}"
    );
}
