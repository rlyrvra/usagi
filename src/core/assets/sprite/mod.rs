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
use sola_raylib::ffi;
use sola_raylib::prelude::*;

/// Conservative cross-platform ceiling for either sheet dimension. WebGL and
/// older GPUs commonly cap `GL_MAX_TEXTURE_SIZE` at 8192; past the limit an
/// upload clamps and samples black with no error.
///
/// sola-raylib-upstream: static guess. Replace with the real
/// `GL_MAX_TEXTURE_SIZE` once a release exposes a getter.
const MAX_SAFE_SPRITE_DIM: i32 = 8192;

/// Decodes PNG bytes into a raylib CPU image. Pure decode — stb, no GL
/// calls, no thread-affine state — so it runs either on the main thread or
/// on a decode worker (`threading.rs`). Errors come back as strings so the
/// main thread owns every `msg` log line.
pub(crate) fn decode_png(bytes: &[u8]) -> Result<Image, String> {
    Image::load_image_from_mem(".png", bytes).map_err(|e| format!("failed to decode png: {e}"))
}

/// A decoded CPU image handed from a decode worker back to the main thread.
///
/// raylib's `Image` is `!Send` because it owns a raw pixel pointer, but the
/// pixels are plain heap memory stb `malloc`ed with no thread-affine state —
/// no GL context, no TLS — so moving the owning pointer across threads is
/// sound as long as the upload and the free both happen on the receiving
/// (main) thread. `upload_image` is that thread: it reads the pixels for the
/// CPU mirror, uploads the GPU texture, and drops the `Image`, whose
/// `UnloadImage` free lands on the same main thread that drained the pool.
///
/// Produced on a worker via [`Image::to_raw`] (which forgets the wrapper, so
/// nothing is freed off-thread) and rebuilt on the main thread via
/// [`Image::from_raw`].
pub(crate) struct DecodedImage(ffi::Image);

// SAFETY: see the type docs — the only non-Send part is the owning pointer,
// and both its uses (pixel read + `UnloadImage`) run on the main thread.
unsafe impl Send for DecodedImage {}

impl DecodedImage {
    /// Rebuilds the raylib image on the receiving (main) thread.
    ///
    /// # Safety
    ///
    /// Call exactly once, on the main thread that drained
    /// `decode_parallel`; the pointer is uniquely owned until then.
    pub(crate) unsafe fn into_image(self) -> Image {
        // SAFETY: the caller guarantees this is the first and only rebuild,
        // on the main thread that drained the pool.
        unsafe { Image::from_raw(self.0) }
    }
}

/// Uploads a decoded image: dimension sanity warn, the CPU mirror that
/// backs `get_spr_px`, the GPU texture, and the POINT filter. GL calls and
/// engine logging — main thread only.
pub(crate) fn upload_image(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    image: Image,
) -> Option<(Texture2D, Pixels)> {
    if image.width > MAX_SAFE_SPRITE_DIM || image.height > MAX_SAFE_SPRITE_DIM {
        crate::msg::warn!(
            "png image is {}x{}; dimensions over {MAX_SAFE_SPRITE_DIM}px can exceed the GPU \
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

/// The per-image half of `upload_image`'s oversize warning, for the atlas
/// path (which mirrors the pixels without uploading the image itself).
pub(crate) fn warn_oversize(stem: &str, image: &Image) {
    if image.width > MAX_SAFE_SPRITE_DIM || image.height > MAX_SAFE_SPRITE_DIM {
        crate::msg::warn!(
            "sprite '{stem}' is {}x{}; dimensions over {MAX_SAFE_SPRITE_DIM}px can exceed the \
             GPU texture limit and render as black past that point (worse on web). \
             Reshape a very wide/tall sheet into a grid of rows.",
            image.width,
            image.height,
        );
    }
}

/// Uploads raw RGBA8 bytes as a POINT-filtered texture — one atlas page, one
/// oversize standalone, or one g3d texture. The CPU buffer goes in through
/// raylib's `MemAlloc` so the `Image` wrapper's `UnloadImage` free pairs
/// with its allocation. GL calls — main thread only.
pub(crate) fn upload_page_rgba(
    _rl: &mut RaylibHandle,
    thread: &RaylibThread,
    width: i32,
    height: i32,
    rgba: &[u8],
) -> Option<Texture2D> {
    // SAFETY: the setup path holds the GL context (Texture setup is main
    // thread + current context by the same contract as load_texture_from_image).
    let tex = unsafe { upload_page_rgba_raw(width, height, rgba) }?;
    // SAFETY: the raw texture's ownership moves into the wrapper, whose
    // Drop unloads it exactly once.
    let wrapped = unsafe { Texture2D::from_raw(tex) };
    wrapped.set_texture_filter(thread, TextureFilter::TEXTURE_FILTER_POINT);
    Some(wrapped)
}

/// The raw core of `upload_page_rgba` for call sites that hold no `rl`
/// handle but ARE inside a live draw pass (the g3d lazy textures): same
/// MemAlloc/Image/LoadTextureFromImage pairing, filter left to the caller.
///
/// # Safety
///
/// The GL context must be current (the caller is inside a render pass or on
/// the setup path). The returned raw texture is owned by the caller until
/// `Texture2D::from_raw` adopts it (its Drop unloads).
pub(crate) unsafe fn upload_page_rgba_raw(width: i32, height: i32, rgba: &[u8]) -> Option<ffi::Texture2D> {
    if width <= 0 || height <= 0 {
        crate::msg::err!("refusing to upload a {}x{} texture", width, height);
        return None;
    }
    let size = (width as usize) * (height as usize) * 4;
    if rgba.len() != size {
        crate::msg::err!(
            "texture upload needs {} bytes, got {}",
            size,
            rgba.len()
        );
        return None;
    }
    unsafe {
        let ptr = ffi::MemAlloc(size as u32);
        if ptr.is_null() {
            crate::msg::err!("out of memory uploading a {width}x{height} texture");
            return None;
        }
        std::ptr::copy_nonoverlapping(rgba.as_ptr(), ptr as *mut u8, size);
        let raw = ffi::Image {
            data: ptr,
            width,
            height,
            mipmaps: 1,
            format: ffi::PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8A8 as i32,
        };
        // LoadTextureFromImage copies to the GPU; UnloadImage then frees the
        // MemAlloc'd buffer — the exact allocation/free pairing.
        let texture = ffi::LoadTextureFromImage(raw);
        ffi::UnloadImage(raw);
        if texture.id == 0 {
            crate::msg::err!("failed to upload texture");
            return None;
        }
        Some(texture)
    }
}

fn load_texture_and_pixels(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    bytes: &[u8],
) -> Option<(Texture2D, Pixels)> {
    match decode_png(bytes) {
        Ok(image) => upload_image(rl, thread, image),
        Err(e) => {
            crate::msg::err!("{e}");
            None
        }
    }
}
