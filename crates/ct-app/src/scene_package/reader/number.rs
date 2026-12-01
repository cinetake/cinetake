//! Decimal admission precedes binary64 conversion, including extension values.

use super::report::Issue;

pub(super) fn admit(token: &str, pointer: &str) -> Result<serde_json::Number, Issue> {
    if token.len() > 64 || !safe_magnitude(token) {
        return Err(Issue::error(
            "JSON-007",
            pointer,
            "Number token exceeds the exact decimal limit or 64 characters.",
        ));
    }
    let number: f64 = token
        .parse()
        .map_err(|_| Issue::error("JSON-003", pointer, "Invalid JSON number."))?;
    if token.starts_with('-') && number == 0.0 {
        return Err(Issue::error(
            "JSON-013",
            pointer,
            "Negative zero and negative binary64 underflow are forbidden.",
        ));
    }
    if !token.contains(['.', 'e', 'E']) {
        return token
            .parse::<i64>()
            .map(Into::into)
            .map_err(|_| Issue::error("JSON-007", pointer, "Integer exceeds the safe range."));
    }
    serde_json::Number::from_f64(number)
        .ok_or_else(|| Issue::error("JSON-007", pointer, "Number must be finite."))
}

fn safe_magnitude(token: &str) -> bool {
    let unsigned = token.strip_prefix('-').unwrap_or(token);
    let (mantissa, exponent) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
    let mut exponent_value = 0_i32;
    for digit in exponent.trim_start_matches(['+', '-']).bytes() {
        exponent_value = (exponent_value * 10 + i32::from(digit - b'0')).min(100_000);
    }
    if exponent.starts_with('-') {
        exponent_value = -exponent_value;
    }
    let fraction = mantissa.split_once('.').map_or(0, |(_, f)| f.len()) as i32;
    let digits: String = mantissa.chars().filter(|&c| c != '.').collect();
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return true;
    }
    let integer_digits = digits.len() as i32 + exponent_value - fraction;
    if integer_digits < 16 {
        return true;
    }
    if integer_digits > 16 {
        return false;
    }
    let mut integer = [b'0'; 16];
    for (to, from) in integer.iter_mut().zip(digits.bytes()) {
        *to = from;
    }
    match integer.cmp(b"9007199254740991") {
        std::cmp::Ordering::Less => true,
        std::cmp::Ordering::Greater => false,
        std::cmp::Ordering::Equal => digits.as_bytes().iter().skip(16).all(|&b| b == b'0'),
    }
}
