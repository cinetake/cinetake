//! Existing effect-kind admission and slot-only changes, no render/source access.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{Annotation, Clip, Group, Project, Time, annotation::Shadow};
use egui::Context;

fn fixture() -> (Timeline, ClipId) {
    let mut a = Annotation::effect(EffectKind::Spotlight);
    a.size = [310.0, 80.0];
    a.style.fill = Some([20, 30, 40, 99]);
    a.style.shadow = Some(Shadow::default());
    a.style.corner_radius = -0.0;
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Annotation(Box::new(a)),
        Time::ZERO,
        None,
    );
    clip.name = Some("Retained region label".into());
    clip.transform
        .position
        .set_at(Time::from_millis(77), [4.0, 8.0], true);
    let mut timeline = Timeline::with_tracks(2);
    let id = timeline.insert_clip(0, clip.clone()).unwrap();
    timeline.insert_clip(1, clip).unwrap();
    timeline.add_marker(Time::from_millis(500), "Retained marker");
    (timeline, id)
}
fn effect(t: &mut Timeline) -> &mut RegionEffect {
    let ClipSource::Annotation(a) = &mut t.tracks[0].clips[0].source else {
        panic!("effect fixture")
    };
    let AnnotationKind::Effect(effect) = &mut a.kind else {
        panic!("effect fixture")
    };
    effect
}
fn pixels(value: u64) -> AnnotationRegionAmount {
    AnnotationRegionAmount::Pixels {
        millipixels: U64(value),
    }
}
fn ratio(value: u64) -> AnnotationRegionAmount {
    AnnotationRegionAmount::Ratio { ppm: U64(value) }
}
#[test]
fn annotation_region_kind_units_and_only_three_fields_keep_style_noop_bits_and_guards() {
    let (original, id) = fixture();
    for (kind, amount, expected_amount) in [
        (EffectKind::Blur, pixels(4_000), 4.0),
        (EffectKind::Pixelate, pixels(32_000), 32.0),
        (EffectKind::Highlight, ratio(250_000), 0.25),
        (EffectKind::Spotlight, ratio(600_000), 0.6),
    ] {
        let mut actual = original.clone();
        effect(&mut actual).kind = kind;
        let mut expected = actual.clone();
        let e = effect(&mut expected);
        e.amount = expected_amount;
        e.feather = 3.75;
        e.ellipse = false;
        set(&mut actual, id, &amount, 3_750, false).unwrap();
        assert_eq!(actual, expected);
        let bytes = serde_json::to_vec(&actual).unwrap();
        set(&mut actual, id, &amount, 3_750, false).unwrap();
        assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    }
    let mut actual = original.clone();
    let e = effect(&mut actual);
    e.amount = -0.0;
    e.feather = -0.0;
    e.ellipse = false;
    let bytes = serde_json::to_vec(&actual).unwrap();
    set(&mut actual, id, &ratio(0), 0, false).unwrap();
    assert_eq!(serde_json::to_vec(&actual).unwrap(), bytes);
    set(&mut actual, id, &ratio(0), 0, true).unwrap();
    assert_eq!(effect(&mut actual).amount.to_bits(), (-0.0_f32).to_bits());
    assert_eq!(effect(&mut actual).feather.to_bits(), (-0.0_f32).to_bits());
    for (kind, amount, feather) in [
        (EffectKind::Blur, ratio(500_000), 0),
        (EffectKind::Blur, pixels(100_001), 0),
        (EffectKind::Pixelate, pixels(1_999), 0),
        (EffectKind::Highlight, pixels(4_000), 0),
        (EffectKind::Spotlight, ratio(1_000_001), 0),
        (EffectKind::Spotlight, ratio(0), 200_001),
    ] {
        let mut bad = original.clone();
        effect(&mut bad).kind = kind;
        let before = bad.clone();
        assert!(set(&mut bad, id, &amount, feather, false).is_err());
        assert_eq!(bad, before);
    }
    for reason in 0..5 {
        let mut bad = original.clone();
        let target = if reason == 0 { ClipId(u64::MAX) } else { id };
        match reason {
            1 => bad.tracks[1].clips[0].id = id,
            2 => bad.tracks[0].locked = true,
            3 => bad.tracks[0].clips[0].source = ClipSource::Color([255; 4]),
            4 => {
                bad.tracks[0].clips[0].source =
                    ClipSource::Annotation(Box::new(Annotation::text("Retained text")))
            }
            _ => {}
        }
        let before = bad.clone();
        assert!(set(&mut bad, target, &ratio(600_000), 24_000, true).is_err());
        assert_eq!(bad, before, "guard{reason}");
    }
}
fn op(id: ClipId) -> Edit {
    Edit::SetAnnotationRegion {
        clip: U64(id.0),
        amount: ratio(600_000),
        feather_millipixels: U64(8_000),
        ellipse: false,
    }
}
fn history(a: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        a.doc.editor.revision(),
        a.doc.editor.undo_id(),
        a.doc.editor.redo_id(),
        a.doc.is_dirty(),
    )
}
#[test]
fn annotation_region_focused_actor_preserves_atomic_one_undo_noop_view_and_fixedpoint_guard() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (child, id) = fixture();
    let mut project = Project::default();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(project, None);
    assert!(app.doc.editor.focus(vec![group]));
    app.state.selection = vec![id];
    app.state.playhead = Time(7);
    app.state.timeline.range = Some((Time(1), Time(8)));
    let original = app.root_project().clone();
    let before = history(&app);
    let view = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    let result = edits::apply(&mut app, &[op(id)], "Generated region parameters").unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![EditResult::SetAnnotationRegion { clip: U64(id.0) }]
    );
    let changed = app.root_project().clone();
    let changed_history = history(&app);
    let mut expected = original.clone();
    let e = effect(expected.timeline.at_path_mut(&[group]).unwrap());
    e.amount = 0.6;
    e.feather = 8.0;
    e.ellipse = false;
    assert_eq!(changed, expected);
    assert!(
        !edits::apply(&mut app, &[op(id)], "Equal region parameters")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), changed_history);
    let first = Edit::SetAnnotationRegion {
        clip: U64(id.0),
        amount: ratio(700_000),
        feather_millipixels: U64(0),
        ellipse: true,
    };
    let failed = edits::apply(
        &mut app,
        &[first, op(ClipId(u64::MAX))],
        "Atomic refused region",
    )
    .err()
    .unwrap();
    assert_eq!((failed.code, failed.operation), (Code::NotFound, Some(1)));
    assert_eq!(app.root_project(), &changed);
    assert_eq!(history(&app), changed_history);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert_eq!(app.doc.editor.undo_id(), before.1);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &changed);
    app.doc.editor.apply_root_untracked(|p| {
        let at = p.timeline.find(group).unwrap();
        let c = &mut p.timeline.tracks[at.track].clips[at.index];
        c.duration = Time::from_millis(3000);
        c.source_len = Some(c.duration);
    });
    let stale = app.root_project().clone();
    let stale_history = history(&app);
    assert_eq!(
        edits::apply(&mut app, &[op(id)], "Refuse stale wrapper")
            .err()
            .unwrap()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &stale);
    assert_eq!(history(&app), stale_history);
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        view
    );
}
