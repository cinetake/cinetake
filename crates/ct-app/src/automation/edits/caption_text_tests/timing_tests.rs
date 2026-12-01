//! Exact explicit timing, without implicit trimming, curve shifts or metadata edits.
use super::*;

fn timing(caption: CaptionId, start: i64, end: i64) -> Edit {
    Edit::UpdateCaptionTiming {
        caption: U64(caption.0),
        start: I64(start),
        end: I64(end),
    }
}

#[test]
fn caption_timing_preflight_noop_rollback_and_stable_order_preserve_every_other_field() {
    let mut f = Fixture::new();
    let before = snapshot(&f.app);
    let original = f
        .app
        .project()
        .timeline
        .captions
        .cue(f.caption)
        .unwrap()
        .clone();
    let ms = Time::from_millis(1).ticks();
    let dto = json!({"edit":"update_caption_timing","caption":"18446744073709551615","start":"7","end":"705607"});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<Edit>(dto.clone()).unwrap()).unwrap(),
        dto
    );
    for value in [
        json!({"edit":"update_caption_timing","caption":1,"start":"0","end":"705600"}),
        json!({"edit":"update_caption_timing","caption":"01","start":"0","end":"705600"}),
        json!({"edit":"update_caption_timing","caption":"1","start":"-0","end":"705600"}),
        json!({"edit":"update_caption_timing","caption":"1","start":"0","end":705600}),
        json!({"edit":"update_caption_timing","caption":"1","start":"0","end":"9223372036854775808"}),
        json!({"edit":"update_caption_timing","caption":"1","start":"0","end":"705600","text":"cannot change"}),
    ] {
        assert!(serde_json::from_value::<Edit>(value).is_err());
    }
    for (start, end) in [
        (-1, ms),
        (0, 0),
        (ms, 0),
        (0, ms - 1),
        (i64::MIN, i64::MAX),
        (i64::MAX - 1, i64::MAX),
        (i64::MAX, i64::MIN),
    ] {
        let edit = timing(f.caption, start, end);
        assert_eq!(
            request(1, None, vec![edit.clone()])
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(
            apply(&mut f.app, &[edit], "Invalid exact timing")
                .err()
                .unwrap()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(snapshot(&f.app), before);
    }
    assert!(
        !apply(
            &mut f.app,
            &[timing(
                f.caption,
                original.start.ticks(),
                original.end.ticks()
            )],
            "Unchanged timing"
        )
        .unwrap()
        .changed
    );
    assert_eq!(
        snapshot(&f.app),
        before,
        "identical times do not sort or create history"
    );
    for later in [
        timing(CaptionId(u64::MAX), 0, ms),
        timing(f.caption, 0, ms - 1),
    ] {
        let expected = if matches!(&later,Edit::UpdateCaptionTiming {caption,..} if caption.0==u64::MAX)
        {
            Code::NotFound
        } else {
            Code::InvalidEdit
        };
        let failed = apply(
            &mut f.app,
            &[timing(f.caption, 7, 7 + ms), later],
            "Atomic timing rollback",
        )
        .err()
        .unwrap();
        assert_eq!((failed.code, failed.operation), (expected, Some(1)));
        assert_eq!(snapshot(&f.app), before);
    }
    // The interval alone is representable, but preserving the authored curves
    // would overflow their absolute key times. Ordinary model validation refuses.
    let overflow = timing(f.caption, i64::MAX - ms, i64::MAX);
    assert!(request(1, None, vec![overflow.clone()]).validate().is_ok());
    assert_eq!(
        apply(&mut f.app, &[overflow], "Preserve overflowing curves")
            .err()
            .unwrap()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(snapshot(&f.app), before);
    // Near-limit accepted times remain exact when all stored curves also fit.
    for (start, end) in [
        (7, 7 + ms),
        (i64::MAX - Time::from_millis(1000).ticks(), i64::MAX),
    ] {
        assert!(
            apply(
                &mut f.app,
                &[timing(f.caption, start, end)],
                "Exact extreme timing"
            )
            .unwrap()
            .changed
        );
        let mut expected = before.project.clone();
        let cue = expected.timeline.captions.cue_mut(f.caption).unwrap();
        cue.start = Time(start);
        cue.end = Time(end);
        expected.timeline.captions.sort();
        assert_eq!(
            f.app.root_project(),
            &expected,
            "only the two explicit values and order change"
        );
        assert!(f.app.doc.editor.undo());
        assert_eq!(f.app.root_project(), &before.project);
    }
    // The exact final one-ms interval is independently accepted without curves.
    let mut plain = Fixture::new();
    let mut project = plain.app.root_project().clone();
    let cue = project.timeline.captions.cue_mut(plain.caption).unwrap();
    cue.fade = None;
    cue.typewriter = None;
    plain.app.doc = Document::new(project, None);
    let plain_before = snapshot(&plain.app);
    assert!(
        apply(
            &mut plain.app,
            &[timing(plain.caption, i64::MAX - ms, i64::MAX)],
            "Exact final plain interval"
        )
        .unwrap()
        .changed
    );
    let mut expected = plain_before.project.clone();
    let cue = expected.timeline.captions.cue_mut(plain.caption).unwrap();
    cue.start = Time(i64::MAX - ms);
    cue.end = Time(i64::MAX);
    expected.timeline.captions.sort();
    assert_eq!(plain.app.root_project(), &expected);
    assert!(plain.app.doc.editor.undo());
    assert_eq!(plain.app.root_project(), &plain_before.project);
    // Overlap is ordinary caption behavior; start ordering still uses the shared sorter.
    let start = Time::from_millis(1500) + Time(7);
    let end = Time::from_millis(1700) + Time(7);
    let changed = apply(
        &mut f.app,
        &[timing(f.caption, start.ticks(), end.ticks())],
        "Explicit overlapping interval",
    )
    .unwrap();
    assert_eq!(
        changed.operations,
        vec![EditResult::UpdateCaptionTiming {
            caption: U64(f.caption.0)
        }]
    );
    let mut expected = before.project.clone();
    let cue = expected.timeline.captions.cue_mut(f.caption).unwrap();
    cue.start = start;
    cue.end = end;
    expected.timeline.captions.sort();
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(f.app.project().timeline.captions.cues[1].id, f.caption);
    assert_eq!(f.app.state.timeline.captions.selected, before.cue);
    assert_eq!(f.app.state.selection, before.selected);
    assert_eq!(
        (f.app.state.playhead, f.app.state.timeline.range),
        (before.playhead, before.range)
    );
    let after = snapshot(&f.app);
    assert!(
        !apply(
            &mut f.app,
            &[timing(f.caption, start.ticks(), end.ticks())],
            "Unchanged sorted interval"
        )
        .unwrap()
        .changed
    );
    assert_eq!(snapshot(&f.app), after);
    assert!(f.app.doc.editor.undo());
    assert_eq!(f.app.root_project(), &before.project);
    assert!(f.app.doc.editor.redo());
    assert_eq!(f.app.root_project(), &expected);
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|name| name == "update_caption_timing")
    );
    f.source_unchanged();
}
