//! The H.264 encoders recordings (screen and webcam) are written with, and opening a
//! file with the first of them that works.

use std::path::Path;

use ct_media::{AudioStream, MediaError, MediaWriter, RateControl, VideoStream};

/// H.264 encoders on the graphics card, best first, with their speed preset.
const HARDWARE: [(&str, Option<&str>); 3] = [
    ("h264_nvenc", Some("p4")),
    ("h264_amf", None),
    ("h264_qsv", None),
];
/// The software encoder, which always works, with its speed preset.
const SOFTWARE: (&str, Option<&str>) = ("libx264", Some("veryfast"));

/// Constant quality on each kind of encoder's own scale (lower is better).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Quality {
    pub hardware: u32,
    pub software: u32,
}

/// Encoders to try, best first, and whether each runs on the graphics card: the
/// hardware ones when `hardware` is set and this machine can open them, then x264.
/// Lazy: a hardware encoder is only probed (once per process, see
/// [`ct_media::video_encoder_available`]) when the ones before it are not usable.
fn candidates(hardware: bool) -> impl Iterator<Item = (&'static str, Option<&'static str>, bool)> {
    HARDWARE
        .into_iter()
        .filter(move |_| hardware)
        .filter(|(name, _)| ct_media::video_encoder_available(name))
        .map(|(name, preset)| (name, preset, true))
        .chain(std::iter::once((SOFTWARE.0, SOFTWARE.1, false)))
}

/// Creates `path` with the video stream `video` (whose encoder, rate control and preset
/// are set here) and the `audio` streams, trying the encoders in turn: one that passed
/// its probe can still refuse this picture size or a second session.
pub(crate) fn create_writer(
    path: &Path,
    video: &VideoStream,
    audio: &[AudioStream],
    hardware: bool,
    quality: Quality,
) -> Result<MediaWriter, MediaError> {
    let mut last_error = None;
    for (name, preset, on_gpu) in candidates(hardware) {
        let mut video = video.clone();
        video.settings.encoder = name.into();
        video.settings.rate = RateControl::Quality(if on_gpu {
            quality.hardware
        } else {
            quality.software
        });
        video.settings.preset = preset.map(str::to_owned);
        match MediaWriter::create_multi(path, &[video], audio, &[]) {
            Ok(writer) => return Ok(writer),
            Err(err) => {
                log::info!("video encoder {name} unavailable: {err}");
                last_error = Some(err);
            }
        }
    }
    Err(last_error.expect("the software encoder is always tried"))
}

/// Opens all recording tracks together. If a second hardware session is refused,
/// retry just the camera with software before giving up the screen's hardware path.
pub(crate) fn create_recording_writer(
    path: &Path,
    videos: &[(VideoStream, Quality)],
    audio: &[AudioStream],
    hardware: bool,
) -> Result<(MediaWriter, Option<String>), MediaError> {
    match try_recording_writer(path, videos, audio, hardware) {
        Ok(writer) => Ok((writer, None)),
        Err(error) if videos.len() > 1 => {
            log::warn!("recording without camera encoder: {error}");
            try_recording_writer(path, &videos[..1], audio, hardware)
                .map(|writer| (writer, Some(error.to_string())))
        }
        Err(error) => Err(error),
    }
}

fn try_recording_writer(
    path: &Path,
    videos: &[(VideoStream, Quality)],
    audio: &[AudioStream],
    hardware: bool,
) -> Result<MediaWriter, MediaError> {
    let mut last_error = None;
    for (name, preset, on_gpu) in candidates(hardware) {
        let camera_choices: &[bool] = if videos.len() > 1 && on_gpu {
            &[true, false]
        } else {
            &[false]
        };
        for &camera_hardware in camera_choices {
            let chosen: Vec<_> = videos
                .iter()
                .enumerate()
                .map(|(index, (video, quality))| {
                    let mut video = video.clone();
                    let use_candidate = index == 0 || camera_hardware;
                    let on_gpu = use_candidate && on_gpu;
                    video.settings.encoder = if use_candidate { name } else { SOFTWARE.0 }.into();
                    video.settings.preset =
                        if use_candidate { preset } else { SOFTWARE.1 }.map(str::to_owned);
                    video.settings.rate = RateControl::Quality(if on_gpu {
                        quality.hardware
                    } else {
                        quality.software
                    });
                    video
                })
                .collect();
            match MediaWriter::create_recording(path, &chosen, audio) {
                Ok(writer) => return Ok(writer),
                Err(error) => {
                    log::info!(
                        "recording encoder {name}, hardware camera {camera_hardware}: {error}"
                    );
                    last_error = Some(error);
                }
            }
        }
    }
    Err(last_error.expect("software recording is always tried"))
}

/// Finds out on a thread of its own which hardware encoder this machine can open
/// (FFmpeg takes a noticeable moment for each one), so a recording that starts later
/// does not wait for it. Probes only up to the first one that works, the one recordings
/// use.
pub fn prepare(hardware: bool) {
    if hardware {
        let _ = std::thread::Builder::new()
            .name("encoder-probe".into())
            .spawn(|| candidates(true).next());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_media::{InputFormat, VideoSettings};
    use ct_model::FrameRate;

    #[test]
    fn software_encoding_needs_no_probe_and_always_comes_last() {
        let list: Vec<_> = candidates(false).collect();
        assert_eq!(list, [("libx264", Some("veryfast"), false)]);
        let list: Vec<_> = candidates(true).collect();
        assert_eq!(list.last(), Some(&("libx264", Some("veryfast"), false)));
        assert!(list[..list.len() - 1].iter().all(|(_, _, gpu)| *gpu));
    }

    #[test]
    fn a_file_is_written_with_the_software_encoder() {
        let dir = std::env::temp_dir().join(format!("ct-encoders-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("software.mkv");
        let video = VideoStream {
            settings: VideoSettings {
                encoder: String::new(),
                width: 64,
                height: 48,
                frame_rate: FrameRate::FPS_30,
                rate: RateControl::Quality(0),
                keyframe_interval: None,
                preset: None,
            },
            title: None,
            input: InputFormat::Bgra,
        };
        let quality = Quality {
            hardware: 21,
            software: 20,
        };
        let mut writer = create_writer(&path, &video, &[], false, quality).unwrap();
        writer.write_video_to(0, &[0; 64 * 48 * 4], 64, 48).unwrap();
        writer.finish().unwrap();
        let info = ct_media::probe(&path).unwrap();
        assert_eq!(info.video[0].codec, "h264");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_unencodable_optional_camera_does_not_prevent_screen_recording() {
        let dir = std::env::temp_dir().join(format!("ct-camera-fallback-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("screen.mkv");
        let screen = VideoStream {
            settings: VideoSettings {
                encoder: String::new(),
                width: 64,
                height: 48,
                frame_rate: FrameRate::FPS_30,
                rate: RateControl::Quality(0),
                keyframe_interval: None,
                preset: None,
            },
            title: Some(ct_model::media::stream_title::SCREEN.into()),
            input: InputFormat::Bgra,
        };
        let mut camera = screen.clone();
        camera.settings.width = 0;
        camera.title = Some(ct_model::media::stream_title::WEBCAM.into());
        let quality = Quality {
            hardware: 21,
            software: 20,
        };
        let (mut writer, warning) =
            create_recording_writer(&path, &[(screen, quality), (camera, quality)], &[], false)
                .unwrap();
        assert!(warning.is_some());
        writer
            .write_video(&[50, 100, 200, 255].repeat(64 * 48), 64, 48)
            .unwrap();
        writer.finish().unwrap();
        let info = ct_media::probe(&path).unwrap();
        assert_eq!(info.video.len(), 1);
        assert_eq!(
            info.video[0].title.as_deref(),
            Some(ct_model::media::stream_title::SCREEN)
        );
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
