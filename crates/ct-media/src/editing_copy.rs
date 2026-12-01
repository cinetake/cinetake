//! Editing copies: files the editor converted foreign media to before it edits them.
//!
//! An editing copy is a Matroska file the editor wrote itself, holding one FFV1
//! picture stream or one stream of 32-bit float PCM, and it says so in its name:
//! its extension is `ctcopy`, for pictures and for sound alike. Every input this
//! crate opens under such a name is opened by the Matroska demuxer and those two
//! decoders only, as one plain file without secondary inputs, and is refused when
//! it holds any other stream.
//!
//! The name is the mark on purpose. Every reader of this crate takes a path and
//! nothing else, and all of them open it through [`crate::restricted_input`], so the
//! rule holds for the player, the thumbnails, the waveform, a proxy, an analysis and
//! an export alike, in every process and on every thread, without a caller having
//! to remember it. A file that was put in a copy's place under its name, a clip in a
//! format with a larger parser behind it for one, is not opened.
//!
//! The mark is the extension, and one extension, because that is what the editor
//! itself keeps of a name when it moves a project's files: a project package names
//! its files by number and extension, so a copy is still a copy after it was packed
//! and unpacked.
//!
//! What the rule does not cover: a media item that is pointed at a file of another
//! name is opened as any file is. That is the person's own choice of a file.

use std::ffi::CStr;
use std::path::Path;

use ffmpeg::ffi;
use ffmpeg_next as ffmpeg;

/// The extension of an editing copy.
pub const EXTENSION: &str = "ctcopy";
/// The demuxers an editing copy is opened with (FFmpeg's `format_whitelist`).
pub const DEMUXERS: &CStr = c"matroska";
/// The decoders an editing copy is read with (FFmpeg's `codec_whitelist`).
pub const DECODERS: &CStr = c"ffv1,pcm_f32le";

/// Whether the name of `path` marks it as an editing copy. Names are compared
/// without regard to ASCII case, as the file systems the editor runs on resolve
/// them.
pub fn named(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION))
}

/// Refuses an input opened under the name of an editing copy that holds anything
/// but FFV1 pictures and 32-bit float PCM: another codec, subtitles, attachments,
/// data, or no stream at all. The demuxer's allowlist has decided the container
/// already; this decides what a decoder is opened for afterwards.
pub(crate) fn check(input: &ffmpeg::format::context::Input) -> Result<(), ffmpeg::Error> {
    let allowed = |id: ffmpeg::codec::Id| {
        matches!(id, ffmpeg::codec::Id::FFV1 | ffmpeg::codec::Id::PCM_F32LE)
    };
    let mut streams = input.streams();
    if !streams
        .next()
        .is_some_and(|stream| allowed(stream.parameters().id()))
        || streams.next().is_some()
    {
        return Err(ffmpeg::Error::Other { errno: ffi::EACCES });
    }
    Ok(())
}

#[cfg(test)]
mod tests;
