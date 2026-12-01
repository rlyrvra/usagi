//! core/persistence/project_name.rs (v3.0)
//!
//! Two renderings of one project name: `display()` is the verbatim user
//! string (window title, macOS `.app` directory, Info.plist *Name keys);
//! `slug()` is ASCII kebab-case (archive filenames, exe names, bundle
//! binary). Source of truth is the configured name, with the caller's
//! path-derived hint as fallback.
//!
//! The slug falls back independently of the display: a name with no
//! slugable chars (all non-ASCII / punctuation) keeps its pretty display
//! but takes the hint's slug, then `FALLBACK_SLUG`.

const FALLBACK_DISPLAY: &str = "Usagi";
const FALLBACK_SLUG: &str = "game";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectName {
    display: String,
    slug: String,
}

impl ProjectName {
    /// Order: explicit configured name → path-derived hint → engine defaults.
    pub fn resolve(config_name: Option<&str>, fallback_hint: Option<&str>) -> Self {
        let configured = config_name.map(str::trim).filter(|s| !s.is_empty());
        let hint = fallback_hint.map(str::trim).filter(|s| !s.is_empty());
        let display = configured
            .or(hint)
            .map(String::from)
            .unwrap_or_else(|| FALLBACK_DISPLAY.to_string());
        // Slug from the display first; if that has nothing slug-able
        // (all non-ASCII, all punctuation), fall through to the hint,
        // then to FALLBACK_SLUG.
        let slug = slugify(&display)
            .or_else(|| hint.and_then(slugify))
            .unwrap_or_else(|| FALLBACK_SLUG.to_string());
        Self { display, slug }
    }

    pub fn display(&self) -> &str {
        &self.display
    }

    pub fn slug(&self) -> &str {
        &self.slug
    }
}

/// Lowercase ASCII kebab-case. Non-alphanumeric and non-ASCII chars are
/// separators; runs collapse; ends are trimmed. `None` when nothing
/// alphanumeric survives.
fn slugify(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut prev_dash = true;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            for c in ch.to_lowercase() {
                out.push(c);
            }
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[cfg(test)]
mod tests;
