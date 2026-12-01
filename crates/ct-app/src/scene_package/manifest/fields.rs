use super::*;

pub(super) fn language(value: &str) -> bool {
    let mut parts = value.split('-');
    let first = parts.next().unwrap_or("");
    (2..=3).contains(&first.len())
        && first.bytes().all(|c| c.is_ascii_alphabetic())
        && parts.clone().count() <= 7
        && parts.all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_alphanumeric()))
}

pub(super) fn id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

pub(super) fn datetime(value: &str) -> bool {
    let b = value.as_bytes();
    if !value.is_ascii()
        || b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return false;
    }
    let number = |from: usize, to: usize| -> Option<u32> {
        let digits = &value[from..to];
        digits
            .bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| digits.parse().ok())
            .flatten()
    };
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
        number(0, 4),
        number(5, 7),
        number(8, 10),
        number(11, 13),
        number(14, 16),
        number(17, 19),
    ) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => return false,
    };
    if year == 0 || !(1..=days).contains(&day) || hour > 23 || minute > 59 || second > 59 {
        return false;
    }
    let mut offset = 19;
    if b[offset] == b'.' {
        offset += 1;
        let from = offset;
        while offset < b.len() && b[offset].is_ascii_digit() {
            offset += 1;
        }
        if !(1..=9).contains(&(offset - from)) {
            return false;
        }
    }
    if &b[offset..] == b"Z" {
        return true;
    }
    b.len() == offset + 6
        && matches!(b[offset], b'+' | b'-')
        && b[offset + 3] == b':'
        && number(offset + 1, offset + 3).is_some_and(|h| h <= 23)
        && number(offset + 4, offset + 6).is_some_and(|m| m <= 59)
}

/// Count before building JSON; final escaped output has a separate hard byte cap.
#[derive(Default)]
pub(super) struct Budget {
    bytes: usize,
    values: usize,
}
impl Budget {
    pub fn values(&mut self, count: usize) -> io::Result<()> {
        self.values = self
            .values
            .checked_add(count)
            .ok_or_else(|| invalid("manifest values"))?;
        if self.values > 1_000_000 {
            return Err(invalid("manifest values"));
        }
        Ok(())
    }
    pub fn text(&mut self, text: &str, limit: usize) -> io::Result<()> {
        if text.is_empty() || text.len() > 65_536 || text.chars().count() > limit {
            return Err(invalid("manifest text"));
        }
        self.bytes = self
            .bytes
            .checked_add(text.len())
            .ok_or_else(|| invalid("manifest size"))?;
        if self.bytes > MAX_MANIFEST_BYTES {
            return Err(invalid("manifest size"));
        }
        self.values(1)
    }
}
