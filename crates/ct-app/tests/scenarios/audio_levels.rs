//! Visible stereo bars through real drawer, properties and all preview callers.
use super::*;
use ct_app::composition_levels::Status;
use ct_app::ui::{annotations, camera, quick_layout};
use ct_model::{ClipId, ClipSource, Time};

#[path = "audio_levels/binding.rs"]
mod binding;

fn annotation(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId) -> ct_model::Annotation {
    let ClipSource::Annotation(value) = &app(h).project().timeline.clip(id).unwrap().source else {
        panic!("selected bars must remain editable");
    };
    value.as_ref().clone()
}

fn ready(h: &mut Harness<'static, Option<EditorApp>>, time: Time) -> [f32; 2] {
    app(h).state.playhead = time;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        h.run_steps(1);
        let ctx = h.ctx.clone();
        match app(h).audio_level_status(&ctx, time) {
            Status::Ready(levels) => {
                h.run_idle();
                return levels;
            }
            Status::Pending if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(5))
            }
            other => panic!("visible composition never became ready: {other:?}"),
        }
    }
}

/// Count actual filled pixels in each half of a composition view, not the drawer.
fn assert_bars(
    h: &mut Harness<'static, Option<EditorApp>>,
    rect: egui::Rect,
    color: [u8; 4],
    left_taller: bool,
) {
    let image = h.render().expect("actual GPU preview");
    let mut counts = [0usize; 2];
    for y in (rect.top().ceil().max(0.0) as u32)..(rect.bottom() as u32).min(image.height()) {
        for x in (rect.left().ceil().max(0.0) as u32)..(rect.right() as u32).min(image.width()) {
            let pixel = image.get_pixel(x, y);
            if (0..3).all(|channel| pixel[channel].abs_diff(color[channel]) < 10) {
                counts[usize::from(x as f32 > rect.center().x)] += 1;
            }
        }
    }
    let (taller, shorter) = if left_taller {
        (counts[0], counts[1])
    } else {
        (counts[1], counts[0])
    };
    assert!(
        shorter > 100 && taller as f64 > shorter as f64 * 1.15,
        "actual bars must follow the current stereo mix: {counts:?}, left_taller={left_taller}"
    );
}

pub fn flow() {
    // Generated signal only. This constructor never opens an audio output device.
    let source = generate_fixture(
        "phase13-bars-stereo.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "aevalsrc=if(lt(t\\,0.9)\\,0.125\\,0.03125)*sin(2*PI*1000*t)|if(lt(t\\,0.9)\\,0.03125\\,0.125)*sin(2*PI*750*t):s=48000:d=2",
            "-c:a",
            "pcm_f32le",
        ],
    );
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    app(&mut h).edit("Generated level fixture", |p| {
        p.settings.canvas = [640, 360];
        Ok(())
    });
    app(&mut h).import_files(vec![source]);
    run_until(&mut h, |a| !a.project().media.is_empty());
    let media = app(&mut h).project().media[0].id;
    app(&mut h).add_media_to_timeline(media, 0, Time::ZERO);
    app(&mut h).state.active_tool = ct_app::ui::tools::Tool::Annotations;
    h.run_idle();
    h.get_by_label_contains("Audio visualizers").click();
    h.run_idle();
    let before = app(&mut h).project().clone();
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Stereo level bars")
        .click();
    h.run_idle();
    let id = app(&mut h).state.selection[0];
    assert!(matches!(
        annotation(&mut h, id).kind,
        ct_model::annotation::AnnotationKind::AudioLevelBars
    ));
    let with_bars = app(&mut h).project().clone();
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).project(),
        &before,
        "drawer insertion is one Undo step"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &with_bars);
    app(&mut h).state.selection = vec![id];
    let original = annotation(&mut h, id);
    h.run_idle();
    h.get_by_role_and_label(egui::accesskit::Role::SpinButton, "Width")
        .scroll_to_me();
    h.run_idle();
    let from = h
        .get_by_role_and_label(egui::accesskit::Role::SpinButton, "Width")
        .rect()
        .center();
    drag_between(&mut h, from, from + egui::vec2(32.0, 0.0));
    h.run_idle();
    let resized = annotation(&mut h, id);
    assert_ne!(resized.size, original.size);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        annotation(&mut h, id),
        original,
        "one width gesture is one Undo step"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(annotation(&mut h, id), resized);
    assert!(!annotations::commands::Command::AddText.enabled(app(&mut h)));
    assert!(!annotations::commands::Command::ToggleSketch.enabled(app(&mut h)));
    let early = Time::from_seconds(0.2);
    let late = Time::from_seconds(1.2);
    let levels = ready(&mut h, early);
    assert!((levels[0] - 0.125).abs() < 0.001 && (levels[1] - 0.03125).abs() < 0.001);
    let color = resized.style.fill.unwrap();
    app(&mut h).state.selection.clear();
    h.run_idle();
    let rect = app(&mut h).state.canvas.last_view;
    assert_bars(&mut h, rect, color, true);
    ready(&mut h, late);
    let rect = app(&mut h).state.canvas.last_view;
    assert_bars(&mut h, rect, color, false);
    ready(&mut h, early);
    app(&mut h).state.selection = vec![id];
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase13-stereo-bars-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    binding::flow(&mut h, id, early);
    app(&mut h).state.selection.clear();
    h.key_press(Key::F11);
    h.run_idle();
    let rect = app(&mut h).state.fullscreen_preview.last_rect.unwrap();
    assert_bars(&mut h, rect, color, true);
    h.key_press(Key::Escape);
    h.run_idle();
    camera::Command::Enable.execute(app(&mut h));
    camera::open(app(&mut h));
    h.run_idle();
    let rect = h.get_by_label(&ct_i18n::tr("camera-overview")).rect();
    assert_bars(&mut h, rect, color, true);
    quick_layout::open(app(&mut h), id, None);
    h.run_steps(3);
    ready(&mut h, late);
    let rect = h.get_by_label(&ct_i18n::tr("quick-layout-preview")).rect();
    assert_bars(&mut h, rect, color, true); // Still captured at early, despite the main playhead.
    app(&mut h).refresh_audio_levels();
    h.run_idle();
    assert!(
        h.query_by_label(&ct_i18n::tr("audio-levels-stale"))
            .is_some()
    );
    h.get_by_label(&ct_i18n::tr("audio-levels-layout-refresh"))
        .click();
    h.run_idle();
    let rect = h.get_by_label(&ct_i18n::tr("quick-layout-preview")).rect();
    assert_bars(&mut h, rect, color, false);
    h.get_by_label(&ct_i18n::tr("quick-layout-skip")).click();
    h.run_idle();
    // The same tile is discoverable and inserts through the command palette.
    let count = app(&mut h).project().timeline.clips_recursive().len();
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    app(&mut h).state.palette.as_mut().unwrap().query = "Stereo level bars".into();
    h.run_idle();
    h.key_press(Key::Enter);
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline.clips_recursive().len(),
        count + 1
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline.clips_recursive().len(),
        count
    );
}
