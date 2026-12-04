//! core/platform/icon.rs (v3.1)
//!
//! Window icon at runtime, plus ICNS generation for `usagi export --target macos`.
//! Games override the default via `icon = N` (1-based `sprites.png` tile, same
//! indexing as `gfx.spr`); the same value feeds the macOS bundle icon.
//!
//! Platform rules:
//! - emscripten: no-op everywhere. The browser tab uses an HTML favicon.
//! - macOS: `apply_multires` is a no-op. Cocoa ignores per-window icons and
//!   `SetWindowIcons` only emits a GLFW warning. The `.app`'s
//!   `Resources/AppIcon.icns` is the supported path.
//! - Linux/Windows: nearest-neighbor upscales of the 16x16 source at several
//!   sizes; the WM picks the closest match.
//!
//! Any failure to resolve a configured tile falls back to the embedded default
//! silently — a bad icon index must never refuse to open a window.
//!
//! Kept whole by ruling: the runtime `apply*` half and the export-only ICNS half
//! share `slice_sprite_tile`, `image_to_rgba`, and `scale_nearest`, so splitting
//! them would cost three visibility widenings and a split test module. The
//! export half depends only on `config` and `vfs`, so `core` stays acyclic.

use sola_raylib::prelude::*;

/// Embedded 16x16 default. Public so export can hand the same bytes to the
/// ICNS encoder.
pub const ICON_PNG: &[u8] = include_bytes!("../../../assets/icon.png");

pub fn apply(rl: &mut RaylibHandle) {
    #[cfg(target_os = "emscripten")]
    let _ = rl;
    #[cfg(not(target_os = "emscripten"))]
    match Image::load_image_from_mem(".png", ICON_PNG) {
        Ok(image) => apply_multires(rl, &image),
        Err(e) => crate::msg::err!("failed to decode icon.png: {e}"),
    }
}

/// Falls back to the embedded default when the index is out of range, the
/// sheet won't decode, or its dimensions aren't a multiple of `sprite_size`.
pub fn apply_from_sprites(
    rl: &mut RaylibHandle,
    sprites_bytes: &[u8],
    index: u32,
    sprite_size: i32,
) {
    #[cfg(target_os = "emscripten")]
    {
        let _ = (rl, sprites_bytes, index, sprite_size);
        return;
    }
    #[cfg(not(target_os = "emscripten"))]
    {
        let Some(tile) = slice_sprite_tile(sprites_bytes, index, sprite_size) else {
            apply(rl);
            return;
        };
        apply_multires(rl, &tile);
    }
}

/// Sizes shipped to the WM. Excluded on macOS, where the const would be dead.
#[cfg(all(not(target_os = "emscripten"), not(target_os = "macos")))]
const ICON_RES_PX: &[u32] = &[16, 32, 48, 64, 128, 256];

/// GLFW copies pixel data during `SetWindowIcons`, so the scaled buffers can
/// drop on return.
#[cfg(not(target_os = "emscripten"))]
fn apply_multires(rl: &mut RaylibHandle, src: &Image) {
    #[cfg(target_os = "macos")]
    {
        let _ = (rl, src);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let src_w = src.width() as u32;
        let src_h = src.height() as u32;
        if src_w == 0 || src_h == 0 {
            return;
        }
        let src_rgba = image_to_rgba(src);
        let mut buffers: Vec<Vec<u8>> = ICON_RES_PX
            .iter()
            .map(|&size| scale_nearest(&src_rgba, src_w, src_h, size, size))
            .collect();
        let mut images: Vec<sola_raylib::ffi::Image> = buffers
            .iter_mut()
            .zip(ICON_RES_PX.iter())
            .map(|(buf, &size)| sola_raylib::ffi::Image {
                data: buf.as_mut_ptr().cast(),
                width: size as i32,
                height: size as i32,
                mipmaps: 1,
                format: sola_raylib::ffi::PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8A8 as i32,
            })
            .collect();
        rl.set_window_icons(&mut images);
    }
}

/// Row-major 1-based tile extraction, matching `gfx.spr`. `None` on any miss.
#[cfg(not(target_os = "emscripten"))]
fn slice_sprite_tile(sprites_bytes: &[u8], index: u32, sprite_size: i32) -> Option<Image> {
    if index < 1 || sprite_size < 1 {
        return None;
    }
    let full = Image::load_image_from_mem(".png", sprites_bytes).ok()?;
    let cols = full.width() / sprite_size;
    let rows = full.height() / sprite_size;
    if cols <= 0 || rows <= 0 {
        return None;
    }
    let total = (cols * rows) as u32;
    if index > total {
        return None;
    }
    let zero = (index - 1) as i32;
    let x = (zero % cols) * sprite_size;
    let y = (zero / cols) * sprite_size;
    Some(full.from_image(Rectangle {
        x: x as f32,
        y: y as f32,
        width: sprite_size as f32,
        height: sprite_size as f32,
    }))
}

#[cfg(not(target_os = "emscripten"))]
pub fn resolve_icns_for_export(
    config: &crate::config::Config,
    script_path: &std::path::Path,
) -> std::io::Result<Vec<u8>> {
    let source = sprite_icon_source(config, script_path)
        .or_else(|| Image::load_image_from_mem(".png", ICON_PNG).ok())
        .ok_or_else(|| std::io::Error::other("no usable icon source"))?;
    image_to_icns(&source)
}

/// Android launcher icon for `usagi export --target android` (v3.1, wave-2
/// C1): the same sprite-tile source the macOS ICNS half uses, re-encoded as
/// a plain PNG. The `apk` crate's `add_res(Some(png), jar)` scales it into
/// every `mipmap-*` density and writes `resources.arsc` with 4-byte
/// alignment — which is also what unlocks targetSdk 30+. The embedded
/// default icon is the fallback, so every APK ships with an icon even when
/// the project never configured one.
///
/// The tile is nearest-neighbor upscaled to 512px first: the `apk` crate's
/// scaler refuses icons below 512x512 ("expected icon of at least 512x512
/// px"), and launcher mipmaps are generated from that one source anyway.
#[cfg(not(target_os = "emscripten"))]
pub fn resolve_android_icon_png_for_export(
    config: &crate::config::Config,
    script_path: &std::path::Path,
) -> std::io::Result<Vec<u8>> {
    const LAUNCHER_ICON_SIZE: i32 = 512;
    let mut source = sprite_icon_source(config, script_path)
        .or_else(|| Image::load_image_from_mem(".png", ICON_PNG).ok())
        .ok_or_else(|| std::io::Error::other("no usable icon source"))?;
    if source.width() < LAUNCHER_ICON_SIZE || source.height() < LAUNCHER_ICON_SIZE {
        source.resize_nn(LAUNCHER_ICON_SIZE, LAUNCHER_ICON_SIZE);
    }
    source
        .export_image_to_memory(".png")
        .map_err(|e| std::io::Error::other(format!("encoding launcher icon: {e}")))
}

#[cfg(not(target_os = "emscripten"))]
fn sprite_icon_source(
    config: &crate::config::Config,
    script_path: &std::path::Path,
) -> Option<Image> {
    let index = config.icon.filter(|&i| i >= 1)?;
    let vfs = crate::vfs::FsBacked::from_script_path(script_path);
    let sprites_bytes = crate::vfs::VirtualFs::read_sprites(&vfs)?;
    slice_sprite_tile(&sprites_bytes, index, config.sprite_size)
}

/// Ships 256/512/1024 (`ic08`/`ic09`/`ic10`); macOS synthesizes smaller Dock
/// sizes from those. `get_image_data` normalizes any source format to RGBA8888,
/// so RGB or palette-indexed PNGs still produce correct entries.
#[cfg(not(target_os = "emscripten"))]
fn image_to_icns(src: &Image) -> std::io::Result<Vec<u8>> {
    let src_w = src.width() as u32;
    let src_h = src.height() as u32;
    if src_w == 0 || src_h == 0 {
        return Err(std::io::Error::other("icon image has zero dimension"));
    }
    let src_rgba = image_to_rgba(src);
    let mut family = icns::IconFamily::new();
    for size in [256u32, 512, 1024] {
        let scaled = scale_nearest(&src_rgba, src_w, src_h, size, size);
        let img = icns::Image::from_data(icns::PixelFormat::RGBA, size, size, scaled)
            .map_err(|e| std::io::Error::other(format!("icns image: {e}")))?;
        family
            .add_icon(&img)
            .map_err(|e| std::io::Error::other(format!("icns add_icon: {e}")))?;
    }
    let mut out = Vec::new();
    family.write(&mut out)?;
    Ok(out)
}

#[cfg(not(target_os = "emscripten"))]
fn image_to_rgba(img: &Image) -> Vec<u8> {
    let pixels = img.get_image_data();
    let mut out = Vec::with_capacity(pixels.len() * 4);
    for c in pixels.iter() {
        out.push(c.r);
        out.push(c.g);
        out.push(c.b);
        out.push(c.a);
    }
    out
}

/// Integer math so destination samples land exactly on source pixels.
#[cfg(not(target_os = "emscripten"))]
fn scale_nearest(src: &[u8], src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Vec<u8> {
    let mut dst = vec![0u8; (dst_w * dst_h * 4) as usize];
    for y in 0..dst_h {
        let sy = (y * src_h) / dst_h;
        for x in 0..dst_w {
            let sx = (x * src_w) / dst_w;
            let s = ((sy * src_w + sx) * 4) as usize;
            let d = ((y * dst_w + x) * 4) as usize;
            dst[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    dst
}

#[cfg(test)]
mod tests;
