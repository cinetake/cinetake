//! Explicit reviewed cuts, using generated source media without native playback.
use super::*;
use ct_app::silence_review::{self, Phase};
use ct_model::{Clip, ClipId, ClipSource, Project, Time};
use egui::accesskit::Role;

use super::silence_review::fixture;

fn row() -> String {
    ct_i18n::tr!(
        "silence-select-range",
        start = Time::from_millis(5_000).clock(),
        end = Time::from_millis(5_200).clock()
    )
}

fn click(h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
    let label = ct_i18n::tr(key);
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, &label).click();
    h.run_idle();
}

fn disabled(h: &Harness<'static, Option<EditorApp>>) -> bool {
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("silence-cut-apply"))
        .accesskit_node()
        .is_disabled()
}

fn set_time(h: &mut Harness<'static, Option<EditorApp>>, key: &str, seconds: f64) {
    let label = ct_i18n::tr(key);
    h.get_by_role_and_label(Role::SpinButton, &label)
        .scroll_to_me();
    h.run_idle();
    let (target_node, target_tree) = h
        .get_by_role_and_label(Role::SpinButton, &label)
        .accesskit_node()
        .locate();
    h.event(egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            target_node,
            target_tree,
            action: egui::accesskit::Action::SetValue,
            data: Some(egui::accesskit::ActionData::NumericValue(seconds)),
        },
    ));
    h.run_idle();
}

fn analyze(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId) {
    app(h).state.selection = vec![id];
    click(h, "silence-analyze");
    run_until(h, |a| a.silence_review.phase() != Phase::Pending);
    h.run_idle();
    assert_eq!(app(h).silence_review.phase(), Phase::Ready);
    assert_eq!(app(h).silence_review.ranges().len(), 2);
    h.get_by_role_and_label(Role::Button, &row()).click();
    h.run_idle();
}

fn spans(project: &Project, track: usize) -> Vec<(Time, Time, Time)> {
    project.timeline.tracks[track]
        .clips
        .iter()
        .map(|clip| (clip.start, clip.duration, clip.source_in))
        .collect()
}

fn verify_cut(h: &mut Harness<'static, Option<EditorApp>>, before: &Project) -> Project {
    let changed = app(h).root_project().clone();
    assert_ne!(&changed, before, "Apply must perform the requested edit");
    let ms = Time::from_millis;
    assert_eq!(
        spans(&changed, 0),
        vec![(ms(5_000), ms(50), ms(500)), (ms(5_050), ms(850), ms(800)),],
        "the retained source tail uses the clip's two-times clock exactly once"
    );
    assert_eq!(
        spans(&changed, 1),
        vec![
            (ms(4_000), ms(1_050), Time::ZERO),
            (ms(5_050), ms(1_850), ms(1_150)),
        ],
        "the other unlocked track participates in the explicit local range edit"
    );
    assert_eq!(app(h).state.playhead, ms(5_050));
    assert!(app(h).state.timeline.range.is_none());
    assert_eq!(app(h).silence_review.phase(), Phase::Stale);
    assert!(app(h).silence_review.ranges().is_empty());
    assert!(!app(h).player.is_playing());
    assert!(app(h).preview.is_none());
    assert!(disabled(h), "old suggestions cannot apply twice");
    changed
}

pub fn flow() {
    let fixture = fixture::Fixture::new();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
        h.run_idle();
        let (mut project, id) = fixture.project();
        project
            .timeline
            .insert_clip(
                1,
                Clip::new(
                    Time::from_seconds(4.0),
                    Time::from_seconds(3.0),
                    ClipSource::Color([40, 100, 180, 255]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        {
            let a = app(&mut h);
            a.doc = ct_app::document::Document::new(project, None);
            a.media.reset_for(a.doc.root_project());
            a.state.selection = vec![id];
            a.state.active_tool = ct_app::ui::tools::Tool::AudioFx;
            a.settings.show_tools = true;
            a.state.timeline.scroll_seconds = 3.8;
            a.state.timeline.pixels_per_second = 200.0;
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
        let before = app(&mut h).root_project().clone();
        let before_json = before.to_json(None).unwrap();
        let undo = app(&mut h).doc.editor.undo_id();
        let revision = app(&mut h).doc.editor.revision();
        analyze(&mut h, id);
        assert!(
            h.query_by_role_and_label(Role::SpinButton, &ct_i18n::tr("silence-cut-start"))
                .is_some(),
            "a reviewed suggestion needs an accessible editable start"
        );
        assert!(!disabled(&h));

        // Painting must not round a retained submillisecond boundary. It is also
        // deliberately ineligible because cutting would discard a one-tick head.
        let exact = (
            Time::from_millis(5_000) + Time(1),
            Time::from_millis(5_200) - Time(1),
        );
        app(&mut h).state.timeline.range = Some(exact);
        h.run_idle();
        assert_eq!(app(&mut h).state.timeline.range, Some(exact));
        assert!(disabled(&h));
        assert!(
            h.query_by_label(&ct_i18n::tr("silence-cut-fragment"))
                .is_some()
        );
        set_time(&mut h, "silence-cut-start", 5.05);
        set_time(&mut h, "silence-cut-end", 5.15);
        assert_eq!(
            app(&mut h).state.timeline.range,
            Some((Time::from_millis(5_050), Time::from_millis(5_150)))
        );
        assert!(!disabled(&h));
        assert_eq!(
            app(&mut h).root_project().to_json(None).unwrap(),
            before_json
        );
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        assert_eq!(app(&mut h).doc.editor.revision(), revision);
        assert!(
            h.query_by_label(&ct_i18n::tr("silence-cut-scope"))
                .is_some()
        );
        h.get_by_role_and_label(Role::Button, &ct_i18n::tr("silence-cut-apply"))
            .scroll_to_me();
        h.run_idle();
        screenshot(&mut h, &format!("phase13-silence-cut-review-{suffix}"));
        click(&mut h, "silence-cut-apply");
        let changed = verify_cut(&mut h, &before);
        screenshot(&mut h, &format!("phase13-silence-cut-applied-{suffix}"));
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(
            app(&mut h).root_project(),
            &before,
            "one Apply is one root Undo"
        );
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        app(&mut h).state.run(Action::Redo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &changed);

        if language == Language::English {
            app(&mut h).state.run(Action::Undo);
            h.run_idle();
            analyze(&mut h, id);
            set_time(&mut h, "silence-cut-start", 5.05);
            set_time(&mut h, "silence-cut-end", 5.15);
            let label = ct_i18n::tr("silence-cut-apply");
            h.key_press_modifiers(Modifiers::COMMAND, Key::K);
            h.run_idle();
            app(&mut h).state.palette.as_mut().unwrap().query = label.clone();
            h.run_idle();
            super::palette_canvas_media::palette_row(&h, &label).click();
            h.run_idle();
            assert_eq!(
                verify_cut(&mut h, &before),
                changed,
                "palette Apply uses the same reviewed edit"
            );
        }
    }
}
