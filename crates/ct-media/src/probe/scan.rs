//! Packet scans (demuxing only, no decoding) for what a container header can omit:
//! the EXIF orientation of a JPEG picture and the presentation end of files without
//! a duration (live/MediaRecorder WebM, raw MJPEG).

use std::sync::atomic::{AtomicBool, Ordering};

use ct_model::Time;
use ffmpeg_next as ffmpeg;
use ffmpeg_next::format::context::Input;
use ffmpeg_next::format::stream::Disposition;
use ffmpeg_next::media::Type;

use crate::error::{MediaError, Result};

/// How much of a file a duration scan may read. Media workers are few, so a huge
/// file without a duration (e.g. a crashed multi-gigabyte Matroska recording) must
/// not occupy one for minutes. Past either limit the duration stays unknown, as
/// without a scan: a partial end would cut the clip short.
pub(super) struct Limits {
    /// Packet bytes: 1 GiB is about 55 minutes of 1080p WebM at 2.5 Mbit/s.
    pub bytes: u64,
    pub packets: u64,
}

pub(super) const LIMITS: Limits = Limits {
    bytes: 1 << 30,
    packets: 4 << 20,
};

#[derive(Default)]
pub(super) struct Scan {
    /// Latest packet end relative to the file's presentation origin; zero when unknown.
    pub end: Time,
    /// Packets of the primary video stream.
    pub pictures: u64,
    pub rotation: Option<i32>,
    packets: u64,
    /// Packet bytes read.
    read: u64,
}

/// The EXIF orientation of the primary stream's first packet (`orientation`) and/or
/// the presentation end of all audio/video streams (`duration`). A set `cancel`
/// ends the scan with [`MediaError::Cancelled`].
pub(super) fn scan(
    input: &mut Input,
    primary: Option<usize>,
    orientation: bool,
    duration: bool,
    limits: &Limits,
    cancel: &AtomicBool,
) -> Result<Scan> {
    let clocks = Clocks::new(input);
    let mut scan = Scan::default();
    let mut ended = false;
    while duration || scan.pictures == 0 {
        if scan.packets >= limits.packets || scan.read >= limits.bytes {
            break;
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(MediaError::Cancelled);
        }
        let mut packet = ffmpeg::Packet::empty();
        // Any demuxer error ends the scan; PacketIter would retry failed reads.
        if packet.read(input).is_err() {
            ended = true;
            break;
        }
        scan.packets += 1;
        scan.read += packet.size() as u64;
        if Some(packet.stream()) == primary {
            if scan.pictures == 0 && orientation {
                scan.rotation = packet.data().and_then(super::exif::jpeg_rotation);
            }
            scan.pictures += 1;
        }
        if let Some(end) = clocks.end(&packet) {
            scan.end = scan.end.max(end);
        }
    }
    if duration && !ended {
        scan.end = Time::ZERO;
    }
    Ok(scan)
}

/// Audio/video stream time bases and the file's presentation origin.
struct Clocks {
    origin: Time,
    bases: Vec<Option<ffmpeg::Rational>>,
}

impl Clocks {
    fn new(input: &Input) -> Self {
        Self {
            origin: crate::timebase::presentation_origin(input).unwrap_or(Time::ZERO),
            bases: input
                .streams()
                .map(|stream| {
                    let base = stream.time_base();
                    (matches!(stream.parameters().medium(), Type::Audio | Type::Video)
                        && !stream.disposition().contains(Disposition::ATTACHED_PIC)
                        && base.numerator() > 0
                        && base.denominator() > 0)
                        .then_some(base)
                })
                .collect(),
        }
    }

    /// A packet's presentation end relative to the presentation origin.
    fn end(&self, packet: &ffmpeg::Packet) -> Option<Time> {
        let base = (*self.bases.get(packet.stream())?)?;
        let start = packet
            .pts()
            .or_else(|| packet.dts())
            .filter(|ts| crate::timebase::is_valid_ts(*ts))?;
        let end = start.saturating_add(packet.duration().max(0));
        let end = Time::checked_from_rational(
            end,
            i64::from(base.numerator()),
            i64::from(base.denominator()),
        )?;
        end.ticks().checked_sub(self.origin.ticks()).map(Time)
    }
}

#[cfg(test)]
mod tests;
