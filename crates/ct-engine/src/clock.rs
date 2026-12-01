//! Playback clock: audio-driven when sound is playing, wall-clock otherwise.

use std::time::Instant;

use ct_model::Time;

/// Media time derived from either a sample counter or the wall clock.
///
/// The clock is anchored at a media time and a reference reading (played audio frames
/// or an `Instant`). Pausing freezes it; seeking re-anchors it.
#[derive(Debug, Clone)]
pub struct PlaybackClock {
    anchor_time: Time,
    anchor_instant: Instant,
    anchor_frames: u64,
    sample_rate: Option<u32>,
    playing: bool,
    rate: f64,
}

impl PlaybackClock {
    /// `sample_rate`: `Some` when an audio device drives the clock.
    pub fn new(sample_rate: Option<u32>) -> Self {
        Self {
            anchor_time: Time::ZERO,
            anchor_instant: Instant::now(),
            anchor_frames: 0,
            sample_rate,
            playing: false,
            rate: 1.0,
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Current media time. `played_frames` is the audio device's frame counter.
    pub fn now(&self, played_frames: u64) -> Time {
        if !self.playing {
            return self.anchor_time;
        }
        let elapsed = match self.sample_rate {
            Some(rate) => Time::from_samples(
                played_frames.saturating_sub(self.anchor_frames) as i64,
                rate,
            ),
            None => Time::from_seconds(self.anchor_instant.elapsed().as_secs_f64()),
        };
        let delta = (elapsed.ticks() as f64 * self.rate) as i64;
        Time(self.anchor_time.ticks().saturating_add(delta))
    }

    pub fn play(&mut self, played_frames: u64) {
        if !self.playing {
            self.anchor_frames = played_frames;
            self.anchor_instant = Instant::now();
            self.playing = true;
        }
    }

    pub fn pause(&mut self, played_frames: u64) {
        if self.playing {
            self.anchor_time = self.now(played_frames);
            self.playing = false;
        }
    }

    pub fn seek(&mut self, t: Time, played_frames: u64) {
        self.anchor_time = t;
        self.anchor_frames = played_frames;
        self.anchor_instant = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_driven_clock() {
        let mut clock = PlaybackClock::new(Some(48_000));
        assert_eq!(clock.now(0), Time::ZERO);
        clock.seek(Time::from_seconds(10.0), 1_000);
        assert_eq!(
            clock.now(5_000),
            Time::from_seconds(10.0),
            "paused clock is frozen"
        );
        clock.play(1_000);
        assert_eq!(clock.now(1_000 + 48_000), Time::from_seconds(11.0));
        clock.pause(1_000 + 24_000);
        assert_eq!(clock.now(999_999), Time::from_seconds(10.5));
        clock.play(50_000);
        assert_eq!(clock.now(50_000 + 4_800), Time::from_seconds(10.6));
    }

    #[test]
    fn live_seek_to_last_representable_tick_stays_at_the_end() {
        let mut clock = PlaybackClock::new(Some(48_000));
        clock.play(0);
        clock.seek(Time(i64::MAX - 1), 10);
        assert_eq!(clock.now(11), Time(i64::MAX));
        clock.pause(12);
        assert_eq!(clock.now(13), Time(i64::MAX));
    }

    #[test]
    fn wall_clock_advances() {
        let mut clock = PlaybackClock::new(None);
        let started = Instant::now();
        clock.play(0);
        std::thread::sleep(std::time::Duration::from_millis(20));
        let t = clock.now(0);
        // At most the time since playing started, however long a busy machine slept.
        let wall = Time::from_seconds(started.elapsed().as_secs_f64());
        assert!(
            t >= Time::from_millis(15) && t <= wall,
            "{t:?} after {wall:?}"
        );
    }
}
