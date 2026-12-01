use std::path::PathBuf;

use ffmpeg_next as ffmpeg;

#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    #[error("cannot open {path}: {source}")]
    Open {
        path: PathBuf,
        source: ffmpeg::Error,
    },
    #[error("no {0} stream")]
    NoStream(&'static str),
    #[error("stream {0} does not exist or has the wrong type")]
    BadStream(usize),
    #[error("unsupported media: {0}")]
    Unsupported(String),
    #[error("{0}")]
    AudioIntegrity(crate::audio::AudioDecodeFailure),
    #[error("{0}")]
    VideoObservation(#[from] crate::video::VideoObservationError),
    #[error("cancelled")]
    Cancelled,
    #[error(transparent)]
    Ffmpeg(#[from] ffmpeg::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, MediaError>;
