//! Localization for the whole application.
//!
//! Messages live in Fluent (`.ftl`) files under `locales/<lang>/`, embedded at compile
//! time. English is the reference language and the fallback for missing messages.
//!
//! Usage:
//! ```
//! use ct_i18n::{tr, Language};
//! ct_i18n::set_language(Language::German);
//! let label = tr!("action-save-project");
//! let count = tr!("media-items-count", count = 3);
//! # let _ = (label, count);
//! ```

use std::sync::{Arc, OnceLock, RwLock};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use serde::{Deserialize, Serialize};
use unic_langid::LanguageIdentifier;

pub use fluent_bundle::FluentValue as Value;

/// Embeds every `.ftl` file of one language. Every language has the same file set;
/// the list below is the single place to register a new file.
macro_rules! ftl_sources {
    ($lang:literal) => {
        &[(
            "app.ftl",
            include_str!(concat!("../locales/", $lang, "/app.ftl")),
        )]
    };
}

/// Supported UI languages.
///
/// Core languages (English, German, Russian) must always be complete. The other
/// languages fall back to English for messages that are not translated yet; they are
/// brought to 100 % before every release (see `translation_coverage`).
///
/// Arabic, Hebrew and Persian are written right to left. The UI lays out
/// right-to-left languages mirrored (see [`Language::is_rtl`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    English,
    German,
    Russian,
    Spanish,
    French,
    PortugueseBrazil,
    Italian,
    Polish,
    Ukrainian,
    Turkish,
    Dutch,
    ChineseSimplified,
    Japanese,
    Korean,
    Arabic,
    Hebrew,
    Persian,
    Hindi,
}

impl Language {
    pub const ALL: [Language; 18] = [
        Language::English,
        Language::German,
        Language::Russian,
        Language::Spanish,
        Language::French,
        Language::PortugueseBrazil,
        Language::Italian,
        Language::Polish,
        Language::Ukrainian,
        Language::Turkish,
        Language::Dutch,
        Language::ChineseSimplified,
        Language::Japanese,
        Language::Korean,
        Language::Arabic,
        Language::Hebrew,
        Language::Persian,
        Language::Hindi,
    ];

    /// BCP-47 language tag (also the name of the `locales/` sub-directory).
    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::German => "de",
            Language::Russian => "ru",
            Language::Spanish => "es",
            Language::French => "fr",
            Language::PortugueseBrazil => "pt-BR",
            Language::Italian => "it",
            Language::Polish => "pl",
            Language::Ukrainian => "uk",
            Language::Turkish => "tr",
            Language::Dutch => "nl",
            Language::ChineseSimplified => "zh-CN",
            Language::Japanese => "ja",
            Language::Korean => "ko",
            Language::Arabic => "ar",
            Language::Hebrew => "he",
            Language::Persian => "fa",
            Language::Hindi => "hi",
        }
    }

    /// Name of the language in that language (shown in the language picker).
    pub fn native_name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::German => "Deutsch",
            Language::Russian => "Русский",
            Language::Spanish => "Español",
            Language::French => "Français",
            Language::PortugueseBrazil => "Português (Brasil)",
            Language::Italian => "Italiano",
            Language::Polish => "Polski",
            Language::Ukrainian => "Українська",
            Language::Turkish => "Türkçe",
            Language::Dutch => "Nederlands",
            Language::ChineseSimplified => "简体中文",
            Language::Japanese => "日本語",
            Language::Korean => "한국어",
            Language::Arabic => "العربية",
            Language::Hebrew => "עברית",
            Language::Persian => "فارسی",
            Language::Hindi => "हिन्दी",
        }
    }

    /// Core languages are required to be complete at all times.
    pub fn is_core(self) -> bool {
        matches!(
            self,
            Language::English | Language::German | Language::Russian
        )
    }

    /// Whether the language is written right to left. The UI mirrors its layout
    /// for these languages.
    pub fn is_rtl(self) -> bool {
        matches!(
            self,
            Language::Arabic | Language::Hebrew | Language::Persian
        )
    }

    /// Whether the language is written in an Indic script; the UI then loads the
    /// Indic system fonts at startup.
    pub fn needs_indic_font(self) -> bool {
        matches!(self, Language::Hindi)
    }

    /// Whether the language needs CJK fonts (the UI loads system fallbacks for these).
    pub fn needs_cjk_font(self) -> bool {
        matches!(
            self,
            Language::ChineseSimplified | Language::Japanese | Language::Korean
        )
    }

    /// Parses a locale string such as `de-DE`, `ru_RU.UTF-8`, `pt_BR` or `zh-Hans-CN`.
    pub fn from_locale(locale: &str) -> Option<Language> {
        let primary = locale
            .split(['-', '_', '.'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        // Older systems still report Hebrew as `iw`; Windows reports Dari as `prs`.
        let primary = match primary.as_str() {
            "iw" => "he".to_owned(),
            "prs" => "fa".to_owned(),
            _ => primary,
        };
        Language::ALL
            .into_iter()
            .find(|l| l.code().split('-').next() == Some(primary.as_str()))
    }

    /// Best match for the operating system's preferred UI languages.
    pub fn detect_system() -> Language {
        sys_locale::get_locales()
            .find_map(|l| Language::from_locale(&l))
            .unwrap_or_default()
    }

    fn sources(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Language::English => ftl_sources!("en"),
            Language::German => ftl_sources!("de"),
            Language::Russian => ftl_sources!("ru"),
            Language::Spanish => ftl_sources!("es"),
            Language::French => ftl_sources!("fr"),
            Language::PortugueseBrazil => ftl_sources!("pt-BR"),
            Language::Italian => ftl_sources!("it"),
            Language::Polish => ftl_sources!("pl"),
            Language::Ukrainian => ftl_sources!("uk"),
            Language::Turkish => ftl_sources!("tr"),
            Language::Dutch => ftl_sources!("nl"),
            Language::ChineseSimplified => ftl_sources!("zh-CN"),
            Language::Japanese => ftl_sources!("ja"),
            Language::Korean => ftl_sources!("ko"),
            Language::Arabic => ftl_sources!("ar"),
            Language::Hebrew => ftl_sources!("he"),
            Language::Persian => ftl_sources!("fa"),
            Language::Hindi => ftl_sources!("hi"),
        }
    }
}

/// Share of reference (English) messages that a language translates, 0.0 ..= 1.0.
pub fn translation_coverage(language: Language) -> f32 {
    let reference = message_ids(Language::English);
    let ids = message_ids(language);
    reference.intersection(&ids).count() as f32 / reference.len().max(1) as f32
}

type Bundle = FluentBundle<FluentResource>;

/// Translator for one language with English fallback.
pub struct Translator {
    language: Language,
    bundle: Bundle,
    fallback: Option<Bundle>,
}

impl Translator {
    pub fn new(language: Language) -> Self {
        let fallback = (language != Language::English).then(|| build_bundle(Language::English));
        Self {
            language,
            bundle: build_bundle(language),
            fallback,
        }
    }

    pub fn language(&self) -> Language {
        self.language
    }

    /// Formats a message with named arguments in this translator's language.
    pub fn format_args(&self, id: &str, args: &[(&str, FluentValue<'_>)]) -> String {
        let mut fluent_args = FluentArgs::new();
        for (name, value) in args {
            fluent_args.set(*name, value.clone());
        }
        self.format(id, Some(&fluent_args))
    }

    /// Formats a message. Missing messages fall back to English, then to the id itself.
    pub fn format(&self, id: &str, args: Option<&FluentArgs<'_>>) -> String {
        if let Some(text) = format_in(&self.bundle, id, args) {
            return if self.language.is_rtl() {
                right_to_left_paragraph(text)
            } else {
                text
            };
        }
        if let Some(text) = self.fallback.as_ref().and_then(|b| format_in(b, id, args)) {
            log::warn!("missing {} translation for '{id}'", self.language.code());
            return text;
        }
        log::warn!("unknown message id '{id}'");
        id.to_owned()
    }
}

fn build_bundle(language: Language) -> Bundle {
    let langid: LanguageIdentifier = language
        .code()
        .parse()
        .expect("language codes are valid BCP-47");
    let mut bundle = FluentBundle::new_concurrent(vec![langid]);
    // Right-to-left languages isolate placeables (FSI … PDI), so that a file name or a
    // number keeps its own direction inside the sentence. The UI renders the marks as
    // invisible. Left-to-right languages do not need them, and their strings stay free
    // of control characters (file names, clipboard text).
    bundle.set_use_isolating(language.is_rtl());
    for (name, source) in language.sources() {
        let resource = match FluentResource::try_new((*source).to_owned()) {
            Ok(r) => r,
            Err((r, errors)) => {
                log::error!("{}/{name}: {errors:?}", language.code());
                r
            }
        };
        if let Err(errors) = bundle.add_resource(resource) {
            log::error!("{}/{name}: {errors:?}", language.code());
        }
    }
    bundle
}

/// Makes a right-to-left message display as a right-to-left paragraph.
///
/// The UI derives a paragraph's direction from its first strong character, ignoring
/// isolated placeables (UAX #9, rule P2). A message such as "Cinetake يحفظ …" starts
/// with a Latin word and would become a left-to-right paragraph; a leading
/// RIGHT-TO-LEFT MARK keeps it right-to-left. Messages without right-to-left letters
/// (for example a shortcut such as "Ctrl+S") are left unchanged.
fn right_to_left_paragraph(text: String) -> String {
    use unicode_bidi::{BidiClass, bidi_class};

    let mut depth = 0usize;
    let mut first_strong = None;
    let mut has_right_to_left = false;
    for c in text.chars() {
        match bidi_class(c) {
            BidiClass::LRI | BidiClass::RLI | BidiClass::FSI => depth += 1,
            BidiClass::PDI => depth = depth.saturating_sub(1),
            class @ (BidiClass::L | BidiClass::R | BidiClass::AL) if depth == 0 => {
                let right_to_left = class != BidiClass::L;
                has_right_to_left |= right_to_left;
                first_strong.get_or_insert(right_to_left);
            }
            _ => {}
        }
    }
    if first_strong == Some(false) && has_right_to_left {
        format!("\u{200F}{text}")
    } else {
        text
    }
}

fn format_in(bundle: &Bundle, id: &str, args: Option<&FluentArgs<'_>>) -> Option<String> {
    // Supports "message.attribute" addressing.
    let (msg_id, attr) = match id.split_once('.') {
        Some((m, a)) => (m, Some(a)),
        None => (id, None),
    };
    let message = bundle.get_message(msg_id)?;
    let pattern = match attr {
        Some(a) => message.get_attribute(a)?.value(),
        None => message.value()?,
    };
    let mut errors = Vec::new();
    let text = bundle.format_pattern(pattern, args, &mut errors);
    if !errors.is_empty() {
        log::warn!("formatting '{id}': {errors:?}");
    }
    Some(text.into_owned())
}

fn current_slot() -> &'static RwLock<Arc<Translator>> {
    static CURRENT: OnceLock<RwLock<Arc<Translator>>> = OnceLock::new();
    CURRENT.get_or_init(|| RwLock::new(Arc::new(Translator::new(Language::English))))
}

/// Switches the global UI language.
pub fn set_language(language: Language) {
    let mut slot = current_slot().write().unwrap_or_else(|e| e.into_inner());
    if slot.language() != language {
        *slot = Arc::new(Translator::new(language));
    }
}

/// Currently active UI language.
pub fn language() -> Language {
    translator().language()
}

/// Shared handle to the active translator.
pub fn translator() -> Arc<Translator> {
    current_slot()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Translates a message without arguments.
pub fn tr(id: &str) -> String {
    translator().format(id, None)
}

/// Translates a message with named arguments.
pub fn tr_args(id: &str, args: &[(&str, FluentValue<'_>)]) -> String {
    translator().format_args(id, args)
}

/// `tr!("id")` or `tr!("id", name = value, ...)`.
#[macro_export]
macro_rules! tr {
    ($id:expr) => {
        $crate::tr($id)
    };
    ($id:expr, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::tr_args($id, &[$((stringify!($name), $crate::Value::from($value))),+])
    };
}

/// All message ids (including `message.attribute` entries) of a language.
/// Used by tests and tooling.
pub fn message_ids(language: Language) -> std::collections::BTreeSet<String> {
    use fluent_syntax::ast::Entry;

    let mut ids = std::collections::BTreeSet::new();
    for (_, source) in language.sources() {
        let resource = FluentResource::try_new((*source).to_owned()).unwrap_or_else(|(r, _)| r);
        for entry in resource.entries() {
            if let Entry::Message(m) = entry {
                ids.insert(m.id.name.to_owned());
                for attr in &m.attributes {
                    ids.insert(format!("{}.{}", m.id.name, attr.id.name));
                }
            }
        }
    }
    ids
}

#[cfg(test)]
mod tests;
