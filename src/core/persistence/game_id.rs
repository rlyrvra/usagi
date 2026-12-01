//! core/persistence/game_id.rs (v3.0)
//!
//! The persistence namespace. One resolved string keys save data, settings,
//! keymap, pad map, capture filenames, and the macOS CFBundleIdentifier.
//!
//! Fallback chain, first match wins:
//! 1. explicit `game_id`, validated by `save::validate_game_id`
//! 2. `com.usagiengine.<sanitized-name-hint>`
//! 3. `com.usagiengine.auto<16 hex of bundle hash>`
//! 4. `com.usagiengine.unknown`
//!
//! Invariants:
//! - An ill-formed explicit id falls through rather than erroring.
//! - Layer 2 is stable only while the project name is stable: renaming a
//!   project without an explicit `game_id` orphans its saves.
//! - Layer 3 changes when bundle bytes change, so it is a last resort, not a
//!   durable identity.
//! - The resolved string is always filesystem-safe, so `short_name()` needs
//!   no further sanitization.
//! - Hash input is `Bundle::serialize`, which sorts keys — identical content
//!   hashes identically regardless of insertion order.

use crate::bundle::Bundle;
use crate::save::validate_game_id;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GameId(String);

impl GameId {
    pub fn resolve(
        explicit: Option<&str>,
        name_hint: Option<&str>,
        bundle: Option<&Bundle>,
    ) -> Self {
        if let Some(id) = from_explicit(explicit) {
            return Self(id);
        }
        if let Some(id) = name_hint.and_then(from_name) {
            return Self(id);
        }
        if let Some(b) = bundle {
            return Self(from_bundle_hash(b));
        }
        Self("com.usagiengine.unknown".to_string())
    }

    /// Wraps an already-validated id without running the fallback chain. For
    /// tools that want "use this or report no valid id" rather than a sentinel.
    pub fn try_from_explicit(id: &str) -> Option<Self> {
        validate_game_id(id).ok()?;
        Some(Self(id.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Last dot segment, for capture filename prefixes. The `unknown` sentinel
    /// reads better as `usagi` in a filename.
    pub fn short_name(&self) -> &str {
        let last = self.0.rsplit('.').next().unwrap_or("");
        if last.is_empty() || last == "unknown" {
            "usagi"
        } else {
            last
        }
    }
}

impl AsRef<str> for GameId {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl std::fmt::Display for GameId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Takes a pre-read `Config` so export doesn't spin up a second throwaway VM
/// just for this field.
#[cfg(not(target_os = "emscripten"))]
pub fn resolve_for_export(config: &crate::config::Config, name: &str, bundle: &Bundle) -> GameId {
    GameId::resolve(config.game_id.as_deref(), Some(name), Some(bundle))
}

fn from_explicit(id: Option<&str>) -> Option<String> {
    let id = id?;
    validate_game_id(id).ok()?;
    Some(id.to_string())
}

/// `None` when sanitization empties the name, so the caller drops to the hash.
fn from_name(name: &str) -> Option<String> {
    let s = sanitize(name);
    if s.is_empty() {
        None
    } else {
        Some(format!("com.usagiengine.{s}"))
    }
}

/// 8 bytes / 16 hex chars. The `auto` prefix keeps the last segment starting
/// with a letter, which Apple recommends for identifier segments.
fn from_bundle_hash(bundle: &Bundle) -> String {
    let mut buf = Vec::new();
    // Writing into a Vec is infallible in practice; on Err we still want a
    // usable id, so fall through with the partial buffer rather than panic.
    let _ = bundle.serialize(&mut buf);
    let digest = Sha256::digest(&buf);
    let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("com.usagiengine.auto{hex}")
}

/// Lowercase, non-`[a-z0-9-_]` becomes `-`, then trim leading/trailing `-`/`_`.
/// Public because directory naming uses it where the full resolver isn't right.
pub fn sanitize(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            let lower = c.to_ascii_lowercase();
            if lower.is_ascii_alphanumeric() || lower == '-' || lower == '_' {
                lower
            } else {
                '-'
            }
        })
        .collect();
    s.trim_matches(|c: char| c == '-' || c == '_').to_string()
}

#[cfg(test)]
mod tests;
