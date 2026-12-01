//! Owned temporary files and synthetic DTOs only; no device or media decoding.
use super::*;
use serde_json::json;

fn cancel() -> AtomicBool {
    AtomicBool::new(false)
}

fn sync_plan_raw(plan: &mut Plan) {
    plan.raw["id"] = json!(plan.package_id);
    plan.raw["origin"]["revision"] = json!(plan.revision);
    plan.raw["canvas"]["width"] = json!(plan.canvas.width);
    plan.raw["shots"] = json!(plan.shots.iter().enumerate().map(|(i,shot)| json!({
        "id":shot.id,"revision":shot.revision,"order":i+1,"title":"Title","instruction":"Literal instruction"
    })).collect::<Vec<_>>());
}
fn plan() -> Plan {
    let raw = json!({
        "format":"scene-package","version":"1.0","kind":"shotlist","id":"package_a",
        "createdAt":"2026-11-11T10:00:00Z","generator":{"name":"Generated fixture","version":"1"},
        "requiredFeatures":[],"optionalFeatures":[],"files":[],
        "origin":{"projectRef":"project_a","revision":"r1"},
        "canvas":{"width":160,"height":90,"frameRate":{"num":30,"den":1},"sampleRate":48000},
        "shots":[{"id":"shot_a","revision":"s1","order":1,"title":"Title","instruction":"Literal instruction"}]
    });
    Plan {
        package_id: "package_a".into(),
        project_ref: "project_a".into(),
        revision: "r1".into(),
        content_key: [1; 32],
        canvas: Canvas {
            width: 160,
            height: 90,
            frame_num: 30,
            frame_den: 1,
            sample_rate: 48000,
        },
        shots: vec![PlannedShot {
            id: "shot_a".into(),
            revision: "s1".into(),
        }],
        raw,
    }
}
fn complete(session: &mut Session, shot: &str) -> TakeRecord {
    let take = session.reserve(shot, None, &cancel()).unwrap();
    let paths = session.paths(&take.id).unwrap();
    fs::write(&paths.project, b"owned editable checkpoint").unwrap();
    fs::write(
        paths.recordings.join("source.mkv"),
        b"owned synthetic source bytes",
    )
    .unwrap();
    session
        .mark_started(&take.id, "2026-11-11T10:01:00Z", &cancel())
        .unwrap();
    session.complete(&take.id, &cancel()).unwrap();
    state::take(session.snapshot(), &take.id).unwrap().clone()
}
fn content(take: &TakeRecord, key: u8, canvas: Canvas) -> ContentInput {
    ContentInput {
        take_id: take.id.clone(),
        source_key: [key; 32],
        content: RenderedContent {
            content_hash: [key; 32],
            render_key: [key + 1; 32],
            sha256: [key + 2; 32],
            bytes: 1000 + u64::from(key),
            canvas,
            metadata: json!({"duration":705600000,"audioSamples":48000}),
        },
    }
}
fn publish(session: &mut Session, inputs: Vec<ContentInput>) -> PublicationPlan {
    let proposal = session.plan_publication(inputs, &cancel()).unwrap();
    let pending = session
        .begin_publication(
            &proposal,
            session.root().join("outgoing.scenepkg"),
            &cancel(),
        )
        .unwrap();
    session
        .finish_publication(
            &pending.id,
            PublicationOutcome::Published {
                bytes: 12345,
                sha256: [9; 32],
            },
        )
        .unwrap();
    proposal
}

#[test]
fn takes_session_reopens_immutable_bindings_and_consumed_cancelled_numbers() {
    let directory = tempfile::tempdir().unwrap();
    let mut session = Session::initialize(directory.path(), &plan(), &cancel()).unwrap();
    let first = complete(&mut session, "shot_a");
    let aborted = session.reserve("shot_a", None, &cancel()).unwrap();
    session.discard(&aborted.id, &cancel()).unwrap();
    let original = session.snapshot().clone();
    drop(session);
    let mut reopened = Session::open(directory.path(), &cancel()).unwrap();
    assert_eq!(reopened.snapshot(), &original);
    let next = reopened.reserve("shot_a", None, &cancel()).unwrap();
    assert_eq!((first.number, aborted.number, next.number), (1, 2, 3));
    assert_ne!(first.id, next.id);
    assert_eq!(
        fs::read(
            reopened
                .paths(&first.id)
                .unwrap()
                .recordings
                .join("source.mkv")
        )
        .unwrap(),
        b"owned synthetic source bytes"
    );
}

#[test]
fn takes_session_start_is_once_and_completion_requires_checkpoint_and_start() {
    let directory = tempfile::tempdir().unwrap();
    let mut session = Session::initialize(directory.path(), &plan(), &cancel()).unwrap();
    let take = session.reserve("shot_a", None, &cancel()).unwrap();
    assert!(session.complete(&take.id, &cancel()).is_err());
    fs::write(session.paths(&take.id).unwrap().project, b"checkpoint").unwrap();
    assert!(session.complete(&take.id, &cancel()).is_err());
    assert!(
        session
            .mark_started(&take.id, "2026-11-11T10:01:00.123Z", &cancel())
            .unwrap()
    );
    let sequence = session.snapshot().sequence;
    assert!(
        !session
            .mark_started(&take.id, "2026-11-11T10:01:00.123Z", &cancel())
            .unwrap()
    );
    assert!(
        session
            .mark_started(&take.id, "2026-11-11T10:01:01Z", &cancel())
            .is_err()
    );
    assert_eq!(session.snapshot().sequence, sequence);
    assert!(session.complete(&take.id, &cancel()).unwrap());
    assert!(!session.complete(&take.id, &cancel()).unwrap());
}

#[test]
fn takes_session_discard_restore_and_preference_are_atomic_without_source_deletion() {
    let directory = tempfile::tempdir().unwrap();
    let mut session = Session::initialize(directory.path(), &plan(), &cancel()).unwrap();
    let a = complete(&mut session, "shot_a");
    let b = complete(&mut session, "shot_a");
    session.prefer(&a.id, &cancel()).unwrap();
    session.prefer(&b.id, &cancel()).unwrap();
    assert!(!state::take(session.snapshot(), &a.id).unwrap().preferred);
    session.discard(&b.id, &cancel()).unwrap();
    assert!(!state::take(session.snapshot(), &b.id).unwrap().preferred);
    session.restore(&b.id, &cancel()).unwrap();
    assert!(!state::take(session.snapshot(), &b.id).unwrap().preferred);
    assert!(
        session
            .paths(&b.id)
            .unwrap()
            .recordings
            .join("source.mkv")
            .exists()
    );
    session.prefer(&b.id, &cancel()).unwrap();
    drop(session);
    let reopened = Session::open(directory.path(), &cancel()).unwrap();
    assert_eq!(
        reopened
            .snapshot()
            .takes
            .iter()
            .filter(|t| t.preferred)
            .count(),
        1
    );
    assert_eq!(
        reopened
            .snapshot()
            .takes
            .iter()
            .find(|t| t.preferred)
            .unwrap()
            .id,
        b.id
    );
}

#[test]
fn takes_session_unpublished_edits_and_a_b_a_keep_known_versions_and_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let mut session = Session::initialize(directory.path(), &plan(), &cancel()).unwrap();
    let take = complete(&mut session, "shot_a");
    let a = content(&take, 1, plan().canvas);
    let b = content(&take, 2, plan().canvas);
    let c = content(&take, 3, plan().canvas);
    assert_eq!(publish(&mut session, vec![a.clone()]).items[0].version, 1);
    let sequence = session.snapshot().sequence;
    assert_eq!(
        session
            .plan_publication(vec![b.clone()], &cancel())
            .unwrap()
            .items[0]
            .version,
        2
    );
    assert_eq!(
        session.plan_publication(vec![c], &cancel()).unwrap().items[0].version,
        2
    );
    assert_eq!(session.snapshot().sequence, sequence);
    assert_eq!(publish(&mut session, vec![b]).items[0].version, 2);
    assert_eq!(publish(&mut session, vec![a.clone()]).items[0].version, 1);
    let mut substituted = a.clone();
    substituted.content.sha256 = [88; 32];
    assert!(
        session
            .plan_publication(vec![substituted], &cancel())
            .is_err()
    );
    drop(session);
    let reopened = Session::open(directory.path(), &cancel()).unwrap();
    let known = reopened
        .known_content(&take.id, &a.source_key)
        .unwrap()
        .unwrap();
    assert_eq!(known.version, 1);
    assert_eq!(known.content, a.content);
    assert_eq!(reopened.snapshot().takes[0].versions.len(), 2);
}

#[test]
fn takes_session_crash_pending_blocks_until_explicit_observed_resolution() {
    let directory = tempfile::tempdir().unwrap();
    let mut session = Session::initialize(directory.path(), &plan(), &cancel()).unwrap();
    let take = complete(&mut session, "shot_a");
    let input = content(&take, 1, plan().canvas);
    let proposal = session
        .plan_publication(vec![input.clone()], &cancel())
        .unwrap();
    let pending = session
        .begin_publication(
            &proposal,
            directory.path().join("published.scenepkg"),
            &cancel(),
        )
        .unwrap();
    drop(session);
    let mut reopened = Session::open(directory.path(), &cancel()).unwrap();
    assert_eq!(reopened.snapshot().pending.as_ref(), Some(&pending));
    assert!(
        reopened
            .plan_publication(vec![input.clone()], &cancel())
            .is_err()
    );
    let outcome = PublicationOutcome::Published {
        bytes: 1234,
        sha256: [7; 32],
    };
    assert!(
        reopened
            .finish_publication(&pending.id, outcome.clone())
            .unwrap()
    );
    assert!(!reopened.finish_publication(&pending.id, outcome).unwrap());
    assert!(
        reopened
            .finish_publication(&pending.id, PublicationOutcome::NotPublished)
            .is_err()
    );
    assert_eq!(
        reopened
            .known_content(&take.id, &input.source_key)
            .unwrap()
            .unwrap()
            .version,
        1
    );
}

#[test]
fn takes_session_observed_nonpublication_does_not_consume_content_version() {
    let directory = tempfile::tempdir().unwrap();
    let mut session = Session::initialize(directory.path(), &plan(), &cancel()).unwrap();
    let take = complete(&mut session, "shot_a");
    let input = content(&take, 1, plan().canvas);
    let proposal = session
        .plan_publication(vec![input.clone()], &cancel())
        .unwrap();
    let pending = session
        .begin_publication(
            &proposal,
            directory.path().join("absent.scenepkg"),
            &cancel(),
        )
        .unwrap();
    session
        .finish_publication(&pending.id, PublicationOutcome::NotPublished)
        .unwrap();
    assert!(
        session
            .known_content(&take.id, &input.source_key)
            .unwrap()
            .is_none()
    );
    assert_eq!(publish(&mut session, vec![input]).items[0].version, 1);
}

#[test]
fn takes_session_confirmed_plan_changes_retain_old_and_removed_bindings() {
    let directory = tempfile::tempdir().unwrap();
    let initial = plan();
    let mut session = Session::initialize(directory.path(), &initial, &cancel()).unwrap();
    let take = complete(&mut session, "shot_a");
    let input = content(&take, 1, initial.canvas.clone());
    publish(&mut session, vec![input.clone()]);
    let mut next = initial.clone();
    next.revision = "r2".into();
    next.package_id = "package_b".into();
    next.content_key = [2; 32];
    next.shots[0].revision = "s2".into();
    sync_plan_raw(&mut next);
    session.update_plan(&next, &cancel()).unwrap();
    assert_eq!(
        session.binding_status(&take.id).unwrap(),
        BindingStatus::Revised
    );
    next.revision = "r3".into();
    next.content_key = [3; 32];
    next.canvas.width = 320;
    next.shots = vec![PlannedShot {
        id: "other_shot".into(),
        revision: "s1".into(),
    }];
    sync_plan_raw(&mut next);
    session.update_plan(&next, &cancel()).unwrap();
    assert_eq!(
        session.binding_status(&take.id).unwrap(),
        BindingStatus::Removed
    );
    let proposed = session.plan_publication(vec![input], &cancel()).unwrap();
    assert_eq!(proposed.based_on.revision, "r3");
    assert_eq!(proposed.items[0].shot_revision, "s1");
    assert_eq!(proposed.items[0].input.content.canvas, initial.canvas);
    assert!(session.reserve("shot_a", None, &cancel()).is_err());
    let fresh = session.reserve("other_shot", None, &cancel()).unwrap();
    assert_eq!(fresh.canvas, next.canvas);
    assert_eq!(
        state::take(session.snapshot(), &take.id)
            .unwrap()
            .recorded_at,
        take.recorded_at
    );
}

#[test]
fn takes_session_stale_review_and_parallel_lease_refuse_without_resetting() {
    let directory = tempfile::tempdir().unwrap();
    let mut session = Session::initialize(directory.path(), &plan(), &cancel()).unwrap();
    assert!(Session::open(directory.path(), &cancel()).is_err());
    assert!(Session::initialize(directory.path(), &plan(), &cancel()).is_err());
    let take = complete(&mut session, "shot_a");
    let proposal = session
        .plan_publication(vec![content(&take, 1, plan().canvas)], &cancel())
        .unwrap();
    session.prefer(&take.id, &cancel()).unwrap();
    assert!(
        session
            .begin_publication(&proposal, directory.path().join("old.scenepkg"), &cancel())
            .is_err()
    );
    assert!(session.snapshot().pending.is_none());
    let sequence = session.snapshot().sequence;
    assert!(
        session
            .reserve("shot_a", None, &AtomicBool::new(true))
            .is_err()
    );
    assert_eq!(session.snapshot().sequence, sequence);
}

#[test]
fn takes_session_partial_event_is_preserved_and_never_silently_rolled_back() {
    let directory = tempfile::tempdir().unwrap();
    let mut session = Session::initialize(directory.path(), &plan(), &cancel()).unwrap();
    let take = session.reserve("shot_a", None, &cancel()).unwrap();
    let project = session.paths(&take.id).unwrap().project;
    fs::write(&project, b"checkpoint survives").unwrap();
    let sequence = session.snapshot().sequence + 1;
    session.fail_after_event = true;
    assert!(
        session
            .mark_started(&take.id, "2026-11-11T10:01:00Z", &cancel())
            .is_err()
    );
    assert!(session.event_path(sequence, false).exists());
    assert!(!session.event_path(sequence, true).exists());
    assert!(session.discard(&take.id, &cancel()).is_err());
    drop(session);
    assert!(Session::open(directory.path(), &cancel()).is_err());
    assert_eq!(fs::read(project).unwrap(), b"checkpoint survives");
}

#[test]
fn takes_session_changed_history_and_unknown_files_are_preserved_and_refused() {
    let directory = tempfile::tempdir().unwrap();
    let mut session = Session::initialize(directory.path(), &plan(), &cancel()).unwrap();
    session.reserve("shot_a", None, &cancel()).unwrap();
    let event = session.event_path(1, false);
    let old = fs::read(&event).unwrap();
    drop(session);
    let mut changed = old.clone();
    changed.push(b' ');
    fs::write(&event, &changed).unwrap();
    assert!(Session::open(directory.path(), &cancel()).is_err());
    assert_eq!(fs::read(&event).unwrap(), changed);
    fs::write(&event, old).unwrap();
    let foreign = directory.path().join("keep-my-notes.txt");
    fs::write(&foreign, b"foreign").unwrap();
    assert!(Session::open(directory.path(), &cancel()).is_err());
    assert_eq!(fs::read(foreign).unwrap(), b"foreign");
}

#[test]
fn takes_session_explicit_clear_preferred_is_one_event_and_survives_reopen() {
    let directory = tempfile::tempdir().unwrap();
    let mut initial = plan();
    initial.shots.push(PlannedShot {
        id: "shot_b".into(),
        revision: "s1".into(),
    });
    sync_plan_raw(&mut initial);
    let mut session = Session::initialize(directory.path(), &initial, &cancel()).unwrap();
    let a = complete(&mut session, "shot_a");
    let b = complete(&mut session, "shot_b");
    session.prefer(&a.id, &cancel()).unwrap();
    session.prefer(&b.id, &cancel()).unwrap();
    let before = session.snapshot().sequence;
    assert!(session.clear_preferred("shot_a", &cancel()).unwrap());
    assert_eq!(session.snapshot().sequence, before + 1);
    assert!(!session.clear_preferred("shot_a", &cancel()).unwrap());
    assert_eq!(session.snapshot().sequence, before + 1);
    assert!(state::take(session.snapshot(), &a.id).unwrap().kept);
    assert!(state::take(session.snapshot(), &b.id).unwrap().preferred);
    let source = session.paths(&a.id).unwrap().recordings.join("source.mkv");
    drop(session);
    let reopened = Session::open(directory.path(), &cancel()).unwrap();
    assert!(!state::take(reopened.snapshot(), &a.id).unwrap().preferred);
    assert!(state::take(reopened.snapshot(), &b.id).unwrap().preferred);
    assert_eq!(fs::read(source).unwrap(), b"owned synthetic source bytes");
}

#[test]
fn takes_session_explicit_uncertainty_resolution_preserves_versions_without_archive_facts() {
    let directory = tempfile::tempdir().unwrap();
    let mut session = Session::initialize(directory.path(), &plan(), &cancel()).unwrap();
    let take = complete(&mut session, "shot_a");
    let a = content(&take, 1, plan().canvas);
    let proposal = session
        .plan_publication(vec![a.clone()], &cancel())
        .unwrap();
    let mut invalid_ids = proposal.clone();
    invalid_ids.based_on.package_id = "x".repeat(129);
    assert!(
        session
            .begin_publication(
                &invalid_ids,
                directory.path().join("invalid.scenepkg"),
                &cancel()
            )
            .is_err()
    );
    let pending = session
        .begin_publication(
            &proposal,
            directory.path().join("uncertain.scenepkg"),
            &cancel(),
        )
        .unwrap();
    assert!(!pending.destination.exists()); // This is not evidence of non-publication.
    assert_eq!(take.id.len(), 37);
    assert_eq!(pending.id.len(), 53);
    validate::publication_ids(&pending.plan).unwrap();
    drop(session);

    let mut reopened = Session::open(directory.path(), &cancel()).unwrap();
    let sequence = reopened.snapshot().sequence;
    for explanation in [" \n\t".to_owned(), "x".repeat(255)] {
        assert!(
            reopened
                .finish_publication(
                    &pending.id,
                    PublicationOutcome::AssumedPublished { explanation }
                )
                .is_err()
        );
        assert_eq!(reopened.snapshot().sequence, sequence);
        assert_eq!(reopened.snapshot().pending.as_ref(), Some(&pending));
    }
    let explanation =
        "Output may have escaped before the crash; explicitly retain its proposed versions."
            .to_owned();
    let outcome = PublicationOutcome::AssumedPublished { explanation };
    reopened
        .finish_publication(&pending.id, outcome.clone())
        .unwrap();
    let record = reopened.snapshot().publications.last().unwrap();
    assert_eq!(record.pending, pending);
    assert_eq!(record.outcome, outcome);
    let stored = serde_json::to_value(&record.outcome).unwrap();
    assert!(stored.get("bytes").is_none() && stored.get("sha256").is_none());
    assert_eq!(stored["outcome"], "AssumedPublished");
    drop(reopened);

    let reopened = Session::open(directory.path(), &cancel()).unwrap();
    assert!(reopened.snapshot().pending.is_none());
    assert_eq!(
        reopened
            .known_content(&take.id, &a.source_key)
            .unwrap()
            .unwrap()
            .version,
        1
    );
    assert_eq!(
        reopened.plan_publication(vec![a], &cancel()).unwrap().items[0].version,
        1
    );
    let b = content(&take, 2, plan().canvas);
    assert_eq!(
        reopened.plan_publication(vec![b], &cancel()).unwrap().items[0].version,
        2
    );
    assert_eq!(
        reopened.snapshot().publications.last().unwrap().outcome,
        outcome
    );

    // Worst escaped explanation and numeric arrays still fit the terminal space
    // reserved by already existing v1/v2 pending records, including the receipt.
    let reason = format!("{}aa", "\u{0}".repeat(42));
    validate::assumption_reason(&reason).unwrap();
    let entry = types::Entry {
        sequence: validate::MAX_EVENTS,
        previous: [255; 32],
        event: types::Event::PublicationFinished {
            id: pending.id,
            outcome: PublicationOutcome::AssumedPublished {
                explanation: reason,
            },
        },
    };
    let sha256 = [255_u8; 32];
    let receipt = json!({"sequence":validate::MAX_EVENTS,"sha256":sha256});
    assert!(
        files::encoded(&entry).unwrap().len() + files::encoded(&receipt).unwrap().len() <= 1024
    );
}

#[test]
fn takes_session_explicit_offsets_roundtrip_without_rewriting_and_bad_dates_refuse() {
    for bad in [
        "2026-11-06T09:01:10",
        "2026-02-29T09:01:10Z",
        "2026-11-06T09:01:60Z",
        "2026-11-06T09:01:10+24:00",
        "2026-11-06T09:01:10+01:60",
        "2026-11-06T09:01:10.1234567890Z",
        "2026-11-06T09:01:10.1234567890+01:00",
    ] {
        assert!(validate::timestamp(bad).is_err(), "{bad}");
    }
    let directory = tempfile::tempdir().unwrap();
    let mut session = Session::initialize(directory.path(), &plan(), &cancel()).unwrap();
    let take = session.reserve("shot_a", None, &cancel()).unwrap();
    let at = "2026-11-06T09:01:10+01:00";
    session.mark_started(&take.id, at, &cancel()).unwrap();
    assert!(!session.mark_started(&take.id, at, &cancel()).unwrap());
    assert!(
        session
            .mark_started(&take.id, "2026-11-06T08:01:10Z", &cancel())
            .is_err()
    );
    drop(session);
    let reopened = Session::open(directory.path(), &cancel()).unwrap();
    assert_eq!(
        reopened.snapshot().takes[0].recorded_at.as_deref(),
        Some(at)
    );
}
