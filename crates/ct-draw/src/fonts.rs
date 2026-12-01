//! Process-wide font database and glyph rasterizer (loading system fonts is slow, so it
//! happens once).

use cosmic_text::{FontSystem, SwashCache};
use parking_lot::Mutex;

pub struct Fonts {
    pub system: FontSystem,
    /// Glyph rasterizer. Use only its uncached methods: its image cache never evicts and
    /// keys on the exact font size, so every size ever drawn would stay in memory.
    pub rasterizer: SwashCache,
}

static FONTS: Mutex<Option<Fonts>> = Mutex::new(None);

mod environment;
pub use environment::write_font_environment;

fn load() -> Fonts {
    let started = std::time::Instant::now();
    let mut system = FontSystem::new();
    // Prefer the platform UI font for "Sans Serif" where fontdb's default differs.
    let preferred = ["Segoe UI", "Helvetica Neue", "Noto Sans", "DejaVu Sans"];
    let available: Vec<String> = families_of(&system);
    if let Some(family) = preferred.iter().find(|f| available.iter().any(|a| a == *f)) {
        system.db_mut().set_sans_serif_family(*family);
    }
    log::info!(
        "loaded {} font faces in {:?}",
        system.db().len(),
        started.elapsed()
    );
    Fonts {
        system,
        rasterizer: SwashCache::new(),
    }
}

fn families_of(system: &FontSystem) -> Vec<String> {
    let mut names: Vec<String> = system
        .db()
        .faces()
        .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}

/// Runs `f` with the shared fonts, loading them on first use.
pub fn with_fonts<R>(f: impl FnOnce(&mut Fonts) -> R) -> R {
    let mut guard = FONTS.lock();
    f(guard.get_or_insert_with(load))
}

/// Starts loading the system fonts in the background.
pub fn preload_fonts() {
    std::thread::Builder::new()
        .name("font-loader".into())
        .spawn(|| with_fonts(|_| ()))
        .ok();
}

/// Installed font families, sorted by name.
pub fn font_families() -> Vec<String> {
    with_fonts(|fonts| families_of(&fonts.system))
}
