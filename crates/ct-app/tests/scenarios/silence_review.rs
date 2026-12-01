//! Visible source review with generated PCM and no playback or capture device.
use super::*;
use ct_app::silence_review::{self, Phase};
use ct_model::Time;

#[path = "silence_review/fixture.rs"]
pub(super) mod fixture;

fn history(a: &EditorApp) -> (Option<u64>, u64, bool, String) {
    (
        a.doc.editor.undo_id(),
        a.doc.editor.revision(),
        a.doc.is_dirty(),
        a.root_project().to_json(None).unwrap(),
    )
}

fn row(start_ms: u64, end_ms: u64) -> String {
    ct_i18n::tr!(
        "silence-select-range",
        start = Time::from_millis(start_ms as i64).clock(),
        end = Time::from_millis(end_ms as i64).clock()
    )
}

pub fn flow() {
    let fixture = fixture::Fixture::new();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let (project, id) = fixture.project();
    {
        let a = app(&mut h);
        a.doc = ct_app::document::Document::new(project, None);
        a.media.reset_for(a.doc.root_project());
        a.state.selection = vec![id];
        a.state.active_tool = ct_app::ui::tools::Tool::AudioFx;
        a.settings.show_tools = true;
        a.silence_review.settings = silence_review::Settings {
            threshold_db: -40.0,
            minimum_ms: 200,
            padding_ms: 100,
        };
    }
    run_until(&mut h, |a| {
        a.media
            .get(ct_model::MediaId(1))
            .is_some_and(|entry| entry.waveform.is_some())
    });
    h.run_idle();
    let before = history(app(&mut h));
    h.get_by_label(&ct_i18n::tr("silence-analyze"))
        .scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(
        egui::accesskit::Role::Button,
        &ct_i18n::tr("silence-analyze"),
    )
    .click();
    run_until(&mut h, |a| a.silence_review.phase() != Phase::Pending);
    assert_eq!(app(&mut h).silence_review.phase(), Phase::Ready);
    assert_eq!(
        app(&mut h).silence_review.ranges(),
        &[
            Time::from_millis(5_000)..Time::from_millis(5_200),
            Time::from_millis(5_800)..Time::from_millis(6_000),
        ]
    );
    h.get_by_role_and_label(egui::accesskit::Role::Button, &row(5_800, 6_000))
        .scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(egui::accesskit::Role::Button, &row(5_800, 6_000))
        .click();
    h.run_idle();
    assert_eq!(
        app(&mut h).state.timeline.range,
        Some((Time::from_millis(5_800), Time::from_millis(6_000)))
    );
    assert_eq!(app(&mut h).state.playhead, Time::from_millis(5_800));
    assert_eq!(history(app(&mut h)), before);
    assert!(!app(&mut h).player.is_playing());
    assert!(app(&mut h).preview.is_none());
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        // Re-run through each language's actual button so newly sized result
        // rows are revealed in the outer drawer, not just its nested list.
        h.get_by_role_and_label(
            egui::accesskit::Role::Button,
            &ct_i18n::tr("silence-analyze"),
        )
        .scroll_to_me();
        h.run_idle();
        h.get_by_role_and_label(
            egui::accesskit::Role::Button,
            &ct_i18n::tr("silence-analyze"),
        )
        .click();
        run_until(&mut h, |a| a.silence_review.phase() != Phase::Pending);
        h.run_idle();
        assert_eq!(app(&mut h).silence_review.phase(), Phase::Ready);
        app(&mut h).state.timeline.range = None;
        h.get_by_role_and_label(egui::accesskit::Role::Button, &row(5_800, 6_000))
            .click();
        h.run_idle();
        assert_eq!(
            app(&mut h).state.timeline.range,
            Some((Time::from_millis(5_800), Time::from_millis(6_000)))
        );
        assert_eq!(history(app(&mut h)), before);
        assert!(h.query_by_label(&ct_i18n::tr("silence-title")).is_some());
        screenshot(&mut h, &format!("phase13-silence-review-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    let threshold = ct_i18n::tr("silence-threshold");
    h.get_by_role_and_label(egui::accesskit::Role::SpinButton, &threshold)
        .scroll_to_me();
    h.run_idle();
    let value_before = app(&mut h).silence_review.settings.threshold_db;
    let from = h
        .get_by_role_and_label(egui::accesskit::Role::SpinButton, &threshold)
        .rect()
        .center();
    drag_between(&mut h, from, from + egui::vec2(12.0, 0.0));
    h.run_idle();
    assert_ne!(
        app(&mut h).silence_review.settings.threshold_db,
        value_before
    );
    assert_eq!(app(&mut h).silence_review.phase(), Phase::Stale);
    assert!(app(&mut h).silence_review.ranges().is_empty());
    assert_eq!(
        history(app(&mut h)),
        before,
        "settings gesture does not edit the project"
    );
    h.get_by_role_and_label(egui::accesskit::Role::Button, &ct_i18n::tr("silence-retry"))
        .click();
    run_until(&mut h, |a| a.silence_review.phase() != Phase::Pending);
    assert_eq!(app(&mut h).silence_review.phase(), Phase::Ready);
    assert_eq!(app(&mut h).silence_review.ranges().len(), 2);
    assert_eq!(history(app(&mut h)), before);
    // Losing the selection must retire rows before another click can target them.
    app(&mut h).state.active_tool = ct_app::ui::tools::Tool::Media;
    app(&mut h).state.selection.clear();
    h.run_idle();
    assert_eq!(app(&mut h).silence_review.phase(), Phase::Stale);
    assert!(h.query_by_label(&row(5_000, 5_200)).is_none());
    assert_eq!(history(app(&mut h)), before);
}
