//! Faults are owned by one generated decoder and cross its actual receive/read paths.
use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy)]
pub(super) enum Fault {
    Missing,
    Timestamp(i64),
    Conflicting,
    Dimensions,
    Alpha,
    FrameFlag,
    DecodeErrors,
    PacketFlag,
    Demux,
    Send,
}

impl VideoDecoder {
    pub(super) fn test_frame_fault(&mut self, frame: &mut frame::Video) {
        let Some(fault) = self.test_fault else {
            return;
        };
        match fault {
            Fault::Missing => {
                frame.set_pts(None);
                // SAFETY: this test exclusively owns the live received AVFrame.
                unsafe {
                    (*frame.as_mut_ptr()).best_effort_timestamp = ffmpeg::ffi::AV_NOPTS_VALUE;
                }
            }
            Fault::Timestamp(value) => {
                frame.set_pts(Some(value));
                unsafe {
                    (*frame.as_mut_ptr()).best_effort_timestamp = value;
                }
            }
            Fault::Conflicting => {
                let pts = frame.pts().unwrap();
                frame.set_pts(Some(pts + 1));
            }
            Fault::Dimensions => frame.set_width(frame.width() + 1),
            Fault::Alpha => frame.set_format(Pixel::RGBA),
            Fault::FrameFlag => unsafe {
                (*frame.as_mut_ptr()).flags |= ffmpeg::ffi::AV_FRAME_FLAG_CORRUPT;
            },
            Fault::DecodeErrors => unsafe {
                (*frame.as_mut_ptr()).decode_error_flags = 1 << 30;
            },
            Fault::PacketFlag | Fault::Demux | Fault::Send => return,
        }
        self.test_fault = None;
    }

    pub(super) fn test_read_fault(
        &mut self,
        result: std::result::Result<(), ffmpeg::Error>,
    ) -> std::result::Result<(), ffmpeg::Error> {
        if matches!(self.test_fault, Some(Fault::Demux)) {
            self.test_fault = None;
            Err(ffmpeg::Error::InvalidData)
        } else {
            result
        }
    }

    pub(super) fn test_packet_fault(&mut self, packet: &mut ffmpeg::Packet) {
        if matches!(self.test_fault, Some(Fault::PacketFlag)) {
            packet.set_flags(packet.flags() | ffmpeg::codec::packet::Flags::CORRUPT);
            self.test_fault = None;
        }
    }

    pub(super) fn test_send_fault(
        &mut self,
        result: std::result::Result<(), ffmpeg::Error>,
    ) -> std::result::Result<(), ffmpeg::Error> {
        if matches!(self.test_fault, Some(Fault::Send)) {
            self.test_fault = None;
            Err(ffmpeg::Error::InvalidData)
        } else {
            result
        }
    }
}

struct Fixture {
    directory: PathBuf,
    video: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let parent = std::env::temp_dir();
        let directory = (0..100)
            .find_map(|_| {
                let path = parent.join(format!(
                    "ct-observed-proxy-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                match std::fs::create_dir(&path) {
                    Ok(()) => Some(path),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => None,
                    Err(error) => panic!("owned fixture reservation: {error}"),
                }
            })
            .expect("unique fixture directory");
        let video = directory.join("source.mkv");
        let mut writer = crate::MediaWriter::create(
            &video,
            Some(&crate::VideoSettings {
                encoder: "ffv1".into(),
                width: 16,
                height: 16,
                frame_rate: ct_model::FrameRate::new(100, 1),
                rate: crate::RateControl::Quality(0),
                keyframe_interval: Some(1),
                preset: None,
            }),
            None,
            &[],
        )
        .unwrap();
        for value in [30, 80, 140] {
            writer
                .write_video(&[value, value, value, 255].repeat(16 * 16), 16, 16)
                .unwrap();
        }
        writer.finish().unwrap();
        Self { directory, video }
    }
    fn decoder(&self) -> VideoDecoder {
        VideoDecoder::open_observed(&self.video, Some(0), true).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.directory).expect("release generated decoder fixture");
    }
}

fn rejects(decoder: &mut VideoDecoder, fault: Fault, expected: VideoObservationError) {
    decoder.test_fault = Some(fault);
    // Raw receive avoids any malformed-frame conversion even in the omission
    // baseline: dimensions/format faults must be rejected before conversion.
    match decoder
        .next_raw()
        .err()
        .expect("observed fault must reject this received data")
    {
        MediaError::VideoObservation(actual) => assert_eq!(actual, expected),
        other => panic!("wrong observation error: {other:?}"),
    }
}

#[test]
fn observed_frames_require_reported_consistent_monotone_timestamps() {
    let fixture = Fixture::new();
    for (fault, expected) in [
        (Fault::Missing, VideoObservationError::MissingTimestamp),
        (
            Fault::Conflicting,
            VideoObservationError::ConflictingTimestamp,
        ),
    ] {
        rejects(&mut fixture.decoder(), fault, expected);
    }
    for value in [0, -1] {
        let mut decoder = fixture.decoder();
        assert_eq!(decoder.next_raw().unwrap().unwrap().pts, Time::ZERO);
        rejects(
            &mut decoder,
            Fault::Timestamp(value),
            VideoObservationError::TimestampOrder,
        );
    }
}

#[test]
fn observed_raw_frames_reject_size_alpha_and_all_decode_error_bits() {
    let fixture = Fixture::new();
    for (fault, expected) in [
        (Fault::Dimensions, VideoObservationError::Dimensions),
        (Fault::Alpha, VideoObservationError::Alpha),
        (Fault::FrameFlag, VideoObservationError::Frame),
        (Fault::DecodeErrors, VideoObservationError::Frame),
    ] {
        rejects(&mut fixture.decoder(), fault, expected);
    }
}

#[test]
fn observed_packet_loop_rejects_demux_send_and_selected_corrupt_packet() {
    let fixture = Fixture::new();
    for (fault, expected) in [
        (Fault::Demux, VideoObservationError::Demux),
        (Fault::Send, VideoObservationError::Packet),
        (Fault::PacketFlag, VideoObservationError::Packet),
    ] {
        rejects(&mut fixture.decoder(), fault, expected);
    }
}

#[test]
fn original_tolerant_decode_and_observed_seek_keep_their_distinct_contracts() {
    let fixture = Fixture::new();
    let mut tolerant = VideoDecoder::open(&fixture.video, Some(0)).unwrap();
    tolerant.test_fault = Some(Fault::Missing);
    assert_eq!(tolerant.next_frame().unwrap().unwrap().pts, Time::ZERO);
    let mut observed = fixture.decoder();
    assert_eq!(observed.next_frame().unwrap().unwrap().pts, Time::ZERO);
    assert_eq!(
        observed.next_frame().unwrap().unwrap().pts,
        Time::from_millis(10)
    );
    observed.seek(Time::ZERO).unwrap();
    assert_eq!(observed.next_frame().unwrap().unwrap().pts, Time::ZERO);
    let mut cancelled = fixture.decoder();
    assert!(matches!(
        cancelled.next_observed_frame(&|| true),
        Err(MediaError::Cancelled)
    ));
    assert_eq!(
        cancelled
            .next_observed_frame(&|| false)
            .unwrap()
            .unwrap()
            .pts,
        Time::ZERO
    );
}
