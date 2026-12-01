use super::*;
use std::sync::Arc;

const FAILURE: &str = "synthetic first-frame failure";

fn picture() -> GrabbedFrame {
    GrabbedFrame {
        width: 2,
        height: 2,
        bgra: Arc::new(vec![23; 16]),
    }
}

fn assert_native_failure(result: Result<GrabbedFrame, RecorderError>) {
    let expected = ScreenGrabber::ended(Some(FAILURE)).finish().unwrap_err();
    assert!(matches!(result, Err(RecorderError::Capture(error)) if error == expected));
}

#[test]
fn first_frame_preserves_the_completed_workers_exact_error() {
    let mut grabber = ScreenGrabber::ended(Some(FAILURE));
    assert_native_failure(wait(&mut grabber, Duration::ZERO));
    assert!(
        !grabber.has_ended(),
        "completed ownership was consumed once"
    );
}

#[test]
fn first_frame_rejects_a_cached_picture_after_worker_failure() {
    let mut grabber = ScreenGrabber::ended(Some(FAILURE));
    *grabber.latest.lock().unwrap() = Some(picture());
    assert_native_failure(wait(&mut grabber, Duration::from_millis(20)));
}

#[test]
fn first_frame_clean_worker_end_is_still_no_picture() {
    let mut grabber = ScreenGrabber::ended(None);
    assert!(matches!(
        wait(&mut grabber, Duration::ZERO),
        Err(RecorderError::NoFrames)
    ));
}

#[test]
fn first_frame_live_picture_keeps_pixels_and_geometry() {
    let mut grabber = ScreenGrabber::idle();
    let expected = picture();
    *grabber.latest.lock().unwrap() = Some(expected.clone());
    let frame = wait(&mut grabber, Duration::from_millis(20)).unwrap();
    assert_eq!([frame.width, frame.height], [2, 2]);
    assert!(Arc::ptr_eq(&frame.bgra, &expected.bgra));
}

#[test]
fn first_frame_live_empty_timeout_is_no_picture() {
    let mut grabber = ScreenGrabber::idle();
    assert!(matches!(
        wait(&mut grabber, Duration::ZERO),
        Err(RecorderError::NoFrames)
    ));
}

#[test]
fn first_frame_failure_does_not_offer_empty_managed_recovery() {
    let fixture = crate::recovery::startup_fixture::Fixture::new("first-frame-failure");
    let session = fixture.registry.begin(&fixture.output).unwrap();
    let mut grabber = ScreenGrabber::ended(Some(FAILURE));
    let result = super::super::startup::complete(&session, wait(&mut grabber, Duration::ZERO));
    assert!(!session.paths().media.exists());
    assert!(!session.paths().cursor.exists());
    drop(session);
    assert!(fixture.registry.discover().unwrap().is_empty());
    fixture.clean();
    assert_native_failure(result);
}
