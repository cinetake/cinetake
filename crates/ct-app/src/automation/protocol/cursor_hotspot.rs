//! Existing custom-cursor hotspot fractions, encoded as required integer PPM.
pub(in crate::automation) fn valid_cursor_hotspot(x: u64, y: u64) -> bool {
    x <= 1_000_000 && y <= 1_000_000
}
