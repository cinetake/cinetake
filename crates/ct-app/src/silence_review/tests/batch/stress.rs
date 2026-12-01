//! Ignored generated transaction benchmark; no wall-time threshold or RSS claim.
//! Install as silence_review/tests/batch/stress.rs, reusing the sibling fixture.
use super::*;
use ct_model::captions::CaptionFade;
use ct_model::{Animatable, Easing, Group, Keyframe, Timeline};
use std::io::{self, Write};
use std::time::Instant;

#[derive(Clone, Copy, Debug)]
enum Outcome {
    Success,
    Fragment,
    Budget,
}

#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    count: usize,
    child_text: Option<usize>,
    outcome: Outcome,
}

fn workload(project: &mut Project, selected: ClipId, child_text: Option<usize>) {
    while project.timeline.tracks.len() < 3 {
        project.timeline.add_track(project.timeline.tracks.len());
    }
    let source = project.timeline.clip(selected).unwrap().clone();
    project
        .timeline
        .insert_clip(1, color(Time::ZERO, ms(5_000)))
        .unwrap();
    let partner = project.timeline.insert_clip(1, source).unwrap();
    project.timeline.link_clips(&[selected, partner]).unwrap();
    let sync_group = project.timeline.new_sync_group_id();
    for id in [selected, partner] {
        let at = project.timeline.find(id).unwrap();
        let clip = &mut project.timeline.tracks[at.track].clips[at.index];
        clip.link = Some(ct_model::timeline::LinkId(77));
        clip.sync_group = Some(sync_group);
    }
    project.timeline.set_magnetic(1, true).unwrap();
    let cue = project
        .timeline
        .captions
        .add(ms(5_000), ms(7_000), "Retained clock ".repeat(32));
    project.timeline.captions.cue_mut(cue).unwrap().fade = Some(CaptionFade::preset(ms(2_000)));
    for index in 0..16 {
        project
            .timeline
            .add_marker(ms(5_250 + index * 100), format!("Generated marker {index}"));
    }
    if let Some(text_bytes) = child_text {
        let mut child = Timeline::with_tracks(1);
        let step = Time::from_ticks(ms(2_000).ticks() / 32);
        for index in 0..32 {
            let start = Time::from_ticks(step.ticks() * index);
            let mut clip = color(start, step);
            clip.transform.opacity = Animatable {
                value: 1.0,
                keyframes: (0..4)
                    .map(|key| Keyframe {
                        time: Time::from_ticks(step.ticks() * key / 4),
                        value: 0.5 + key as f32 / 8.0,
                        easing: Easing::Linear,
                    })
                    .collect(),
            };
            child.insert_clip(0, clip).unwrap();
            let cue = child
                .captions
                .add(start, start + step, "x".repeat(text_bytes));
            child.captions.cue_mut(cue).unwrap().fade = Some(CaptionFade::preset(step));
        }
        project
            .timeline
            .insert_clip(
                2,
                Clip::new(
                    ms(5_000),
                    ms(2_000),
                    ClipSource::Group(Box::new(Group::new(child))),
                    Time::ZERO,
                    Some(ms(2_000)),
                ),
            )
            .unwrap();
    }
    project.timeline.validate().unwrap();
}

fn ranges(case: Case) -> Vec<Range<Time>> {
    let mut ranges: Vec<_> = (0..case.count)
        .map(|index| {
            let start = ms(5_020 + index as i64 * 2);
            start..start + ms(1)
        })
        .collect();
    if matches!(case.outcome, Outcome::Fragment) {
        // Both ranges fit the original continuous clip. After every later cut
        // succeeded, the earliest would leave a half-millisecond outside island.
        ranges[0].end += Time::from_ticks(ms(1).ticks() / 2);
    }
    ranges
}

fn assert_retained_source(app: &EditorApp, cuts: &[Range<Time>]) {
    let removed = cuts
        .iter()
        .fold(Time::ZERO, |sum, cut| sum + cut.end - cut.start);
    for track in [0, 1] {
        let total = app.project().timeline.tracks[track]
            .clips
            .iter()
            .filter(|clip| matches!(clip.source, ClipSource::Media { .. }))
            .fold(Time::ZERO, |sum, clip| sum + clip.duration);
        assert_eq!(total, ms(2_000) - removed);
        for old in [ms(5_010), ms(5_150), ms(6_000), ms(6_990)] {
            assert!(!cuts.iter().any(|cut| cut.contains(&old)));
            let shift = cuts
                .iter()
                .filter(|cut| cut.end <= old)
                .fold(Time::ZERO, |sum, cut| sum + cut.end - cut.start);
            let now = old - shift;
            let clip = app.project().timeline.tracks[track].clip_at(now).unwrap();
            assert_eq!(clip.source_time(now), ms(500) + (old - ms(5_000)) * 2);
        }
    }
    let prefix = &app.project().timeline.tracks[1].clips[0];
    assert_eq!((prefix.start, prefix.duration), (Time::ZERO, ms(5_000)));
}

// Measurement output only. Independent phase/history assertions above and below
// are the correctness oracle; these byte counts are not resident memory.
fn metadata_bytes(value: &impl serde::Serialize) -> u64 {
    struct Count(u64);
    impl Write for Count {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0 = self.0.checked_add(bytes.len() as u64).unwrap();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut sink = Count(0);
    serde_json::to_writer(&mut sink, value).unwrap();
    sink.0
}

#[test]
#[ignore = "generated release-only transaction measurement; run explicitly with --nocapture"]
fn generated_reviewed_batch_transaction_stress() {
    let fixture = fixture::BatchFixture::new();
    for case in [
        Case {
            name: "64-cuts-saved-group-magnetic",
            count: 64,
            child_text: None,
            outcome: Outcome::Success,
        },
        Case {
            name: "16-cuts-nested-caption-payload",
            count: 16,
            child_text: Some(512),
            outcome: Outcome::Success,
        },
        Case {
            name: "64-cuts-last-step-fragment-rollback",
            count: 64,
            child_text: None,
            outcome: Outcome::Fragment,
        },
        Case {
            name: "16-cuts-growing-group-budget-rollback",
            count: 16,
            child_text: Some(16_384),
            outcome: Outcome::Budget,
        },
    ] {
        let (ctx, mut app) = setup(&fixture);
        let selected = app.state.selection[0];
        let mut project = app.root_project().clone();
        workload(&mut project, selected, case.child_text);
        replace(&mut app, &ctx, project, selected);
        analyzed(&mut app, &ctx);
        let cuts = ranges(case);
        assert!(
            cuts.iter()
                .all(|cut| ms(5_000) <= cut.start && cut.end <= ms(5_200))
        );
        // Adversarial review granularity inside one actually analyzed quiet span.
        // The detector is NOT claimed to emit 1 ms or 64 adjacent suggestions.
        app.silence_review.ranges = cuts.clone();
        let initial_bytes = metadata_bytes(app.root_project());
        let started = Instant::now();
        for (index, cut) in cuts.iter().enumerate() {
            mark(&mut app, index, cut.clone());
        }
        let mark_time = started.elapsed();
        assert_eq!(marked_count(&app), case.count);
        assert_eq!(can_apply(&app), Ok(()));
        let before = app.root_project().clone();
        let history = (
            app.doc.editor.undo_id(),
            app.doc.editor.revision(),
            app.doc.is_dirty(),
        );
        let saved_marks = marks(&app);
        let selection = app.state.timeline.range;
        let playhead = app.state.playhead;
        // Establish a real, nontrivial first transaction step independently of
        // whether the eventual production batch will commit or reject.
        let mut witness = before.clone();
        let last = cuts.last().unwrap();
        witness
            .timeline
            .delete_range(last.start, last.end, None, true)
            .unwrap();
        assert!(
            witness != before,
            "{}: first tentative cut is not vacuous",
            case.name
        );
        drop(witness);
        let started = Instant::now();
        let result = apply_marked(&mut app);
        let apply_time = started.elapsed();
        match case.outcome {
            Outcome::Success => {
                assert_eq!(result, Ok(()), "{}", case.name);
                assert_retained_source(&app, &cuts);
                app.project().timeline.validate().unwrap();
                let edited = app.root_project().clone();
                assert!(edited != before);
                assert!(app.doc.editor.undo());
                assert_eq!(app.root_project(), &before);
                assert!(!app.doc.editor.can_undo());
                assert!(app.doc.editor.redo());
                assert_eq!(app.root_project(), &edited);
            }
            Outcome::Fragment | Outcome::Budget => {
                let expected = if matches!(case.outcome, Outcome::Fragment) {
                    BatchError::Cut(CutError::Fragment)
                } else {
                    BatchError::Limit
                };
                assert_eq!(result, Err(expected), "{}", case.name);
                assert_eq!(app.root_project(), &before);
                assert_eq!(
                    (
                        app.doc.editor.undo_id(),
                        app.doc.editor.revision(),
                        app.doc.is_dirty()
                    ),
                    history
                );
                assert_eq!(marks(&app), saved_marks);
                assert_eq!(app.state.timeline.range, selection);
                assert_eq!(app.state.playhead, playhead);
                assert_eq!(app.silence_review.phase(), Phase::Ready);
            }
        }
        eprintln!(
            "BATCH_STRESS case={} cuts={} initial_json_bytes={} final_json_bytes={} mark_ms={:.3} apply_ms={:.3} outcome={:?}",
            case.name,
            case.count,
            initial_bytes,
            metadata_bytes(app.root_project()),
            mark_time.as_secs_f64() * 1000.0,
            apply_time.as_secs_f64() * 1000.0,
            result
        );
    }
}
