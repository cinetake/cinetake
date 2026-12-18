//! One short-lived capture at a time, requested only for visible tiles.
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use ct_capture::win::{self, GrabbedFrame, Target};
use egui::{ColorImage, Context};
use std::time::{Duration, Instant};

pub(super) struct Preview {
    pub id: usize,
    pub image: Option<ColorImage>,
    pub icon: Option<ColorImage>,
}

pub(super) struct Worker {
    pub requests: Sender<(usize, Target)>,
    pub results: Receiver<Preview>,
    // Dropping the modal or changing tabs also interrupts a first-frame wait.
    _cancel: Sender<()>,
}

impl Worker {
    pub fn spawn(ctx: Context) -> Option<Self> {
        let (requests, jobs) = unbounded::<(usize, Target)>();
        let (output, results) = bounded(4);
        let (cancel, stopped) = bounded(0);
        std::thread::Builder::new()
            .name("source-previews".into())
            .spawn(move || {
                for (id, target) in jobs {
                    if stopped.try_recv().is_err_and(|e| e.is_disconnected()) {
                        break;
                    }
                    let icon = match &target {
                        Target::Window(handle) => win::window_icon(*handle).map(|icon| {
                            ColorImage::from_rgba_unmultiplied(
                                [icon.width as usize, icon.height as usize],
                                &icon.rgba,
                            )
                        }),
                        _ => None,
                    };
                    let image = snapshot(&target, &stopped);
                    if output.send(Preview { id, image, icon }).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .ok()?;
        Some(Self {
            requests,
            results,
            _cancel: cancel,
        })
    }
}

fn snapshot(target: &Target, stopped: &Receiver<()>) -> Option<ColorImage> {
    if let Target::Window(handle) = target {
        win::window_target::check(*handle).ok()?;
    }
    let grabber = win::ScreenGrabber::start(target, None).ok()?;
    let deadline = Instant::now() + Duration::from_millis(650);
    let frame = loop {
        if let Some(frame) = grabber.latest.lock().ok()?.take() {
            break frame;
        }
        if grabber.has_ended()
            || Instant::now() >= deadline
            || stopped
                .recv_timeout(Duration::from_millis(10))
                .is_err_and(|e| e.is_disconnected())
        {
            return None;
        }
    };
    drop(grabber);
    thumbnail(&frame)
}

fn thumbnail(frame: &GrabbedFrame) -> Option<ColorImage> {
    let (w, h) = (frame.width, frame.height);
    if w == 0 || h == 0 {
        return None;
    }
    let scale = (520.0 / w as f32).min(300.0 / h as f32).min(1.0);
    let width = ((w as f32 * scale).round() as u32).max(1);
    let height = ((h as f32 * scale).round() as u32).max(1);
    // Resize BGRA directly. Only the small result needs channel conversion.
    let src = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(w, h, frame.bgra.as_slice())?;
    let mut pixels = image::imageops::thumbnail(&src, width, height).into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    Some(ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        &pixels,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_preserves_aspect_and_converts_bgra_without_trusting_desktop_alpha() {
        let frame = GrabbedFrame {
            width: 1200,
            height: 600,
            bgra: [12, 72, 180, 0].repeat(1200 * 600).into(),
        };
        let image = thumbnail(&frame).unwrap();
        assert_eq!(image.size, [520, 260]);
        assert_eq!(image.pixels[0], egui::Color32::from_rgb(180, 72, 12));
        assert!(thumbnail(&GrabbedFrame { width: 0, ..frame }).is_none());
    }
}
