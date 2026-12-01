//! A timeline preview whose clock the test runs, for the tests that play.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ct_audio::ManualDevice;
use ct_engine::TimelinePlayer;
use ct_model::{Project, Time};

/// Sample rate of the output a [`Preview`] plays on.
const RATE: u32 = 48_000;
/// The most a [`Preview`]'s clock moves on between two updates.
const MAX_STEP: Duration = Duration::from_millis(4);

/// A preview whose clock the test runs: it plays on an output without a sound card,
/// which plays as long as the wall clock says between two updates, but at most
/// [`MAX_STEP`]. On an idle machine that is the wall clock. When a busy machine holds
/// up this thread, it holds up the decoder threads as well, and the clock waits for
/// them instead of running away; and other programs do not take their time (see
/// [`ahead_of_other_programs`]).
pub struct Preview {
    player: TimelinePlayer,
    device: ManualDevice,
    last: Instant,
}

impl Preview {
    pub fn new(project: Project) -> Self {
        ahead_of_other_programs();
        let (output, sink, device) = ct_audio::manual_output(RATE);
        Self {
            player: TimelinePlayer::new(Arc::new(project), Some((output, sink)), || {}),
            device,
            last: Instant::now(),
        }
    }

    pub fn play(&mut self) {
        self.player.play();
        self.last = Instant::now();
    }

    /// Lets the output play for the time since the last call (at most [`MAX_STEP`]),
    /// then updates the player: its position, and the time played.
    pub fn tick(&mut self) -> (Time, Time) {
        let now = Instant::now();
        let step = (now - self.last).min(MAX_STEP);
        self.last = now;
        let frames = (step.as_secs_f64() * RATE as f64).round() as usize;
        let mut out = vec![0.0f32; frames * 2];
        self.device.pull(&mut out);
        let played = if self.player.is_playing() {
            Time::from_samples(frames as i64, RATE)
        } else {
            Time::ZERO
        };
        (self.player.update(), played)
    }
}

/// Lets this test process run above normal priority, so that other programs keeping the
/// machine busy do not take the time its decoder threads need (they share the machine
/// with the other tests of this process as before).
fn ahead_of_other_programs() {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut c_void;
            fn SetPriorityClass(process: *mut c_void, class: u32) -> i32;
        }
        // SAFETY: the pseudo handle of the current process is always valid.
        let ok = unsafe { SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS) };
        assert_ne!(ok, 0, "SetPriorityClass failed");
    }
}

impl Deref for Preview {
    type Target = TimelinePlayer;

    fn deref(&self) -> &TimelinePlayer {
        &self.player
    }
}

impl DerefMut for Preview {
    fn deref_mut(&mut self) -> &mut TimelinePlayer {
        &mut self.player
    }
}
