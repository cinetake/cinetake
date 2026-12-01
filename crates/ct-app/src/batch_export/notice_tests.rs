use super::*;
use ct_engine::captions::CaptionExport;
use ct_model::{Time, captions::CaptionFade};

#[test]
fn actual_queue_emits_one_animation_notice_per_affected_job_without_blocking() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = Project::default();
    let id = project
        .timeline
        .captions
        .add(Time::ZERO, Time::from_seconds(1.0), "cue".into());
    project.timeline.captions.cue_mut(id).unwrap().fade =
        Some(CaptionFade::preset(Time::from_seconds(1.0)));
    let source = directory.path().join("generated.ctproj");
    project.save(&source).unwrap();
    let mut items: Vec<_> = CaptionExport::ALL
        .into_iter()
        .enumerate()
        .map(|(index, mode)| Item {
            delivery: crate::export_delivery::Delivery::File,
            project: source.clone(),
            output: directory.path().join(format!("out-{index}.mkv")),
            options: ExportOptions {
                format: crate::export_presets::Format::MkvH264,
                captions: mode,
                hardware: false,
                ..Default::default()
            },
        })
        .collect();
    let mut out_of_range = items[2].clone();
    out_of_range.output = directory.path().join("outside.mkv");
    out_of_range.options.range = Some((Time::from_seconds(1.0), Time::from_seconds(2.0)));
    items.push(out_of_range);
    let mut events = Vec::new();
    let outcomes = run_with(
        &items,
        &AtomicBool::new(false),
        |event| events.push(event),
        |_, job, _, progress| {
            for done in 0..4 {
                progress(Progress {
                    done,
                    total: 3,
                    elapsed: std::time::Duration::ZERO,
                });
            }
            fs::write(&job.path, b"generated output").unwrap();
            Ok(())
        },
    );
    assert_eq!(outcomes, vec![Outcome::Completed; 5]);
    let noticed: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::CaptionAnimationOmitted { index } => Some(*index),
            _ => None,
        })
        .collect();
    assert_eq!(noticed, [2, 3]);
    for index in [2, 3] {
        let notice = events
            .iter()
            .position(
                |event| matches!(event, Event::CaptionAnimationOmitted { index: i } if *i == index),
            )
            .unwrap();
        let progress = events
            .iter()
            .position(|event| matches!(event, Event::Progress { index: i, .. } if *i == index))
            .unwrap();
        assert!(notice < progress);
    }
    for item in items {
        assert_eq!(fs::read(item.output).unwrap(), b"generated output");
    }
    assert_eq!(Project::load(&source).unwrap(), project);
}

#[test]
fn rejected_or_cancelled_queue_items_do_not_emit_caption_notices() {
    let directory = tempfile::tempdir().unwrap();
    let mut project = Project::default();
    let id = project
        .timeline
        .captions
        .add(Time::ZERO, Time::from_seconds(1.0), "cue".into());
    project.timeline.captions.cue_mut(id).unwrap().fade =
        Some(CaptionFade::preset(Time::from_seconds(1.0)));
    let source = directory.path().join("generated.ctproj");
    project.save(&source).unwrap();
    let item = Item {
        delivery: crate::export_delivery::Delivery::File,
        project: source,
        output: directory.path().join("protected.mkv"),
        options: ExportOptions {
            format: crate::export_presets::Format::MkvH264,
            captions: CaptionExport::Soft,
            hardware: false,
            ..Default::default()
        },
    };
    fs::write(&item.output, b"protected").unwrap();
    for cancelled in [false, true] {
        let mut notices = 0;
        let result = run_with(
            std::slice::from_ref(&item),
            &AtomicBool::new(cancelled),
            |event| {
                if matches!(event, Event::CaptionAnimationOmitted { .. }) {
                    notices += 1;
                }
            },
            |_, _, _, _| panic!("rejected item must not render"),
        );
        assert_eq!(notices, 0);
        assert_eq!(fs::read(&item.output).unwrap(), b"protected");
        assert!(matches!(
            &result[0],
            Outcome::Failed(Failure::OutputExists(_)) | Outcome::Cancelled
        ));
    }
}
