use ct_media::{
    AudioSettings, AudioStream, InputFormat, MediaWriter, RateControl, VideoSettings, VideoStream,
};
use ct_model::{FrameRate, media::stream_title};

use super::owned_recording::OwnedRecording;

#[derive(Clone, Copy)]
pub enum Fault {
    None,
    MissingCamera,
    MissingMicrophone,
    EmptyMicrophone,
    EarlyMicrophoneEnd,
    EmptySystem,
    LateCamera,
    CameraGap,
    EarlyCameraEnd,
    OneCameraPicture,
}

pub fn recording(fault: Fault, camera_first: bool) -> OwnedRecording {
    recording_with_audio(fault, camera_first, "pcm_f32le")
}

pub fn recording_with_audio(
    fault: Fault,
    camera_first: bool,
    audio_encoder: &str,
) -> OwnedRecording {
    let files = OwnedRecording::new();
    let rate = FrameRate::new(30, 1);
    let mut definitions = vec![
        (stream_title::SCREEN, [128, 96]),
        (stream_title::WEBCAM, [64, 48]),
    ];
    if camera_first {
        definitions.reverse();
    }
    if matches!(fault, Fault::MissingCamera) {
        definitions.retain(|(title, _)| *title != stream_title::WEBCAM);
    }
    let videos: Vec<_> = definitions
        .iter()
        .map(|(title, size)| VideoStream {
            settings: VideoSettings {
                encoder: "ffv1".into(),
                width: size[0],
                height: size[1],
                frame_rate: rate,
                rate: RateControl::Quality(0),
                keyframe_interval: Some(30),
                preset: None,
            },
            title: Some((*title).into()),
            input: InputFormat::Rgba,
        })
        .collect();
    let audios: Vec<_> = [stream_title::MICROPHONE, stream_title::SYSTEM_AUDIO]
        .into_iter()
        .filter(|title| {
            !(matches!(fault, Fault::MissingMicrophone) && *title == stream_title::MICROPHONE)
        })
        .map(|title| AudioStream {
            settings: AudioSettings {
                encoder: audio_encoder.into(),
                sample_rate: 48_000,
                channels: 2,
                bitrate: (audio_encoder == "aac").then_some(192_000),
            },
            title: Some(title.into()),
        })
        .collect();
    let mut writer = MediaWriter::create_recording(&files.path(), &videos, &audios).unwrap();
    let sound = vec![0.125; 1_600 * 2];
    for frame in 0..60 {
        for (index, (title, size)) in definitions.iter().enumerate() {
            let camera = *title == stream_title::WEBCAM;
            let skip = camera
                && match fault {
                    Fault::LateCamera => frame < 6,
                    Fault::CameraGap => (20..31).contains(&frame),
                    Fault::EarlyCameraEnd => frame >= 30,
                    Fault::OneCameraPicture => frame > 0,
                    _ => false,
                };
            if skip {
                writer.skip_video_frames(index, 1);
                continue;
            }
            // The screen is both larger and a different primary color. Selecting
            // FFmpeg's best stream or assuming index zero cannot satisfy the camera
            // pixel/geometry assertions. Its green channel changes at each frame.
            let color = if camera {
                [20, 20 + frame as u8, 220, 255]
            } else {
                [220, 20 + frame as u8, 20, 255]
            };
            writer
                .write_video_to(
                    index,
                    &color.repeat((size[0] * size[1]) as usize),
                    size[0],
                    size[1],
                )
                .unwrap();
        }
        for (index, audio) in audios.iter().enumerate() {
            if matches!(fault, Fault::EmptyMicrophone)
                && audio.title.as_deref() == Some(stream_title::MICROPHONE)
            {
                continue;
            }
            if matches!(fault, Fault::EarlyMicrophoneEnd)
                && frame >= 30
                && audio.title.as_deref() == Some(stream_title::MICROPHONE)
            {
                continue;
            }
            if matches!(fault, Fault::EmptySystem)
                && audio.title.as_deref() == Some(stream_title::SYSTEM_AUDIO)
            {
                continue;
            }
            writer.write_audio_to(index, &sound).unwrap();
        }
    }
    writer.finish().unwrap();
    files
}
