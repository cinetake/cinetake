#[cfg(test)]
use super::super::release_identity;
use super::{
    Error, ErrorKind, Language, MAX_ONE_TEXT, MAX_SEGMENTS, MAX_TEXT, ModelProfile, VAD_SHA,
};
#[cfg(test)]
use super::{MAX_FRAMES, MODEL_SHA};
use ct_engine::transcription::RawSegment;
use std::io::{Cursor, Read, Write};

#[cfg(test)]
mod tests;
mod word_result;

const MAX_RESULT: usize = 28 + MAX_SEGMENTS * 20 + MAX_TEXT;

pub(super) fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 15) as usize] as char);
    }
    output
}
pub(super) fn hash32(text: &str) -> Result<[u8; 32], Error> {
    let mut value = [0; 32];
    if text.len() != 64 {
        return Err(Error::protocol("invalid release hash"));
    }
    let digit = |x| match x {
        b'0'..=b'9' => Ok(x - b'0'),
        b'a'..=b'f' => Ok(x - b'a' + 10),
        _ => Err(Error::protocol("invalid release hash")),
    };
    for (i, pair) in text.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        value[i] = digit(pair[0])? * 16 + digit(pair[1])?;
    }
    Ok(value)
}
fn read_array<const N: usize>(input: &mut impl Read) -> Result<[u8; N], Error> {
    let mut output = [0; N];
    input.read_exact(&mut output)?;
    Ok(output)
}
fn read_u32(input: &mut impl Read) -> Result<u32, Error> {
    Ok(u32::from_le_bytes(read_array(input)?))
}
fn frame(input: &mut impl Read) -> Result<(u32, Vec<u8>), Error> {
    bounded_frame(input, MAX_RESULT)
}
fn bounded_frame(input: &mut impl Read, result_limit: usize) -> Result<(u32, Vec<u8>), Error> {
    let kind = read_u32(input)?;
    let length = read_u32(input)? as usize;
    let limit = match kind {
        1 => 134,
        2 => result_limit,
        4 => 512,
        _ => return Err(Error::protocol("unknown output frame kind")),
    };
    if length > limit {
        return Err(Error::protocol("output frame length exceeds admission"));
    }
    let mut body = vec![0; length];
    input.read_exact(&mut body)?;
    if kind == 4 {
        let detail =
            String::from_utf8(body).map_err(|_| Error::protocol("invalid error encoding"))?;
        return Err(Error::new(
            ErrorKind::Native,
            format!("speech worker refused: {detail}"),
        ));
    }
    Ok((kind, body))
}
pub(super) fn read_output(
    input: impl Read,
    nonce: [u8; 16],
    language: Language,
    ready: impl FnOnce(),
) -> Result<Vec<RawSegment>, Error> {
    read_output_for_profile(input, nonce, language, ModelProfile::SmallQ8, ready)
}
pub(super) fn read_output_for_profile(
    mut input: impl Read,
    nonce: [u8; 16],
    language: Language,
    profile: ModelProfile,
    ready: impl FnOnce(),
) -> Result<Vec<RawSegment>, Error> {
    if profile == ModelProfile::TurboWordPoints {
        return Err(Error::protocol("word profile requires word result parser"));
    }
    let (kind, body) = frame(&mut input)?;
    let mut expected = b"CTP4RDY1".to_vec();
    expected.extend_from_slice(&nonce);
    expected.extend_from_slice(&hash32(profile.build_id())?);
    expected.extend_from_slice(&hash32(profile.model_sha())?);
    expected.extend_from_slice(&hash32(VAD_SHA)?);
    for number in [16000_u32, 4, 1] {
        expected.extend_from_slice(&number.to_le_bytes());
    }
    expected.extend_from_slice(language.code().as_bytes());
    if kind != 1 || body != expected {
        return Err(Error::protocol("readiness identity/options mismatch"));
    }
    ready();
    let (kind, body) = frame(&mut input)?;
    if kind != 2 {
        return Err(Error::protocol("result frame required"));
    }
    let segments = parse_result(&body, nonce)?;
    let mut trailing = [0; 1];
    if input.read(&mut trailing)? != 0 {
        return Err(Error::protocol("trailing output bytes"));
    }
    Ok(segments)
}
fn parse_result(body: &[u8], nonce: [u8; 16]) -> Result<Vec<RawSegment>, Error> {
    let mut input = Cursor::new(body);
    if &read_array::<8>(&mut input)? != b"CTP4RES1" || read_array::<16>(&mut input)? != nonce {
        return Err(Error::protocol("result identity mismatch"));
    }
    let count = read_u32(&mut input)? as usize;
    if count > MAX_SEGMENTS {
        return Err(Error::protocol("segment count exceeds admission"));
    }
    let mut segments = Vec::with_capacity(count);
    let mut total = 0;
    for _ in 0..count {
        let start_sample = i64::from_le_bytes(read_array(&mut input)?);
        let end_sample = i64::from_le_bytes(read_array(&mut input)?);
        let length = read_u32(&mut input)? as usize;
        if length > MAX_ONE_TEXT || length > MAX_TEXT - total {
            return Err(Error::protocol("segment text exceeds admission"));
        }
        total += length;
        let mut bytes = vec![0; length];
        input.read_exact(&mut bytes)?;
        let text =
            String::from_utf8(bytes).map_err(|_| Error::protocol("segment text is not UTF-8"))?;
        segments.push(RawSegment {
            start_sample,
            end_sample,
            text,
        });
    }
    if input.position() != body.len() as u64 {
        return Err(Error::protocol("trailing result fields"));
    }
    Ok(segments)
}
pub(super) fn write_input(output: impl Write, nonce: [u8; 16], pcm: &[i16]) -> Result<(), Error> {
    write_input_for_profile(output, nonce, pcm, ModelProfile::SmallQ8)
}
pub(super) fn write_input_for_profile(
    mut output: impl Write,
    nonce: [u8; 16],
    pcm: &[i16],
    profile: ModelProfile,
) -> Result<(), Error> {
    if pcm.is_empty() || pcm.len() > profile.max_frames() {
        return Err(Error::protocol("request frame limit"));
    }
    output.write_all(&3_u32.to_le_bytes())?;
    output.write_all(&(28_u32 + pcm.len() as u32 * 2).to_le_bytes())?;
    output.write_all(b"CTP4REQ1")?;
    output.write_all(&nonce)?;
    output.write_all(&(pcm.len() as u32).to_le_bytes())?;
    let mut buffer = [0; 8192];
    for samples in pcm.chunks(buffer.len() / 2) {
        for (sample, pair) in samples.iter().zip(buffer.as_chunks_mut::<2>().0.iter_mut()) {
            pair.copy_from_slice(&sample.to_le_bytes());
        }
        output.write_all(&buffer[..samples.len() * 2])?;
    }
    output.flush()?;
    // ChildStdin closes here, establishing exactly one complete request/EOF.
    Ok(())
}

#[cfg(test)]
mod profile_tests;

/// New result is admitted with the exact request length, never through the legacy parser.
pub(super) fn read_word_output(
    mut input: impl Read,
    nonce: [u8; 16],
    language: Language,
    frames: u64,
    ready: impl FnOnce(),
) -> Result<super::NativeResult, Error> {
    let profile = ModelProfile::TurboWordPoints;
    if frames == 0 || frames > profile.max_frames() as u64 {
        return Err(Error::protocol("word request frame limit"));
    }
    let (kind, body) = frame(&mut input)?;
    let mut expected = b"CTP4RDY1".to_vec();
    expected.extend_from_slice(&nonce);
    expected.extend_from_slice(&hash32(profile.build_id())?);
    expected.extend_from_slice(&hash32(profile.model_sha())?);
    expected.extend_from_slice(&hash32(VAD_SHA)?);
    for number in [16000_u32, 4, 1] {
        expected.extend_from_slice(&number.to_le_bytes());
    }
    expected.extend_from_slice(language.code().as_bytes());
    if kind != 1 || body != expected {
        return Err(Error::protocol("word readiness identity/options mismatch"));
    }
    ready();
    let (kind, body) = bounded_frame(&mut input, word_result::MAX_WORD_RESULT)?;
    if kind != 2 {
        return Err(Error::protocol("word result frame required"));
    }
    let result = word_result::parse(&body, nonce, frames)?;
    let mut trailing = [0; 1];
    if input.read(&mut trailing)? != 0 {
        return Err(Error::protocol("trailing word output bytes"));
    }
    Ok(result)
}
