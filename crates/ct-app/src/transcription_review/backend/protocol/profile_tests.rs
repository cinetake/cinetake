use super::*;
use std::cell::Cell;

const NONCE: [u8; 16] = [0x93; 16];

fn framed(kind: u32, body: &[u8]) -> Vec<u8> {
    let mut bytes = kind.to_le_bytes().to_vec();
    bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
    bytes.extend_from_slice(body);
    bytes
}

fn reply(build: ModelProfile, model: ModelProfile) -> Vec<u8> {
    let mut ready = b"CTP4RDY1".to_vec();
    ready.extend_from_slice(&NONCE);
    for value in [build.build_id(), model.model_sha(), VAD_SHA] {
        ready.extend_from_slice(&hash32(value).unwrap());
    }
    for value in [16_000_u32, 4, 1] {
        ready.extend_from_slice(&value.to_le_bytes());
    }
    ready.extend_from_slice(b"en");
    let mut result = b"CTP4RES1".to_vec();
    result.extend_from_slice(&NONCE);
    result.extend_from_slice(&0_u32.to_le_bytes());
    let mut bytes = framed(1, &ready);
    bytes.extend(framed(2, &result));
    bytes
}

#[test]
fn selected_profile_requires_both_its_helper_build_and_model_before_ready() {
    let small = ModelProfile::SmallQ8;
    let large = ModelProfile::LargeV3TurboQ8;
    for selected in [small, large] {
        for build in [small, large] {
            for model in [small, large] {
                let called = Cell::new(false);
                let got = read_output_for_profile(
                    Cursor::new(reply(build, model)),
                    NONCE,
                    Language::English,
                    selected,
                    || called.set(true),
                );
                let accepted = selected == build && selected == model;
                assert_eq!(got.is_ok(), accepted);
                assert_eq!(called.get(), accepted, "refusal must precede Ready");
            }
        }
    }
    assert!(
        read_output(
            Cursor::new(reply(large, large)),
            NONCE,
            Language::English,
            || {}
        )
        .is_err()
    );
}

#[derive(Default)]
struct CountedWrite {
    bytes: usize,
    header: Vec<u8>,
}
impl Write for CountedWrite {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let retain = (36 - self.header.len()).min(bytes.len());
        self.header.extend_from_slice(&bytes[..retain]);
        self.bytes += bytes.len();
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn request_limits_are_profile_specific_and_refuse_before_writing_any_header() {
    let small = ModelProfile::SmallQ8;
    let large = ModelProfile::LargeV3TurboQ8;
    let samples = vec![0_i16; 9_600_001];
    let mut refused = CountedWrite::default();
    assert!(write_input(&mut refused, NONCE, &samples[..960_001]).is_err());
    assert_eq!(refused.bytes, 0);
    assert!(write_input_for_profile(&mut refused, NONCE, &samples, large).is_err());
    assert_eq!(refused.bytes, 0);
    for (profile, length) in [(small, 960_000), (large, 960_001), (large, 9_600_000)] {
        let mut output = CountedWrite::default();
        write_input_for_profile(&mut output, NONCE, &samples[..length], profile).unwrap();
        assert_eq!(output.bytes, 36 + length * 2);
        assert_eq!(&output.header[..4], &3_u32.to_le_bytes());
        assert_eq!(&output.header[8..16], b"CTP4REQ1");
        assert_eq!(&output.header[16..32], &NONCE);
        assert_eq!(&output.header[32..36], &(length as u32).to_le_bytes());
    }
}
