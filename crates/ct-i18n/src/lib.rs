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
/// Right-to-left scripts and scripts that need complex shaping (Arabic, Hebrew,
/// Devanagari, …) are not offered until the UI text renderer supports them.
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
}

impl Language {
    pub const ALL: [Language; 14] = [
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
        }
    }

    /// Core languages are required to be complete at all times.
    pub fn is_core(self) -> bool {
        matches!(
            self,
            Language::English | Language::German | Language::Russian
        )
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

    /// Formats a message. Missing messages fall back to English, then to the id itself.
    pub fn format(&self, id: &str, args: Option<&FluentArgs<'_>>) -> String {
        if let Some(text) = format_in(&self.bundle, id, args) {
            return text;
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
    // Unicode isolation marks around placeables render as boxes in some fonts and are
    // unnecessary because all supported languages are left-to-right.
    bundle.set_use_isolating(false);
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
    let mut fluent_args = FluentArgs::new();
    for (name, value) in args {
        fluent_args.set(*name, value.clone());
    }
    translator().format(id, Some(&fluent_args))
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
