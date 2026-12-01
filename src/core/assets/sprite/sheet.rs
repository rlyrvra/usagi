//! core/assets/sprite/sheet.rs (v1.1)
//!
//! `sprites.png` as a fixed grid. One mtime covers the whole sheet, so reload
//! replaces both the texture and the CPU mirror together.

use super::load_texture_and_pixels;
use crate::core::pixels::Pixels;
use crate::core::vfs::VirtualFs;
use sola_raylib::prelude::*;
use std::time::SystemTime;

pub struct SpriteSheet {
    pub texture: Option<Texture2D>,
    pub pixels: Option<Pixels>,
    mtime: Option<SystemTime>,
}

impl SpriteSheet {
    pub fn load(rl: &mut RaylibHandle, thread: &RaylibThread, vfs: &dyn VirtualFs) -> Self {
        let (texture, pixels) = match vfs
            .read_sprites()
            .and_then(|bytes| load_texture_and_pixels(rl, thread, &bytes))
        {
            Some((t, p)) => (Some(t), Some(p)),
            None => (None, None),
        };
        Self {
            texture,
            pixels,
            mtime: vfs.sprites_mtime(),
        }
    }

    pub fn reload_if_changed(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn VirtualFs,
    ) -> bool {
        let new_mtime = vfs.sprites_mtime();
        if new_mtime == self.mtime {
            return false;
        }
        self.mtime = new_mtime;
        let (texture, pixels) = match vfs
            .read_sprites()
            .and_then(|bytes| load_texture_and_pixels(rl, thread, &bytes))
        {
            Some((t, p)) => (Some(t), Some(p)),
            None => (None, None),
        };
        self.texture = texture;
        self.pixels = pixels;
        true
    }

    pub fn texture(&self) -> Option<&Texture2D> {
        self.texture.as_ref()
    }

    pub fn pixels(&self) -> Option<&Pixels> {
        self.pixels.as_ref()
    }
}
