use super::*;

#[test]
fn command_freezes_time_before_finalizer_starts_without_stopping_the_consumer_early() {
    for already_paused in [false, true] {
        let recorder = session(|stop| {
            while !stop.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            Ok(4)
        });
        if already_paused {
            recorder.pause();
        }
        let boundary = recorder.freeze_stop_boundary();
        let after_command = Instant::now();
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(recorder.elapsed(), boundary);
        assert_eq!(recorder.clock.at(after_command), None);
        assert!(
            !recorder.stop.load(Ordering::Acquire),
            "the encoder must still drain producers during shutdown"
        );
        let finished = std::thread::spawn(move || recorder.stop())
            .join()
            .unwrap()
            .unwrap();
        assert_eq!(finished.duration, boundary);
        assert_eq!(finished.frames, 4);
    }
}
