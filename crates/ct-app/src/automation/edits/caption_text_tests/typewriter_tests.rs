//! Exact visual reveal durations, with fade/text and authored metadata preserved.
use super::*;

fn set(id: CaptionId, duration: i64) -> Edit {
    Edit::SetCaptionTypewriter {
        caption: U64(id.0),
        duration: I64(duration),
    }
}
fn clear(id: CaptionId) -> Edit {
    Edit::ClearCaptionTypewriter { caption: U64(id.0) }
}

#[test]
fn caption_typewriter_bounds_custom_replacement_noops_rollback_and_absolute_guard_are_exact() {
    let mut f = Fixture::new();
    let before = snapshot(&f.app);
    let span = Time::from_millis(800);
    let ms = Time::from_millis(1).ticks();
    let dto =
        json!({"edit":"set_caption_typewriter","caption":"18446744073709551615","duration":"7"});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<Edit>(dto.clone()).unwrap()).unwrap(),
        dto
    );
    for value in [
        json!({"edit":"set_caption_typewriter","caption":1,"duration":"0"}),
        json!({"edit":"set_caption_typewriter","caption":"01","duration":"0"}),
        json!({"edit":"set_caption_typewriter","caption":"1","duration":"-0"}),
        json!({"edit":"set_caption_typewriter","caption":"1","duration":0}),
        json!({"edit":"set_caption_typewriter","caption":"1","duration":"9223372036854775808"}),
        json!({"edit":"set_caption_typewriter","caption":"1","duration":"0","words":[]}),
        json!({"edit":"clear_caption_typewriter","caption":"1","duration":"0"}),
    ] {
        assert!(serde_json::from_value::<Edit>(value).is_err());
    }
    for duration in [-1, i64::MIN] {
        let edit = set(f.caption, duration);
        assert_eq!(
            request(1, None, vec![edit.clone()])
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(
            apply(&mut f.app, &[edit], "Negative reveal")
                .err()
                .unwrap()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(snapshot(&f.app), before);
    }
    for duration in [span.ticks() + 1, i64::MAX] {
        assert_eq!(
            apply(
                &mut f.app,
                &[set(f.caption, duration)],
                "No reveal clamping"
            )
            .err()
            .unwrap()
            .code,
            Code::InvalidEdit
        );
        assert_eq!(snapshot(&f.app), before);
    }
    for edit in [set(CaptionId(u64::MAX), 0), clear(CaptionId(u64::MAX))] {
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
            &[set(f.caption, Time::from_millis(400).ticks()), clear(other)],
            "Equal reveal and absent reveal"
        )
        .unwrap()
        .changed
    );
    assert_eq!(snapshot(&f.app), before);
    for (operations, code) in [
        (
            vec![set(f.caption, 0), clear(CaptionId(u64::MAX))],
            Code::NotFound,
        ),
        (
            vec![clear(f.caption), set(f.caption, span.ticks() + 1)],
            Code::InvalidEdit,
        ),
    ] {
        let failed = apply(&mut f.app, &operations, "All-or-none reveal")
            .err()
            .unwrap();
        assert_eq!((failed.code, failed.operation), (code, Some(1)));
        assert_eq!(snapshot(&f.app), before);
    }
    f.app.doc.editor.apply_untracked(|project| {
        let reveal = &mut project
            .timeline
            .captions
            .cue_mut(f.caption)
            .unwrap()
            .typewriter
            .as_mut()
            .unwrap()
            .reveal;
        reveal.shift(Time::from_millis(-10));
        reveal.opacity.value = 0.5;
    });
    f.app.root_project().timeline.validate().unwrap();
    let custom = snapshot(&f.app);
    let changed = apply(
        &mut f.app,
        &[set(f.caption, span.ticks())],
        "Explicit complete-cue reveal",
    )
    .unwrap();
    assert!(changed.changed);
    assert_eq!(
        changed.operations,
        vec![EditResult::SetCaptionTypewriter {
            caption: U64(f.caption.0)
        }]
    );
    let effect = f
        .app
        .project()
        .timeline
        .captions
        .cue(f.caption)
        .unwrap()
        .typewriter
        .as_ref()
        .unwrap();
    assert_eq!(
        effect
            .reveal
            .opacity
            .keyframes
            .iter()
            .map(|key| (key.time, key.value))
            .collect::<Vec<_>>(),
        vec![(Time::ZERO, 0.0), (span, 1.0)]
    );
    assert!(
        effect
            .reveal
            .opacity
            .keyframes
            .iter()
            .all(|key| key.easing == ct_model::Easing::Linear)
    );
    let mut expected = custom.project.clone();
    expected
        .timeline
        .captions
        .cue_mut(f.caption)
        .unwrap()
        .typewriter = Some(CaptionTypewriter::with_reveal_duration(span, span).unwrap());
    assert_eq!(
        f.app.root_project(),
        &expected,
        "fade/text/ticks/order/styles/import/source fields remain exact"
    );
    let canonical = snapshot(&f.app);
    assert!(
        !apply(
            &mut f.app,
            &[set(f.caption, span.ticks())],
            "Equal complete effect"
        )
        .unwrap()
        .changed
    );
    assert_eq!(snapshot(&f.app), canonical);
    assert!(
        apply(&mut f.app, &[clear(f.caption)], "Remove visual reveal only")
            .unwrap()
            .changed
    );
    let mut cleared = expected.clone();
    cleared
        .timeline
        .captions
        .cue_mut(f.caption)
        .unwrap()
        .typewriter = None;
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
            &[set(f.caption, 0)],
            "Instant reveal remains Some"
        )
        .unwrap()
        .changed
    );
    let instant = f
        .app
        .project()
        .timeline
        .captions
        .cue(f.caption)
        .unwrap()
        .typewriter
        .as_ref()
        .unwrap();
    assert_eq!(instant.reveal.opacity.value, 1.0);
    assert!(instant.reveal.opacity.keyframes.is_empty());
    let before_extreme = snapshot(&f.app);
    let failure = apply(
        &mut f.app,
        &[
            Edit::UpdateCaptionTiming {
                caption: U64(f.caption.0),
                start: I64(i64::MAX - ms),
                end: I64(i64::MAX),
            },
            set(f.caption, 0),
        ],
        "Preserved fade absolute keys still refuse",
    )
    .err()
    .unwrap();
    assert_eq!(failure.code, Code::InvalidEdit);
    assert_eq!(
        snapshot(&f.app),
        before_extreme,
        "instant reveal cannot bypass validation of preserved fade keys"
    );
    assert_eq!(f.app.state.selection, custom.selected);
    assert_eq!(f.app.state.timeline.captions.selected, custom.cue);
    assert_eq!(
        (f.app.state.playhead, f.app.state.timeline.range),
        (custom.playhead, custom.range)
    );
    for name in ["set_caption_typewriter", "clear_caption_typewriter"] {
        assert!(
            Capabilities::default()
                .batch_edits
                .iter()
                .any(|op| op == name)
        );
    }
    f.source_unchanged();
}
