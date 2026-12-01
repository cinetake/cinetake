//! Actual generated analysis plus atomic batch edits; no devices or user media.
use super::*;
use crate::silence_review::batch::*;
use ct_model::{ClipId, ClipSource, Project, Speed};

mod failure;
mod fixture;
mod flow;
mod lifecycle;

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn setup(fixture: &fixture::BatchFixture) -> (Context, EditorApp) {
    let ctx = Context::default();
    let mut app =
        EditorApp::new_with_audio(&ctx, crate::app::tests::settings(), None, None, || None);
    let (project, id) = fixture.project();
    replace(&mut app, &ctx, project, id);
    (ctx, app)
}

fn replace(app: &mut EditorApp, ctx: &Context, project: Project, selected: ClipId) {
    project.timeline.validate().unwrap();
    app.doc = crate::document::Document::new(project, None);
    app.media.reset_for(app.doc.root_project());
    app.state.selection = vec![selected];
    app.silence_review.settings = Settings {
        threshold_db: -40.0,
        minimum_ms: 200,
        padding_ms: 100,
    };
    super::finish_assets(app, ctx);
}

fn analyzed(app: &mut EditorApp, ctx: &Context) {
    super::ready(app, ctx);
    assert_eq!(
        app.silence_review.ranges(),
        &[
            ms(5_000)..ms(5_200),
            ms(5_800)..ms(6_200),
            ms(6_800)..ms(7_000)
        ]
    );
}

fn mark(app: &mut EditorApp, index: usize, range: Range<Time>) {
    select(app, index);
    if app.state.timeline.range.unwrap().0 != range.start {
        assert!(adjust(app, true, range.start));
    }
    if app.state.timeline.range.unwrap().1 != range.end {
        assert!(adjust(app, false, range.end));
    }
    mark_current(app).unwrap();
}

fn two_marks(app: &mut EditorApp) {
    // Deliberately mark the later range first; storage insertion order is irrelevant.
    mark(app, 2, ms(6_850)..ms(6_950));
    mark(app, 0, ms(5_050)..ms(5_150));
}

fn marks(app: &EditorApp) -> Vec<(usize, Range<Time>)> {
    marked_ranges(app)
        .map(|(index, range)| (index, range.clone()))
        .collect()
}

fn color(start: Time, duration: Time) -> Clip {
    Clip::new(
        start,
        duration,
        ClipSource::Color([13, 27, 39, 255]),
        Time::ZERO,
        None,
    )
}

fn rejected(app: &mut EditorApp, expected: BatchError) {
    let before = super::history(app);
    let range = app.state.timeline.range;
    let playhead = app.state.playhead;
    let candidates = app.silence_review.ranges().to_vec();
    let marked = marks(app);
    assert_eq!(apply_marked(app), Err(expected));
    assert_eq!(super::history(app), before);
    assert_eq!(app.state.timeline.range, range);
    assert_eq!(app.state.playhead, playhead);
    assert_eq!(app.silence_review.ranges(), candidates);
    assert_eq!(marks(app), marked);
    assert_eq!(app.silence_review.phase(), Phase::Ready);
}

mod stress;

mod additional;
mod narrow;
