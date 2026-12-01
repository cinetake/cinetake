use super::*;
use crate::diagnostic_log::AUDIO_TARGET;

const SUMMARY: &str = "pid=4294967295 operation=18446744073709551615 kind=discard source=system_audio sample_rate=4294967295 callbacks=18446744073709551615 callback_frames=18446744073709551615 queue_dropped_frames=18446744073709551615 provisional_origins=18446744073709551615 chain_starts=18446744073709551615 chain_restarts=18446744073709551615";

#[test]
fn maximum_audio_summaries_keep_the_existing_whole_record_cap_and_queue_bound() {
    let summary = StageLine::from_record(
        &log::Record::builder()
            .level(log::Level::Info)
            .target(AUDIO_TARGET)
            .args(format_args!("{SUMMARY}"))
            .build(),
    )
    .expect("maximum typed audio summary must reach the owned writer");
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let (sink, guard) = start(Buffer(bytes.clone()), 1024, QUEUE_LENGTH, spawn).unwrap();
    for _ in 0..20 {
        sink.offer(summary);
        sink.offer(line());
    }
    let Drain::Complete(report) = guard.finish() else {
        panic!("owned writer did not complete")
    };
    assert_eq!(report.reason, Reason::ByteLimit);
    assert!(report.lost > 0);
    let bytes = bytes.lock().unwrap();
    assert_eq!(bytes.len(), report.bytes);
    assert!(bytes.len() <= 1024);
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(text.ends_with("diagnostic status=byte_limit\n"));
    assert!(text.contains("diagnostic status=loss dropped="));
    assert!(text.lines().any(|event| event == SUMMARY));
    assert!(text.lines().any(|event| event == EVENT));
    assert!(
        text.lines()
            .filter(|event| event.starts_with("pid="))
            .all(|event| event == SUMMARY || event == EVENT)
    );
    assert_eq!(BYTE_LIMIT, 1024 * 1024);
    assert_eq!(QUEUE_LENGTH, 128);
}
