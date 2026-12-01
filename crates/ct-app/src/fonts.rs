//! Font setup.
//!
//! The UI uses the platform's UI font when available (Segoe UI on Windows), the
//! Phosphor icon font, and egui's bundled fonts as the last fallback. CJK fonts are
//! large, so they are only loaded from the system when a CJK language is active or the
//! language picker is opened (it shows every language's native name), or visible
//! caption, annotation, marker, clip or track text requires them. Missing system
//! fonts are attempted only once per preference, just like successful installations.

use std::path::PathBuf;
use std::sync::Arc;

use ct_i18n::Language;
use egui::{Context, FontData, FontDefinitions, FontFamily};

/// Tracks which optional fonts are installed in the egui context.
#[derive(Debug, Default)]
pub struct FontState {
    cjk_for: Option<Language>,
}

impl FontState {
    /// Inspect only text that a caller is presenting, not hidden project payloads.
    /// Once the fallback was attempted, even an unavailable system font is settled.
    pub(crate) fn needs_cjk_for_text(&self, text: &str) -> bool {
        self.needs_cjk_for_chars(text.chars())
    }

    pub(crate) fn needs_cjk_for_chars(&self, mut chars: impl Iterator<Item = char>) -> bool {
        self.cjk_for.is_none() && chars.any(is_cjk)
    }

    /// Installs fonts for the given UI language.
    pub fn install(ctx: &Context, language: Language) -> Self {
        let mut state = FontState::default();
        let cjk = language.needs_cjk_font().then_some(language);
        ctx.set_fonts(build(cjk));
        state.cjk_for = cjk;
        state
    }

    /// Makes sure CJK glyphs are available, preferring the variant of `language`
    /// (Chinese, Japanese and Korean share code points but differ in glyph shapes).
    pub fn ensure_cjk(&mut self, ctx: &Context, language: Language) {
        self.ensure_cjk_with(ctx, language, |preferred| build(Some(preferred)));
    }

    fn ensure_cjk_with(
        &mut self,
        ctx: &Context,
        language: Language,
        build_fonts: impl FnOnce(Language) -> FontDefinitions,
    ) {
        let preferred = if language.needs_cjk_font() {
            language
        } else {
            self.cjk_for.unwrap_or(Language::ChineseSimplified)
        };
        if self.cjk_for != Some(preferred) {
            ctx.set_fonts(build_fonts(preferred));
            self.cjk_for = Some(preferred);
            // set_fonts is applied on the next pass and does not itself wake an
            // idle viewport. Schedule that pass only when changing the preference.
            ctx.request_repaint();
        }
    }

    /// Re-installs fonts after a language change.
    pub fn on_language_changed(&mut self, ctx: &Context, language: Language) {
        if language.needs_cjk_font() || self.cjk_for.is_some() {
            self.ensure_cjk(ctx, language);
        }
    }
}

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32,
        0x1100..=0x11ff | // Hangul Jamo
        0x2e80..=0x33ff | // CJK radicals, punctuation, kana, Bopomofo and compatibility
        0x3400..=0x4dbf | 0x4e00..=0x9fff | // Han
        0xa960..=0xa97f | 0xac00..=0xd7ff | // Hangul syllables and extended Jamo
        0xf900..=0xfaff | 0xfe30..=0xfe4f | // Compatibility ideographs/forms
        0xff01..=0xffdc | // Full-width forms, half-width punctuation/kana/Hangul
        0x16fe0..=0x18dff | 0x1aff0..=0x1b2ff | // Ideographic symbols and supplementary kana
        0x20000..=0x323af // Supplementary Han/compatibility
    )
}

fn build(cjk: Option<Language>) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();

    if let Some(data) = ui_font_candidates().into_iter().find_map(load) {
        fonts.font_data.insert("system-ui".into(), Arc::new(data));
        prepend(&mut fonts, FontFamily::Proportional, "system-ui");
    }

    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    if let Some(language) = cjk {
        for (i, data) in cjk_candidates(language)
            .into_iter()
            .filter_map(load)
            .enumerate()
        {
            let name = format!("cjk-{i}");
            fonts.font_data.insert(name.clone(), Arc::new(data));
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push(name.clone());
            }
        }
    }
    fonts
}

fn prepend(fonts: &mut FontDefinitions, family: FontFamily, name: &str) {
    fonts
        .families
        .entry(family)
        .or_default()
        .insert(0, name.to_owned());
}

/// A font file, the face index inside it (for `.ttc` collections) and a vertical
/// correction that aligns its glyphs with the Latin UI font's baseline.
#[derive(Debug, Clone)]
struct Candidate {
    path: PathBuf,
    index: u32,
    y_offset_factor: f32,
}

impl Candidate {
    fn new(path: impl Into<PathBuf>, index: u32, y_offset_factor: f32) -> Self {
        Self {
            path: path.into(),
            index,
            y_offset_factor,
        }
    }
}

fn load(candidate: Candidate) -> Option<FontData> {
    let bytes = std::fs::read(&candidate.path).ok()?;
    log::debug!("loaded font {}", candidate.path.display());
    let mut data = FontData::from_owned(bytes);
    data.index = candidate.index;
    data.tweak.y_offset_factor = candidate.y_offset_factor;
    Some(data)
}

#[cfg(windows)]
fn fonts_dir() -> PathBuf {
    std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts")
}

fn ui_font_candidates() -> Vec<Candidate> {
    #[cfg(windows)]
    {
        vec![Candidate::new(fonts_dir().join("segoeui.ttf"), 0, 0.0)]
    }
    #[cfg(target_os = "macos")]
    {
        vec![]
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        vec![
            Candidate::new(
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                0,
                0.0,
            ),
            Candidate::new("/usr/share/fonts/noto/NotoSans-Regular.ttf", 0, 0.0),
        ]
    }
}

/// CJK fallback fonts, the preferred language's font first.
fn cjk_candidates(preferred: Language) -> Vec<Candidate> {
    let order = match preferred {
        Language::Japanese => [
            Language::Japanese,
            Language::ChineseSimplified,
            Language::Korean,
        ],
        Language::Korean => [
            Language::Korean,
            Language::ChineseSimplified,
            Language::Japanese,
        ],
        _ => [
            Language::ChineseSimplified,
            Language::Japanese,
            Language::Korean,
        ],
    };
    order.into_iter().flat_map(cjk_font_for).collect()
}

/// First installed font for a CJK language. Offsets were tuned visually against
/// Segoe UI at 13.5 pt (see the `ui_smoke` screenshots).
fn cjk_font_for(language: Language) -> Option<Candidate> {
    #[cfg(windows)]
    let candidates = {
        let d = fonts_dir();
        match language {
            Language::Japanese => vec![
                Candidate::new(d.join("YuGothR.ttc"), 1, 0.2),
                Candidate::new(d.join("YuGothM.ttc"), 1, 0.2),
                Candidate::new(d.join("meiryo.ttc"), 2, 0.1),
            ],
            Language::Korean => vec![Candidate::new(d.join("malgun.ttf"), 0, 0.1)],
            _ => vec![
                Candidate::new(d.join("msyh.ttc"), 0, 0.1),
                Candidate::new(d.join("simsun.ttc"), 0, 0.1),
            ],
        }
    };
    #[cfg(target_os = "macos")]
    let candidates = {
        let _ = language;
        vec![Candidate::new("/System/Library/Fonts/PingFang.ttc", 0, 0.0)]
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let candidates = {
        // Noto Sans CJK collection face order: JP, KR, SC, TC, HK.
        let index = match language {
            Language::Japanese => 0,
            Language::Korean => 1,
            _ => 2,
        };
        vec![
            Candidate::new(
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                index,
                0.0,
            ),
            Candidate::new(
                "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
                index,
                0.0,
            ),
        ]
    };
    candidates.into_iter().find(|c| c.path.exists())
}

#[cfg(test)]
mod tests;
