mod audio_summary;

use super::*;
use std::fmt;
use std::fs;
use std::sync::{Arc, Mutex};

const VALID: &str = "pid=12 operation=3 kind=stop stage=encoder_join phase=begin elapsed_ms=4";

fn ordinary(level: LevelFilter) -> env_logger::Logger {
    env_logger::Builder::new().filter_level(level).build()
}

fn record(logger: &StageLogger, level: log::Level, target: &str, message: &str) {
    logger.log(
        &Record::builder()
            .level(level)
            .target(target)
            .args(format_args!("{message}"))
            .build(),
    );
}

#[test]
fn requested_stage_file_receives_info_when_ordinary_logging_is_off() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("stages.log");
    let (producer, guard) = writer::open(&path).unwrap();
    let logger = StageLogger {
        ordinary: ordinary(LevelFilter::Off),
        sink: Some(producer),
    };
    let metadata = Metadata::builder()
        .level(log::Level::Info)
        .target(TARGET)
        .build();
    assert!(logger.enabled(&metadata));
    assert_eq!(logger.maximum(), LevelFilter::Info);
    record(&logger, log::Level::Info, TARGET, VALID);
    let result = guard.finish();
    assert!(matches!(
        result,
        writer::Drain::Complete(writer::Report {
            reason: writer::Reason::Closed,
            lost: 0,
            ..
        })
    ));
    let bytes = fs::read_to_string(&path).unwrap();
    assert_eq!(bytes.lines().filter(|line| *line == VALID).count(), 1);
    assert!(bytes.starts_with("diagnostic version=1 scope=recorder_finish state=open\n"));
    assert!(bytes.ends_with("diagnostic status=closed\n"));
    drop(logger);
    directory.close().unwrap();
}

#[test]
fn ordinary_filter_and_output_remain_unchanged_with_or_without_sink() {
    #[derive(Clone)]
    struct Capture(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Capture {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("stages.log");
    let (sink, guard) = writer::open(&path).unwrap();
    let stderr = Arc::new(Mutex::new(Vec::new()));
    let inner = env_logger::Builder::new()
        .filter_level(LevelFilter::Warn)
        .format(|buffer, record| {
            use std::io::Write;
            writeln!(buffer, "{}:{}", record.level(), record.args())
        })
        .target(env_logger::Target::Pipe(Box::new(Capture(stderr.clone()))))
        .build();
    let logger = StageLogger {
        ordinary: inner,
        sink: Some(sink),
    };
    record(
        &logger,
        log::Level::Info,
        "ct_media",
        "ordinary-info-hidden",
    );
    record(
        &logger,
        log::Level::Warn,
        "ct_media",
        "ordinary-warning-kept",
    );
    record(&logger, log::Level::Info, TARGET, VALID);
    assert!(matches!(guard.finish(), writer::Drain::Complete(_)));
    assert_eq!(&*stderr.lock().unwrap(), b"WARN:ordinary-warning-kept\n");
    let file = fs::read_to_string(&path).unwrap();
    assert!(file.contains(VALID));
    assert!(!file.contains("ordinary-"));
    drop(logger);
    for level in [LevelFilter::Off, LevelFilter::Warn, LevelFilter::Trace] {
        let logger = StageLogger {
            ordinary: ordinary(level),
            sink: None,
        };
        assert_eq!(logger.maximum(), level);
    }
    directory.close().unwrap();
}

#[test]
fn wrong_target_or_level_is_never_formatted_by_the_sink() {
    struct Private;
    impl fmt::Display for Private {
        fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
            panic!("private record was formatted")
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let (sink, guard) = writer::open(&directory.path().join("stages.log")).unwrap();
    let logger = StageLogger {
        ordinary: ordinary(LevelFilter::Off),
        sink: Some(sink),
    };
    for (level, target) in [
        (log::Level::Info, "ffmpeg"),
        (log::Level::Info, "ct_capture::recorder::finish::private"),
        (log::Level::Warn, TARGET),
        (log::Level::Debug, TARGET),
    ] {
        logger.log(
            &Record::builder()
                .level(level)
                .target(target)
                .args(format_args!("{}", Private))
                .build(),
        );
    }
    assert!(matches!(guard.finish(), writer::Drain::Complete(_)));
    drop(logger);
    let file = fs::read_to_string(directory.path().join("stages.log")).unwrap();
    assert_eq!(file.lines().count(), 2);
    directory.close().unwrap();
}

#[test]
fn strict_grammar_accepts_every_typed_stage_but_rejects_payloads_and_overflow() {
    use format::StageLine;
    for stage in [
        "operation",
        "drop_shutdown",
        "shutdown",
        "hooks",
        "audio_health",
        "microphone",
        "system_audio",
        "screen_capture",
        "encoder_join",
        "cursor_join",
        "webcam",
        "publication",
        "recycle",
        "remove",
        "registry_discard",
    ] {
        for kind in ["stop", "discard", "drop"] {
            for phase in ["begin", "returned", "unwinding"] {
                let text = format!(
                    "pid=4294967295 operation=18446744073709551615 kind={kind} stage={stage} phase={phase} elapsed_ms=340282366920938463463374607431768211455"
                );
                assert!(
                    StageLine::from_record(
                        &Record::builder()
                            .level(log::Level::Info)
                            .target(TARGET)
                            .args(format_args!("{text}"))
                            .build()
                    )
                    .is_some()
                );
            }
        }
    }
    let bad = [
        VALID.replace("pid=12", "pid=4294967296"),
        VALID.replace("operation=3", "operation=18446744073709551616"),
        VALID.replace("elapsed_ms=4", "elapsed_ms=-1"),
        VALID.replace(
            "elapsed_ms=4",
            "elapsed_ms=340282366920938463463374607431768211456",
        ),
        VALID.replace("pid=12", "pid=012"),
        VALID.replace("kind=stop", "kind=private"),
        VALID.replace("stage=encoder_join", "stage=C:\\private\\name"),
        VALID.replace("phase=begin", "phase=success"),
        format!("{VALID} error=private"),
        format!("{VALID}\n{VALID}"),
        format!("{VALID} "),
        VALID.replace(' ', "\t"),
        "x".repeat(16 * 1024),
    ];
    for text in bad {
        assert!(
            StageLine::from_record(
                &Record::builder()
                    .level(log::Level::Info)
                    .target(TARGET)
                    .args(format_args!("{text}"))
                    .build()
            )
            .is_none()
        );
    }
}

#[test]
fn fresh_absolute_files_only_and_independent_instances() {
    let directory = tempfile::tempdir().unwrap();
    let first = directory.path().join("one.log");
    fs::write(&first, b"existing private content").unwrap();
    assert!(writer::open(&first).is_err());
    assert_eq!(fs::read(&first).unwrap(), b"existing private content");
    assert!(writer::open(std::path::Path::new("relative-stages.log")).is_err());
    assert!(writer::open(&directory.path().join("absent-parent/stages.log")).is_err());
    assert!(!directory.path().join("absent-parent").exists());
    let mut pairs = Vec::new();
    for name in ["second.log", "third.log"] {
        let path = directory.path().join(name);
        let (sink, guard) = writer::open(&path).unwrap();
        let logger = StageLogger {
            ordinary: ordinary(LevelFilter::Off),
            sink: Some(sink),
        };
        record(&logger, log::Level::Info, TARGET, VALID);
        pairs.push((path, logger, guard));
    }
    for (path, logger, guard) in pairs {
        assert!(matches!(guard.finish(), writer::Drain::Complete(_)));
        assert!(fs::read_to_string(path).unwrap().contains(VALID));
        drop(logger);
    }
    directory.close().unwrap();
}

#[test]
fn optional_sink_failure_retains_the_normal_logger_without_installing_a_global() {
    let directory = tempfile::tempdir().unwrap();
    let existing = directory.path().join("existing.log");
    fs::write(&existing, b"keep this file").unwrap();
    let (logger, mut guard, failed) = prepare(ordinary(LevelFilter::Warn), Some(existing.clone()));
    assert!(failed);
    assert!(logger.sink.is_none());
    assert_eq!(logger.maximum(), LevelFilter::Warn);
    guard.finish();
    assert_eq!(fs::read(&existing).unwrap(), b"keep this file");
    let (logger, mut guard, failed) = prepare(ordinary(LevelFilter::Off), None);
    assert!(!failed);
    assert!(logger.sink.is_none());
    assert_eq!(logger.maximum(), LevelFilter::Off);
    guard.finish();
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    directory.close().unwrap();
}
