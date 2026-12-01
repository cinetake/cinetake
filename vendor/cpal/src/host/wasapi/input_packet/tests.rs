use super::*;
use crate::{InputStreamTimestamp, StreamInstant};
use windows::Win32::Media::Audio;

fn info() -> InputCallbackInfo {
    InputCallbackInfo {
        timestamp: InputStreamTimestamp {
            capture: StreamInstant::from_nanos(9_999),
            callback: StreamInstant::from_nanos(12_345),
        },
    }
}

#[test]
fn silent_packet_ignores_nonzero_native_payload() {
    let mut packets = InputPackets::new(SampleFormat::F32, 4, 8).unwrap();
    let mut sentinel = [0.5_f32, -0.25, 0.75, -0.125, 0.5, -0.25];
    let mut calls = 0;
    unsafe {
        packets
            .dispatch(
                sentinel.as_mut_ptr().cast(),
                3,
                Audio::AUDCLNT_BUFFERFLAGS_SILENT.0 as u32,
                &info(),
                &mut |data, received| {
                    assert_eq!(*received, info());
                    assert_eq!(data.as_slice::<f32>().unwrap(), &[0.0; 6]);
                    calls += 1;
                },
            )
            .unwrap();
    }
    assert_eq!(calls, 1);
    assert_eq!(sentinel, [0.5, -0.25, 0.75, -0.125, 0.5, -0.25]);
}

#[test]
fn ordinary_packet_preserves_values_order_and_metadata() {
    let mut packets = InputPackets::new(SampleFormat::F32, 4, 8).unwrap();
    let mut samples = [0.5_f32, -0.25, 0.75, -0.125];
    let expected = samples;
    let mut calls = 0;
    unsafe {
        packets
            .dispatch(
                samples.as_mut_ptr().cast(),
                2,
                0,
                &info(),
                &mut |data, received| {
                    assert_eq!(*received, info());
                    assert_eq!(data.as_slice::<f32>().unwrap(), expected);
                    calls += 1;
                },
            )
            .unwrap();
    }
    assert_eq!(calls, 1);
}

fn check_silence<T: crate::SizedSample + std::fmt::Debug + PartialEq>() {
    for channels in [1, 2, 6] {
        let frame_bytes = channels * T::FORMAT.sample_size();
        let mut packets = InputPackets::new(T::FORMAT, 5, frame_bytes as u16).unwrap();
        let mut native = vec![SilenceWord([0x55; 8]); (5 * frame_bytes).div_ceil(8)];
        let mut calls = 0;
        unsafe {
            packets
                .dispatch(
                    native.as_mut_ptr().cast(),
                    3,
                    Audio::AUDCLNT_BUFFERFLAGS_SILENT.0 as u32
                        | Audio::AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32,
                    &info(),
                    &mut |data, received| {
                        assert_eq!(*received, info());
                        assert_eq!(data.sample_format(), T::FORMAT);
                        assert_eq!(data.len(), 3 * channels);
                        assert_eq!(data.bytes().as_ptr() as usize % 8, 0);
                        assert!(data
                            .as_slice::<T>()
                            .unwrap()
                            .iter()
                            .all(|sample| *sample == T::EQUILIBRIUM));
                        calls += 1;
                    },
                )
                .unwrap();
        }
        assert_eq!(calls, 1);
        assert!(native.iter().all(|word| word.0 == [0x55; 8]));
    }
}

#[test]
fn all_native_formats_deliver_equilibrium_at_the_original_channel_count() {
    check_silence::<u8>();
    check_silence::<i16>();
    check_silence::<crate::I24>();
    check_silence::<i32>();
    check_silence::<i64>();
    check_silence::<f32>();
    check_silence::<f64>();
}

fn check_ordinary<T: crate::SizedSample + Copy + PartialEq + std::fmt::Debug>(mut input: [T; 4]) {
    let expected = input;
    let mut packets = InputPackets::new(T::FORMAT, 2, (2 * size_of::<T>()) as u16).unwrap();
    let mut calls = 0;
    unsafe {
        packets
            .dispatch(
                input.as_mut_ptr().cast(),
                2,
                0,
                &info(),
                &mut |data, received| {
                    assert_eq!(*received, info());
                    assert_eq!(data.as_slice::<T>().unwrap(), expected);
                    calls += 1;
                },
            )
            .unwrap();
    }
    assert_eq!(calls, 1);
    assert_eq!(input, expected);
}

#[test]
fn ordinary_integer_and_float_formats_keep_the_exact_native_samples() {
    check_ordinary::<u8>([0, 255, 128, 64]);
    check_ordinary::<i16>([i16::MIN, i16::MAX, -1, 1]);
    check_ordinary::<i32>([i32::MIN, i32::MAX, -1, 1]);
    check_ordinary::<i64>([i64::MIN, i64::MAX, -1, 1]);
    check_ordinary::<f32>([-0.25, 0.5, -0.75, 0.125]);
    check_ordinary::<f64>([-0.25, 0.5, -0.75, 0.125]);
}

#[test]
fn i24_shift_silence_and_packet_lengths_do_not_pollute_the_next_packet() {
    let mut packets = InputPackets::new(SampleFormat::I24, 4, 8).unwrap();
    let scratch = packets.i24.as_ptr();
    let silence = packets.silence.as_ptr();
    let mut native = [0x7fffff00_i32, i32::MIN, -256, 256, 0, 512, -512, 768];
    let expected = [8_388_607, -8_388_608, -1, 1, 0, 2, -2, 3];
    for (frames, silent) in [(4, false), (1, true), (2, false), (4, true), (3, false)] {
        let flags = if silent {
            Audio::AUDCLNT_BUFFERFLAGS_SILENT.0 as u32
        } else {
            0
        };
        let mut calls = 0;
        unsafe {
            packets
                .dispatch(
                    native.as_mut_ptr().cast(),
                    frames,
                    flags,
                    &info(),
                    &mut |data, _| {
                        let actual: Vec<_> = data
                            .as_slice::<crate::I24>()
                            .unwrap()
                            .iter()
                            .map(|value| value.inner())
                            .collect();
                        let wanted = if silent {
                            vec![0; frames as usize * 2]
                        } else {
                            expected[..frames as usize * 2].to_vec()
                        };
                        assert_eq!(actual, wanted);
                        calls += 1;
                    },
                )
                .unwrap();
        }
        assert_eq!(calls, 1);
        assert_eq!(packets.i24.as_ptr(), scratch);
        assert_eq!(packets.silence.as_ptr(), silence);
        assert_eq!(packets.i24.len(), 8);
        assert_eq!(packets.silence.len(), 4);
        assert_eq!(native, [0x7fffff00, i32::MIN, -256, 256, 0, 512, -512, 768]);
    }
}

#[test]
fn silent_payload_may_be_null_and_unsigned_silence_is_the_midpoint() {
    let mut packets = InputPackets::new(SampleFormat::U8, 5, 1).unwrap();
    for frames in [1, 5, 3] {
        unsafe {
            packets
                .dispatch(
                    std::ptr::null_mut(),
                    frames,
                    Audio::AUDCLNT_BUFFERFLAGS_SILENT.0 as u32,
                    &info(),
                    &mut |data, _| {
                        assert_eq!(data.as_slice::<u8>().unwrap(), vec![128; frames as usize]);
                    },
                )
                .unwrap();
        }
    }
}

#[test]
fn malformed_packets_fail_before_callback_or_native_payload_access() {
    assert!(InputPackets::new(SampleFormat::F32, 1, 3).is_err());
    assert!(InputPackets::new(SampleFormat::F32, 0, 8).is_err());
    assert!(InputPackets::new(SampleFormat::F32, 1, 0).is_err());
    assert!(InputPackets::new(SampleFormat::U16, 1, 2).is_err());
    let mut packets = InputPackets::new(SampleFormat::F32, 4, 8).unwrap();
    let mut native = [0.0_f32; 8];
    let aligned = native.as_mut_ptr().cast::<u8>();
    let mut callback = |_: &Data, _: &InputCallbackInfo| panic!("invalid packet reached callback");
    unsafe {
        assert!(packets
            .dispatch(aligned, 5, 0, &info(), &mut callback)
            .is_err());
        assert!(packets
            .dispatch(
                std::ptr::null_mut(),
                u32::MAX,
                Audio::AUDCLNT_BUFFERFLAGS_SILENT.0 as u32,
                &info(),
                &mut callback
            )
            .is_err());
        assert!(packets
            .dispatch(aligned.add(1), 1, 0, &info(), &mut callback)
            .is_err());
        assert!(packets
            .dispatch(std::ptr::null_mut(), 1, 0, &info(), &mut callback)
            .is_err());
        packets
            .dispatch(std::ptr::null_mut(), 0, 0, &info(), &mut callback)
            .unwrap();
    }
}

#[test]
fn empty_getbuffer_result_does_not_inspect_outputs_or_release_a_packet() {
    with_packet(
        0,
        || panic!("unspecified packet outputs inspected"),
        |_| panic!("empty packet released"),
    )
    .unwrap();
}

#[test]
fn rounded_silence_capacity_cannot_cross_the_allocation_limit() {
    assert_eq!(silence_words(1).unwrap(), 1);
    assert_eq!(silence_words(8).unwrap(), 1);
    assert_eq!(silence_words(9).unwrap(), 2);
    let limit = isize::MAX as usize;
    assert_eq!(silence_words(limit - 7).unwrap() * 8, limit - 7);
    assert!(silence_words(limit).is_err());
    assert!(silence_words(usize::MAX).is_err());
}

#[test]
fn every_acquired_packet_releases_once_after_processing_even_on_error() {
    use std::cell::RefCell;
    for process_fails in [false, true] {
        for release_fails in [false, true] {
            let calls = RefCell::new(Vec::new());
            let result = with_packet(
                127,
                || {
                    calls.borrow_mut().push("process");
                    if process_fails {
                        Err(Error::with_message(
                            ErrorKind::BackendError,
                            "process failed",
                        ))
                    } else {
                        Ok(())
                    }
                },
                |frames| {
                    assert_eq!(frames, 127);
                    calls.borrow_mut().push("release");
                    if release_fails {
                        Err(Error::with_message(
                            ErrorKind::BackendError,
                            "release failed",
                        ))
                    } else {
                        Ok(())
                    }
                },
            );
            assert_eq!(*calls.borrow(), ["process", "release"]);
            if process_fails {
                assert!(result.unwrap_err().to_string().contains("process failed"));
            } else if release_fails {
                assert!(result.unwrap_err().to_string().contains("release failed"));
            } else {
                result.unwrap();
            }
        }
    }
}
