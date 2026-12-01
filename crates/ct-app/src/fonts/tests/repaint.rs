//! Runs through the existing public method; no new loader seam is needed.
use super::*;

#[test]
fn installing_optional_fonts_wakes_a_settled_viewport_before_another_pass() {
    let ctx = Context::default();
    settle(&ctx);
    let mut state = FontState::default();
    state.ensure_cjk(&ctx, Language::English);
    assert!(
        ctx.has_requested_repaint(),
        "optional font installation must wake an idle viewport before another forced pass"
    );
    assert_eq!(state.cjk_for, Some(Language::ChineseSimplified));
    settle(&ctx);
    state.ensure_cjk(&ctx, Language::English);
    assert!(
        !ctx.has_requested_repaint(),
        "the same retained preference must not continuously wake the viewport"
    );
}
