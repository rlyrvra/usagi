//! core/assets/sprite/library.rs (v1.3)
//!
//! Named `sprites/<name>.png` images, each at its own native dimensions rather
//! than the sheet's fixed grid. Reload is incremental: only changed mtimes
//! rebuild, and deleted files drop out.

use super::{DecodedImage, decode_png, upload_image};
use crate::core::assets::threading::decode_parallel;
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
        // Read every sprite's bytes on the main thread, decode them across
        // the worker pool (`threading.rs`), then upload on the main thread.
        // Boot is the one place every image decodes back to back, so the
        // wall-clock win is roughly largest_decode x instead of their sum
        // when threads are available; with none (no SharedArrayBuffer, or
        // a native single-core box) the helper runs jobs inline in order —
        // the exact pre-pthreads path. GL upload stays main-thread.
        let decoded = decode_parallel(
            vfs.sprite_stems()
                .into_iter()
                .filter_map(|stem| vfs.read_sprite(&stem).map(|bytes| (stem, bytes)))
                .map(|(stem, bytes)| {
                    move || {
                        // Decode on the worker, then detach the raylib
                        // wrapper (`to_raw` forgets it) and cross the pool
                        // boundary inside the `Send` carrier — the raw
                        // pixel pointer is re-owned on the main thread by
                        // `into_image`, right before its upload.
                        let image = decode_png(&bytes).map(|img| DecodedImage(img.to_raw()));
                        (stem, image)
                    }
                })
                .collect(),
        );
        let mut sprites = HashMap::new();
        for (stem, decoded) in decoded {
            match decoded {
                Ok(decoded) => {
                    // SAFETY: first and only rebuild of this carrier, on
                    // the main thread that drained the pool.
                    let image = unsafe { decoded.into_image() };
                    if let Some((texture, pixels)) = upload_image(rl, thread, image) {
                        sprites.insert(stem, SpriteAsset { texture, pixels });
                    }
                }
                Err(e) => crate::msg::err!("{e}"),
            }
        }
        Self {
            sprites,
            manifest: vfs.sprite_manifest(),
        }
    }

    /// Incremental: only rebuilds sprites whose mtime changed, and drops
    /// sprites whose files were deleted. Changed sprites decode across the
    /// worker pool (`threading.rs`) before the main-thread uploads, same
    /// split as `load`.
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
        let changed: Vec<String> = new_manifest
            .iter()
            .filter_map(|(stem, mtime)| {
                let changed = !matches!(self.manifest.get(stem), Some(old) if *old == *mtime);
                changed.then(|| stem.clone())
            })
            .collect();
        let decoded = decode_parallel(
            changed
                .into_iter()
                .filter_map(|stem| vfs.read_sprite(&stem).map(|bytes| (stem, bytes)))
                .map(|(stem, bytes)| {
                    move || {
                        // Same split as `load`: worker decode, `Send`
                        // carrier across the pool boundary, main-thread
                        // re-own and upload.
                        let image = decode_png(&bytes).map(|img| DecodedImage(img.to_raw()));
                        (stem, image)
                    }
                })
                .collect(),
        );
        for (stem, decoded) in decoded {
            match decoded
                .ok()
                .map(|decoded| {
                    // SAFETY: first and only rebuild of this carrier, on
                    // the main thread that drained the pool.
                    unsafe { decoded.into_image() }
                })
                .and_then(|image| upload_image(rl, thread, image))
            {
                Some((texture, pixels)) => {
                    self.sprites.insert(stem, SpriteAsset { texture, pixels });
                }
                None => {
                    self.sprites.remove(&stem);
                }
            }
        }
        self.manifest = new_manifest;
        true
    }

    pub fn get(&self, name: &str) -> Option<&SpriteAsset> {
        self.sprites.get(name)
    }

    /// Mutable iteration over every named image — the palette theme re-bake
    /// (core/recolor `apply_theme`) walks all assets in one pass. Field is
    /// private so callers go through this instead of touching the map.
    pub fn assets_mut(&mut self) -> impl Iterator<Item = (&String, &mut SpriteAsset)> {
        self.sprites.iter_mut()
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
