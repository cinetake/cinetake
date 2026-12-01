use super::*;

pub(super) fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

pub(super) fn replace_project(
    app: &mut EditorApp,
    ctx: &Context,
    project: Project,
    selected: ClipId,
) {
    project.timeline.validate().unwrap();
    project.validate_media_references().unwrap();
    app.doc = crate::document::Document::new(project, None);
    app.media.reset_for(app.doc.root_project());
    app.state.selection = vec![selected];
    finish_assets(app, ctx);
}

pub(super) fn clip_mut(project: &mut Project, id: ClipId) -> &mut Clip {
    let place = project.timeline.find(id).unwrap();
    &mut project.timeline.tracks[place.track].clips[place.index]
}

pub(super) fn choose_inward(app: &mut EditorApp) {
    select(app, 0);
    assert!(adjust(app, true, ms(5_050)));
    assert!(adjust(app, false, ms(5_150)));
    assert_eq!(current_cut(app).unwrap(), ms(5_050)..ms(5_150));
}

pub(super) fn color(start: Time, duration: Time) -> Clip {
    Clip::new(
        start,
        duration,
        ClipSource::Color([19, 35, 51, 255]),
        Time::ZERO,
        None,
    )
}

pub(super) fn linear(start: Time, end: Time, from: f32, to: f32) -> Animatable<f32> {
    Animatable {
        value: from,
        keyframes: vec![
            Keyframe {
                time: start,
                value: from,
                easing: Easing::Linear,
            },
            Keyframe {
                time: end,
                value: to,
                easing: Easing::Linear,
            },
        ],
    }
}

pub(super) fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.000_02,
        "{actual} != {expected}"
    );
}

pub(super) fn assert_one_undo(
    app: &mut EditorApp,
    ctx: &Context,
    original: &Project,
    edited: &Project,
) {
    assert!(app.doc.editor.can_undo());
    app.execute(ctx, Action::Undo);
    assert_eq!(app.root_project(), original);
    assert!(
        !app.doc.editor.can_undo(),
        "one command must create exactly one step"
    );
    app.execute(ctx, Action::Redo);
    assert_eq!(app.root_project(), edited);
}

pub(super) fn assert_rejected_preserves_review(app: &mut EditorApp, ctx: &Context) {
    let before = history(app);
    let range = app.state.timeline.range;
    let at = app.state.playhead;
    let candidates = app.silence_review.ranges().to_vec();
    let phase = app.silence_review.phase();
    apply(app);
    commands::Command::Apply.execute(app, ctx);
    assert_eq!(history(app), before);
    assert_eq!(app.state.timeline.range, range);
    assert_eq!(app.state.playhead, at);
    assert_eq!(app.silence_review.phase(), phase);
    assert_eq!(app.silence_review.ranges(), candidates);
    assert!(!app.player.is_playing());
}
