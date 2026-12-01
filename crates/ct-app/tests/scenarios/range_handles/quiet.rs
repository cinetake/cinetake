use super::super::silence_review::fixture;
use super::*;
use ct_app::silence_review::{self as review, Phase};

pub(super) fn flow() {
    let source = fixture::Fixture::new();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let (mut project, id) = source.project();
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
        a.silence_review.settings = review::Settings {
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
    click(&mut h, "silence-analyze");
    run_until(&mut h, |a| a.silence_review.phase() != Phase::Pending);
    h.run_idle();
    assert_eq!(app(&mut h).silence_review.phase(), Phase::Ready);
    let row = ct_i18n::tr!(
        "silence-select-range",
        start = Time::from_seconds(5.0).clock(),
        end = Time::from_millis(5_200).clock()
    );
    h.get_by_role_and_label(Role::Button, &row).click();
    h.run_idle();
    configure(
        &mut h,
        (Time::from_seconds(5.0), Time::from_millis(5_200)),
        600.0,
        4.7,
    );
    let snapshot = Snapshot::take(&mut h);
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let begin = app(&mut h).frame_rate().time_of_frame(152);
    let end = app(&mut h).frame_rate().time_of_frame(154);

    move_edge(&mut h, true, 40.0);
    move_edge(&mut h, false, -40.0);
    assert_eq!(app(&mut h).state.timeline.range, Some((begin, end)));
    assert!(!disabled(&h));
    snapshot.assert_unchanged(&mut h);
    move_edge(&mut h, true, -100.0);
    assert_eq!(
        app(&mut h).state.timeline.range,
        Some((Time::from_millis(4_900), end))
    );
    assert!(
        disabled(&h),
        "generic handles must allow leaving the analyzed candidate"
    );
    assert_eq!(
        app(&mut h).silence_review.phase(),
        Phase::Ready,
        "outward review is not a new analysis"
    );
    snapshot.assert_unchanged(&mut h);
    move_edge(&mut h, true, 100.0);
    assert_eq!(app(&mut h).state.timeline.range, Some((begin, end)));
    assert!(!disabled(&h));
    snapshot.assert_unchanged(&mut h);
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("silence-cut-apply"))
        .scroll_to_me();
    h.run_idle();
    screenshot(&mut h, "phase13-range-handles-quiet-review-en");

    click(&mut h, "silence-cut-apply");
    let changed = app(&mut h).root_project().clone();
    assert_ne!(&changed, &before);
    let audio = &changed.timeline.tracks[0].clips;
    assert_eq!(audio.len(), 2);
    assert_eq!(
        (audio[0].start, audio[0].duration, audio[0].source_in),
        (
            Time::from_seconds(5.0),
            begin - Time::from_seconds(5.0),
            Time::from_millis(500)
        )
    );
    assert_eq!(
        (audio[1].start, audio[1].duration, audio[1].source_in),
        (
            begin,
            Time::from_seconds(6.0) - end,
            Time::from_millis(500) + (end - Time::from_seconds(5.0)) * 2
        )
    );
    let other = &changed.timeline.tracks[1].clips;
    assert_eq!(other.len(), 2);
    assert_eq!(
        (other[0].start, other[0].duration),
        (Time::from_seconds(4.0), begin - Time::from_seconds(4.0))
    );
    assert_eq!(
        (other[1].start, other[1].duration),
        (begin, Time::from_seconds(7.0) - end)
    );
    assert_eq!(app(&mut h).silence_review.phase(), Phase::Stale);
    assert!(app(&mut h).state.timeline.range.is_none());
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "the explicit Apply is the only Undo step"
    );
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &changed);
}

fn disabled(h: &Harness<'static, Option<EditorApp>>) -> bool {
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("silence-cut-apply"))
        .accesskit_node()
        .is_disabled()
}

fn click(h: &mut Harness<'static, Option<EditorApp>>, key: &str) {
    let label = ct_i18n::tr(key);
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, &label).click();
    h.run_idle();
}
