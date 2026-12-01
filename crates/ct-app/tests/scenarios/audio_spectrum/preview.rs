use super::*;

pub(super) fn ready(h: &mut Harness<'static, Option<EditorApp>>, time: Time, early: bool) {
    app(h).state.playhead = time;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        h.run_steps(1);
        let ctx = h.ctx.clone();
        match app(h).audio_level_status(&ctx, time) {
            Status::ReadySpectrum {
                levels,
                window,
                spectrum: Some(spectrum),
            } => {
                let expected = if early { [16, 20] } else { [24, 31] };
                for channel in 0..2 {
                    let dominant = spectrum[channel]
                        .iter()
                        .enumerate()
                        .max_by(|(_, a), (_, b)| a.total_cmp(b))
                        .unwrap()
                        .0;
                    assert_eq!(dominant, expected[channel]);
                    let last = window.last().unwrap();
                    assert_eq!(
                        levels[channel],
                        last.min[channel].abs().max(last.max[channel].abs())
                    );
                }
                h.run_idle();
                return;
            }
            Status::Pending if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            other => panic!("visible spectrum never became ready: {other:?}"),
        }
    }
}

fn purple(pixel: &image::Rgba<u8>) -> bool {
    i16::from(pixel[2]) - i16::from(pixel[1]) > 20 && i16::from(pixel[0]) - i16::from(pixel[1]) > 3
}

pub(super) fn assert_blank(h: &mut Harness<'static, Option<EditorApp>>, rect: egui::Rect) {
    let image = h.render().expect("actual GPU warm-up preview");
    let rect = rect.shrink(4.0);
    let mut count = 0;
    for y in (rect.top().ceil().max(0.0) as u32)..(rect.bottom() as u32).min(image.height()) {
        for x in (rect.left().ceil().max(0.0) as u32)..(rect.right() as u32).min(image.width()) {
            count += usize::from(purple(image.get_pixel(x, y)));
        }
    }
    assert_eq!(
        count, 0,
        "warm-up must not reuse the previous visible spectrum"
    );
}

/// The thumbnail must contain illustrative bars, not merely a hovered tile edge.
pub(super) fn assert_thumbnail(h: &mut Harness<'static, Option<EditorApp>>, rect: egui::Rect) {
    let image = h.render().expect("actual GPU annotation thumbnail");
    let rect = rect.shrink(12.0);
    let mut count = 0;
    for y in (rect.top().ceil().max(0.0) as u32)..(rect.bottom() as u32).min(image.height()) {
        for x in (rect.left().ceil().max(0.0) as u32)..(rect.right() as u32).min(image.width()) {
            count += usize::from(purple(image.get_pixel(x, y)));
        }
    }
    assert!(
        count > 100,
        "illustrative spectrum thumbnail is blank: {count}"
    );
}

/// Actual offscreen GPU pixels must put independent channel peaks in the expected
/// frequency columns. The fixed centered 640x240 annotation sits in a 640x360
/// composition; the low/high frequency change keeps each channel's level equal.
pub(super) fn assert_spectrum(
    h: &mut Harness<'static, Option<EditorApp>>,
    rect: egui::Rect,
    early: bool,
) {
    let image = h.render().expect("actual GPU spectrum preview");
    let mut counts = [[0usize; 32]; 2];
    for y in (rect.top().ceil().max(0.0) as u32)..(rect.bottom() as u32).min(image.height()) {
        let v = (y as f32 - rect.top()) / rect.height();
        let lane = if (0.20..0.46).contains(&v) {
            0
        } else if (0.56..0.82).contains(&v) {
            1
        } else {
            continue;
        };
        for x in (rect.left().ceil().max(0.0) as u32)..(rect.right() as u32).min(image.width()) {
            let u = (x as f32 - rect.left()) / rect.width();
            if !(0.004..0.996).contains(&u) {
                continue;
            }
            if purple(image.get_pixel(x, y)) {
                counts[lane][(u * 32.0) as usize] += 1;
            }
        }
    }
    let expected = if early { [16, 20] } else { [24, 31] };
    for (channel, row) in counts.iter().enumerate() {
        let (dominant, count) = row
            .iter()
            .enumerate()
            .max_by_key(|(_, count)| *count)
            .unwrap();
        assert!(
            *count > 8,
            "spectrum lane {channel} must contain actual pixels: {row:?}"
        );
        assert_eq!(
            dominant, expected[channel],
            "lane {channel}, early={early}: {row:?}"
        );
    }
}
