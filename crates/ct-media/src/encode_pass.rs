//! Encoder-owned stats files for x264/x265; libvpx uses libavcodec's stats buffers.

use crate::{MediaError, MuxOptions, Result};
use ffmpeg_next as ffmpeg;
use std::ffi::{CStr, CString};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum EncoderPass {
    #[default]
    Single,
    First(PathBuf),
    Second(PathBuf),
}

#[derive(Debug, Clone, Default)]
pub struct WriterOptions {
    pub mux: Option<MuxOptions>,
    pub pass: EncoderPass,
    /// Preserve 8-bit RGBA channels without subsampling; supported by FFV1 and PNG.
    pub preserve_alpha: bool,
    /// Optional exact movie/edit clock for an explicitly selected MP4/MOV muxer.
    /// None preserves the native muxer's existing default.
    pub movie_timescale: Option<u32>,
    /// Metadata of the file, written with its header in this order. What of it a
    /// container keeps is its muxer's to say: see [`crate::Container::metadata`].
    /// MP4 and MOV are written with free-form keys when there is any.
    pub metadata: Vec<(String, String)>,
}

pub fn supports_two_pass(encoder: &str) -> bool {
    matches!(encoder, "libx264" | "libx265" | "libvpx-vp9")
}

#[derive(Default)]
pub(crate) struct Stats {
    input: Option<CString>,
    output: Option<std::fs::File>,
    last: String,
    first_logs: Option<FirstPassLogs>,
}

/// x264 and x265 write their first-pass logs as `.temp` files and rename them when
/// the encoder is destroyed. On Windows such a rename can fail (a scanner or another
/// handle holds the file); the codec only logs it and it never reaches FFmpeg. This
/// finishes the renames, for the principal log and the encoder's side file
/// (x264 `.mbtree`, x265 `.cutree`).
struct FirstPassLogs {
    path: PathBuf,
    side: &'static str,
    encoder: &'static str,
    pending_at_start: [bool; 2],
}

fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

impl FirstPassLogs {
    fn x264(path: &Path) -> std::io::Result<Self> {
        Self::new(path, ".mbtree", "x264")
    }

    fn x265(path: &Path) -> std::io::Result<Self> {
        Self::new(path, ".cutree", "x265")
    }

    fn new(path: &Path, side: &'static str, encoder: &'static str) -> std::io::Result<Self> {
        Ok(Self {
            path: path.to_owned(),
            side,
            encoder,
            pending_at_start: [
                suffixed(&suffixed(path, side), ".temp").try_exists()?,
                suffixed(path, ".temp").try_exists()?,
            ],
        })
    }

    fn finish(self) -> std::io::Result<()> {
        let mut recover = Vec::new();
        // Restore the optional side file before making the principal log available.
        for (path, preexisting) in [suffixed(&self.path, self.side), self.path.clone()]
            .into_iter()
            .zip(self.pending_at_start)
        {
            let pending = suffixed(&path, ".temp");
            let exists = pending.try_exists()?;
            if exists && preexisting {
                return Err(std::io::Error::other(format!(
                    "{} left incomplete or previously existing pass statistics",
                    self.encoder
                )));
            }
            if path == self.path {
                let main = std::fs::metadata(if exists { &pending } else { &path })?;
                if !main.is_file() || main.len() == 0 {
                    return Err(std::io::Error::other(format!(
                        "{} produced empty pass statistics",
                        self.encoder
                    )));
                }
            }
            if exists {
                recover.push((pending, path));
            }
        }
        for (pending, path) in recover {
            let mut retries = 0;
            loop {
                match std::fs::rename(&pending, &path) {
                    Ok(()) => break,
                    Err(error)
                        if cfg!(windows)
                            && matches!(error.raw_os_error(), Some(5 | 32 | 33))
                            && retries < 6 =>
                    {
                        std::thread::sleep(std::time::Duration::from_millis(10 << retries));
                        retries += 1;
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(())
    }
}

impl Stats {
    /// The owned input buffer outlives the AVCodecContext using its pointer.
    pub(crate) unsafe fn configure(
        context: *mut ffmpeg::ffi::AVCodecContext,
        encoder: &str,
        pass: &EncoderPass,
        options: &mut ffmpeg::Dictionary,
    ) -> Result<Self> {
        let mut stats = Self::default();
        let (path, second) = match pass {
            EncoderPass::Single => return Ok(stats),
            EncoderPass::First(path) => (path, false),
            EncoderPass::Second(path) => (path, true),
        };
        if !supports_two_pass(encoder) {
            return Err(MediaError::Unsupported(format!(
                "two-pass encoder {encoder}"
            )));
        }
        // SAFETY: caller owns a live encoder context. These are ordinary codec flags.
        unsafe {
            (*context).flags |= if second {
                ffmpeg::ffi::AV_CODEC_FLAG_PASS2 as i32
            } else {
                ffmpeg::ffi::AV_CODEC_FLAG_PASS1 as i32
            };
        }
        match encoder {
            "libx264" => {
                if !second {
                    stats.first_logs = Some(FirstPassLogs::x264(path)?);
                }
                options.set("stats", &path.to_string_lossy());
            }
            "libx265" => {
                if !second {
                    stats.first_logs = Some(FirstPassLogs::x265(path)?);
                }
                options.set("x265-stats", &path.to_string_lossy());
            }
            _ if second => {
                stats.input = Some(
                    CString::new(std::fs::read(path)?)
                        .map_err(|_| MediaError::Unsupported("invalid pass statistics".into()))?,
                );
                // SAFETY: CString has a terminating NUL and remains owned by Stats.
                unsafe {
                    (*context).stats_in = stats.input.as_ref().unwrap().as_ptr().cast_mut();
                }
            }
            _ => {
                stats.output = Some(std::fs::File::create(path)?);
            }
        }
        Ok(stats)
    }

    pub(crate) unsafe fn collect(
        &mut self,
        context: *const ffmpeg::ffi::AVCodecContext,
    ) -> Result<()> {
        let Some(output) = &mut self.output else {
            return Ok(());
        };
        // SAFETY: libavcodec owns a NUL-terminated stats_out string until next encode.
        let pointer = unsafe { (*context).stats_out };
        if !pointer.is_null() {
            let text = unsafe { CStr::from_ptr(pointer) }.to_string_lossy();
            if text != self.last {
                output.write_all(text.as_bytes())?;
                self.last = text.into_owned();
            }
        }
        Ok(())
    }

    pub(crate) fn finish(self) -> Result<()> {
        if let Some(pass) = self.first_logs {
            pass.finish()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn x264_and_x265_recover_both_closed_logs_and_preserve_an_unowned_leftover() {
        for (open, side) in [
            FirstPassLogs::x265 as fn(&Path) -> std::io::Result<FirstPassLogs>,
            FirstPassLogs::x264,
        ]
        .into_iter()
        .zip([".cutree", ".mbtree"])
        {
            recovers_both_closed_logs(open, side);
        }
    }

    fn recovers_both_closed_logs(open: fn(&Path) -> std::io::Result<FirstPassLogs>, side: &str) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pass.log");
        let side_path = suffixed(&path, side);
        assert!(open(&path).unwrap().finish().is_err());
        let empty = open(&path).unwrap();
        fs::write(suffixed(&path, ".temp"), []).unwrap();
        assert!(empty.finish().is_err());
        assert!(!path.exists());
        fs::remove_file(suffixed(&path, ".temp")).unwrap();
        let pass = open(&path).unwrap();
        fs::write(suffixed(&path, ".temp"), b"new stats").unwrap();
        fs::write(suffixed(&side_path, ".temp"), b"new tree").unwrap();
        pass.finish().unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new stats");
        assert_eq!(fs::read(&side_path).unwrap(), b"new tree");
        assert!(!suffixed(&path, ".temp").exists());
        assert!(!suffixed(&side_path, ".temp").exists());

        fs::write(suffixed(&path, ".temp"), b"old incomplete stats").unwrap();
        let pass = open(&path).unwrap();
        assert!(pass.finish().is_err());
        assert_eq!(fs::read(&path).unwrap(), b"new stats");
        assert_eq!(
            fs::read(suffixed(&path, ".temp")).unwrap(),
            b"old incomplete stats"
        );
    }
}
