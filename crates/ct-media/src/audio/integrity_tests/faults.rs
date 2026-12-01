//! Instance-local injections at the actual decoder loop's native boundaries.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::audio) enum Fault {
    Read(ffmpeg::Error),
    ForeignCorruptPacket,
    CorruptPacket,
    SendInvalidData,
    Frame {
        corrupt: bool,
        errors: i32,
        empty: bool,
    },
    InvalidRate,
    Timing {
        pts: Option<i64>,
        best_effort: Option<i64>,
        rate: Option<u32>,
    },
    OutputTiming {
        start_ticks: i64,
        end_ticks: i64,
    },
}

impl AudioDecoder {
    pub(in crate::audio) fn test_read(
        &mut self,
    ) -> Option<std::result::Result<ffmpeg::Packet, ffmpeg::Error>> {
        match self.test_fault {
            Some(Fault::Read(error)) => {
                self.test_fault = None;
                Some(Err(error))
            }
            Some(Fault::ForeignCorruptPacket) => {
                self.test_fault = None;
                let mut packet = ffmpeg::Packet::copy(&[1]);
                packet.set_stream(self.stream_index + 1);
                packet.set_flags(ffmpeg::packet::Flags::CORRUPT);
                Some(Ok(packet))
            }
            _ => None,
        }
    }

    pub(in crate::audio) fn test_packet(&mut self, packet: &mut ffmpeg::Packet) {
        if self.test_fault == Some(Fault::CorruptPacket) {
            self.test_fault = None;
            packet.set_flags(packet.flags() | ffmpeg::packet::Flags::CORRUPT);
        }
    }

    pub(in crate::audio) fn test_send(&mut self) -> Option<std::result::Result<(), ffmpeg::Error>> {
        if self.test_fault == Some(Fault::SendInvalidData) {
            self.test_fault = None;
            Some(Err(ffmpeg::Error::InvalidData))
        } else {
            None
        }
    }

    pub(in crate::audio) fn test_frame(&mut self, frame: &mut frame::Audio) {
        match self.test_fault {
            Some(Fault::Frame {
                corrupt,
                errors,
                empty,
            }) => {
                self.test_fault = None;
                // SAFETY: exclusively borrowed, allocated test frame; only scalar
                // evidence fields change, never pointers or allocation ownership.
                unsafe {
                    if corrupt {
                        (*frame.as_mut_ptr()).flags |= ffmpeg::ffi::AV_FRAME_FLAG_CORRUPT;
                    }
                    (*frame.as_mut_ptr()).decode_error_flags = errors;
                    if empty {
                        (*frame.as_mut_ptr()).nb_samples = 0;
                    }
                }
            }
            Some(Fault::Timing {
                pts,
                best_effort,
                rate,
            }) => {
                self.test_fault = None;
                frame.set_pts(pts);
                // SAFETY: only this exclusively borrowed test frame's scalar
                // timestamp evidence changes, without pointer/ownership changes.
                unsafe {
                    (*frame.as_mut_ptr()).best_effort_timestamp =
                        best_effort.unwrap_or(ffmpeg::ffi::AV_NOPTS_VALUE);
                }
                if let Some(rate) = rate {
                    frame.set_rate(rate);
                }
            }
            Some(Fault::InvalidRate) => {
                self.test_fault = None;
                frame.set_rate(0);
            }
            _ => {}
        }
    }
}

impl AudioDecoder {
    pub(in crate::audio) fn test_output(&mut self, mut output: Produced) -> Produced {
        if let Some(Fault::OutputTiming {
            start_ticks,
            end_ticks,
        }) = self.test_fault
        {
            self.test_fault = None;
            output.pts += Time::from_ticks(start_ticks);
            output.end += Time::from_ticks(end_ticks);
        }
        output
    }
}
