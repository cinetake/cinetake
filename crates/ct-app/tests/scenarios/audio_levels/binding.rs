//! A local source renders through dispatch; an unassigned source stays unavailable.
use super::*;
use ct_model::annotation::AudioVisualizerSource;

pub(super) fn flow(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId, at: Time) {
    let track = app(h).project().timeline.tracks[0].id;
    let original = app(h).project().clone();
    let color = annotation(h, id).style.fill.unwrap();
    for (source, name) in [
        (AudioVisualizerSource::TrackPreMaster(track), "track"),
        (AudioVisualizerSource::Unbound, "unbound"),
    ] {
        app(h).edit("Generated visualizer source choice", |project| {
            let location = project.timeline.find(id).unwrap();
            let ClipSource::Annotation(value) =
                &mut project.timeline.tracks[location.track].clips[location.index].source
            else {
                unreachable!()
            };
            value.audio_source = source;
            Ok(())
        });
        app(h).state.playhead = at;
        run_until(h, |app| !app.composition_levels.is_waiting());
        h.run_idle();
        let bound = app(h).project().clone();
        app(h).state.selection.clear();
        h.run_idle();
        let rect = app(h).state.canvas.last_view;
        let image = h.render().expect("actual GPU preview");
        let mut painted = 0;
        for y in rect.top().ceil().max(0.0) as u32..(rect.bottom() as u32).min(image.height()) {
            for x in rect.left().ceil().max(0.0) as u32..(rect.right() as u32).min(image.width()) {
                let pixel = image.get_pixel(x, y);
                if (0..3).all(|channel| pixel[channel].abs_diff(color[channel]) < 10) {
                    painted += 1;
                }
            }
        }
        if source == AudioVisualizerSource::Unbound {
            assert_eq!(
                painted, 0,
                "Unbound cannot borrow the previously known signal"
            );
        } else {
            assert!(painted > 100, "a valid local source must render real bars");
            assert_bars(h, rect, color, true);
        }
        app(h).state.selection = vec![id];
        for (language, suffix) in [
            (Language::English, "en"),
            (Language::German, "de"),
            (Language::Russian, "ru"),
        ] {
            let ctx = h.ctx.clone();
            app(h).set_language(&ctx, Some(language));
            h.run_idle();
            h.get_by_role_and_label(
                egui::accesskit::Role::ComboBox,
                &ct_i18n::tr("audio-source-select"),
            )
            .scroll_to_me();
            h.run_idle();
            assert!(
                h.query_by_label(&ct_i18n::tr("audio-levels-source"))
                    .is_none()
            );
            if source == AudioVisualizerSource::Unbound {
                assert!(
                    h.query_all_by_label(&ct_i18n::tr("audio-source-unavailable"))
                        .next()
                        .is_some()
                );
            } else {
                assert!(
                    h.query_all_by_label(&ct_i18n::tr("audio-source-unavailable"))
                        .next()
                        .is_none()
                );
            }
            screenshot(h, &format!("phase13-audio-source-dispatch-{name}-{suffix}"));
        }
        let validation = ct_engine::export::validate_visual_audio_sources(&bound);
        if source == AudioVisualizerSource::Unbound {
            assert!(matches!(
                validation,
                Err(ct_engine::export::ExportError::AudioSourceUnavailable)
            ));
        } else {
            assert!(
                validation.is_ok(),
                "a valid local source is now exportable: {validation:?}"
            );
        }
        assert_eq!(
            app(h).project(),
            &bound,
            "rendering and status must not alter the saved binding"
        );
        app(h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(
            app(h).project(),
            &original,
            "one Undo restores the complete original annotation"
        );
        let ctx = h.ctx.clone();
        app(h).set_language(&ctx, Some(Language::English));
        ready(h, at);
        app(h).state.selection.clear();
        h.run_idle();
        let rect = app(h).state.canvas.last_view;
        assert_bars(h, rect, color, true);
    }
    app(h).state.selection = vec![id];
}
