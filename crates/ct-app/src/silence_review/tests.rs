//! Real generated source analysis, runtime-only review and explicit edit boundaries.
use super::*;
use ct_model::MediaId;

#[path = "../../tests/scenarios/silence_review/fixture.rs"]
mod fixture;

fn setup(fixture: &fixture::Fixture) -> (egui::Context, EditorApp) {
    let ctx = egui::Context::default();
    let mut app =
        EditorApp::new_with_audio(&ctx, crate::app::tests::settings(), None, None, || None);
    let (project, id) = fixture.project();
    app.doc = crate::document::Document::new(project, None);
    app.media.reset_for(app.doc.root_project());
    app.state.selection = vec![id];
    app.silence_review.settings = Settings {
        threshold_db: -40.0,
        minimum_ms: 200,
        padding_ms: 100,
    };
    finish_assets(&mut app, &ctx);
    (ctx, app)
}

fn finish_assets(app: &mut EditorApp, ctx: &egui::Context) {
    let stream = app.project().media[0].info.audio[0].index;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        app.media.poll(ctx);
        if app
            .media
            .get(MediaId(1))
            .and_then(|entry| entry.stream_waveform(stream))
            .is_some()
        {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "generated waveform did not finish"
        );
        std::thread::yield_now();
    }
}

fn ready(app: &mut EditorApp, ctx: &egui::Context) {
    start(app, ctx);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        update(app, ctx);
        match app.silence_review.phase() {
            Phase::Ready => return,
            Phase::Pending if std::time::Instant::now() < deadline => std::thread::yield_now(),
            phase => panic!("real generated analysis did not become ready: {phase:?}"),
        }
    }
}

fn history(app: &EditorApp) -> (Option<u64>, u64, bool, String) {
    (
        app.doc.editor.undo_id(),
        app.doc.editor.revision(),
        app.doc.is_dirty(),
        app.root_project().to_json(None).unwrap(),
    )
}

#[test]
fn real_source_candidates_map_trim_and_speed_without_creating_history() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    let before = history(&app);
    ready(&mut app, &ctx);
    assert_eq!(
        app.silence_review.ranges(),
        &[
            Time::from_millis(5_000)..Time::from_millis(5_200),
            Time::from_millis(5_800)..Time::from_millis(6_000),
        ]
    );
    assert_eq!(
        history(&app),
        before,
        "analysis creates no project fields or Undo step"
    );
    select(&mut app, 1);
    assert_eq!(
        app.state.timeline.range,
        Some((Time::from_millis(5_800), Time::from_millis(6_000)))
    );
    assert_eq!(app.state.playhead, Time::from_millis(5_800));
    assert_eq!(
        history(&app),
        before,
        "selection is not an edit or automatic cut"
    );
    assert!(!app.player.is_playing());
    let range = app.state.timeline.range;
    select(&mut app, usize::MAX);
    assert_eq!(app.state.timeline.range, range);
    assert_eq!(history(&app), before);
}

#[test]
fn equal_model_new_document_rejects_previously_ready_candidates() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    ready(&mut app, &ctx);
    let project = app.root_project().clone();
    app.doc = crate::document::Document::new(project, None);
    let before = history(&app);
    let range = Some((Time::from_millis(100), Time::from_millis(200)));
    app.state.timeline.range = range;
    select(&mut app, 0); // No intervening UI update may be required for safety.
    assert_eq!(app.state.timeline.range, range);
    update(&mut app, &ctx);
    assert_eq!(app.silence_review.phase(), Phase::Stale);
    assert_eq!(history(&app), before);
}

#[test]
fn changed_settings_selection_or_source_generation_invalidates_without_an_edit() {
    let fixture = fixture::Fixture::new();
    for reason in 0..3 {
        let (ctx, mut app) = setup(&fixture);
        ready(&mut app, &ctx);
        let before = history(&app);
        match reason {
            0 => app.silence_review.settings.padding_ms = 120,
            1 => app.state.selection.clear(),
            _ => {
                let generation = app.media.get(MediaId(1)).unwrap().generation();
                app.media.reload_path(app.doc.root_project(), &fixture.path);
                assert_ne!(app.media.get(MediaId(1)).unwrap().generation(), generation);
            }
        }
        let sentinel = Some((Time::from_millis(10), Time::from_millis(20)));
        app.state.timeline.range = sentinel;
        select(&mut app, 0);
        assert_eq!(app.state.timeline.range, sentinel);
        update(&mut app, &ctx);
        assert_eq!(app.silence_review.phase(), Phase::Stale, "reason {reason}");
        assert_eq!(history(&app), before);
        finish_assets(&mut app, &ctx);
    }
}

#[test]
fn edit_then_undo_cannot_resurrect_a_previous_analysis_generation() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    ready(&mut app, &ctx);
    let original = app.root_project().clone();
    app.edit("Generated independent edit", |project| {
        project.timeline.tracks[0]
            .name
            .get_or_insert_default()
            .push_str(" changed");
        Ok(())
    });
    app.doc.editor.undo();
    assert_eq!(app.root_project(), &original);
    let before = history(&app);
    update(&mut app, &ctx);
    assert_eq!(app.silence_review.phase(), Phase::Stale);
    assert_eq!(history(&app), before);
}

#[test]
fn cancellation_and_explicit_retry_leave_project_and_history_unchanged() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    let before = history(&app);
    start(&mut app, &ctx);
    cancel(&mut app);
    update(&mut app, &ctx);
    assert_eq!(app.silence_review.phase(), Phase::Cancelled);
    assert!(app.silence_review.ranges().is_empty());
    assert_eq!(history(&app), before);
    ready(&mut app, &ctx);
    assert_eq!(app.silence_review.ranges().len(), 2);
    assert_eq!(history(&app), before);
}

#[test]
fn fractional_speed_ranges_match_the_models_discrete_source_clock() {
    for ppm in [
        100_000, 333_333, 500_000, 1_000_001, 1_500_000, 3_000_000, 10_000_000,
    ] {
        let mut clip = ct_model::Clip::new(
            Time::from_ticks(17),
            Time::from_ticks(31),
            ct_model::ClipSource::Media {
                media: MediaId(1),
                video_stream: None,
                audio_stream: Some(0),
            },
            Time::from_ticks(13),
            None,
        );
        clip.speed = ct_model::Speed::from_ppm(ppm);
        let clip_source_end = clip.source_time(clip.start + clip.duration);
        for source_start in 10..=30 {
            for source_end in source_start + 1..=35 {
                let source = Time::from_ticks(source_start)..Time::from_ticks(source_end);
                let mapped = mapping::timeline_range(&clip, &source);
                for tick in 16..=49 {
                    let at = Time::from_ticks(tick);
                    let actual_source = clip.source_time(at);
                    let expected = (clip.start..clip.start + clip.duration).contains(&at)
                        && actual_source < clip_source_end
                        && source.contains(&actual_source);
                    assert_eq!(
                        mapped.as_ref().is_some_and(|range| range.contains(&at)),
                        expected,
                        "speed={ppm}, source={source:?}, timeline={at:?}, mapped={mapped:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn focused_group_candidates_use_local_time_and_cannot_select_after_leaving_scope() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    let child = app.state.selection[0];
    let mut project = app.root_project().clone();
    let inner = std::mem::take(&mut project.timeline);
    project.timeline.add_track(0);
    let group = project
        .timeline
        .insert_clip(
            0,
            ct_model::Clip::new(
                Time::from_seconds(30.0),
                Time::from_seconds(6.0),
                ct_model::ClipSource::Group(Box::new(ct_model::Group::new(inner))),
                Time::ZERO,
                Some(Time::from_seconds(6.0)),
            ),
        )
        .unwrap();
    app.doc = crate::document::Document::new(project, None);
    app.state.selection = vec![group];
    let root_range = Some((Time::from_seconds(9.0), Time::from_seconds(10.0)));
    app.state.timeline.range = root_range;
    let root_before = history(&app);
    crate::ui::groups::open(&mut app, group);
    assert_eq!(app.doc.editor.path(), &[group]);
    app.state.selection = vec![child];
    let local_before = history(&app);
    ready(&mut app, &ctx);
    assert_eq!(
        app.silence_review.ranges(),
        &[
            Time::from_millis(5_000)..Time::from_millis(5_200),
            Time::from_millis(5_800)..Time::from_millis(6_000),
        ],
        "focused candidates are local, not shifted by the 30-second wrapper"
    );
    select(&mut app, 0);
    assert_eq!(
        app.state.timeline.range,
        Some((Time::from_millis(5_000), Time::from_millis(5_200)))
    );
    assert_eq!(history(&app), local_before);
    crate::ui::groups::navigate(&mut app, vec![]);
    assert!(app.doc.editor.path().is_empty());
    assert_eq!(
        app.state.timeline.range, root_range,
        "navigation restores the root view"
    );
    // An old row click must not depend on an intervening update to notice scope.
    select(&mut app, 0);
    assert_eq!(app.state.timeline.range, root_range);
    update(&mut app, &ctx);
    assert_eq!(app.silence_review.phase(), Phase::Stale);
    let root_after = history(&app);
    assert_eq!(root_after.0, root_before.0);
    assert_eq!(root_after.2, root_before.2);
    assert_eq!(root_after.3, root_before.3);
}

mod cuts;
mod navigation;

mod batch;
mod owner_guards;
