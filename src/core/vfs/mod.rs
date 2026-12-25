//! core/vfs/mod.rs (v3.2)
//!
//! Asset boundary: every read goes through `VirtualFs`, so disk projects and
//! fused bundles are indistinguishable downstream. Paths are slash-relative;
//! `FsBacked` has mtimes, `BundleBacked` is immutable.
//!
//! Layout: the trait and shared guards live here; backends, walkers, and path
//! validation live in the concern files. `FsBacked`'s struct stays here so its
//! private fields remain reachable to the tests without visibility widening
//! (same ruling as `core/input`'s `InputState`).

pub mod bundle;
mod bundle_backed;
mod fs_backed;
mod safe_path;
mod walk;
// The re-export only has a consumer on the desktop targets (session/reload's
// watcher); the bundle-backed targets import the walkers through super::walk
// directly, so the un-gated re-export warns there.
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
pub(crate) use walk::{for_each_data_file, for_each_lua_file};

pub use bundle::Bundle;
pub use bundle_backed::BundleBacked;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Recognized `music/` extensions. OGG is the safest shipping format: the
/// emscripten build explicitly enables its decoder.
pub(crate) const MUSIC_EXTS: &[&str] = &["ogg", "mp3", "wav", "flac"];

pub trait VirtualFs {
    /// Chunk name used in Lua stack traces and error messages.
    fn script_name(&self) -> String;
    fn read_script(&self) -> Option<Vec<u8>>;
    fn read_sprites(&self) -> Option<Vec<u8>>;
    fn sprites_mtime(&self) -> Option<SystemTime>;
    fn sprite_stems(&self) -> Vec<String>;
    fn read_sprite(&self, stem: &str) -> Option<Vec<u8>>;
    fn sprite_manifest(&self) -> HashMap<String, SystemTime>;
    /// Optional `palette.png`, read row-major at any rectangular size.
    fn read_palette(&self) -> Option<Vec<u8>>;
    fn palette_mtime(&self) -> Option<SystemTime>;
    fn sfx_stems(&self) -> Vec<String>;
    fn read_sfx(&self, stem: &str) -> Option<Vec<u8>>;
    fn sfx_manifest(&self) -> HashMap<String, SystemTime>;
    /// `(stem, lowercased ext)` for every recognized `music/` file.
    fn music_entries(&self) -> Vec<(String, String)>;
    fn read_music(&self, stem: &str, ext: &str) -> Option<Vec<u8>>;
    fn music_manifest(&self) -> HashMap<String, SystemTime>;
    /// Dotted module name → `(bytes, chunk_name)`; tries `name.lua` then
    /// `name/init.lua`. None for invalid names, meta stubs, or misses.
    fn read_module(&self, mod_name: &str) -> Option<(Vec<u8>, String)>;
    /// Chunk name a compile check must use for a slash-relative path so its
    /// error points at the same file and line a require-time error would.
    /// Default: the relative path itself (bundle backends never compile-
    /// check, so only disk builds override this).
    fn chunk_name_for(&self, rel: &str) -> String {
        rel.to_string()
    }
    /// Mtime of the file `read_module` would read; None on bundle backends.
    fn module_mtime(&self, _mod_name: &str) -> Option<SystemTime> {
        None
    }
    /// Slash-relative read under the project root; traversal rejected.
    fn read_file(&self, rel: &str) -> Option<Vec<u8>>;
    fn file_mtime(&self, _rel: &str) -> Option<SystemTime> {
        None
    }
    /// Dev-only write under the project root (`usagi.write_json` /
    /// `usagi.write_text`, docs/0108 E2.2). Default: refused. Bundles are
    /// immutable and web/Android have no project dir, so every backend that
    /// cannot honor a write keeps this default and the API errors at the
    /// Lua boundary; only the disk backend overrides it. New backends opt
    /// IN to writes — they never inherit them.
    fn write_file(&self, _rel: &str, _bytes: &[u8]) -> Result<(), String> {
        Err(
            "writes are not supported on this target (bundled/web builds have no project dir)"
                .to_string(),
        )
    }
    /// Directory to recursively watch for hot-reload events, or None for
    /// backends without a filesystem. Default None — `maybe_reload_assets`
    /// early-returns when this is None, so non-Fs backends silently skip
    /// reload even when `supports_reload` were true.
    fn watch_root(&self) -> Option<&Path> {
        None
    }
    fn supports_reload(&self) -> bool;
    /// Directory/script-stem hint for the `game_id` fallback; None on bundles.
    fn project_name_hint(&self) -> Option<String> {
        None
    }
    /// The backing bundle, for the `game_id` hash fallback.
    fn as_bundle(&self) -> Option<&Bundle> {
        None
    }
}

/// True when the first non-blank line carries the LSP `---@meta` marker.
/// Such files must never execute or ship: they would clobber engine globals.
pub(crate) fn is_meta_chunk(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(256)];
    let s = std::str::from_utf8(head).unwrap_or("");
    for line in s.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        return trimmed.starts_with("---@meta");
    }
    false
}

/// Disk-backed vfs. `root` holds `sprites.png`, `sfx/`, etc.;
/// `script_filename` is None for asset-only browsing (the tools window).
#[derive(Clone)]
pub struct FsBacked {
    root: PathBuf,
    script_filename: Option<String>,
}

#[cfg(test)]
mod tests;
