//! Canonical whole-fade replacement is explicit; no timing or reveal inference.
use super::*;

fn set(id: CaptionId, entry: i64, exit: i64) -> Edit {
    Edit::SetCaptionFade {
        caption: U64(id.0),
        entry: I64(entry),
        exit: I64(exit),
    }
}
fn clear(id: CaptionId) -> Edit {
    Edit::ClearCaptionFade { caption: U64(id.0) }
}

#[test]
fn caption_fade_bounds_custom_replacement_noops_rollback_and_absolute_validation_are_exact() {
    let mut f = Fixture::new();
    let before = snapshot(&f.app);
    let duration = Time::from_millis(800);
    let ms = Time::from_millis(1).ticks();
    let dto =
        json!({"edit":"set_caption_fade","caption":"18446744073709551615","entry":"7","exit":"0"});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<Edit>(dto.clone()).unwrap()).unwrap(),
        dto
    );
    for value in [
        json!({"edit":"set_caption_fade","caption":1,"entry":"0","exit":"0"}),
        json!({"edit":"set_caption_fade","caption":"01","entry":"0","exit":"0"}),
        json!({"edit":"set_caption_fade","caption":"1","entry":"-0","exit":"0"}),
        json!({"edit":"set_caption_fade","caption":"1","entry":0,"exit":"0"}),
        json!({"edit":"set_caption_fade","caption":"1","entry":"0","exit":"9223372036854775808"}),
        json!({"edit":"set_caption_fade","caption":"1","entry":"0","exit":"0","curve":{}}),
        json!({"edit":"clear_caption_fade","caption":"1","entry":"0"}),
    ] {
        assert!(serde_json::from_value::<Edit>(value).is_err());
    }
    for (entry, exit) in [(-1, 0), (0, -1), (i64::MIN, 0)] {
        let edit = set(f.caption, entry, exit);
        assert_eq!(
            request(1, None, vec![edit.clone()])
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(
            apply(&mut f.app, &[edit], "Negative edge")
                .err()
                .unwrap()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(snapshot(&f.app), before);
    }
    for (entry, exit) in [
        (duration.ticks() + 1, 0),
        (duration.ticks(), 1),
        (i64::MAX, 0),
        (i64::MAX, i64::MAX),
    ] {
        assert_eq!(
            apply(
                &mut f.app,
                &[set(f.caption, entry, exit)],
                "No edge clamping"
            )
            .err()
            .unwrap()
            .code,
            Code::InvalidEdit
        );
        assert_eq!(snapshot(&f.app), before);
    }
    for edit in [set(CaptionId(u64::MAX), 0, 0), clear(CaptionId(u64::MAX))] {
        assert_eq!(
            apply(&mut f.app, &[edit], "Missing cue")
                .err()
                .unwrap()
                .code,
            Code::NotFound
        );
        assert_eq!(snapshot(&f.app), before);
    }
    let other = f.app.project().timeline.captions.cues[1].id;
    assert!(
        !apply(
            &mut f.app,
            &[
                set(
                    f.caption,
                    Time::from_millis(200).ticks(),
                    Time::from_millis(200).ticks()
                ),
                clear(other)
            ],
            "Both admitted no-ops"
        )
        .unwrap()
        .changed
    );
    assert_eq!(snapshot(&f.app), before);
    for (operations, code) in [
        (
            vec![set(f.caption, 0, 0), clear(CaptionId(u64::MAX))],
            Code::NotFound,
        ),
        (
            vec![clear(f.caption), set(f.caption, duration.ticks(), 1)],
            Code::InvalidEdit,
        ),
    ] {
        let failure = apply(&mut f.app, &operations, "All-or-none fade")
            .err()
            .unwrap();
        assert_eq!((failure.code, failure.operation), (code, Some(1)));
        assert_eq!(snapshot(&f.app), before);
    }
    // Accepted phase-preserved/custom keys remain untouched until this explicit Set.
    f.app.doc.editor.apply_untracked(|project| {
        let fade = project
            .timeline
            .captions
            .cue_mut(f.caption)
            .unwrap()
            .fade
            .as_mut()
            .unwrap();
        fade.shift(Time::from_millis(-10));
        fade.opacity.value = 0.5;
    });
    f.app.root_project().timeline.validate().unwrap();
    let custom = snapshot(&f.app);
    let entry = Time::from_millis(300);
    let exit = Time::from_millis(100);
    assert!(
        apply(
            &mut f.app,
            &[set(f.caption, entry.ticks(), exit.ticks())],
            "Explicit full fade replacement"
        )
        .unwrap()
        .changed
    );
    let fade = f
        .app
        .project()
        .timeline
        .captions
        .cue(f.caption)
        .unwrap()
        .fade
        .as_ref()
        .unwrap();
    assert_eq!(
        fade.opacity
            .keyframes
            .iter()
            .map(|key| (key.time, key.value))
            .collect::<Vec<_>>(),
        vec![
            (Time::ZERO, 0.0),
            (entry, 1.0),
            (Time::from_millis(700), 1.0),
            (duration, 0.0)
        ]
    );
    assert!(
        fade.opacity
            .keyframes
            .iter()
            .all(|key| key.easing == ct_model::Easing::Linear)
    );
    let mut expected = custom.project.clone();
    expected.timeline.captions.cue_mut(f.caption).unwrap().fade =
        Some(CaptionFade::with_durations(duration, entry, exit).unwrap());
    assert_eq!(
        f.app.root_project(),
        &expected,
        "all other cue/clip/source fields and order are exact"
    );
    let canonical = snapshot(&f.app);
    assert!(
        !apply(
            &mut f.app,
            &[set(f.caption, entry.ticks(), exit.ticks())],
            "Equal complete curve"
        )
        .unwrap()
        .changed
    );
    assert_eq!(snapshot(&f.app), canonical);
    assert!(
        apply(&mut f.app, &[clear(f.caption)], "Remove only opacity fade")
            .unwrap()
            .changed
    );
    let mut cleared = expected.clone();
    cleared.timeline.captions.cue_mut(f.caption).unwrap().fade = None;
    assert_eq!(f.app.root_project(), &cleared);
    assert!(f.app.doc.editor.undo());
    assert_eq!(f.app.root_project(), &expected);
    assert!(f.app.doc.editor.undo());
    assert_eq!(f.app.root_project(), &custom.project);
    assert!(!f.app.doc.editor.can_undo());
    assert!(f.app.doc.editor.redo());
    assert_eq!(f.app.root_project(), &expected);
    assert!(
        apply(
            &mut f.app,
            &[set(f.caption, 0, 0)],
            "Constant fade remains Some"
        )
        .unwrap()
        .changed
    );
    let constant = f
        .app
        .project()
        .timeline
        .captions
        .cue(f.caption)
        .unwrap()
        .fade
        .as_ref()
        .unwrap();
    assert_eq!(constant.opacity.value, 1.0);
    assert!(constant.opacity.keyframes.is_empty());
    let before_extreme = snapshot(&f.app);
    let failure = apply(
        &mut f.app,
        &[
            Edit::UpdateCaptionTiming {
                caption: U64(f.caption.0),
                start: I64(i64::MAX - ms),
                end: I64(i64::MAX),
            },
            set(f.caption, 0, 0),
        ],
        "Preserved reveal absolute time still refuses",
    )
    .err()
    .unwrap();
    assert_eq!(failure.code, Code::InvalidEdit);
    assert_eq!(
        snapshot(&f.app),
        before_extreme,
        "constant fade cannot bypass validation of preserved Typewriter keys"
    );
    assert_eq!(f.app.state.selection, custom.selected);
    assert_eq!(f.app.state.timeline.captions.selected, custom.cue);
    assert_eq!(
        (f.app.state.playhead, f.app.state.timeline.range),
        (custom.playhead, custom.range)
    );
    for name in ["set_caption_fade", "clear_caption_fade"] {
        assert!(
            Capabilities::default()
                .batch_edits
                .iter()
                .any(|op| op == name)
        );
    }
    f.source_unchanged();
}
