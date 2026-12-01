//! core/vfs/bundle_backed.rs (v1.0)
//!
//! Immutable in-memory backend. All mtimes are None, so reload checks no-op.
//! Meta stubs were already excluded at bundle build time; no re-check here.

use super::safe_path::{module_candidates, safe_rel_path};
use super::{Bundle, MUSIC_EXTS, VirtualFs};
use std::collections::HashMap;
use std::time::SystemTime;

pub struct BundleBacked {
    bundle: Bundle,
}

impl BundleBacked {
    pub fn new(bundle: Bundle) -> Self {
        Self { bundle }
    }
}

impl VirtualFs for BundleBacked {
    fn script_name(&self) -> String {
        "main.lua".to_string()
    }

    fn read_script(&self) -> Option<Vec<u8>> {
        self.bundle.get("main.lua").map(<[u8]>::to_vec)
    }

    fn read_sprites(&self) -> Option<Vec<u8>> {
        self.bundle.get("sprites.png").map(<[u8]>::to_vec)
    }

    fn sprites_mtime(&self) -> Option<SystemTime> {
        None
    }

    fn sprite_stems(&self) -> Vec<String> {
        self.bundle
            .names()
            .filter_map(|name| {
                name.strip_prefix("sprites/")
                    .and_then(|f| f.strip_suffix(".png"))
                    .map(String::from)
            })
            .collect()
    }

    fn read_sprite(&self, stem: &str) -> Option<Vec<u8>> {
        if stem.is_empty() || stem.contains('/') || stem.contains('\\') || stem.contains("..") {
            return None;
        }
        self.bundle
            .get(&format!("sprites/{stem}.png"))
            .map(<[u8]>::to_vec)
    }

    fn sprite_manifest(&self) -> HashMap<String, SystemTime> {
        HashMap::new()
    }

    fn read_palette(&self) -> Option<Vec<u8>> {
        self.bundle.get("palette.png").map(<[u8]>::to_vec)
    }

    fn palette_mtime(&self) -> Option<SystemTime> {
        None
    }

    fn sfx_stems(&self) -> Vec<String> {
        self.bundle
            .names()
            .filter_map(|name| {
                name.strip_prefix("sfx/")
                    .and_then(|f| f.strip_suffix(".wav"))
                    .map(String::from)
            })
            .collect()
    }

    fn read_sfx(&self, stem: &str) -> Option<Vec<u8>> {
        self.bundle
            .get(&format!("sfx/{stem}.wav"))
            .map(<[u8]>::to_vec)
    }

    fn sfx_manifest(&self) -> HashMap<String, SystemTime> {
        HashMap::new()
    }

    fn music_entries(&self) -> Vec<(String, String)> {
        self.bundle
            .names()
            .filter_map(|name| {
                let rel = name.strip_prefix("music/")?;
                let dot = rel.rfind('.')?;
                let stem = &rel[..dot];
                let ext = rel[dot + 1..].to_ascii_lowercase();
                if !MUSIC_EXTS.contains(&ext.as_str()) {
                    return None;
                }
                Some((stem.to_string(), ext))
            })
            .collect()
    }

    fn read_music(&self, stem: &str, ext: &str) -> Option<Vec<u8>> {
        self.bundle
            .get(&format!("music/{stem}.{ext}"))
            .map(<[u8]>::to_vec)
    }

    fn music_manifest(&self) -> HashMap<String, SystemTime> {
        HashMap::new()
    }

    fn read_module(&self, mod_name: &str) -> Option<(Vec<u8>, String)> {
        let candidates = module_candidates(mod_name)?;
        for rel in candidates {
            if let Some(bytes) = self.bundle.get(&rel) {
                return Some((bytes.to_vec(), rel));
            }
        }
        None
    }

    fn read_file(&self, rel: &str) -> Option<Vec<u8>> {
        if !safe_rel_path(rel) {
            return None;
        }
        self.bundle.get(rel).map(<[u8]>::to_vec)
    }

    fn supports_reload(&self) -> bool {
        false
    }

    fn as_bundle(&self) -> Option<&Bundle> {
        Some(&self.bundle)
    }
}
