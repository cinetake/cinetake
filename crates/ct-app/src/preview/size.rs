//! Physical upload bounds are independent of the desired viewport resolution.

pub(super) fn limit(ctx: &egui::Context) -> u32 {
    u32::try_from(ctx.input(|input| input.max_texture_side)).unwrap_or(u32::MAX)
}

pub(super) fn rounded(side: u32) -> u32 {
    side.div_ceil(64).saturating_mul(64).max(1)
}

pub(super) fn bounded(requested: Option<(u32, u32)>, limit: u32) -> (u32, u32) {
    // Decoder dimensions must be positive. A zero advertised upload limit still
    // refuses every positive picture at the upload boundary until it changes.
    let maximum = limit.max(1);
    let (width, height) = requested.unwrap_or((maximum, maximum));
    (width.min(maximum), height.min(maximum))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_is_positive_saturating_and_never_rounds_the_cap_up() {
        assert_eq!(rounded(0), 1);
        assert_eq!(rounded(1), 64);
        assert_eq!(rounded(64), 64);
        assert_eq!(rounded(65), 128);
        assert_eq!(rounded(u32::MAX), u32::MAX);
        assert_eq!(bounded(Some((rounded(1023), rounded(2))), 1023), (1023, 64));
        assert_eq!(bounded(None, 0), (1, 1));
    }

    #[test]
    fn advertised_usize_limit_cannot_wrap_into_a_smaller_decoder_limit() {
        let ctx = egui::Context::default();
        ctx.run_ui(
            egui::RawInput {
                max_texture_side: Some(usize::MAX),
                ..Default::default()
            },
            |_| {},
        )
        .drop_without_applying_deltas();
        assert_eq!(limit(&ctx), u32::MAX);
    }
}
