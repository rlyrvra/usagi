//! core/assets/sprite/mod.rs (v1.1)
//!
//! Shared decode path for the sheet and the named-image library. One decode
//! feeds both the GPU upload and the CPU mirror, so `gfx.get_spr_px` is
//! guaranteed to match what was uploaded.

mod library;
mod sheet;

pub use library::{SpriteAsset, SpriteLibrary};
pub use sheet::SpriteSheet;

use crate::core::pixels::Pixels;
use sola_raylib::prelude::*;

/// Conservative cross-platform ceiling for either sheet dimension. WebGL and
/// older GPUs commonly cap `GL_MAX_TEXTURE_SIZE` at 8192; past the limit an
/// upload clamps and samples black with no error.
///
/// sola-raylib-upstream: static guess. Replace with the real
/// `GL_MAX_TEXTURE_SIZE` once a release exposes a getter.
const MAX_SAFE_SPRITE_DIM: i32 = 8192;

fn load_texture_and_pixels(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    bytes: &[u8],
) -> Option<(Texture2D, Pixels)> {
    let image = Image::load_image_from_mem(".png", bytes)
        .map_err(|e| crate::msg::err!("failed to decode sprites.png: {e}"))
        .ok()?;
    if image.width > MAX_SAFE_SPRITE_DIM || image.height > MAX_SAFE_SPRITE_DIM {
        crate::msg::warn!(
            "sprites.png is {}x{}; dimensions over {MAX_SAFE_SPRITE_DIM}px can exceed the GPU \
             texture limit and render as black past that point (worse on web). \
             Reshape a very wide/tall sheet into a grid of rows.",
            image.width,
            image.height,
        );
    }
    let pixels = Pixels::from_image(&image);
    let texture = rl
        .load_texture_from_image(thread, &image)
        .map_err(|e| crate::msg::err!("failed to upload sprite texture: {e}"))
        .ok()?;
    texture.set_texture_filter(thread, TextureFilter::TEXTURE_FILTER_POINT);
    Some((texture, pixels))
}
