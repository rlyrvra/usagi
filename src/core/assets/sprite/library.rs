//! core/assets/sprite/library.rs (v1.3)
//!
//! Named `sprites/<name>.png` images, each at its own native dimensions rather
//! than the sheet's fixed grid. Reload is incremental: only changed mtimes
//! rebuild, and deleted files drop out.

use super::load_texture_and_pixels;
use crate::core::pixels::Pixels;
use crate::core::vfs::VirtualFs;
use sola_raylib::prelude::*;
use std::collections::HashMap;
use std::time::SystemTime;

/// One named image. Fields are public: the draw closures read `texture`
/// dimensions and the pixel readers sample `pixels` directly.
pub struct SpriteAsset {
    pub texture: Texture2D,
    pub pixels: Pixels,
}

impl SpriteAsset {
    pub fn width(&self) -> i32 {
        self.texture.width
    }

    pub fn height(&self) -> i32 {
        self.texture.height
    }
}

pub struct SpriteLibrary {
    sprites: HashMap<String, SpriteAsset>,
    manifest: HashMap<String, SystemTime>,
}

impl SpriteLibrary {
    pub fn empty() -> Self {
        Self {
            sprites: HashMap::new(),
            manifest: HashMap::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.sprites.is_empty()
    }

    pub fn load(rl: &mut RaylibHandle, thread: &RaylibThread, vfs: &dyn VirtualFs) -> Self {
        let mut sprites = HashMap::new();
        for stem in vfs.sprite_stems() {
            if let Some(bytes) = vfs.read_sprite(&stem)
                && let Some((texture, pixels)) = load_texture_and_pixels(rl, thread, &bytes)
            {
                sprites.insert(stem, SpriteAsset { texture, pixels });
            }
        }
        Self {
            sprites,
            manifest: vfs.sprite_manifest(),
        }
    }

    /// Incremental: only rebuilds sprites whose mtime changed, and drops
    /// sprites whose files were deleted.
    pub fn reload_if_changed(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn VirtualFs,
    ) -> bool {
        let new_manifest = vfs.sprite_manifest();
        if new_manifest == self.manifest {
            return false;
        }
        self.sprites
            .retain(|stem, _| new_manifest.contains_key(stem));
        for (stem, new_mtime) in &new_manifest {
            let should_load =
                !matches!(self.manifest.get(stem), Some(old_mtime) if old_mtime == new_mtime);
            if !should_load {
                continue;
            }
            match vfs
                .read_sprite(stem)
                .and_then(|bytes| load_texture_and_pixels(rl, thread, &bytes))
            {
                Some((texture, pixels)) => {
                    self.sprites
                        .insert(stem.clone(), SpriteAsset { texture, pixels });
                }
                None => {
                    self.sprites.remove(stem);
                }
            }
        }
        self.manifest = new_manifest;
        true
    }

    pub fn get(&self, name: &str) -> Option<&SpriteAsset> {
        self.sprites.get(name)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.sprites.contains_key(name)
    }

    pub fn len(&self) -> usize {
        self.sprites.len()
    }

    pub fn sorted_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.sprites.keys().cloned().collect();
        names.sort();
        names
    }
}
