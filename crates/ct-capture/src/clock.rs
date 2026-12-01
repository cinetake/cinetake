//! Recording time: wall time since the start minus paused periods.

use std::sync::{Arc, Mutex};
#[cfg(test)]
use std::time::Duration;
use std::time::Instant;

use ct_model::Time;

#[derive(Debug)]
struct State {
    start: Instant,
    pauses: Vec<std::ops::Range<Instant>>,
    paused_at: Option<Instant>,
    stopped_at: Option<Instant>,
}

/// Shared between the capture threads; cheap to clone.
#[derive(Debug, Clone)]
pub struct RecordingClock {
    state: Arc<Mutex<State>>,
}

impl RecordingClock {
    pub fn start() -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                start: Instant::now(),
                pauses: Vec::new(),
                paused_at: None,
                stopped_at: None,
            })),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn pause(&self) {
        let mut s = self.lock();
        if s.paused_at.is_none() && s.stopped_at.is_none() {
            s.paused_at = Some(Instant::now());
        }
    }

    pub fn resume(&self) {
        let mut s = self.lock();
        if s.stopped_at.is_some() {
            return;
        }
        if let Some(at) = s.paused_at.take() {
            s.pauses.push(at..Instant::now());
        }
    }

    pub fn is_paused(&self) -> bool {
        let s = self.lock();
        s.paused_at.is_some() || s.stopped_at.is_some()
    }

    /// Recording time now.
    pub fn now(&self) -> Time {
        let s = self.lock();
        s.time_at(s.stopped_at.or(s.paused_at).unwrap_or_else(Instant::now))
    }

    /// Freezes the one stop boundary shared by every source. Calls after the first
    /// return the same time; already queued events before it retain their time.
    pub fn stop(&self) -> Time {
        let mut s = self.lock();
        let at = *s.stopped_at.get_or_insert_with(Instant::now);
        s.time_at(at)
    }

    /// Recording time of a past instant, or `None` when it falls into a pause.
    pub fn at(&self, instant: Instant) -> Option<Time> {
        let s = self.lock();
        if s.stopped_at.is_some_and(|end| instant >= end)
            || s.paused_at.is_some_and(|p| instant >= p)
            || s.pauses.iter().any(|pause| pause.contains(&instant))
        {
            return None;
        }
        Some(s.time_at(instant))
    }

    /// Active pieces of a sampled wall-clock interval, with each piece's recording
    /// start, active interval origin and optional exclusive pause/stop bound.
    /// The bound is the known interval end, never an ordinary callback end.
    pub(crate) fn active_ranges(
        &self,
        start: Instant,
        end: Instant,
    ) -> Vec<(std::ops::Range<Instant>, Time, Instant, Option<Time>)> {
        let s = self.lock();
        let closed_end = s.stopped_at.into_iter().chain(s.paused_at).min();
        let end = s.stopped_at.unwrap_or(end).min(end);
        let end = s.paused_at.unwrap_or(end).min(end);
        let mut at = start.max(s.start);
        let mut interval = s.start;
        let mut ranges = Vec::new();
        for pause in &s.pauses {
            if at >= end {
                break;
            }
            if pause.end <= at {
                interval = pause.end;
                continue;
            }
            let before = pause.start.min(end);
            if at < before {
                let boundary = closed_end.map_or(pause.start, |end| end.min(pause.start));
                let limit = Some(s.time_at(boundary));
                ranges.push((at..before, s.time_at(at), interval, limit));
            }
            at = at.max(pause.end);
            interval = pause.end;
        }
        if at < end {
            let limit = closed_end.map(|boundary| s.time_at(boundary));
            ranges.push((at..end, s.time_at(at), interval, limit));
        }
        ranges
    }

    pub(crate) fn has_active_range(&self, start: Instant, end: Instant) -> bool {
        let s = self.lock();
        let end = s.stopped_at.unwrap_or(end).min(end);
        let end = s.paused_at.unwrap_or(end).min(end);
        let mut at = start.max(s.start);
        for pause in &s.pauses {
            if at >= end {
                return false;
            }
            if pause.end <= at {
                continue;
            }
            if at < pause.start.min(end) {
                return true;
            }
            at = at.max(pause.end);
        }
        at < end
    }
}

impl State {
    fn time_at(&self, instant: Instant) -> Time {
        let mut elapsed = instant.saturating_duration_since(self.start);
        for pause in &self.pauses {
            elapsed = elapsed.saturating_sub(
                instant
                    .min(pause.end)
                    .saturating_duration_since(pause.start),
            );
        }
        if let Some(start) = self.paused_at {
            elapsed = elapsed.saturating_sub(instant.saturating_duration_since(start));
        }
        Time::from_seconds(elapsed.as_secs_f64())
    }
}

#[cfg(test)]
mod recording_endurance;

#[cfg(test)]
mod audio_sample_grid;

#[cfg(test)]
mod narration_boundary_tests;

#[cfg(test)]
mod narration_grid_tests;

#[cfg(test)]
mod narration_guard_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_is_frozen_and_sample_spans_crossing_pauses_are_split() {
        let start = Instant::now();
        let clock = RecordingClock {
            state: Arc::new(Mutex::new(State {
                start,
                pauses: vec![start + Duration::from_millis(20)..start + Duration::from_millis(40)],
                paused_at: None,
                stopped_at: Some(start + Duration::from_millis(80)),
            })),
        };
        assert_eq!(clock.now(), Time::from_millis(60));
        assert_eq!(clock.stop(), Time::from_millis(60));
        clock.resume();
        clock.pause();
        assert_eq!(clock.now(), Time::from_millis(60));
        assert_eq!(clock.at(start + Duration::from_millis(80)), None);
        let ranges = clock.active_ranges(
            start + Duration::from_millis(10),
            start + Duration::from_millis(90),
        );
        assert_eq!(ranges.len(), 2);
        assert_eq!(
            ranges[0],
            (
                start + Duration::from_millis(10)..start + Duration::from_millis(20),
                Time::from_millis(10),
                start,
                Some(Time::from_millis(20))
            )
        );
        assert_eq!(
            ranges[1],
            (
                start + Duration::from_millis(40)..start + Duration::from_millis(80),
                Time::from_millis(20),
                start + Duration::from_millis(40),
                Some(Time::from_millis(60))
            )
        );
    }

    #[test]
    fn delayed_source_timestamps_keep_their_time_after_completed_pauses() {
        let clock = RecordingClock::start();
        std::thread::sleep(Duration::from_millis(5));
        let captured = Instant::now();
        let original = clock.at(captured).unwrap();
        clock.pause();
        std::thread::sleep(Duration::from_millis(10));
        clock.resume();
        assert_eq!(
            clock.at(captured),
            Some(original),
            "a queued picture/audio/input event does not move when a later pause ends"
        );
    }

    #[test]
    fn queued_events_from_a_completed_pause_remain_excluded() {
        let start = Instant::now();
        let pause = start + Duration::from_millis(20);
        let resume = start + Duration::from_millis(40);
        let clock = RecordingClock {
            state: Arc::new(Mutex::new(State {
                start,
                pauses: Vec::new(),
                paused_at: Some(pause),
                stopped_at: None,
            })),
        };
        // Consecutive Instant::now calls may return the same counter tick. Keep
        // this queued event strictly inside the pause, not at its exclusive end.
        let captured_while_paused = start + Duration::from_millis(30);
        assert_eq!(clock.at(captured_while_paused), None);
        {
            let mut state = clock.lock();
            state.paused_at = None;
            state.pauses.push(pause..resume);
        }
        assert_eq!(
            clock.at(captured_while_paused),
            None,
            "resuming cannot admit input or camera frames captured during the pause"
        );
    }

    #[test]
    fn completed_pauses_have_an_exclusive_resume_boundary() {
        let start = Instant::now();
        let pause = start + Duration::from_millis(20);
        let resume = start + Duration::from_millis(40);
        let clock = RecordingClock {
            state: Arc::new(Mutex::new(State {
                start,
                pauses: Vec::new(),
                paused_at: Some(pause),
                stopped_at: None,
            })),
        };
        // This recreates equal counter values for a queued event and resume.
        // Once the end is known, that boundary belongs to resumed recording.
        assert_eq!(clock.at(resume), None);
        {
            let mut state = clock.lock();
            state.paused_at = None;
            state.pauses.push(pause..resume);
        }
        assert_eq!(clock.at(pause), None);
        assert_eq!(clock.at(start + Duration::from_millis(39)), None);
        assert_eq!(clock.at(resume - Duration::from_nanos(1)), None);
        assert_eq!(clock.at(resume), Some(Time::from_millis(20)));
        assert_eq!(
            clock.active_ranges(resume, resume + Duration::from_millis(1)),
            vec![(
                resume..resume + Duration::from_millis(1),
                Time::from_millis(20),
                resume,
                None
            )]
        );
    }

    #[test]
    fn a_picture_already_available_when_the_clock_starts_keeps_zero_time() {
        let captured = Instant::now();
        let clock = RecordingClock::start();
        assert_eq!(clock.at(captured), Some(Time::ZERO));
    }

    #[test]
    fn pauses_are_excluded() {
        let started = Instant::now();
        let clock = RecordingClock::start();
        std::thread::sleep(Duration::from_millis(30));
        clock.pause();
        let paused = Instant::now();
        let paused_at = clock.now();
        assert!(clock.is_paused());
        std::thread::sleep(Duration::from_millis(50));
        assert!(
            clock.at(Instant::now()).is_none(),
            "instants during a pause have no time"
        );
        assert_eq!(clock.now(), paused_at, "time stands still while paused");
        let resuming = Instant::now();
        clock.resume();
        std::thread::sleep(Duration::from_millis(20));
        let t = clock.now();
        // At least the time slept outside the pause, at most all the time outside it
        // (however long a busy machine took for the rest).
        let outside_pause = started.elapsed() - (resuming - paused);
        assert!(
            t >= Time::from_millis(45) && t <= Time::from_seconds(outside_pause.as_secs_f64()),
            "{t:?} for {outside_pause:?} outside the pause"
        );
    }
}
