use std::sync::Arc;
use std::time::{Duration, Instant};

use ct_capture::win::{ScreenGrabber, Target};

use crate::{
    oracle,
    owned_window::{OwnedCover, OwnedWindow},
};

/// Only this module constructs the immutable buffers accepted by the encoder.
pub struct ValidatedFrame(Arc<Vec<u8>>);

impl ValidatedFrame {
    pub fn rgba(&self) -> Vec<u8> {
        let mut rgba = self.0.as_ref().clone();
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        rgba
    }
}

pub fn collect(window: &OwnedWindow) -> Result<Vec<ValidatedFrame>, String> {
    collect_inner(window, None)
}

pub fn collect_occluded(cover: &OwnedCover<'_>) -> Result<Vec<ValidatedFrame>, String> {
    collect_inner(cover.target(), Some(cover))
}

fn collect_inner(
    window: &OwnedWindow,
    cover: Option<&OwnedCover<'_>>,
) -> Result<Vec<ValidatedFrame>, String> {
    window.validate()?;
    if let Some(cover) = cover {
        cover.validate()?;
    }
    // This is the exact owned HWND, never an enumerated window or display.
    // ScreenGrabber does not install Recorder's input hooks or cursor polling.
    let mut capture = ScreenGrabber::start(&Target::Window(window.handle()), None)?;
    let result = (|| {
        let mut accepted = Vec::with_capacity(4);
        for requested in 0..4 {
            if let Some(cover) = cover {
                cover.validate()?;
            }
            window.show(requested)?;
            let start = Instant::now();
            loop {
                if capture.has_ended() {
                    return Err("owned native capture ended before the handshake".into());
                }
                let frame = capture
                    .latest
                    .lock()
                    .map_err(|_| "owned capture buffer lock was poisoned")?
                    .clone();
                if let Some(frame) = frame {
                    // Unknown dimensions, alpha or even one foreign pixel fail
                    // immediately. Never persist or print a rejected buffer.
                    let id = oracle::validate_bgra([frame.width, frame.height], &frame.bgra)?;
                    if id == requested {
                        if let Some(cover) = cover {
                            cover.validate()?;
                        }
                        accepted.push(ValidatedFrame(frame.bgra));
                        break;
                    }
                    if id > requested {
                        return Err("owned capture returned a future pattern".into());
                    }
                    // A completely recognized older picture may still be queued.
                }
                if start.elapsed() >= Duration::from_secs(3) {
                    return Err(format!(
                        "owned capture timed out waiting for pattern {requested}"
                    ));
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        Ok(accepted)
    })();
    // stop() joins the native worker. Its public API logs rather than returns
    // stop errors; this fixture does not assert Recorder's stop-error handling.
    capture.stop();
    result
}
