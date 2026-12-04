//! Right-to-left layout through the patched text layout (vendor/epaint) with the real
//! UI fonts. Windows always has Segoe UI with Arabic; other hosts skip when the
//! installed fonts lack Arabic.
use super::*;
use egui::text::{CCursor, LayoutJob};
use egui::{Color32, FontId, Galley};

fn arabic_context() -> Option<Context> {
    let ctx = Context::default();
    ctx.set_fonts(build(None, false));
    settle(&ctx);
    let font = FontId::proportional(14.0);
    ctx.fonts_mut(|fonts| fonts.has_glyph(&font, 'ح'))
        .then_some(ctx)
}

fn layout(ctx: &Context, text: &str, wrap_width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple(
        text.to_owned(),
        FontId::proportional(14.0),
        Color32::WHITE,
        wrap_width,
    );
    job.wrap.max_rows = usize::MAX;
    ctx.fonts_mut(|fonts| fonts.layout_job(job))
}

/// Left edge of the glyph of the first occurrence of `c` in the first row.
fn x_of(galley: &Galley, text: &str, c: char) -> f32 {
    let index = text.chars().position(|ch| ch == c).unwrap();
    galley.rows[0].row.glyphs[index].pos.x
}

#[test]
fn arabic_reads_right_to_left_with_one_glyph_per_character() {
    let Some(ctx) = arabic_context() else { return };
    let text = "حفظ المشروع";
    let galley = layout(&ctx, text, f32::INFINITY);
    assert_eq!(galley.rows.len(), 1);
    let glyphs = &galley.rows[0].row.glyphs;
    assert_eq!(glyphs.len(), text.chars().count(), "cursor invariant");
    // The first character in reading order is the rightmost one.
    assert!(glyphs[0].pos.x > glyphs[glyphs.len() - 1].pos.x);
    let xs: Vec<f32> = glyphs.iter().map(|g| g.pos.x).collect();
    assert!(
        xs.windows(2).all(|pair| pair[0] >= pair[1]),
        "every glyph left of its predecessor: {xs:?}"
    );
    assert!(glyphs.iter().all(|g| g.pos.x >= -0.5));
    assert!(galley.rect.width() > 40.0);
}

#[test]
fn mixed_line_keeps_latin_and_numbers_left_to_right_inside_arabic() {
    let Some(ctx) = arabic_context() else { return };
    let text = "حفظ Cinetake 2026 الآن";
    let galley = layout(&ctx, text, f32::INFINITY);
    // Right-to-left paragraph: Arabic starts at the right, the Latin run reads left to
    // right in the middle, and the last Arabic word ends at the left.
    let first_arabic = x_of(&galley, text, 'ح');
    let last_arabic = x_of(&galley, text, 'ن');
    let c = x_of(&galley, text, 'C');
    let k = x_of(&galley, text, 'k');
    let two = x_of(&galley, text, '2');
    let six = x_of(&galley, text, '6');
    assert!(last_arabic < c && c < k && k < two && two < six && six < first_arabic);
}

#[test]
fn latin_text_stays_in_logical_order() {
    let Some(ctx) = arabic_context() else { return };
    let galley = layout(&ctx, "Save project (Ctrl+S)", f32::INFINITY);
    let xs: Vec<f32> = galley.rows[0].row.glyphs.iter().map(|g| g.pos.x).collect();
    assert!(xs.windows(2).all(|pair| pair[0] <= pair[1]), "{xs:?}");
}

#[test]
fn brackets_mirror_and_an_icon_leads_on_the_right() {
    let Some(ctx) = arabic_context() else { return };
    // The opening bracket in reading order is drawn on the right side of its content.
    let text = "ملف (مشروع)";
    let galley = layout(&ctx, text, f32::INFINITY);
    let open = x_of(&galley, text, '(');
    let close = x_of(&galley, text, ')');
    let inside = x_of(&galley, text, 'ش');
    assert!(close < inside && inside < open);

    // A private-use icon glyph takes the direction of the label after it.
    let icon = egui_phosphor::regular::FLOPPY_DISK;
    let label = format!("{icon}  حفظ");
    let galley = layout(&ctx, &label, f32::INFINITY);
    let glyphs = &galley.rows[0].row.glyphs;
    assert!(glyphs[0].pos.x > glyphs.last().unwrap().pos.x);
}

#[test]
fn wrapping_starts_with_the_first_words_and_cursors_follow_the_reading_direction() {
    let Some(ctx) = arabic_context() else { return };
    let text = "سجل الشاشة ثم قص المقاطع وأضف التسميات التوضيحية وصدر الفيديو";
    let galley = layout(&ctx, text, 120.0);
    assert!(galley.rows.len() >= 3, "wraps: {}", galley.rows.len());
    let first_row: String = galley.rows[0].row.glyphs.iter().map(|g| g.chr).collect();
    assert!(text.starts_with(first_row.trim_end()), "{first_row:?}");
    let glyph_count: usize = galley.rows.iter().map(|r| r.row.glyphs.len()).sum();
    // Wrapped rows drop the space at each break from their glyphs but count it.
    let counted: usize = galley
        .rows
        .iter()
        .map(|r| r.char_count_including_newline().0)
        .sum();
    assert!(glyph_count <= counted);

    // The cursor before the first character sits at the right edge of the first row,
    // the cursor after the last character at the left edge of the last row.
    let first = &galley.rows[0];
    let start = galley.pos_from_cursor(CCursor::new(0));
    assert!(
        (start.min.x - first.rect().right()).abs() < 2.0,
        "{start:?}"
    );
    let end = galley.pos_from_cursor(galley.end());
    let last = galley.rows.last().unwrap();
    assert!(
        (end.min.x - last.rect().left()).abs() < 2.0,
        "{end:?} / {:?}",
        last.rect()
    );

    // Clicking near the right end of the first row places the cursor at the start.
    let near_start = galley.cursor_from_pos(egui::vec2(
        first.rect().right() - 1.0,
        first.rect().center().y,
    ));
    assert_eq!(near_start.index.0, 0);
}

#[test]
fn elided_right_to_left_text_ends_on_the_left_and_ligatures_keep_the_char_count() {
    let Some(ctx) = arabic_context() else { return };
    let text = "التسميات التوضيحية للمشروع الطويل جدا";
    let mut job = LayoutJob::simple(
        text.to_owned(),
        FontId::proportional(14.0),
        Color32::WHITE,
        90.0,
    );
    job.wrap.max_rows = 1;
    let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
    assert!(galley.elided);
    let glyphs = &galley.rows[0].row.glyphs;
    let ellipsis = glyphs.last().unwrap();
    assert_eq!(ellipsis.chr, '…');
    assert!(glyphs.iter().all(|g| g.pos.x >= ellipsis.pos.x - 0.5));

    // Lam-alef forms one ligature glyph; a zero-width continuation keeps the count.
    let galley = layout(&ctx, "لا", f32::INFINITY);
    assert_eq!(galley.rows[0].row.glyphs.len(), 2);
}

#[test]
fn indic_text_shapes_with_the_optional_fonts() {
    let ctx = Context::default();
    settle(&ctx);
    let mut state = FontState::default();
    assert!(state.needs_cjk_for_text("हिन्दी"));
    state.ensure_cjk(&ctx, Language::English);
    settle(&ctx);
    let font = FontId::proportional(14.0);
    if !ctx.fonts_mut(|fonts| fonts.has_glyph(&font, 'ह')) {
        // No Indic system font on this host.
        #[cfg(windows)]
        panic!("Nirmala UI ships with Windows");
        #[cfg(not(windows))]
        return;
    }
    let galley = ctx
        .fonts_mut(|fonts| fonts.layout_no_wrap("हिन्दी".to_owned(), font.clone(), Color32::WHITE));
    assert!(galley.rect.width() > 10.0);
    assert!(
        !state.needs_cjk_for_text("தமிழ்"),
        "loaded once with the CJK set"
    );
}

#[test]
fn hebrew_reads_right_to_left_and_persian_non_joiners_break_the_joining() {
    let Some(ctx) = arabic_context() else { return };
    let text = "שמירת הפרויקט";
    let galley = layout(&ctx, text, f32::INFINITY);
    let glyphs = &galley.rows[0].row.glyphs;
    assert_eq!(glyphs.len(), text.chars().count());
    assert!(glyphs[0].pos.x > glyphs[glyphs.len() - 1].pos.x);

    // The zero width non-joiner keeps its character slot, stays invisible and ends the
    // joining, so the letters around it take other forms with other widths.
    let joined = layout(&ctx, "میخواهم", f32::INFINITY);
    let separated = "می\u{200C}خواهم";
    let galley = layout(&ctx, separated, f32::INFINITY);
    let glyphs = &galley.rows[0].row.glyphs;
    assert_eq!(glyphs.len(), separated.chars().count());
    assert!(glyphs[0].pos.x > glyphs[glyphs.len() - 1].pos.x);
    assert!(
        (galley.rect.width() - joined.rect.width()).abs() > 0.5,
        "{} / {}",
        galley.rect.width(),
        joined.rect.width()
    );
}

#[test]
fn hindi_ui_loads_indic_fonts_at_startup_and_keeps_one_glyph_per_character() {
    let ctx = Context::default();
    let state = FontState::install(&ctx, Language::Hindi);
    settle(&ctx);
    assert!(state.indic);
    assert_eq!(state.cjk_for, None, "a Hindi UI does not load the CJK set");
    let font = FontId::proportional(14.0);
    if !ctx.fonts_mut(|fonts| fonts.has_glyph(&font, 'ह')) {
        #[cfg(windows)]
        panic!("Nirmala UI ships with Windows");
        #[cfg(not(windows))]
        return;
    }
    // Cursor and selection code counts one glyph per character, and each glyph now
    // carries its own character. Nirmala UI shapes "शि" in "निर्देशित", "ने" or Bengali "কো" into
    // more glyphs than characters; the surplus glyphs ride along (vendor/epaint).
    let row_text = |text: &str| -> String {
        layout(&ctx, text, f32::INFINITY)
            .rows
            .iter()
            .flat_map(|row| row.row.glyphs.iter().map(|glyph| glyph.chr))
            .collect()
    };
    for word in ["निर्देशित", "मैंने", "क्योंकि", "কোথায়", "கொடு", "हिन्दी"]
    {
        assert_eq!(row_text(word), word, "one glyph per character in {word}");
    }
    let translator = ct_i18n::Translator::new(Language::Hindi);
    let mismatched: Vec<String> = ct_i18n::message_ids(Language::Hindi)
        .into_iter()
        .filter_map(|id| {
            let text = translator.format(&id, None);
            let expected: String = text.chars().filter(|&c| c != '\n').collect();
            let laid_out = row_text(&text);
            (laid_out != expected).then(|| format!("{id}: {text:?} became {laid_out:?}"))
        })
        .collect();
    assert!(mismatched.is_empty(), "{mismatched:#?}");
}

#[test]
fn surplus_glyphs_are_drawn_with_their_cluster() {
    let ctx = Context::default();
    let _state = FontState::install(&ctx, Language::Hindi);
    settle(&ctx);
    let font = FontId::proportional(14.0);
    if !ctx.fonts_mut(|fonts| fonts.has_glyph(&font, 'श')) {
        return;
    }
    // "निर्देशित" has nine characters. Nirmala UI shapes "र्दे" into fewer glyphs than
    // characters (empty slots) and "शि" into three glyphs for two characters (one
    // attached glyph). Nine glyph slots, and the mesh still draws every glyph.
    let galley = layout(&ctx, "निर्देशित", f32::INFINITY);
    let row = &galley.rows[0].row;
    assert_eq!(row.glyphs.len(), 9);
    let visible_slots = row
        .glyphs
        .iter()
        .filter(|glyph| !glyph.uv_rect.is_nothing())
        .count();
    let quads = row.visuals.glyph_vertex_range.len() / 4;
    assert!(
        quads > visible_slots,
        "{quads} quads for {visible_slots} visible slots"
    );
    // The selection recolors a contiguous vertex range from the first glyph slot on,
    // which therefore also covers the attached glyph.
    assert_eq!(
        row.glyphs[0].first_vertex as usize,
        row.visuals.glyph_vertex_range.start
    );
}
