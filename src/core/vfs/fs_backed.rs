//! core/vfs/fs_backed.rs (v1.0)
//!
//! Disk backend: constructors, path helpers, and the `VirtualFs` impl.
//! Case-insensitive filesystem hits warn, because the exported bundle is a
//! case-sensitive map and the require would fail there.

use super::safe_path::{module_candidates, safe_rel_path};
use super::walk::{freshest_lua_mtime_under, on_disk_case};
use super::{FsBacked, MUSIC_EXTS, VirtualFs, is_meta_chunk};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

impl FsBacked {
    pub fn from_script_path(script_path: &Path) -> Self {
        // `Path::parent` of a bare filename returns `Some("")`, not `None`,
        // and an empty path can't be `read_dir`'d — treat it as "." or the
        // live-reload walk silently fails.
        let root = match script_path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => PathBuf::from("."),
        };
        let script_filename = script_path
            .file_name()
            .and_then(|n| n.to_str())
            .map(String::from);
        Self {
            root,
            script_filename,
        }
    }

    pub fn from_project_dir(root: PathBuf) -> Self {
        Self {
            root,
            script_filename: None,
        }
    }

    fn script_path(&self) -> Option<PathBuf> {
        self.script_filename.as_deref().map(|n| self.root.join(n))
    }

    fn sprites_path(&self) -> PathBuf {
        self.root.join("sprites.png")
    }

    fn sprites_dir(&self) -> PathBuf {
        self.root.join("sprites")
    }

    fn palette_path(&self) -> PathBuf {
        self.root.join("palette.png")
    }

    fn sfx_dir(&self) -> PathBuf {
        self.root.join("sfx")
    }

    fn music_dir(&self) -> PathBuf {
        self.root.join("music")
    }

    fn data_dir(&self) -> PathBuf {
        self.root.join("data")
    }
}

impl VirtualFs for FsBacked {
    fn script_name(&self) -> String {
        self.script_path()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "<no script>".to_string())
    }

    fn read_script(&self) -> Option<Vec<u8>> {
        std::fs::read(self.script_path()?).ok()
    }

    fn read_sprites(&self) -> Option<Vec<u8>> {
        std::fs::read(self.sprites_path()).ok()
    }

    fn sprites_mtime(&self) -> Option<SystemTime> {
        std::fs::metadata(self.sprites_path())
            .and_then(|m| m.modified())
            .ok()
    }

    fn sprite_stems(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.sprites_dir()) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) != Some("png") {
                    return None;
                }
                p.file_stem().and_then(|s| s.to_str()).map(String::from)
            })
            .collect()
    }

    fn read_sprite(&self, stem: &str) -> Option<Vec<u8>> {
        if stem.is_empty() || stem.contains('/') || stem.contains('\\') || stem.contains("..") {
            return None;
        }
        std::fs::read(self.sprites_dir().join(format!("{stem}.png"))).ok()
    }

    fn sprite_manifest(&self) -> HashMap<String, SystemTime> {
        let Ok(entries) = std::fs::read_dir(self.sprites_dir()) else {
            return HashMap::new();
        };
        let mut out = HashMap::new();
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) != Some("png") {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(mtime) = entry.metadata().and_then(|m| m.modified()) else {
                continue;
            };
            out.insert(stem.to_string(), mtime);
        }
        out
    }

    fn read_palette(&self) -> Option<Vec<u8>> {
        std::fs::read(self.palette_path()).ok()
    }

    fn palette_mtime(&self) -> Option<SystemTime> {
        std::fs::metadata(self.palette_path())
            .and_then(|m| m.modified())
            .ok()
    }

    fn sfx_stems(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.sfx_dir()) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) != Some("wav") {
                    return None;
                }
                p.file_stem().and_then(|s| s.to_str()).map(String::from)
            })
            .collect()
    }

    // TODO(refactor, not-a-bug-fix): read_sfx/read_music lack read_sprite's
    // stem guard; callers only pass listed stems today, so behavior is kept.
    fn read_sfx(&self, stem: &str) -> Option<Vec<u8>> {
        std::fs::read(self.sfx_dir().join(format!("{stem}.wav"))).ok()
    }

    fn sfx_manifest(&self) -> HashMap<String, SystemTime> {
        let Ok(entries) = std::fs::read_dir(self.sfx_dir()) else {
            return HashMap::new();
        };
        let mut out = HashMap::new();
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) != Some("wav") {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(mtime) = entry.metadata().and_then(|m| m.modified()) else {
                continue;
            };
            out.insert(stem.to_string(), mtime);
        }
        out
    }

    fn music_entries(&self) -> Vec<(String, String)> {
        let Ok(entries) = std::fs::read_dir(self.music_dir()) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let ext = p
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(str::to_ascii_lowercase)?;
                if !MUSIC_EXTS.contains(&ext.as_str()) {
                    return None;
                }
                let stem = p.file_stem().and_then(|s| s.to_str())?.to_string();
                Some((stem, ext))
            })
            .collect()
    }

    fn read_music(&self, stem: &str, ext: &str) -> Option<Vec<u8>> {
        std::fs::read(self.music_dir().join(format!("{stem}.{ext}"))).ok()
    }

    fn music_manifest(&self) -> HashMap<String, SystemTime> {
        let Ok(entries) = std::fs::read_dir(self.music_dir()) else {
            return HashMap::new();
        };
        let mut out = HashMap::new();
        for entry in entries.flatten() {
            let p = entry.path();
            let Some(ext) = p
                .extension()
                .and_then(|s| s.to_str())
                .map(str::to_ascii_lowercase)
            else {
                continue;
            };
            if !MUSIC_EXTS.contains(&ext.as_str()) {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(mtime) = entry.metadata().and_then(|m| m.modified()) else {
                continue;
            };
            out.insert(stem.to_string(), mtime);
        }
        out
    }

    fn read_module(&self, mod_name: &str) -> Option<(Vec<u8>, String)> {
        let candidates = module_candidates(mod_name)?;
        for rel in candidates {
            let full = self.root.join(&rel);
            if let Ok(bytes) = std::fs::read(&full) {
                if is_meta_chunk(&bytes) {
                    return None;
                }
                if let Some(actual) = on_disk_case(&self.root, &rel) {
                    crate::msg::warn!(
                        "require(\"{mod_name}\") only resolved because this filesystem ignores case; the file is actually \"{actual}\". Fix the case, it will fail to load once exported."
                    );
                }
                return Some((bytes, full.to_string_lossy().into_owned()));
            }
        }
        None
    }

    fn module_mtime(&self, mod_name: &str) -> Option<SystemTime> {
        let candidates = module_candidates(mod_name)?;
        for rel in candidates {
            let full = self.root.join(&rel);
            if let Ok(t) = std::fs::metadata(&full).and_then(|m| m.modified()) {
                return Some(t);
            }
        }
        None
    }

    fn read_file(&self, rel: &str) -> Option<Vec<u8>> {
        if !safe_rel_path(rel) {
            return None;
        }
        std::fs::read(self.root.join(rel)).ok()
    }

    fn file_mtime(&self, rel: &str) -> Option<SystemTime> {
        if !safe_rel_path(rel) {
            return None;
        }
        std::fs::metadata(self.root.join(rel))
            .and_then(|m| m.modified())
            .ok()
    }

    fn supports_reload(&self) -> bool {
        true
    }

    fn freshest_lua_mtime(&self) -> Option<SystemTime> {
        freshest_lua_mtime_under(&self.root)
    }

    fn freshest_data_mtime(&self) -> Option<SystemTime> {
        let mut newest: Option<SystemTime> = None;
        super::walk::for_each_data_file(&self.data_dir(), |entry, _rel| {
            let Ok(t) = entry.metadata().and_then(|m| m.modified()) else {
                return;
            };
            newest = Some(match newest {
                Some(prev) => prev.max(t),
                None => t,
            });
        });
        newest
    }

    /// Mirrors `export::path_name_hint`: `main.lua` → parent dir name, else
    /// file stem. Keeps runtime saves and export identity on one fallback.
    fn project_name_hint(&self) -> Option<String> {
        if let Some(name) = self.script_filename.as_deref() {
            let stem = std::path::Path::new(name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("game");
            if stem == "main" {
                self.root
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(String::from)
            } else {
                Some(stem.to_string())
            }
        } else {
            self.root
                .file_name()
                .and_then(|s| s.to_str())
                .map(String::from)
        }
    }
}
