//! Static Lottie dash/gap order maps directly to the shared SVG stroke contract.
use super::{Result, Value, allowed, array, object, property, required, scalar};
use ct_model::svg::SvgDash;

const MAX_LENGTHS: usize = 32;

pub(super) fn parse(value: Option<&Value>) -> Result<Option<SvgDash>> {
    let Some(value) = value else {
        return Ok(None);
    };
    let entries = array(value)?;
    if entries.is_empty() || entries.len() > MAX_LENGTHS + 1 {
        return Err("Lottie dashes need 1..32 pattern entries and an optional final offset".into());
    }
    let mut lengths = Vec::new();
    let mut offset = 0.0;
    for (index, value) in entries.iter().enumerate() {
        let entry = object(value)?;
        allowed(entry, &["n", "v", "nm"])?;
        if entry.get("nm").is_some_and(|name| !name.is_string()) {
            return Err("Lottie dash names must be strings".into());
        }
        let kind = required(entry, "n")?
            .as_str()
            .ok_or("Invalid Lottie dash type")?;
        let (value, animated) = property(required(entry, "v")?)?;
        if animated {
            return Err("Animated Lottie stroke dashes are unsupported".into());
        }
        let value = scalar(value, 1_000_000.0)?;
        match kind {
            "o" if index + 1 == entries.len() && !lengths.is_empty() => offset = value,
            "d" | "g" => {
                let expected = if lengths.len().is_multiple_of(2) {
                    "d"
                } else {
                    "g"
                };
                if kind != expected || lengths.len() == MAX_LENGTHS {
                    return Err(
                        "Lottie dash entries must alternate d/g starting with d, at most 32".into(),
                    );
                }
                if value < 0.0 {
                    return Err("Lottie dash and gap lengths must be nonnegative".into());
                }
                lengths.push(value);
            }
            _ => {
                return Err(
                    "Lottie dash offset must occur once at the end of a d/g pattern".into(),
                );
            }
        }
    }
    // SvgDash owns finite/period/offset/f32-underflow limits and odd-list parity;
    // the complete LottieArtwork then applies its existing shared dash-work cap.
    SvgDash::new(&lengths, offset)
        .map(Some)
        .map_err(|error| error.to_string())
}
