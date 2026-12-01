use super::super::{NativeResult, RawTextToken};
use super::*;

const MAX_TOKENS: usize = 1024;
pub(super) const MAX_WORD_RESULT: usize = MAX_RESULT + 4 + MAX_TOKENS * 36 + MAX_TEXT;

pub(super) fn parse(body: &[u8], nonce: [u8; 16], frames: u64) -> Result<NativeResult, Error> {
    if frames == 0 || frames > 320_000 || body.len() > MAX_WORD_RESULT {
        return Err(Error::protocol("word result/request limit"));
    }
    let mut input = Cursor::new(body);
    if &read_array::<8>(&mut input)? != b"CTP4WRD1" || read_array::<16>(&mut input)? != nonce {
        return Err(Error::protocol("word result identity mismatch"));
    }
    let count = read_u32(&mut input)? as usize;
    if count > MAX_SEGMENTS {
        return Err(Error::protocol("word segment count limit"));
    }
    let mut segments = Vec::with_capacity(count);
    let mut total = 0;
    for _ in 0..count {
        let start_sample = i64::from_le_bytes(read_array(&mut input)?);
        let end_sample = i64::from_le_bytes(read_array(&mut input)?);
        if start_sample < 0 || end_sample <= start_sample || end_sample as u64 > frames {
            return Err(Error::protocol("word segment outside request"));
        }
        let length = read_u32(&mut input)? as usize;
        if length > MAX_ONE_TEXT || length > MAX_TEXT - total {
            return Err(Error::protocol("word segment text limit"));
        }
        total += length;
        let mut bytes = vec![0; length];
        input.read_exact(&mut bytes)?;
        let text =
            String::from_utf8(bytes).map_err(|_| Error::protocol("word segment invalid UTF-8"))?;
        segments.push(RawSegment {
            start_sample,
            end_sample,
            text,
        });
    }
    let count = read_u32(&mut input)? as usize;
    if count > MAX_TOKENS {
        return Err(Error::protocol("word token count limit"));
    }
    let mut tokens: Vec<RawTextToken> = Vec::with_capacity(count);
    let mut total = 0;
    for _ in 0..count {
        let segment_index = read_u32(&mut input)? as usize;
        let from = i64::from_le_bytes(read_array(&mut input)?);
        let end = i64::from_le_bytes(read_array(&mut input)?);
        let token_id = read_u32(&mut input)?;
        let native_point_cs = i64::from_le_bytes(read_array(&mut input)?);
        if segment_index >= segments.len() || from < 0 || end <= from || end as u64 > frames {
            return Err(Error::protocol("word token support/index"));
        }
        let segment = &segments[segment_index];
        if segment.start_sample < from || segment.end_sample > end {
            return Err(Error::protocol("word segment/island mismatch"));
        }
        if native_point_cs != -1
            && (native_point_cs < 0 || i128::from(native_point_cs) * 160 >= i128::from(end - from))
        {
            return Err(Error::protocol("word token point outside support"));
        }
        if let Some(previous) = tokens.last()
            && (segment_index < previous.segment_index
                || (segment_index == previous.segment_index
                    && (from as u64 != previous.island_start_sample
                        || end as u64 != previous.island_end_sample))
                || (segment_index > previous.segment_index
                    && (from as u64 != previous.island_start_sample
                        || end as u64 != previous.island_end_sample)
                    && (from as u64) <= previous.island_end_sample))
        {
            return Err(Error::protocol("word token order/island mismatch"));
        }
        let length = read_u32(&mut input)? as usize;
        if length > MAX_ONE_TEXT || length > MAX_TEXT - total {
            return Err(Error::protocol("word token text limit"));
        }
        total += length;
        let mut bytes = vec![0; length];
        input.read_exact(&mut bytes)?;
        tokens.push(RawTextToken {
            segment_index,
            island_start_sample: from as u64,
            island_end_sample: end as u64,
            token_id,
            native_point_cs,
            bytes,
        });
    }
    if input.position() != body.len() as u64 {
        return Err(Error::protocol("trailing word result fields"));
    }
    Ok(NativeResult {
        segments,
        tokens: Some(tokens),
    })
}

#[cfg(test)]
mod tests;
