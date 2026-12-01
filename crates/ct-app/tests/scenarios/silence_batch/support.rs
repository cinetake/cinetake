use super::*;
use ct_app::silence_review;
use ct_model::{Clip, ClipSource};

pub(super) fn setup(
    fixture: &super::super::silence_review::fixture::Fixture,
    language: Language,
) -> Harness<'static, Option<EditorApp>> {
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
    run_until(&mut h, |a| {
        a.media
            .get(ct_model::MediaId(1))
            .is_some_and(|entry| entry.waveform.is_some())
    });
    h.run_idle();
    h
}

pub(super) fn history(a: &EditorApp) -> (Option<u64>, u64, bool, String) {
    (
        a.doc.editor.undo_id(),
        a.doc.editor.revision(),
        a.doc.is_dirty(),
        a.root_project().to_json(None).unwrap(),
    )
}

pub(super) fn spans(project: &Project, track: usize) -> Vec<(Time, Time, Time)> {
    project.timeline.tracks[track]
        .clips
        .iter()
        .map(|clip| (clip.start, clip.duration, clip.source_in))
        .collect()
}

pub(super) fn click(h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
    let label = ct_i18n::tr(key);
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, &label).click();
    h.run_idle();
}

pub(super) fn disabled(h: &Harness<'static, Option<EditorApp>>, key: &str) -> bool {
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr(key))
        .accesskit_node()
        .is_disabled()
}

pub(super) fn count(h: &Harness<'static, Option<EditorApp>>, value: i64) {
    assert!(
        h.query_by_label(&ct_i18n::tr!("silence-batch-count", count = value))
            .is_some(),
        "expected {value} explicitly included cuts"
    );
}

pub(super) fn included(h: &Harness<'static, Option<EditorApp>>, start: i64, end: i64) {
    let label = ct_i18n::tr!(
        "silence-batch-included-range",
        start = Time::from_millis(start).clock(),
        end = Time::from_millis(end).clock()
    );
    assert!(
        h.query_by_label(&label).is_some(),
        "saved reviewed bounds must stay visible: {label}"
    );
}

pub(super) fn set_time(h: &mut Harness<'static, Option<EditorApp>>, key: &str, seconds: f64) {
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

pub(super) fn select(h: &mut Harness<'static, Option<EditorApp>>, start: i64, end: i64) {
    let label = ct_i18n::tr!(
        "silence-select-range",
        start = Time::from_millis(start).clock(),
        end = Time::from_millis(end).clock()
    );
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, &label).click();
    h.run_idle();
    let expected = Some((Time::from_millis(start), Time::from_millis(end)));
    let actual = app(h).state.timeline.range;
    if actual != expected {
        screenshot(
            h,
            &format!("phase13-silence-batch-select-diagnostic-{start}-{end}"),
        );
    }
    assert_eq!(
        actual, expected,
        "clicking the result row must select that exact candidate"
    );
}

pub(super) fn analyze(h: &mut Harness<'static, Option<EditorApp>>) {
    let id = app(h).root_project().timeline.tracks[0].clips[0].id;
    app(h).state.selection = vec![id];
    click(h, "silence-analyze");
    run_until(h, |a| a.silence_review.phase() != Phase::Pending);
    h.run_idle();
    assert_eq!(app(h).silence_review.phase(), Phase::Ready);
    assert_eq!(app(h).silence_review.ranges().len(), 2);
}

pub(super) fn palette(h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
    let label = ct_i18n::tr(key);
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    app(h).state.palette.as_mut().unwrap().query = label.clone();
    h.run_idle();
    super::super::palette_canvas_media::palette_row(h, &label).click();
    h.run_idle();
}
