//! Real quiet-result navigation and virtual-row reveal, without playback devices.
use super::*;
use ct_app::silence_review::{self, Phase, commands::Command};
use ct_model::Time;

fn row(index: usize) -> String {
    ct_i18n::tr!(
        "silence-select-range",
        start = Time::from_millis(index as i64 * 1_000 + 100).clock(),
        end = Time::from_millis(index as i64 * 1_000 + 500).clock()
    )
}

fn history(a: &EditorApp) -> (Option<u64>, u64, bool, String) {
    (
        a.doc.editor.undo_id(),
        a.doc.editor.revision(),
        a.doc.is_dirty(),
        a.root_project().to_json(None).unwrap(),
    )
}

fn disabled(h: &Harness<'static, Option<EditorApp>>, key: &str) -> bool {
    h.get_by_role_and_label(egui::accesskit::Role::Button, &ct_i18n::tr(key))
        .accesskit_node()
        .is_disabled()
}

fn assert_position(h: &Harness<'static, Option<EditorApp>>, index: usize) {
    assert!(
        h.query_by_label(&ct_i18n::tr!(
            "silence-position",
            current = (index + 1) as i64,
            total = 20
        ))
        .is_some()
    );
    let label = row(index);
    let selected = h.get_by_role_and_label(egui::accesskit::Role::Button, &label);
    assert_eq!(
        selected.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
}

pub fn flow() {
    let source = generate_fixture(
        "phase13-silence-navigation.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "aevalsrc=if(lt(mod(t\\,1)\\,0.6)\\,0\\,0.25*sin(2*PI*1000*t))|if(lt(mod(t\\,1)\\,0.6)\\,0\\,-0.25*sin(2*PI*1000*t)):s=48000:d=20",
            "-c:a",
            "pcm_f32le",
        ],
    );
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    app(&mut h).import_files(vec![source]);
    run_until(&mut h, |a| {
        !a.project().media.is_empty()
            && a.media
                .entries()
                .iter()
                .all(|entry| entry.waveform.is_some())
    });
    let media = app(&mut h).project().media[0].id;
    app(&mut h).add_media_to_timeline(media, 0, Time::ZERO);
    app(&mut h).state.active_tool = ct_app::ui::tools::Tool::AudioFx;
    app(&mut h).silence_review.settings = silence_review::Settings {
        threshold_db: -40.0,
        minimum_ms: 200,
        padding_ms: 100,
    };
    h.run_idle();
    h.get_by_label(&ct_i18n::tr("silence-analyze"))
        .scroll_to_me();
    h.run_idle();
    h.get_by_label(&ct_i18n::tr("silence-analyze")).click();
    run_until(&mut h, |a| a.silence_review.phase() != Phase::Pending);
    h.run_idle();
    assert_eq!(app(&mut h).silence_review.phase(), Phase::Ready);
    assert_eq!(app(&mut h).silence_review.ranges().len(), 20);
    for (index, range) in app(&mut h).silence_review.ranges().iter().enumerate() {
        assert_eq!(
            range,
            &(Time::from_millis(index as i64 * 1_000 + 100)
                ..Time::from_millis(index as i64 * 1_000 + 500))
        );
    }
    let before = history(app(&mut h));
    assert!(disabled(&h, "silence-previous"));
    assert!(!disabled(&h, "silence-next"));
    assert!(
        h.query_by_label(&row(19)).is_none(),
        "last result starts outside virtual viewport"
    );
    for index in 0..20 {
        h.get_by_role_and_label(egui::accesskit::Role::Button, &ct_i18n::tr("silence-next"))
            .click();
        h.run_idle();
        assert_position(&h, index);
        assert_eq!(
            app(&mut h).state.playhead,
            Time::from_millis(index as i64 * 1_000 + 100)
        );
    }
    assert!(disabled(&h, "silence-next"));
    assert!(!disabled(&h, "silence-previous"));
    assert_eq!(history(app(&mut h)), before);
    // A real click after clearing runtime selection proves the revealed final row
    // is not merely present in AccessKit while clipped by the outer drawer.
    app(&mut h).state.timeline.range = None;
    h.run_idle();
    h.get_by_role_and_label(egui::accesskit::Role::Button, &row(19))
        .click();
    h.run_idle();
    assert_position(&h, 19);
    assert_eq!(
        app(&mut h).state.timeline.range,
        Some((Time::from_millis(19_100), Time::from_millis(19_500)))
    );
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    app(&mut h).state.palette.as_mut().unwrap().query = Command::Previous.label();
    h.run_idle();
    super::palette_canvas_media::palette_row(&h, &Command::Previous.label()).click();
    h.run_idle();
    assert_position(&h, 18);
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        h.get_by_role_and_label(egui::accesskit::Role::Button, &ct_i18n::tr("silence-next"))
            .click();
        h.run_idle();
        assert_position(&h, 19);
        screenshot(&mut h, &format!("phase13-silence-navigation-{suffix}"));
        h.get_by_role_and_label(
            egui::accesskit::Role::Button,
            &ct_i18n::tr("silence-previous"),
        )
        .click();
        h.run_idle();
        assert_position(&h, 18);
    }
    app(&mut h).state.timeline.range = Some((Time::from_millis(18_100), Time::from_millis(18_501)));
    h.run_idle();
    assert!(
        h.query_by_label(&ct_i18n::tr!("silence-count", total = 20))
            .is_some()
    );
    assert!(disabled(&h, "silence-previous"));
    h.get_by_role_and_label(egui::accesskit::Role::Button, &ct_i18n::tr("silence-next"))
        .click();
    h.run_idle();
    assert_position(&h, 0);
    assert_eq!(history(app(&mut h)), before);
    assert!(!app(&mut h).player.is_playing());
    app(&mut h).state.active_tool = ct_app::ui::tools::Tool::Media;
    app(&mut h).state.selection.clear();
    let sentinel = Some((Time::from_millis(30), Time::from_millis(40)));
    app(&mut h).state.timeline.range = sentinel;
    h.run_idle();
    assert_eq!(app(&mut h).silence_review.phase(), Phase::Stale);
    assert!(!Command::Next.enabled(app(&mut h)));
    let ctx = h.ctx.clone();
    Command::Next.execute(app(&mut h), &ctx);
    assert_eq!(app(&mut h).state.timeline.range, sentinel);
    assert_eq!(history(app(&mut h)), before);
}
