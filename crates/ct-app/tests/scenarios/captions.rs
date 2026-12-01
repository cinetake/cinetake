use super::*;

pub fn flow() {
    use ct_app::ui::tools::Tool;
    use ct_model::Time;
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).state.active_tool = Tool::Captions;
    app(&mut h).settings.show_tools = true;
    h.run_idle();
    h.get_by_label("Add caption").click();
    h.run_idle();
    assert_eq!(app(&mut h).project().timeline.captions.cues.len(), 1);
    let before_import = app(&mut h).project().timeline.captions.clone();
    for (format, source) in [
        (
            ct_model::captions::CaptionFormat::Srt,
            "\u{feff}00:00:00,500 --> 00:00:02,500\r\nImported\r\n",
        ),
        (
            ct_model::captions::CaptionFormat::WebVtt,
            "WEBVTT\n\nintro\n00:00.500 --> 00:02.500 line:90%\nИмпорт\n",
        ),
    ] {
        ct_app::ui::captions::import_text(app(&mut h), source, format).unwrap();
        h.run_idle();
        assert_eq!(
            app(&mut h).project().timeline.captions.export(format),
            source
        );
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).project().timeline.captions, before_import);
    }
    h.get_by_label("Caption text").click();
    h.get_by_label("Caption text")
        .type_text(" multilingual Привет");
    h.run_idle();
    app(&mut h).finish_live_edit();
    let text = app(&mut h).project().timeline.captions.cues[0].text.clone();
    assert!(text.contains("Привет"));
    h.get_by_label("Bold").scroll_to_me();
    h.run_idle();
    h.get_by_label("Bold").click();
    h.run_idle();
    assert!(
        app(&mut h).project().timeline.captions.cues[0]
            .style
            .text
            .bold
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(
        !app(&mut h).project().timeline.captions.cues[0]
            .style
            .text
            .bold
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    app(&mut h).state.timeline.pixels_per_second = 120.0;
    h.run_idle();
    let label = format!("Caption: {text}");
    let from = h.get_by_label(&label).rect().center();
    drag_between(&mut h, from, from + egui::vec2(120.0, 0.0));
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline.captions.cues[0].start,
        Time::from_seconds(1.0)
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline.captions.cues[0].start,
        Time::ZERO
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    let from = h.get_by_label(&label).rect().right_center() - egui::vec2(2.0, 0.0);
    drag_between(&mut h, from, from + egui::vec2(120.0, 0.0));
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline.captions.cues[0].end,
        Time::from_seconds(4.0)
    );
    assert_eq!(
        app(&mut h).project().timeline.captions.cues[0].start,
        Time::from_seconds(1.0),
        "trimming the right edge keeps the left edge"
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline.captions.cues[0].end,
        Time::from_seconds(3.0)
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    let from = h.get_by_label(&label).rect().left_center() + egui::vec2(2.0, 0.0);
    drag_between(&mut h, from, from + egui::vec2(60.0, 0.0));
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline.captions.cues[0].start,
        Time::from_seconds(1.5)
    );
    assert_eq!(
        app(&mut h).project().timeline.captions.cues[0].end,
        Time::from_seconds(4.0)
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline.captions.cues[0].start,
        Time::from_seconds(1.0)
    );
    app(&mut h).state.playhead = Time::from_seconds(2.0);
    h.run_idle();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase9-captions-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    h.get_by_label("Delete caption").scroll_to_me();
    h.run_idle();
    h.get_by_label("Delete caption").click();
    h.run_idle();
    assert!(app(&mut h).project().timeline.captions.cues.is_empty());
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project().timeline.captions.cues.len(), 1);
}
