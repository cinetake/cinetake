//! What runs inside the confined process: measure every staged medium, decode
//! every stream to its end, and write the editing copies.
//!
//! The process first asks Windows whether it is confined, and reads nothing if it
//! is not: started by hand or by anything but the launcher, it ends at once.
//!
//! FFmpeg sees a staged file only as bytes this process read itself: no protocol
//! is allowed for anything further, and only the demuxers and decoders of the
//! allowed formats (spec 8.2) are. A file that is something else, or that keeps
//! track data in another file, is reported without a demuxer ever opening it.

use super::{
    Answer, Answered, Asked, Copy, MESSAGE_LIMIT, RESULT_HANDLE, Request, boxes,
    media::{AudioStream, Container, Measured, VideoStream},
};
use crate::scene_package::reader::json;
use ct_media::{
    AudioDecodePolicy, AudioDecoder, AudioSettings, Container as Muxer, EncoderPass, MediaWriter,
    MuxOptions, RateControl, VideoDecoder, VideoSettings, WriterOptions,
};
use ct_model::FrameRate;
use std::{
    ffi::CStr,
    fs::File,
    io::{Read, Write},
    path::Path,
};

/// MP4, MOV and M4A share one demuxer; WAV, FLAC and MP3 have their own.
const DEMUXERS: &CStr = c"mov,wav,flac,mp3";
/// H.264 and HEVC pictures; AAC, 16 and 24 bit PCM, FLAC and MP3 sound.
const DECODERS: &CStr = c"h264,hevc,aac,pcm_s16le,pcm_s24le,flac,mp3,mp3float";
const VIDEO_CODECS: [&str; 2] = ["h264", "hevc"];
const AUDIO_CODECS: [&str; 5] = ["aac", "pcm_s16le", "pcm_s24le", "flac", "mp3"];

/// The entry of the console binary's hidden subcommand. Returns the exit code.
pub fn main() -> i32 {
    serve(|_| None)
}

/// The exit code of a process that found itself outside a container.
pub(super) const NOT_CONFINED: i32 = 5;

/// Reads one request from standard input, answers it, and writes the answer to the
/// handle the launcher passed. `probe` answers the question of an evidence test; it
/// is `None` everywhere but in the test build.
pub(super) fn serve(probe: impl FnOnce(&serde_json::Value) -> Option<serde_json::Value>) -> i32 {
    if !confined() {
        return NOT_CONFINED;
    }
    let Some(mut output) = result_pipe() else {
        return 2;
    };
    let mut text = Vec::new();
    let read = std::io::stdin()
        .take(MESSAGE_LIMIT as u64 + 1)
        .read_to_end(&mut text);
    if read.is_err() || text.len() > MESSAGE_LIMIT {
        return 3;
    }
    let request: Request = match json::parse(&text)
        .ok()
        .and_then(|parsed| serde_json::from_value(parsed.value).ok())
    {
        Some(request) => request,
        None => return 3,
    };
    let answer = match &request.probe {
        Some(question) => Answer {
            media: Vec::new(),
            probe: probe(question),
        },
        None => Answer {
            media: request
                .media
                .iter()
                .map(|asked| medium(&request, asked))
                .collect(),
            probe: None,
        },
    };
    let text = serde_json::to_vec(&answer).expect("an answer serializes");
    if output
        .write_all(&text)
        .and_then(|()| output.flush())
        .is_err()
    {
        return 4;
    }
    0
}

/// Whether this process runs in an AppContainer, by its own token.
#[cfg(windows)]
fn confined() -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE},
        Security::{GetTokenInformation, TOKEN_QUERY, TokenIsAppContainer},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    let mut token: HANDLE = std::ptr::null_mut();
    let mut inside = 0u32;
    let mut size = 0u32;
    // SAFETY: the pseudo handle of this process, a valid out pointer for its token,
    // and a four-byte buffer for a four-byte answer. The token is closed here.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let read = GetTokenInformation(
            token,
            TokenIsAppContainer,
            (&raw mut inside).cast(),
            size_of::<u32>() as u32,
            &mut size,
        );
        CloseHandle(token);
        read != 0 && inside != 0
    }
}

/// There is no confinement on this platform yet, so nothing is read on it.
#[cfg(not(windows))]
fn confined() -> bool {
    false
}

#[cfg(windows)]
fn result_pipe() -> Option<File> {
    use std::os::windows::io::{FromRawHandle, RawHandle};
    let handle: usize = std::env::var(RESULT_HANDLE).ok()?.parse().ok()?;
    // SAFETY: the launcher created this pipe end for this process alone, passed
    // its value in the environment and inherits nothing else under that name.
    Some(unsafe { File::from_raw_handle(handle as RawHandle) })
}

#[cfg(not(windows))]
fn result_pipe() -> Option<File> {
    let _ = RESULT_HANDLE;
    None
}

/// The file name of a copy: the medium's stem, the kind and the stream, and the
/// extension that marks an editing copy. Under that name the editor opens the file
/// as Matroska with FFV1 or 32-bit float PCM and as nothing else, wherever it opens
/// it later (`ct_media::editing_copy`).
pub(super) fn copy_name(stem: &str, video: bool, stream: u32) -> String {
    let kind = if video { 'v' } else { 'a' };
    format!(
        "{stem}.{kind}{stream}.{}",
        ct_media::editing_copy::EXTENSION
    )
}

fn medium(request: &Request, asked: &Asked) -> Answered {
    let mut copies = Vec::new();
    let mut measured = Measured {
        container: Container::Other,
        external_reference: false,
        failure: None,
        over_length: false,
        streams: 0,
        video: Vec::new(),
        audio: Vec::new(),
    };
    if let Err(failure) = measure(request, asked, &mut measured, &mut copies) {
        measured.failure = Some(failure);
    }
    if measured.failure.is_some() || measured.external_reference || measured.over_length {
        // No copy of a medium that was not read to its end.
        for copy in copies.drain(..) {
            let _ = std::fs::remove_file(request.copies.join(copy.file));
        }
    }
    Answered {
        id: asked.id.clone(),
        measured,
        copies,
    }
}

fn measure(
    request: &Request,
    asked: &Asked,
    measured: &mut Measured,
    copies: &mut Vec<Copy>,
) -> Result<(), String> {
    // A package path is canonical: plain ASCII segments, none of them `..`.
    let plain = |segment: &str| {
        !segment.is_empty()
            && !segment.starts_with('.')
            && segment
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    if !asked.file.split('/').all(plain) || !plain(&asked.copy) {
        return Err("not a package path".into());
    }
    let path = request.package.join(&asked.file);
    let mut file = File::open(&path).map_err(|error| format!("cannot open: {error}"))?;
    let mut head = [0u8; 16];
    let read = file
        .read(&mut head)
        .map_err(|error| format!("cannot read: {error}"))?;
    measured.container = boxes::sniff(&head[..read]);
    match measured.container {
        Container::Other => return Ok(()),
        Container::IsoMedia => {
            measured.external_reference = boxes::external_reference(&mut file)
                .map_err(|error| format!("cannot read the box structure: {error}"))?;
            if measured.external_reference {
                return Ok(());
            }
        }
        Container::Wav => {
            let format = boxes::wav_format(&mut file)
                .map_err(|error| format!("cannot read the chunk structure: {error}"))?
                .ok_or("a WAV file without a format chunk")?;
            if !format.pcm || !matches!(format.bits, 16 | 24) {
                // Reported as it declares itself, and not handed to a decoder.
                measured.streams = 1;
                measured.audio.push(AudioStream {
                    codec: format!("WAV format {:#06x} with {} bits", format.tag, format.bits),
                    sample_rate: format.sample_rate,
                    channels: format.channels,
                    samples: 0,
                    start: 0,
                });
                return Ok(());
            }
        }
        Container::Flac | Container::Mp3 => {}
    }
    drop(file);
    // A clip without a colour description is BT.709 by the format, whatever its
    // size (spec 8.3). Under that convention the copy is converted back with the
    // same matrix and says so, and the editor that reads it has nothing to guess.
    ct_media::restricted_input::with_input_allowlist(DEMUXERS, DECODERS, || {
        ct_media::with_bt709(|| decode(&path, request, asked, measured, copies))
    })
}

fn decode(
    path: &Path,
    request: &Request,
    asked: &Asked,
    measured: &mut Measured,
    copies: &mut Vec<Copy>,
) -> Result<(), String> {
    let text = |error: ct_media::MediaError| error.to_string();
    let info = ct_media::probe(path).map_err(text)?;
    let layout = ct_media::stream_layout(path).map_err(text)?;
    measured.streams = layout.streams as u32;
    let rate = asked
        .frame_rate
        .map(|(num, den)| FrameRate::new(num, den))
        .filter(|rate| rate.num > 0 && rate.den > 0);
    for (number, stream) in info.video.iter().enumerate() {
        let colour = layout
            .video
            .iter()
            .find(|layout| layout.index == stream.index);
        let mut found = VideoStream {
            codec: stream.codec.clone(),
            width: stream.width,
            height: stream.height,
            frames: 0,
            start: colour.map_or(0, |layout| layout.start.ticks()),
            last_frame: 0,
            off_grid: 0,
            primaries: colour.map_or(2, |layout| layout.primaries),
            transfer: colour.map_or(2, |layout| layout.transfer),
            matrix: colour.map_or(2, |layout| layout.matrix),
        };
        // A stream of another codec is reported and never handed to a decoder.
        if VIDEO_CODECS.contains(&stream.codec.as_str()) {
            // The first stream is the picture of the medium and gets the copy. It
            // is listed before it is written, so that it is removed however the
            // reading of this medium ends.
            let target = (number == 0 && rate.is_some()).then(|| {
                let name = copy_name(&asked.copy, true, 0);
                copies.push(Copy {
                    file: name.clone(),
                    stream: 0,
                    video: true,
                    units: 0,
                });
                request.copies.join(name)
            });
            let whole = picture(
                path,
                stream.index,
                target.as_deref(),
                rate,
                asked.max_frames,
                &mut found,
            )?;
            if target.is_some() {
                match found.frames {
                    // No picture, no file.
                    0 => drop(copies.pop()),
                    frames => copies.last_mut().expect("listed above").units = frames,
                }
            }
            if !whole {
                measured.video.push(found);
                measured.over_length = true;
                return Ok(());
            }
        }
        measured.video.push(found);
    }
    for (number, stream) in info.audio.iter().enumerate() {
        let stated = layout
            .audio
            .iter()
            .find(|layout| layout.index == stream.index);
        let mut found = AudioStream {
            codec: stream.codec.clone(),
            sample_rate: stream.sample_rate,
            channels: stream.channels,
            samples: 0,
            start: stated.map_or(0, |layout| layout.start.ticks()),
        };
        // An MP4 or M4A says how much of a sound stream is presented: its edit
        // list leaves out the samples that only fill the last AAC frame. That
        // length, in sample frames, is the length of the stream (spec 7.5).
        let presented = stated
            .and_then(|layout| layout.duration)
            .filter(|_| measured.container == Container::IsoMedia)
            .map(|length| {
                let exact = i128::from(length.ticks()) * i128::from(stream.sample_rate);
                u64::try_from((exact + 352_800_000) / 705_600_000).unwrap_or(0)
            });
        // More than two channels, another codec and a stream the manifest does not
        // declare are refused by the verdict; nothing of them is decoded.
        let bound = asked.max_samples.get(number).copied().filter(|_| {
            AUDIO_CODECS.contains(&stream.codec.as_str()) && (1..=2).contains(&stream.channels)
        });
        if let Some(bound) = bound {
            let name = copy_name(&asked.copy, false, number as u32);
            copies.push(Copy {
                file: name.clone(),
                stream: number as u32,
                video: false,
                units: 0,
            });
            let file = request.copies.join(&name);
            let whole = sound(path, stream.index, &file, bound, presented, &mut found)?;
            copies.last_mut().expect("listed above").units = found.samples;
            if !whole {
                measured.audio.push(found);
                measured.over_length = true;
                return Ok(());
            }
        }
        measured.audio.push(found);
    }
    Ok(())
}

/// Decodes one video stream to its end, or until it holds more than `bound` frames;
/// whether it was read to its end. With a target, every picture also goes into a
/// lossless copy (FFV1 in Matroska, as the editor's own conformed media) that runs
/// at the declared frame rate.
fn picture(
    path: &Path,
    index: usize,
    target: Option<&Path>,
    rate: Option<FrameRate>,
    bound: u64,
    found: &mut VideoStream,
) -> Result<bool, String> {
    let text = |error: ct_media::MediaError| error.to_string();
    let mut decoder = VideoDecoder::open(path, Some(index)).map_err(text)?;
    let mut writer: Option<MediaWriter> = None;
    let mut first = None;
    while let Some(frame) = decoder.next_frame().map_err(text)? {
        if found.frames >= bound {
            // One frame more than the declaration allows. Nothing more is decoded
            // or written; the caller removes what the writer leaves when it drops.
            return Ok(false);
        }
        if let (Some(file), Some(rate)) = (target, rate) {
            if writer.is_none() {
                let settings = VideoSettings {
                    encoder: "ffv1".into(),
                    width: frame.width,
                    height: frame.height,
                    frame_rate: rate,
                    rate: RateControl::Quality(0),
                    keyframe_interval: Some(rate.nominal_fps()),
                    preset: None,
                };
                writer = Some(
                    MediaWriter::create_with_options(
                        file,
                        Some(&settings),
                        None,
                        &[],
                        None,
                        &matroska(),
                    )
                    .map_err(text)?,
                );
            }
            let writer = writer.as_mut().expect("created above");
            writer
                .write_video(&frame.rgba, frame.width, frame.height)
                .map_err(text)?;
        }
        let start = frame.pts.ticks();
        if let Some(rate) = rate {
            // The copy shows frame n at n frames of the declared rate after the
            // first; how far the file's own time of the frame is from there.
            let origin = *first.get_or_insert(start);
            let place = i128::from(origin)
                + i128::from(found.frames) * 705_600_000 * i128::from(rate.den)
                    / i128::from(rate.num);
            let off = (i128::from(start) - place).unsigned_abs();
            found.off_grid = found.off_grid.max(i64::try_from(off).unwrap_or(i64::MAX));
        }
        found.frames += 1;
        found.last_frame = start;
    }
    if let Some(writer) = writer {
        writer.finish().map_err(text)?;
    }
    Ok(true)
}

/// Decodes one audio stream to its end at its own rate and channels, or until it
/// holds more than `bound` sample frames; whether it was read to its end. Damage
/// the decoder observes is refused. The copy is 32-bit float PCM in Matroska: the
/// samples exactly as the editor's own pipeline would hold them. Of a stream whose
/// container presents `presented` sample frames, what is decoded beyond them is
/// neither counted nor copied.
fn sound(
    path: &Path,
    index: usize,
    file: &Path,
    bound: u64,
    presented: Option<u64>,
    found: &mut AudioStream,
) -> Result<bool, String> {
    let text = |error: ct_media::MediaError| error.to_string();
    let mut decoder = AudioDecoder::open_with_policy(
        path,
        Some(index),
        found.sample_rate,
        found.channels,
        AudioDecodePolicy::RejectObservedDamage,
    )
    .map_err(text)?;
    let settings = AudioSettings {
        encoder: "pcm_f32le".into(),
        sample_rate: found.sample_rate,
        channels: found.channels,
        bitrate: None,
    };
    let mut writer =
        MediaWriter::create_with_options(file, None, Some(&settings), &[], None, &matroska())
            .map_err(text)?;
    while let Some(chunk) = decoder.next_chunk().map_err(text)? {
        let decoded = chunk.frames(found.channels) as u64;
        let kept = presented.map_or(decoded, |presented| {
            decoded.min(presented.saturating_sub(found.samples))
        });
        found.samples += kept;
        if found.samples > bound {
            return Ok(false);
        }
        let values = kept as usize * usize::from(found.channels);
        writer.write_audio(&chunk.samples[..values]).map_err(text)?;
    }
    writer.finish().map_err(text)?;
    Ok(true)
}

fn matroska() -> WriterOptions {
    WriterOptions {
        mux: Some(MuxOptions {
            container: Muxer::Matroska,
            fast_start: false,
        }),
        pass: EncoderPass::Single,
        preserve_alpha: false,
        movie_timescale: None,
        metadata: Vec::new(),
    }
}
