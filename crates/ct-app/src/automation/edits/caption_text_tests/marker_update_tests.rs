//! Explicit local manual-marker edits never reinterpret a removed identity.
use super::*;

fn update(id: MarkerId, time: i64, label: &str) -> Edit {
    Edit::UpdateMarker {
        marker: U64(id.0),
        time: I64(time),
        label: label.into(),
    }
}
fn loaded_at_wrap(project: &Project) -> Project {
    let mut value: serde_json::Value =
        serde_json::from_str(&project.to_json(None).unwrap()).unwrap();
    value["timeline"]["next_id"] = json!(u64::MAX);
    Project::from_json(&serde_json::to_string(&value).unwrap(), None).unwrap()
}

#[test]
fn marker_update_canonical_noop_rollback_retired_identity_and_focused_locks_preserve_metadata() {
    let mut f = Fixture::new();
    let (first, group) = (f.first, f.group);
    let mut id = None;
    f.app.doc.editor.apply_untracked(|project| {
        let target = project
            .timeline
            .add_marker(Time::from_millis(100) + Time(7), "Old literal <marker>");
        id = Some(target);
        project
            .timeline
            .add_marker(Time::from_millis(800), "Other manual point");
        project
            .timeline
            .at_path_mut(&[group])
            .unwrap()
            .markers
            .push(ct_model::Marker {
                id: target,
                time: Time::from_millis(300),
                label: "Child namesake".into(),
            });
        let at = project.timeline.find(first).unwrap();
        project.timeline.tracks[at.track].clips[at.index]
            .markers
            .push(ct_model::ClipMarker {
                id: target,
                source_time: Time::from_millis(50),
                label: "Clip source point".into(),
            });
    });
    let id = id.unwrap();
    let address = ct_model::MarkerAddress {
        path: vec![],
        clip: None,
        id,
    };
    f.app.state.markers.selected = Some(address.clone());
    let before = snapshot(&f.app);
    let dto = json!({"edit":"update_marker","marker":"18446744073709551615","time":"7","label":" Literal <&界>\n "});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<Edit>(dto.clone()).unwrap()).unwrap(),
        dto
    );
    for value in [
        json!({"edit":"update_marker","marker":1,"time":"7","label":"x"}),
        json!({"edit":"update_marker","marker":"01","time":"7","label":"x"}),
        json!({"edit":"update_marker","marker":"1","time":"-0","label":"x"}),
        json!({"edit":"update_marker","marker":"1","time":7,"label":"x"}),
        json!({"edit":"update_marker","marker":"1","time":"9223372036854775808","label":"x"}),
        json!({"edit":"update_marker","marker":"1","time":"7","label":"x","clip":"1"}),
    ] {
        assert!(serde_json::from_value::<Edit>(value).is_err());
    }
    for text in [
        "x".repeat(MAX_TEXT_BYTES + 1),
        "界".repeat(MAX_TEXT_BYTES / 3 + 1),
        "bad\0label".into(),
    ] {
        assert_eq!(
            request(1, None, vec![update(id, 0, &text)])
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    assert!(
        request(1, None, vec![update(id, 0, &"x".repeat(MAX_TEXT_BYTES))])
            .validate()
            .is_ok()
    );
    for time in [-1, i64::MIN] {
        let edit = update(id, time, "Refused before clamp");
        assert_eq!(
            request(1, None, vec![edit.clone()])
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
        assert_eq!(
            apply(&mut f.app, &[edit], "Negative marker")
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
            &[update(
                id,
                (Time::from_millis(100) + Time(7)).ticks(),
                "Old literal <marker>"
            )],
            "Unchanged manual point"
        )
        .unwrap()
        .changed
    );
    assert_eq!(snapshot(&f.app), before);
    let failure = apply(
        &mut f.app,
        &[
            update(id, 7, "Tentative"),
            update(MarkerId(u64::MAX), 0, "Missing"),
        ],
        "Atomic marker rollback",
    )
    .err()
    .unwrap();
    assert_eq!((failure.code, failure.operation), (Code::NotFound, Some(1)));
    assert_eq!(snapshot(&f.app), before);
    assert_eq!(f.app.state.markers.selected, Some(address));
    assert!(
        apply(
            &mut f.app,
            &[update(id, i64::MAX, "")],
            "Exact maximum point"
        )
        .unwrap()
        .changed
    );
    let mut expected = before.project.clone();
    expected.timeline.move_marker(id, Time(i64::MAX)).unwrap();
    expected.timeline.rename_marker(id, "").unwrap();
    assert_eq!(f.app.root_project(), &expected);
    assert!(f.app.doc.editor.undo());
    assert_eq!(f.app.root_project(), &before.project);

    let mut session = Session::new(&f.app, "marker-update-focus-token".into()).unwrap();
    let root_ref = session.document_ref(&f.app);
    assert!(f.app.doc.editor.focus(vec![group]));
    let focused = snapshot(&f.app);
    assert_eq!(
        session
            .dispatch(
                &mut f.app,
                &f.ctx,
                request(1, Some(root_ref), vec![update(id, 7, "Wrong scope")])
            )
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(snapshot(&f.app), focused);
    let current = session.document_ref(&f.app);
    assert!(matches!(
        session
            .dispatch(
                &mut f.app,
                &f.ctx,
                request(2, Some(current), vec![update(id, 7, "Local child only")])
            )
            .result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    let mut expected = focused.project.clone();
    let child = expected.timeline.at_path_mut(&[group]).unwrap();
    child.move_marker(id, Time(7)).unwrap();
    child.rename_marker(id, "Local child only").unwrap();
    assert_eq!(
        f.app.root_project(),
        &expected,
        "neither root namesake nor clip-source marker changes"
    );
    f.app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[2].locked = true);
    let current = session.document_ref(&f.app);
    let locked = snapshot(&f.app);
    assert_eq!(
        session
            .dispatch(
                &mut f.app,
                &f.ctx,
                request(3, Some(current), vec![update(id, 7, "Locked")])
            )
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(snapshot(&f.app), locked);
    f.source_unchanged();

    // A fresh loaded lineage can reuse an imported hole after cursor wrap. Prove
    // that actual model precondition; new update batches must refuse the alias.
    let mut alias = Fixture::new();
    let mut project = alias.app.root_project().clone();
    project.timeline.markers = vec![ct_model::Marker {
        id: MarkerId(u64::MAX),
        time: Time::from_millis(900),
        label: "Maximum".into(),
    }];
    let mut project = loaded_at_wrap(&project);
    let retired = project
        .timeline
        .add_marker(Time::from_millis(100), "Imported hole");
    let project = loaded_at_wrap(&project);
    let mut witness = project.clone();
    witness.timeline.remove_marker(retired).unwrap();
    let reused = witness
        .timeline
        .add_marker(Time::from_millis(200), "New point");
    assert_eq!(reused, retired);
    alias.app.doc = Document::new(project.clone(), None);
    let before_alias = snapshot(&alias.app);
    let remove = Edit::RemoveMarker {
        marker: U64(retired.0),
    };
    let add = Edit::AddMarker {
        time: I64(Time::from_millis(200).ticks()),
        label: "New point".into(),
    };
    let failure = apply(
        &mut alias.app,
        &[
            remove.clone(),
            add.clone(),
            update(retired, 0, "Must not redirect"),
        ],
        "Retired marker cannot alias",
    )
    .err()
    .unwrap();
    assert_eq!(
        (failure.code, failure.operation),
        (Code::InvalidEdit, Some(1))
    );
    assert_eq!(snapshot(&alias.app), before_alias);
    let legacy = apply(&mut alias.app, &[remove, add], "Existing add/remove domain").unwrap();
    assert_eq!(
        legacy.operations[1],
        EditResult::AddMarker {
            marker: U64(retired.0)
        }
    );
    assert_eq!(
        alias.app.root_project(),
        &witness,
        "old batches without UpdateMarker retain their existing behavior"
    );
    alias.source_unchanged();
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|name| name == "update_marker")
    );
}
