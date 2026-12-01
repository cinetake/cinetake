//! Explicitly included ranges remain distinct from the currently reviewed range.
use super::*;
use ct_app::silence_review::Phase;
use ct_model::{Project, Time};
use egui::accesskit::Role;

#[path = "silence_batch/support.rs"]
mod support;
use support::*;

fn prepare_two(h: &mut Harness<'static, Option<EditorApp>>) {
    select(h, 5_000, 5_200);
    set_time(h, "silence-cut-start", 5.05);
    set_time(h, "silence-cut-end", 5.10);
    click(h, "silence-batch-mark");
    select(h, 5_800, 6_000);
    set_time(h, "silence-cut-start", 5.85);
    set_time(h, "silence-cut-end", 5.95);
    click(h, "silence-batch-mark");
    included(h, 5_850, 5_950);
    count(h, 2);
}

fn verify(h: &mut Harness<'static, Option<EditorApp>>, original: &Project) -> Project {
    let changed = app(h).root_project().clone();
    assert_ne!(&changed, original);
    let ms = Time::from_millis;
    assert_eq!(
        spans(&changed, 0),
        vec![
            (ms(5_000), ms(50), ms(500)),
            (ms(5_050), ms(750), ms(700)),
            (ms(5_800), ms(50), ms(2_400)),
        ],
        "literal two-times source bounds preserve the audible middle and untouched gaps"
    );
    assert_eq!(
        spans(&changed, 1),
        vec![
            (ms(4_000), ms(1_050), Time::ZERO),
            (ms(5_050), ms(750), ms(1_100)),
            (ms(5_800), ms(1_050), ms(1_950)),
        ],
        "both stored cuts apply once to every unlocked track"
    );
    assert_eq!(app(h).state.playhead, ms(5_050));
    assert!(app(h).state.timeline.range.is_none());
    assert_eq!(app(h).silence_review.phase(), Phase::Stale);
    assert!(app(h).silence_review.ranges().is_empty());
    assert!(!app(h).player.is_playing());
    assert!(app(h).preview.is_none());
    assert!(disabled(h, "silence-batch-apply"));
    count(h, 0);
    changed
}

pub fn flow() {
    let fixture = super::silence_review::fixture::Fixture::new();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let mut h = setup(&fixture, language);
        let before = app(&mut h).root_project().clone();
        let history_before = history(app(&mut h));
        analyze(&mut h);
        select(&mut h, 5_000, 5_200);
        assert!(
            h.query_by_role_and_label(Role::Button, &ct_i18n::tr("silence-batch-mark"))
                .is_some(),
            "quiet review needs an explicit Include this cut control"
        );
        assert!(disabled(&h, "silence-batch-apply"));
        count(&h, 0);
        set_time(&mut h, "silence-cut-start", 5.05);
        set_time(&mut h, "silence-cut-end", 5.15);
        click(&mut h, "silence-batch-mark");
        count(&h, 1);
        included(&h, 5_050, 5_150);
        assert!(
            h.query_by_label(&ct_i18n::tr("silence-batch-included"))
                .is_some()
        );

        set_time(&mut h, "silence-cut-end", 5.10);
        included(&h, 5_050, 5_150); // Merely changing the current range cannot update a mark.
        assert_eq!(
            app(&mut h).state.timeline.range,
            Some((Time::from_millis(5_050), Time::from_millis(5_100)))
        );
        click(&mut h, "silence-batch-update");
        included(&h, 5_050, 5_100);
        count(&h, 1);

        select(&mut h, 5_800, 6_000);
        set_time(&mut h, "silence-cut-start", 5.85);
        set_time(&mut h, "silence-cut-end", 5.95);
        click(&mut h, "silence-batch-mark");
        count(&h, 2);
        click(&mut h, "silence-batch-remove");
        count(&h, 1);
        select(&mut h, 5_000, 5_200);
        included(&h, 5_050, 5_100);
        click(&mut h, "silence-batch-clear");
        count(&h, 0);
        assert!(disabled(&h, "silence-batch-apply"));
        assert_eq!(
            history(app(&mut h)),
            history_before,
            "mark/update/remove/clear/navigation are runtime-only"
        );

        if language == Language::English {
            set_time(&mut h, "silence-cut-start", 5.05);
            set_time(&mut h, "silence-cut-end", 5.10);
            palette(&mut h, "silence-batch-mark-command");
            included(&h, 5_050, 5_100);
            count(&h, 1);
            palette(&mut h, "silence-batch-remove");
            count(&h, 0);
            palette(&mut h, "silence-batch-mark-command");
            count(&h, 1);
            palette(&mut h, "silence-batch-clear");
            count(&h, 0);
            assert_eq!(history(app(&mut h)), history_before);
        }
        prepare_two(&mut h);
        set_time(&mut h, "silence-cut-end", 5.90);
        included(&h, 5_850, 5_950);
        assert_eq!(history(app(&mut h)), history_before);
        assert!(
            h.query_by_label(&ct_i18n::tr("silence-batch-scope"))
                .is_some()
        );
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr("silence-batch-apply"))
            .scroll_to_me();
        h.run_idle();
        screenshot(&mut h, &format!("phase13-silence-batch-review-{suffix}"));
        click(&mut h, "silence-batch-apply");
        let changed = verify(&mut h, &before);
        screenshot(&mut h, &format!("phase13-silence-batch-applied-{suffix}"));
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(
            app(&mut h).root_project(),
            &before,
            "one batch is one root Undo"
        );
        assert_eq!(app(&mut h).doc.editor.undo_id(), history_before.0);
        app(&mut h).state.run(Action::Redo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &changed);

        if language == Language::English {
            app(&mut h).state.run(Action::Undo);
            h.run_idle();
            analyze(&mut h);
            prepare_two(&mut h);
            let label = ct_i18n::tr("silence-batch-apply");
            h.key_press_modifiers(Modifiers::COMMAND, Key::K);
            h.run_idle();
            app(&mut h).state.palette.as_mut().unwrap().query = label.clone();
            h.run_idle();
            super::palette_canvas_media::palette_row(&h, &label).click();
            h.run_idle();
            assert_eq!(
                verify(&mut h, &before),
                changed,
                "palette shares the batch transaction"
            );
        }
    }
}
