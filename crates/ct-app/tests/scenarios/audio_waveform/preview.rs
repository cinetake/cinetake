use super::*;

pub(super) fn ready(h: &mut Harness<'static, Option<EditorApp>>, time: Time, positive_left: bool) {
    app(h).state.playhead = time;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        h.run_steps(1);
        let ctx = h.ctx.clone();
        match app(h).audio_level_status(&ctx, time) {
            Status::ReadyWaveform { levels, window } => {
                let expected = if positive_left {
                    [0.75, -0.5]
                } else {
                    [-0.75, 0.5]
                };
                assert_eq!(window[99].min, expected);
                assert_eq!(window[99].max, expected);
                assert_eq!(
                    levels,
                    [0.75, 0.5],
                    "same peak cannot replace signed history"
                );
                h.run_idle();
                return;
            }
            Status::Pending if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            other => panic!("visible waveform never became ready: {other:?}"),
        }
    }
}

/// Inspect the newest columns of the actual GPU composition, outside selection
/// handles. Opposite DC polarities move the two traces in opposite directions.
/// Hue contrast admits antialias coverage; no exact lossy screenshot match.
pub(super) fn assert_polarity(
    h: &mut Harness<'static, Option<EditorApp>>,
    rect: egui::Rect,
    positive_left: bool,
) {
    let image = h.render().expect("actual GPU preview");
    let mut counts = [0usize; 2];
    let mut sum_y = [0.0f64; 2];
    for y in (rect.top().ceil().max(0.0) as u32)..(rect.bottom() as u32).min(image.height()) {
        let normalized_y = (y as f32 - rect.top()) / rect.height();
        if !(0.05..0.95).contains(&normalized_y) {
            continue;
        }
        let lane = usize::from(normalized_y > 0.5);
        for x in ((rect.left() + rect.width() * 0.82).ceil().max(0.0) as u32)
            ..((rect.left() + rect.width() * 0.94) as u32).min(image.width())
        {
            let pixel = image.get_pixel(x, y);
            // The preset's purple fill over the neutral composition background.
            if i16::from(pixel[2]) - i16::from(pixel[1]) > 20
                && i16::from(pixel[0]) - i16::from(pixel[1]) > 3
            {
                counts[lane] += 1;
                sum_y[lane] += f64::from(normalized_y);
            }
        }
    }
    assert!(
        counts.iter().all(|n| *n > 8),
        "both real stereo traces must be visible: {counts:?}"
    );
    let means = [sum_y[0] / counts[0] as f64, sum_y[1] / counts[1] as f64];
    if positive_left {
        assert!(
            means[0] < 0.32 && means[1] > 0.70,
            "signed early traces: {means:?}"
        );
    } else {
        assert!(
            means[0] > 0.32 && means[1] < 0.70,
            "signed late traces: {means:?}"
        );
    }
}
