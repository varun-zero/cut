use cosmic_text::fontdb::{Database, Source};
use cosmic_text::FontSystem;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Apache-2.0 bundled Latin fallback typeface (JetBrains Mono Regular).
pub const BUNDLED_LATIN_FONT_BYTES: &[u8] = include_bytes!("../assets/JetBrainsMono-Regular.ttf");

/// SIL OFL-1.1 bundled Arabic/RTL fallback typeface (Noto Sans Arabic Regular).
pub const BUNDLED_ARABIC_FONT_BYTES: &[u8] = include_bytes!("../assets/NotoSansArabic-Regular.ttf");

/// Manages system font discovery, bundled permissive fallback fonts, and a local font cache directory.
pub struct FontManager {
    font_system: FontSystem,
    cache_dir: Option<PathBuf>,
    system_fonts_loaded: bool,
    bundled_face_count: usize,
    cached_face_count: usize,
}

impl FontManager {
    /// Creates a `FontManager` loading system fonts (when `load_system` is true),
    /// bundled fallback fonts (always), and any `.ttf`/`.otf` fonts inside `cache_dir`.
    pub fn new(load_system: bool, cache_dir: Option<PathBuf>) -> Self {
        let mut db = Database::new();
        if load_system {
            db.load_system_fonts();
        }
        let before_bundled = db.len();
        db.load_font_source(Source::Binary(Arc::new(BUNDLED_LATIN_FONT_BYTES)));
        db.load_font_source(Source::Binary(Arc::new(BUNDLED_ARABIC_FONT_BYTES)));
        let bundled_face_count = db.len().saturating_sub(before_bundled);

        let mut cached_face_count = 0;
        if let Some(ref dir) = cache_dir {
            cached_face_count = load_fonts_from_dir(&mut db, dir);
        }

        // Configure deterministic generic family defaults backed by system or bundled fonts.
        if db
            .faces()
            .any(|f| f.families.iter().any(|(name, _)| name == "Noto Sans"))
        {
            db.set_sans_serif_family("Noto Sans");
        } else if db
            .faces()
            .any(|f| f.families.iter().any(|(name, _)| name == "DejaVu Sans"))
        {
            db.set_sans_serif_family("DejaVu Sans");
        } else {
            db.set_sans_serif_family("JetBrains Mono");
        }
        db.set_monospace_family("JetBrains Mono");
        db.set_serif_family("JetBrains Mono");
        db.set_cursive_family("JetBrains Mono");
        db.set_fantasy_family("JetBrains Mono");

        let font_system = FontSystem::new_with_locale_and_db("en-US".to_string(), db);
        Self {
            font_system,
            cache_dir,
            system_fonts_loaded: load_system,
            bundled_face_count,
            cached_face_count,
        }
    }

    /// Standard runtime font manager with system fonts + bundled fallbacks.
    pub fn with_system_fonts() -> Self {
        Self::new(true, None)
    }

    /// Offline deterministic font manager loading only bundled fallback fonts + optional cache dir.
    pub fn bundled_only(cache_dir: Option<PathBuf>) -> Self {
        Self::new(false, cache_dir)
    }

    /// Writes font bytes into the configured `cache_dir` and registers them immediately.
    pub fn cache_font_bytes(&mut self, filename: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
        let dir = self.cache_dir.clone().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "FontManager has no cache_dir configured",
            )
        })?;
        std::fs::create_dir_all(&dir)?;
        let safe_name = Path::new(filename)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("cached.ttf");
        let target = dir.join(safe_name);
        std::fs::write(&target, bytes)?;
        let before = self.font_system.db().len();
        self.font_system
            .db_mut()
            .load_font_source(Source::Binary(Arc::new(bytes.to_vec())));
        self.cached_face_count += self.font_system.db().len().saturating_sub(before);
        Ok(target)
    }

    pub fn font_system_mut(&mut self) -> &mut FontSystem {
        &mut self.font_system
    }

    pub fn face_count(&self) -> usize {
        self.font_system.db().len()
    }

    pub fn bundled_face_count(&self) -> usize {
        self.bundled_face_count
    }

    pub fn cached_face_count(&self) -> usize {
        self.cached_face_count
    }

    pub fn system_fonts_loaded(&self) -> bool {
        self.system_fonts_loaded
    }

    pub fn cache_dir(&self) -> Option<&Path> {
        self.cache_dir.as_deref()
    }

    pub fn has_family(&self, family: &str) -> bool {
        self.font_system
            .db()
            .faces()
            .any(|face| face.families.iter().any(|(name, _)| name == family))
    }

    pub fn has_italic_face(&self) -> bool {
        self.font_system.db().faces().any(|face| {
            matches!(
                face.style,
                cosmic_text::fontdb::Style::Italic | cosmic_text::fontdb::Style::Oblique
            )
        })
    }

    pub fn list_families(&self) -> Vec<String> {
        let mut set = BTreeSet::new();
        for face in self.font_system.db().faces() {
            for (name, _) in &face.families {
                set.insert(name.clone());
            }
        }
        set.into_iter().collect()
    }
}

fn load_fonts_from_dir(db: &mut Database, dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let before = db.len();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase);
        if matches!(ext.as_deref(), Some("ttf" | "otf" | "ttc")) {
            let _ = db.load_font_file(&path);
        }
    }
    db.len().saturating_sub(before)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_manager_loads_bundled_fallbacks_system_fonts_and_cache_dir() {
        let cache = std::env::temp_dir().join(format!("cut_gfx_font_cache_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&cache);
        std::fs::create_dir_all(&cache).unwrap();

        let mut fm = FontManager::bundled_only(Some(cache.clone()));
        assert!(fm.bundled_face_count() >= 2);
        assert!(fm.has_family("JetBrains Mono"));
        assert!(fm.has_family("Noto Sans Arabic"));
        assert_eq!(fm.cached_face_count(), 0);

        let saved = fm
            .cache_font_bytes("extra_mono.ttf", BUNDLED_LATIN_FONT_BYTES)
            .expect("cache font to disk");
        assert!(saved.exists());
        assert!(fm.cached_face_count() >= 1);

        // Reloading a fresh manager from the same cache dir discovers the cached font.
        let reloaded = FontManager::bundled_only(Some(cache.clone()));
        assert!(reloaded.cached_face_count() >= 1);

        // System manager discovers system fonts in addition to bundled fallbacks.
        let sys = FontManager::with_system_fonts();
        assert!(sys.system_fonts_loaded());
        assert!(sys.face_count() >= fm.bundled_face_count());
        assert!(!sys.list_families().is_empty());

        let _ = std::fs::remove_dir_all(&cache);
    }
}
