//! The Time domain can end before the integer sample-index domain does.
use super::*;
use crate::mixer::SOURCES_OPENED;

#[test]
fn time_tick_limit_is_inclusive_and_rejection_preserves_output_and_position() {
    let project = Arc::new(Project::default());
    let track = project.timeline.tracks[0].id;
    let mut bus = TrackBusMixer::new(project, RATE, track).unwrap();
    // Use the established model conversion, independently of the wrapper's
    // checked i128 comparison. This is below i64::MAX at the canonical rate.
    let limit = u64::try_from(Time::MAX.to_samples(RATE)).unwrap();
    assert!(limit < i64::MAX as u64);
    bus.next = limit - 1;
    let opened = SOURCES_OPENED.get();
    let mut output = [99.0; 2];
    bus.render_interruptible(limit - 1, &mut output, || false)
        .unwrap();
    assert_eq!(output, [0.0; 2]);
    assert_eq!(bus.position(), limit);
    let sum = bus.sum.clone();
    output = [99.0; 2];
    assert_eq!(
        bus.render_interruptible(limit, &mut output, || panic!(
            "time overflow polled cancellation"
        )),
        Err(TrackBusError::PositionOverflow)
    );
    assert_eq!(output, [99.0; 2]);
    assert_eq!(bus.position(), limit);
    assert_eq!(bus.sum, sum);
    assert_eq!(SOURCES_OPENED.get(), opened);
    bus.render_interruptible(limit, &mut [], || {
        panic!("valid empty boundary polled cancellation")
    })
    .unwrap();
    assert_eq!(bus.position(), limit);
}
