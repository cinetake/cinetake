//! The media verdict (spec 13.2, MED-001 to MED-013): what was measured in each
//! staged file against what the admitted manifest declares.
//!
//! Pure: no file is opened here. The facts come from the confined process, which
//! decoded every stream to its end; this module only compares. Codes are those of
//! the format's reference validator, which reads headers and so sees less.
//!
//! One decision here is the profile's and not a media rule: the editing copy of a
//! clip runs at the declared constant frame rate, so a clip whose frames are not
//! evenly spaced cannot be shown exactly and is refused (PRF-002).

use super::{Format, Issue, Manifest, Medium, Report, manifest::PROFILE};
use crate::scene_package::reader::semantic::{DAY, FLICKS_PER_SECOND};
use ct_model::FrameRate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

/// Limits of spec 13.2.
pub const MAX_SIDE: u32 = 8192;
pub const MAX_PIXELS: u64 = 40_000_000;
pub const MAX_STREAMS: u32 = 8;
pub const MAX_CHANNELS: u16 = 2;
pub const MAX_FRAMES_PER_SECOND: u64 = 120;

/// What kind of file the first bytes say it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Container {
    /// MP4, MOV or M4A.
    IsoMedia,
    Wav,
    Flac,
    Mp3,
    /// Anything else, a playlist or other text included.
    Other,
}

/// What the confined process found in one staged file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Measured {
    pub container: Container,
    /// A track of an MP4 or MOV keeps its data in another file (MED-007). Such a
    /// file is reported and not opened any further.
    pub external_reference: bool,
    /// Why the file could not be opened or not be decoded to its end, if so.
    pub failure: Option<String>,
    /// A stream held more frames or samples than [`bounds`] allows. Decoding
    /// stopped there, so the counts are those of the part that was read.
    pub over_length: bool,
    /// Every stream of the container, whatever its kind.
    pub streams: u32,
    pub video: Vec<VideoStream>,
    pub audio: Vec<AudioStream>,
}

/// One video stream, decoded to its end.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VideoStream {
    /// FFmpeg's codec name: `h264`, `hevc`, or whatever else it is.
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub frames: u64,
    /// Start of the stream on the file's normalized clock (spec 7.5), in flicks.
    pub start: i64,
    /// Start of the last decoded frame after the start of the stream, in flicks.
    pub last_frame: i64,
    /// The largest distance of a frame's start from its place on the declared
    /// grid, in flicks: frame `n` belongs `n` frames of the declared rate after
    /// the first.
    pub off_grid: i64,
    /// ITU-T H.273 code points of the colour description; 2 is "unspecified".
    pub primaries: u32,
    pub transfer: u32,
    pub matrix: u32,
}

/// One audio stream, decoded to its end.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AudioStream {
    /// FFmpeg's codec name: `pcm_s16le`, `pcm_s24le`, `flac`, `mp3`, `aac`, …
    pub codec: String,
    pub sample_rate: u32,
    pub channels: u16,
    /// Decoded sample frames.
    pub samples: u64,
    /// Start of the stream on the file's normalized clock, in flicks.
    pub start: i64,
}

/// Compares every video and audio medium of the manifest with what was measured,
/// by medium id. A medium without a measurement fails like an unreadable one.
/// Errors make the package invalid; MED-013 and an unspecified colour description
/// are reported and do not.
pub fn judge(manifest: &Manifest, measured: &BTreeMap<String, Measured>) -> Report {
    let mut report = Report::accepted();
    let raw = manifest.raw["media"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    for medium in &manifest.media {
        let index = raw
            .iter()
            .position(|entry| entry["id"] == medium.id.as_str());
        let mut findings = Findings {
            at: format!("/media/{}", index.unwrap_or_default()),
            report: &mut report,
        };
        match measured.get(&medium.id) {
            None => findings.fail("MED-012", "The medium was not measured.".into()),
            Some(found) => one(medium, found, &mut findings),
        }
    }
    report
}

struct Findings<'a> {
    at: String,
    report: &'a mut Report,
}

impl Findings<'_> {
    fn fail(&mut self, code: &str, message: String) {
        self.report.push(Issue::error(code, &self.at, message));
    }
    fn refuse(&mut self, message: String) {
        let message = format!("{PROFILE}: {message}");
        self.report
            .push(Issue::refusal("PRF-002", &self.at, message));
    }
    fn warn(&mut self, code: &str, message: &str) {
        self.report.push(Issue::warning(code, &self.at, message));
    }
    fn note(&mut self, code: &str, message: &str) {
        self.report.push(Issue::info(code, &self.at, message));
    }
}

fn one(medium: &Medium, found: &Measured, findings: &mut Findings) {
    let video = matches!(medium.format, Format::Video { .. });
    // MED-001: the content is of the kind the manifest says, in an allowed format.
    let allowed = match found.container {
        Container::IsoMedia => true,
        Container::Wav | Container::Flac | Container::Mp3 => !video,
        Container::Other => false,
    };
    if !allowed {
        let expected = if video {
            "MP4 or MOV"
        } else {
            "WAV, FLAC, MP3 or M4A"
        };
        findings.fail("MED-001", format!("The file is not {expected}."));
        return;
    }
    if found.external_reference {
        findings.fail("MED-007", "A track refers to data outside the file.".into());
        return;
    }
    if let Some(failure) = &found.failure {
        findings.fail(
            "MED-012",
            format!("The file cannot be read to its end: {failure}"),
        );
        return;
    }
    if found.streams > MAX_STREAMS {
        findings.fail(
            "MED-009",
            format!("{} streams; at most {MAX_STREAMS}.", found.streams),
        );
    }
    let declared = i128::from(medium.duration.ticks());
    match &medium.format {
        Format::Video {
            width,
            height,
            frame_rate,
            audio_streams,
        } => {
            let [picture] = found.video.as_slice() else {
                findings.fail(
                    "MED-010",
                    format!("{} video streams; exactly one.", found.video.len()),
                );
                return;
            };
            // A stream of a codec or layout that is not allowed was never handed to
            // a decoder: its count and its length are unknown and not judged.
            let mut decoded = matches!(picture.codec.as_str(), "h264" | "hevc");
            if !decoded {
                findings.fail(
                    "MED-006",
                    format!("Video codec {} is not H.264 or HEVC.", picture.codec),
                );
            }
            if (picture.width, picture.height) != (*width, *height) {
                findings.fail(
                    "MED-002",
                    format!(
                        "{}x{} differs from the declared {width}x{height}.",
                        picture.width, picture.height
                    ),
                );
            }
            if picture.width > MAX_SIDE
                || picture.height > MAX_SIDE
                || u64::from(picture.width) * u64::from(picture.height) > MAX_PIXELS
            {
                findings.fail(
                    "MED-009",
                    "Picture exceeds 8192 px per side or 40 megapixels.".into(),
                );
            }
            colour(picture, findings);
            if found.audio.len() != audio_streams.len() {
                findings.fail(
                    "MED-010",
                    format!(
                        "{} audio streams; {} declared.",
                        found.audio.len(),
                        audio_streams.len()
                    ),
                );
            }
            for (i, (stream, declared)) in found.audio.iter().zip(audio_streams).enumerate() {
                if stream.codec != "aac" {
                    findings.fail(
                        "MED-006",
                        format!("Audio stream {i}: codec {} is not AAC.", stream.codec),
                    );
                    decoded = false;
                }
                decoded &= sound(stream, declared.sample_rate, declared.channels, findings);
            }
            if !decoded {
                return;
            }
            if found.over_length {
                findings.fail("MED-004", LONGER.into());
                return;
            }
            // The end of the last presented frame or sample (spec 7.5). A frame
            // lasts one frame of the declared rate; one such frame is also the
            // tolerance (OI-24).
            let frame = frame_flicks(*frame_rate);
            let picture_end = i128::from(picture.start) + i128::from(picture.last_frame) + frame;
            let end = found
                .audio
                .iter()
                .map(audio_end)
                .fold(picture_end, i128::max);
            if picture.frames == 0 {
                findings.fail("MED-012", "The video stream holds no picture.".into());
            } else if (end - declared).abs() > frame {
                findings.fail(
                    "MED-004",
                    format!("Measured duration {end} flicks differs from the declared {declared} by more than one frame."),
                );
            }
            if end > i128::from(DAY) {
                findings.fail("MED-009", "Longer than 24 hours.".into());
            }
            // Frames per second over the stream's own length.
            let span = i128::from(picture.last_frame) + frame;
            let (frames, second) = (i128::from(picture.frames), i128::from(FLICKS_PER_SECOND));
            if picture.frames > 0 && frames * second > i128::from(MAX_FRAMES_PER_SECOND) * span {
                findings.fail("MED-009", "More than 120 frames per second.".into());
            }
            // MED-013: the measured rate within half a percent of the declared one.
            let (num, den) = (i128::from(frame_rate.num), i128::from(frame_rate.den));
            let (measured, expected) = (frames * second * den, span * num);
            if picture.frames > 0 && (measured - expected).abs() * 200 > expected {
                findings.warn(
                    "MED-013",
                    "The measured frame rate differs from the declared one.",
                );
            }
            // The copy places frame n at n frames of the declared rate. A frame
            // that starts more than half a frame from there would be shown at
            // another time than its file says.
            if i128::from(picture.off_grid) * 2 > frame {
                findings.refuse(format!(
                    "accepts clips whose frames are evenly spaced at the declared frame rate; one starts {} flicks from its place, more than half a frame",
                    picture.off_grid
                ));
            }
        }
        Format::Audio(format) => {
            let ([stream], []) = (found.audio.as_slice(), found.video.as_slice()) else {
                findings.fail(
                    "MED-010",
                    "An audio medium has exactly one audio stream and no video.".into(),
                );
                return;
            };
            let codec_allowed = match found.container {
                Container::Wav => matches!(stream.codec.as_str(), "pcm_s16le" | "pcm_s24le"),
                Container::Flac => stream.codec == "flac",
                Container::Mp3 => stream.codec == "mp3",
                Container::IsoMedia => stream.codec == "aac",
                Container::Other => false,
            };
            if !codec_allowed {
                findings.fail(
                    "MED-006",
                    format!(
                        "Audio codec {} is not allowed in this container.",
                        stream.codec
                    ),
                );
            }
            if !sound(stream, format.sample_rate, format.channels, findings) || !codec_allowed {
                return;
            }
            if found.over_length {
                findings.fail("MED-004", LONGER.into());
                return;
            }
            // PCM and FLAC count their samples exactly. AAC and MP3 pad their first
            // and last frames; the reference allows a millisecond for AAC and leaves
            // MP3 unverified, where one MP3 frame of 1152 samples is allowed here.
            let rate = i128::from(stream.sample_rate.max(1));
            let tolerance = match found.container {
                Container::Wav | Container::Flac | Container::Other => 0,
                Container::IsoMedia => i128::from(FLICKS_PER_SECOND / 1000),
                Container::Mp3 => 1152 * i128::from(FLICKS_PER_SECOND) / rate,
            };
            let end = audio_end(stream);
            if (end - declared).abs() > tolerance {
                findings.fail(
                    "MED-004",
                    format!("Measured duration {end} flicks differs from the declared {declared}."),
                );
            }
            if end > i128::from(DAY) {
                findings.fail("MED-009", "Longer than 24 hours.".into());
            }
        }
    }
}

const LONGER: &str = "The file holds more frames or samples than its declared duration allows.";

/// The most a medium may hold and still be as long as it declares: its declared
/// duration at the declared rate, the tolerance of MED-004, and one more. The
/// confined process stops decoding a medium at the first stream that passes its
/// bound, so that a file cannot make it decode and write without end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// Frames of the video stream; zero for a sound medium.
    pub frames: u64,
    /// Sample frames of each declared sound stream, in the manifest's order.
    pub samples: Vec<u64>,
}

pub fn bounds(medium: &Medium) -> Bounds {
    let declared = u128::try_from(medium.duration.ticks()).unwrap_or(0);
    let second = u128::from(FLICKS_PER_SECOND);
    // The bounds travel as JSON numbers, which are exact up to 2^53.
    let most = |count: u128| u64::try_from(count).unwrap_or(u64::MAX).min((1 << 53) - 1);
    let count =
        |flicks: u128, rate: u32, more: u128| most(flicks * u128::from(rate) / second + more);
    match &medium.format {
        Format::Video {
            frame_rate,
            audio_streams,
            ..
        } => {
            // One frame is the tolerance, for the picture and for the sound.
            let frame = frame_flicks(*frame_rate).unsigned_abs().max(1);
            Bounds {
                frames: most(declared / frame + 2),
                samples: audio_streams
                    .iter()
                    .map(|stream| count(declared + frame, stream.sample_rate, 2))
                    .collect(),
            }
        }
        // The kind of file is not known before it is read: the widest tolerance
        // of a sound medium is one MP3 frame of 1152 samples, or a millisecond
        // where that is more.
        Format::Audio(format) => {
            let tolerance = u128::from(format.sample_rate / 1000 + 1).max(1152);
            Bounds {
                frames: 0,
                samples: vec![count(declared, format.sample_rate, tolerance + 2)],
            }
        }
    }
}

/// MED-005 and the channel limit of MED-009. Whether the stream is within that
/// limit, which is what the confined process decodes.
fn sound(stream: &AudioStream, rate: u32, channels: u8, findings: &mut Findings) -> bool {
    if stream.sample_rate != rate || stream.channels != u16::from(channels) {
        findings.fail(
            "MED-005",
            format!(
                "{} Hz with {} channels differs from the declared {rate} Hz with {channels}.",
                stream.sample_rate, stream.channels
            ),
        );
    }
    if stream.channels > MAX_CHANNELS {
        findings.fail("MED-009", "More than two channels.".into());
    }
    (1..=MAX_CHANNELS).contains(&stream.channels)
}

/// MED-008: version 1 is BT.709 SDR. BT.2020 primaries or matrix and the PQ and
/// HLG transfers are refused; an unspecified description is assumed BT.709.
fn colour(picture: &VideoStream, findings: &mut Findings) {
    if picture.primaries == 9
        || matches!(picture.transfer, 16 | 18)
        || matches!(picture.matrix, 9 | 10)
    {
        findings.fail(
            "MED-008",
            "BT.2020 or HDR colour is not allowed in version 1.".into(),
        );
    } else if picture.primaries == 2 && picture.transfer == 2 && picture.matrix == 2 {
        findings.note("MED-008", "No colour description; BT.709 is assumed.");
    }
}

/// One frame of a rate in flicks, rounded down as the reference does.
fn frame_flicks(rate: FrameRate) -> i128 {
    i128::from(FLICKS_PER_SECOND) * i128::from(rate.den) / i128::from(rate.num.max(1))
}

/// The end of the last sample on the normalized clock, to the nearest flick, ties
/// to even (spec 7.2).
fn audio_end(stream: &AudioStream) -> i128 {
    let rate = i128::from(stream.sample_rate.max(1));
    let exact = i128::from(stream.samples) * i128::from(FLICKS_PER_SECOND);
    let (whole, rest) = (exact / rate, exact % rate);
    let up = rest * 2 > rate || rest * 2 == rate && whole % 2 == 1;
    i128::from(stream.start) + whole + i128::from(up)
}
