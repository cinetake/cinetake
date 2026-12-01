use super::*;
use ct_model::{Time, audio::db_to_gain};
use egui::Pos2;

// Measure actual opaque raster samples, including stroke antialiasing.
fn luminance(rgb: [u8; 4]) -> f32 {
    let linear = |channel: u8| {
        let s = f32::from(channel) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
}

fn contrast(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn line_against_backdrop(image: &image::RgbaImage, position: Pos2) -> (f32, f32) {
    let x = position.x.floor() as u32;
    let y = position.y.floor() as u32;
    let luma = |x: u32, y: u32| luminance(image.get_pixel(x, y).0);
    let mut worst = f32::INFINITY;
    // Check eight neighboring columns. Each can use its strongest stroke sample,
    // so a readable contrasting outline can pass as well as a solid stroke.
    for column in x..x + 8 {
        let background = luma(column, y - 5);
        let best = (y - 2..=y + 2)
            .map(|row| contrast(luma(column, row), background))
            .fold(1.0, f32::max);
        worst = worst.min(best);
    }
    (worst, luma(x, y - 5))
}

fn check(theme: ThemeChoice) {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let path = generate_fixture(
        "envelope-contrast-silence-then-tone.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            r"aevalsrc=0.94*sin(2*PI*440*t)*gte(t\,2):s=48000:d=4",
            "-c:a",
            "pcm_s16le",
        ],
    );
    let mut h = harness_with_playback(Language::English, theme, false);
    h.run_idle();
    app(&mut h).import_files(vec![path]);
    run_until(&mut h, |a| {
        a.media
            .entries()
            .first()
            .is_some_and(|e| e.waveform.is_some())
    });
    let a = app(&mut h);
    let id = a.project().media[0].id;
    let count = a.project().timeline.tracks.len();
    let track = count - 1;
    let clip = a.add_media_to_timeline(id, track, Time::ZERO).unwrap();
    a.edit("Generated audio envelope", |p| {
        let t = &mut p.timeline.tracks[track];
        t.set_display_height(180);
        t.clips[0].audio.volume.value = db_to_gain(-12.0);
        Ok(())
    })
    .unwrap();
    a.state.timeline.request_fit();
    a.state.selection = vec![clip];
    h.remove_cursor();
    h.run_idle();
    let a = app(&mut h);
    // -12 dB is the middle of the lane. In the first half the stroke lies on
    // the plain fill; in the second half the tall generated peaks run behind it.
    let quiet = a
        .state
        .timeline
        .screen_pos(Time::from_seconds(1.0), track, count);
    let loud = a
        .state
        .timeline
        .screen_pos(Time::from_seconds(3.0), track, count);
    let before = a.root_project().clone();
    let history = a.doc.editor.undo_id();
    let image = h.render().expect("actual timeline render");
    let (plain, plain_bg) = line_against_backdrop(&image, quiet);
    let (wave, wave_bg) = line_against_backdrop(&image, loud);
    eprintln!("{theme:?} envelope contrast: plain={plain:.2}, waveform={wave:.2}");
    assert!(
        contrast(plain_bg, wave_bg) > 1.5,
        "fixture must render distinct clip fill and waveform behind the envelope: {plain_bg} vs {wave_bg}"
    );
    assert!(
        plain >= 3.0 && wave >= 3.0,
        "{theme:?} envelope must have 3:1 contrast across clip fill ({plain:.2}) and waveform ({wave:.2})"
    );
    screenshot(&mut h, &format!("phase13-audio-envelope-{theme:?}"));
    double_click_at(&mut h, loud);
    let a = app(&mut h);
    let keys = &a
        .project()
        .timeline
        .clip(clip)
        .unwrap()
        .audio
        .volume
        .keyframes;
    assert_eq!(keys.len(), 1, "the visible line is the editable envelope");
    assert!((keys[0].time.as_seconds() - 3.0).abs() < 0.05);
    assert_eq!(a.state.timeline.envelope.selected, Some((clip, 0)));
    a.state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}

#[test]
fn light_theme_envelope_is_readable_and_editable() {
    check(ThemeChoice::Light);
}

#[test]
fn dark_theme_envelope_is_readable_and_editable() {
    check(ThemeChoice::Dark);
}
