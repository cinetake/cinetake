use super::{VALID, ordinary, record};
use crate::diagnostic_log::{AUDIO_TARGET, StageLogger, TARGET, format, writer};
use log::{Level, LevelFilter, Log, Metadata, Record};
use std::{fmt, fs};

const SUMMARY: &str = "pid=12 operation=3 kind=stop source=microphone sample_rate=48000 callbacks=20 callback_frames=9600 queue_dropped_frames=480 provisional_origins=1 chain_starts=1 chain_restarts=2";

fn line(level: Level, target: &str, text: &str) -> Option<format::StageLine> {
    format::StageLine::from_record(
        &Record::builder()
            .level(level)
            .target(target)
            .args(format_args!("{text}"))
            .build(),
    )
}

fn widest(kind: &str, source: &str) -> String {
    format!(
        "pid=4294967295 operation=18446744073709551615 kind={kind} source={source} sample_rate=4294967295 callbacks=18446744073709551615 callback_frames=18446744073709551615 queue_dropped_frames=18446744073709551615 provisional_origins=18446744073709551615 chain_starts=18446744073709551615 chain_restarts=18446744073709551615"
    )
}

#[test]
fn requested_file_retains_both_audio_roles_and_finish_with_ordinary_logging_off() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("audio-stages.log");
    let (sink, guard) = writer::open(&path).unwrap();
    let logger = StageLogger {
        ordinary: ordinary(LevelFilter::Off),
        sink: Some(sink),
    };
    for target in [TARGET, AUDIO_TARGET] {
        assert!(
            logger.enabled(
                &Metadata::builder()
                    .level(Level::Info)
                    .target(target)
                    .build()
            ),
            "the optional sink must admit {target} even when ordinary logging is off"
        );
    }
    assert_eq!(logger.maximum(), LevelFilter::Info);
    let system = SUMMARY.replace("source=microphone", "source=system_audio");
    record(&logger, Level::Info, AUDIO_TARGET, SUMMARY);
    record(&logger, Level::Info, AUDIO_TARGET, &system);
    record(&logger, Level::Info, TARGET, VALID);
    record(&logger, Level::Warn, AUDIO_TARGET, "private device name");
    record(&logger, Level::Info, "unrelated", "private media path");
    let result = guard.finish();
    assert!(matches!(
        result,
        writer::Drain::Complete(writer::Report {
            reason: writer::Reason::Closed,
            lost: 0,
            ..
        })
    ));
    let contents = fs::read_to_string(&path).unwrap();
    let events: Vec<_> = contents
        .lines()
        .filter(|line| line.starts_with("pid="))
        .collect();
    assert_eq!(events, [SUMMARY, system.as_str(), VALID]);
    assert_eq!(contents.lines().count(), 5);
    assert!(contents.starts_with("diagnostic version=1 scope=recorder_finish state=open\n"));
    assert!(contents.ends_with("diagnostic status=closed\n"));
    assert!(!contents.contains("private"));
    drop(logger);
    directory.close().unwrap();
}

#[test]
fn every_audio_kind_and_role_fits_at_maximum_numeric_width_without_truncation() {
    for kind in ["stop", "discard", "drop"] {
        for source in ["microphone", "system_audio"] {
            let text = widest(kind, source);
            let parsed = line(Level::Info, AUDIO_TARGET, &text)
                .expect("a typed maximum-width audio summary must be retained");
            assert_eq!(parsed.bytes(), format!("{text}\n").as_bytes());
        }
    }
    let largest = widest("discard", "system_audio");
    assert_eq!(largest.len(), 322, "independent protocol-width calculation");
    assert_eq!(
        format::LINE_BYTES,
        323,
        "only the final newline is reserved"
    );
    assert_eq!(
        line(Level::Info, AUDIO_TARGET, &largest)
            .unwrap()
            .bytes()
            .len(),
        323
    );
    assert!(line(Level::Info, AUDIO_TARGET, &format!("{largest}x")).is_none());
    assert!(line(Level::Info, AUDIO_TARGET, &"x".repeat(16 * 1024)).is_none());
}

#[test]
fn zero_counters_are_valid_but_sample_rate_must_be_positive() {
    let minimum = "pid=0 operation=0 kind=drop source=system_audio sample_rate=1 callbacks=0 callback_frames=0 queue_dropped_frames=0 provisional_origins=0 chain_starts=0 chain_restarts=0";
    assert_eq!(
        line(Level::Info, AUDIO_TARGET, minimum).unwrap().bytes(),
        format!("{minimum}\n").as_bytes()
    );
    assert!(
        line(
            Level::Info,
            AUDIO_TARGET,
            &minimum.replace("sample_rate=1", "sample_rate=0")
        )
        .is_none()
    );
}

#[test]
fn every_audio_numeric_field_rejects_noncanonical_values_and_its_own_overflow() {
    for field in SUMMARY
        .split(' ')
        .filter(|field| !field.starts_with("kind=") && !field.starts_with("source="))
    {
        let (key, value) = field.split_once('=').unwrap();
        let overflow = if matches!(key, "pid" | "sample_rate") {
            "4294967296"
        } else {
            "18446744073709551616"
        };
        for invalid in [
            String::new(),
            format!("0{value}"),
            "-1".into(),
            "+1".into(),
            "1.0".into(),
            "١".into(),
            overflow.into(),
        ] {
            let text = SUMMARY.replace(field, &format!("{key}={invalid}"));
            assert!(
                line(Level::Info, AUDIO_TARGET, &text).is_none(),
                "accepted {key}={invalid}"
            );
        }
    }
}

#[test]
fn target_and_order_are_part_of_the_grammar_and_finish_records_stay_unchanged() {
    assert_eq!(
        line(Level::Info, TARGET, VALID).unwrap().bytes(),
        format!("{VALID}\n").as_bytes()
    );
    assert!(line(Level::Info, AUDIO_TARGET, VALID).is_none());
    assert!(line(Level::Info, TARGET, SUMMARY).is_none());
    let fields: Vec<_> = SUMMARY.split(' ').collect();
    for index in 0..fields.len() - 1 {
        let mut reordered = fields.clone();
        reordered.swap(index, index + 1);
        assert!(
            line(Level::Info, AUDIO_TARGET, &reordered.join(" ")).is_none(),
            "accepted reordered field {index}"
        );
    }
    for index in 0..fields.len() {
        let mut missing = fields.clone();
        missing.remove(index);
        assert!(
            line(Level::Info, AUDIO_TARGET, &missing.join(" ")).is_none(),
            "accepted missing field {index}"
        );
    }
}

#[test]
fn audio_summary_rejects_private_payloads_unknown_enums_and_whitespace() {
    let mut bad = vec![
        SUMMARY.replace("kind=stop", "kind=success"),
        SUMMARY.replace("source=microphone", "source=HyperX"),
        SUMMARY.replace("source=microphone", "source=C:\\private\\device"),
        format!("{SUMMARY} name=private"),
        format!("{SUMMARY} callbacks=20"),
        format!("private {SUMMARY}"),
        format!("{SUMMARY}\n"),
        format!("{SUMMARY}\r\n{SUMMARY}"),
        format!("{SUMMARY}\0"),
        format!(" {SUMMARY}"),
        format!("{SUMMARY} "),
        SUMMARY.replace(' ', "  "),
        SUMMARY.replace(' ', "\t"),
        SUMMARY.replace(' ', "\u{a0}"),
    ];
    bad.extend(["\n", "\r", "\t", "\0"].map(|separator| SUMMARY.replacen(' ', separator, 1)));
    for text in bad {
        assert!(
            line(Level::Info, AUDIO_TARGET, &text).is_none(),
            "accepted {text:?}"
        );
    }
}

#[test]
fn unrelated_or_wrong_level_audio_records_are_rejected_before_formatting() {
    struct Private;
    impl fmt::Display for Private {
        fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
            panic!("private payload must never be formatted by the file sink")
        }
    }
    for (level, target) in [
        (Level::Error, AUDIO_TARGET),
        (Level::Warn, AUDIO_TARGET),
        (Level::Debug, AUDIO_TARGET),
        (Level::Trace, AUDIO_TARGET),
        (Level::Info, "ct_capture::recorder::audio_summary::private"),
        (Level::Info, "ct_capture::recorder::audio_summary "),
        (Level::Info, "ct_capture::recorder::audio"),
        (Level::Info, "unrelated"),
    ] {
        assert!(!format::accepts(level, target));
        assert!(
            format::StageLine::from_record(
                &Record::builder()
                    .level(level)
                    .target(target)
                    .args(format_args!("{Private}"))
                    .build()
            )
            .is_none()
        );
    }
}
