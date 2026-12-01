//! Explicit intervals, transaction-local identities and ordinary Undo semantics.
use super::*;

fn add(start: i64, end: i64, text: &str) -> Edit {
    Edit::AddCaption {
        start: I64(start),
        end: I64(end),
        text: text.into(),
    }
}
fn remove(id: CaptionId) -> Edit {
    Edit::RemoveCaption { caption: U64(id.0) }
}
fn inspected(
    session: &mut Session,
    app: &mut EditorApp,
    ctx: &Context,
    sequence: u64,
) -> DocumentRef {
    let request = Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: None,
        command: Command::Inspect {
            clip_offset: U64(0),
            marker_offset: U64(0),
            limit: 1,
        },
    };
    let Outcome::Inspection(info) = session.dispatch(app, ctx, request).result.unwrap() else {
        panic!("Inspect reference required");
    };
    info.document
}

#[test]
fn caption_add_rejects_invalid_intervals_before_clamp_and_preserves_exact_extremes() {
    let mut f = Fixture::new();
    let before = snapshot(&f.app);
    let ms = Time::from_millis(1).ticks();
    for (start, end) in [
        (-1, ms),
        (0, 0),
        (ms, 0),
        (0, ms - 1),
        (i64::MIN, i64::MAX),
        (i64::MAX - 1, i64::MAX),
        (i64::MAX, i64::MIN),
    ] {
        let op = add(start, end, "Never widened");
        assert_eq!(
            request(1, None, vec![op.clone()])
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(
            apply(&mut f.app, &[op], "Invalid explicit interval")
                .err()
                .unwrap()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(snapshot(&f.app), before);
    }
    for value in [
        json!({"edit":"add_caption","start":0,"end":"705600","text":"x"}),
        json!({"edit":"add_caption","start":"-0","end":"705600","text":"x"}),
        json!({"edit":"add_caption","start":"0","end":"9223372036854775808","text":"x"}),
        json!({"edit":"add_caption","start":"0","end":"705600","text":"x","style":{}}),
        json!({"edit":"remove_caption","caption":"01"}),
        json!({"edit":"remove_caption","caption":"1","ripple":true}),
    ] {
        assert!(serde_json::from_value::<Edit>(value).is_err());
    }
    for text in [
        "x".repeat(MAX_TEXT_BYTES + 1),
        "界".repeat(MAX_TEXT_BYTES / 3 + 1),
        "bad\0text".into(),
    ] {
        assert_eq!(
            request(1, None, vec![add(0, ms, &text)])
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    for (start, end) in [(7, 7 + ms), (i64::MAX - ms, i64::MAX)] {
        let op = add(start, end, " Exact <literal> \n界 ");
        assert!(request(1, None, vec![op.clone()]).validate().is_ok());
        let result = apply(&mut f.app, &[op], "Exact explicit interval").unwrap();
        let EditResult::AddCaption { caption } = &result.operations[0] else {
            panic!("created caption ID expected");
        };
        let cue = f
            .app
            .project()
            .timeline
            .captions
            .cue(CaptionId(caption.0))
            .unwrap();
        assert_eq!((cue.start.ticks(), cue.end.ticks()), (start, end));
        assert_eq!(cue.text, " Exact <literal> \n界 ");
        assert_eq!(cue.style, ct_model::captions::CaptionStyle::default());
        assert!(
            cue.fade.is_none()
                && cue.typewriter.is_none()
                && cue.identifier.is_none()
                && cue.settings.is_empty()
        );
        assert!(f.app.doc.editor.undo());
        assert_eq!(f.app.root_project(), &before.project);
    }
    for name in ["add_caption", "remove_caption"] {
        assert!(
            Capabilities::default()
                .batch_edits
                .iter()
                .any(|op| op == name)
        );
    }
    f.source_unchanged();
}

#[test]
fn mixed_cue_batch_rolls_back_then_retries_one_id_with_undo_redo_save_and_selective_cleanup() {
    let mut f = Fixture::new();
    let before = snapshot(&f.app);
    let start = Time::from_millis(1500) + Time(7);
    let end = start + Time::from_millis(1);
    let failed = apply(
        &mut f.app,
        &[
            add(start.ticks(), end.ticks(), "tentative"),
            remove(CaptionId(u64::MAX)),
        ],
        "Missing later cue",
    )
    .err()
    .unwrap();
    assert_eq!((failed.code, failed.operation), (Code::NotFound, Some(1)));
    assert_eq!(snapshot(&f.app), before);
    let erased = f.app.project().timeline.captions.cues[1].id;
    f.app.state.timeline.captions.selected = Some(erased);
    let before = snapshot(&f.app);
    let mut session = Session::new(&f.app, "caption-cues-test-token".into()).unwrap();
    let reference = inspected(&mut session, &mut f.app, &f.ctx, 1);
    let text = " Explicit default <cue> \n界 ";
    let req = request(
        2,
        Some(reference),
        vec![
            remove(erased),
            add(start.ticks(), end.ticks(), text),
            Edit::RenameClip {
                clip: U64(f.first.0),
                name: Some("Explicit mixed rename".into()),
            },
        ],
    );
    let stale_reference = req.document.clone();
    let reply = session.dispatch(&mut f.app, &f.ctx, req.clone());
    let Outcome::Edited {
        changed: true,
        operations,
        ..
    } = reply.result.as_ref().unwrap()
    else {
        panic!("one changed mixed batch expected");
    };
    let EditResult::AddCaption { caption: created } = &operations[1] else {
        panic!("created ID expected");
    };
    assert_ne!(created.0, erased.0);
    let mut expected = before.project.clone();
    let expected_id = expected.timeline.captions.add(start, end, text.into());
    assert_eq!(
        created.0, expected_id.0,
        "removed pre-batch ID stays reserved"
    );
    expected
        .timeline
        .captions
        .cues
        .retain(|cue| cue.id != erased);
    expected
        .timeline
        .rename_clip(f.first, Some("Explicit mixed rename".into()))
        .unwrap();
    assert_eq!(f.app.root_project(), &expected);
    assert_eq!(
        f.app.state.timeline.captions.selected, None,
        "clear only truly removed selected cue"
    );
    assert_eq!(f.app.state.selection, before.selected);
    assert_eq!(
        (f.app.state.playhead, f.app.state.timeline.range),
        (before.playhead, before.range)
    );
    let after = snapshot(&f.app);
    assert_eq!(session.dispatch(&mut f.app, &f.ctx, req), reply);
    assert_eq!(
        snapshot(&f.app),
        after,
        "retry does not allocate another ID"
    );
    assert!(f.app.doc.editor.undo());
    assert_eq!(f.app.root_project(), &before.project);
    assert!(!f.app.doc.editor.can_undo());
    assert!(f.app.doc.editor.redo());
    assert_eq!(f.app.root_project(), &expected);
    let before_stale = snapshot(&f.app);
    assert_eq!(
        session
            .dispatch(
                &mut f.app,
                &f.ctx,
                request(3, stale_reference, vec![remove(f.caption)])
            )
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(snapshot(&f.app), before_stale);
    let saved = f.directory.path().join("caption-cue-batch.ctproj");
    f.app.doc.save_as(&saved).unwrap();
    assert_eq!(Document::open(&saved).unwrap().root_project(), &expected);
    f.source_unchanged();
    let mut control = Fixture::new();
    let surviving = control.caption;
    let removed = control.app.project().timeline.captions.cues[1].id;
    assert!(
        apply(&mut control.app, &[remove(removed)], "Surviving selection")
            .unwrap()
            .changed
    );
    assert_eq!(
        control.app.state.timeline.captions.selected,
        Some(surviving)
    );
}

#[test]
fn remove_then_split_identity_alias_rolls_back_but_valid_and_legacy_splits_remain() {
    let mut f = Fixture::new();
    let erased = f.app.project().timeline.captions.cues[1].id;
    f.app.state.timeline.captions.selected = Some(erased);
    let before = snapshot(&f.app);
    let mut witness = before.project.timeline.clone();
    witness.captions.cues.retain(|cue| cue.id != erased);
    witness.split(&[f.first], Time::from_millis(500)).unwrap();
    assert!(
        witness.captions.cue(erased).is_some(),
        "ordinary model really reuses the removed ID without batch reservation"
    );
    let split = Edit::SplitClip {
        clip: U64(f.first.0),
        time: I64(Time::from_millis(500).ticks()),
    };
    let failure = apply(
        &mut f.app,
        &[remove(erased), split],
        "Cannot alias removed caption",
    )
    .err()
    .unwrap();
    assert_eq!(
        (failure.code, failure.operation),
        (Code::InvalidEdit, Some(1))
    );
    assert_eq!(
        snapshot(&f.app),
        before,
        "including surviving import data and selection on rollback"
    );
    for caption_edit in [false, true] {
        let mut control = Fixture::new();
        let mut operations = Vec::new();
        if caption_edit {
            operations.push(add(
                Time::from_millis(2500).ticks(),
                Time::from_millis(2600).ticks(),
                "New explicit cue",
            ));
        }
        operations.push(Edit::SplitClip {
            clip: U64(control.first.0),
            time: I64(Time::from_millis(500).ticks()),
        });
        assert!(
            apply(&mut control.app, &operations, "Nonaliasing split")
                .unwrap()
                .changed
        );
        control.app.project().timeline.validate().unwrap();
        control.source_unchanged();
    }
    f.source_unchanged();
}
