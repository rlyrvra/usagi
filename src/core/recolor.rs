//! core/recolor.rs (v4.1)
//!
//! Palette-swap sprite/image copies behind a bounded texture cache, backing
//! `gfx.spr_swapped` / `gfx.img_sspr_swapped` and friends.
//!
//! Per pixel: resolve the source RGB to a palette slot, look the slot up in the
//! swap map, emit the target slot's RGB. Alpha is preserved. Pixels whose RGB
//! isn't in the active palette pass through untouched, as do alpha-0 pixels.
//! Swaps are single-hop — `9->10` plus `10->8` sends a slot-9 pixel to 10.
//!
//! Cache: keyed by (source kind, source id, swaps hash), LRU-capped at 256
//! entries with a 300-frame TTL. `clear` runs on palette reload because every
//! cached copy was built from the old palette's RGBs.
//!
//! SAFETY: upload happens while `rl` is mutably borrowed by the draw handle, so
//! this module calls `sola_raylib::ffi` directly instead of
//! `rl.load_texture_from_image`. Raylib is single-threaded and the GL context is
//! global, so the C entry points are safe to call without `&mut RaylibHandle`.
//! Prefer a `&self` upload method if a future sola-raylib release adds one.
//!
//! Ownership: the cache holds owning `Texture2D`s; callers receive non-owning
//! `WeakTexture2D` views (`no_drop`). A view is valid until tick/clear evicts
//! its entry, which runs at frame start — never mid-draw.

use crate::core::assets::{SpriteAsset, SpriteLibrary, SpriteSheet};
use crate::core::palette::Palette;
use crate::core::pixels::Pixels;
use sola_raylib::consts::TextureFilter;
use sola_raylib::ffi;
use sola_raylib::prelude::*;
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// 1-based palette slot -> 1-based palette slot.
pub type SwapMap = BTreeMap<i32, i32>;

const RECOLOR_CACHE_CAP: usize = 256;
const RECOLOR_CACHE_TTL_FRAMES: u64 = 300;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum CacheKind {
    SheetSprite,
    SheetRect,
    Image,
    ImageRect,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct CacheKey {
    kind: CacheKind,
    source_id: u64,
    swaps_hash: u64,
}

struct CacheEntry {
    texture: Texture2D,
    last_used_frame: u64,
}

pub struct RecolorCache {
    entries: HashMap<CacheKey, CacheEntry>,
    frame: u64,
}

impl RecolorCache {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            frame: 0,
        }
    }

    /// Advances the frame counter and evicts by TTL then LRU. Called once per
    /// frame before `run_draw`; needs no raylib handle.
    pub fn tick(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        let cutoff = self.frame.saturating_sub(RECOLOR_CACHE_TTL_FRAMES);
        let stale: Vec<CacheKey> = self
            .entries
            .iter()
            .filter(|(_, e)| e.last_used_frame < cutoff)
            .map(|(k, _)| k.clone())
            .collect();
        for key in stale {
            self.unload(&key);
        }
        if self.entries.len() > RECOLOR_CACHE_CAP {
            let excess = self.entries.len() - RECOLOR_CACHE_CAP;
            let mut by_age: Vec<(CacheKey, u64)> = self
                .entries
                .iter()
                .map(|(k, e)| (k.clone(), e.last_used_frame))
                .collect();
            by_age.sort_by_key(|(_, f)| *f);
            for (key, _) in by_age.into_iter().take(excess) {
                self.unload(&key);
            }
        }
    }

    /// Unloads everything. Called on palette reload.
    pub fn clear(&mut self) {
        for (_, entry) in self.entries.drain() {
            unsafe { ffi::UnloadTexture(entry.texture.to_raw()) };
        }
    }

    pub fn sheet_sprite(
        &mut self,
        thread: &RaylibThread,
        sheet: &SpriteSheet,
        cell: i32,
        idx: i32,
        swaps: &SwapMap,
    ) -> Option<WeakTexture2D> {
        if swaps.is_empty() || cell <= 0 || idx < 1 {
            return None;
        }
        let pixels = sheet.pixels()?;
        let cols = pixels.width / cell;
        if cols <= 0 {
            return None;
        }
        let idx0 = idx - 1;
        let col = idx0 % cols;
        let row = idx0 / cols;
        if (row + 1) * cell > pixels.height {
            return None;
        }
        let key = CacheKey {
            kind: CacheKind::SheetSprite,
            source_id: idx as u64,
            swaps_hash: hash_swaps(swaps),
        };
        self.get_or_build(
            thread,
            key,
            pixels,
            col * cell,
            row * cell,
            cell,
            cell,
            swaps,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sheet_rect(
        &mut self,
        thread: &RaylibThread,
        sheet: &SpriteSheet,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
        swaps: &SwapMap,
    ) -> Option<WeakTexture2D> {
        if swaps.is_empty() || sw <= 0 || sh <= 0 {
            return None;
        }
        let pixels = sheet.pixels()?;
        let key = CacheKey {
            kind: CacheKind::SheetRect,
            source_id: hash_rect(sx, sy, sw, sh),
            swaps_hash: hash_swaps(swaps),
        };
        self.get_or_build(thread, key, pixels, sx, sy, sw, sh, swaps)
    }

    pub fn image(
        &mut self,
        thread: &RaylibThread,
        images: &SpriteLibrary,
        name: &str,
        swaps: &SwapMap,
    ) -> Option<WeakTexture2D> {
        if swaps.is_empty() {
            return None;
        }
        let asset = images.get(name)?;
        let key = CacheKey {
            kind: CacheKind::Image,
            source_id: hash_str(name),
            swaps_hash: hash_swaps(swaps),
        };
        self.get_or_build(
            thread,
            key,
            &asset.pixels,
            0,
            0,
            asset.pixels.width,
            asset.pixels.height,
            swaps,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn image_rect(
        &mut self,
        thread: &RaylibThread,
        images: &SpriteLibrary,
        name: &str,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
        swaps: &SwapMap,
    ) -> Option<WeakTexture2D> {
        if swaps.is_empty() || sw <= 0 || sh <= 0 {
            return None;
        }
        let asset = images.get(name)?;
        let key = CacheKey {
            kind: CacheKind::ImageRect,
            source_id: hash_str_rect(name, sx, sy, sw, sh),
            swaps_hash: hash_swaps(swaps),
        };
        self.get_or_build(thread, key, &asset.pixels, sx, sy, sw, sh, swaps)
    }

    fn unload(&mut self, key: &CacheKey) {
        if let Some(entry) = self.entries.remove(key) {
            unsafe { ffi::UnloadTexture(entry.texture.to_raw()) };
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn get_or_build(
        &mut self,
        thread: &RaylibThread,
        key: CacheKey,
        src: &Pixels,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
        swaps: &SwapMap,
    ) -> Option<WeakTexture2D> {
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.last_used_frame = self.frame;
            let raw: ffi::Texture2D = *entry.texture.as_ref();
            // SAFETY: raw is copied from the live owning handle the cache
            // retains. WeakTexture2D is no_drop, so this view never unloads;
            // eviction happens at frame start, after this view's draw.
            return Some(unsafe { WeakTexture2D::from_raw(raw) });
        }
        let palette = crate::core::palette::active_snapshot();
        let texture = build_recolored(thread, src, sx, sy, sw, sh, swaps, &palette)?;
        let raw: ffi::Texture2D = *texture.as_ref();
        self.entries.insert(
            key,
            CacheEntry {
                texture,
                last_used_frame: self.frame,
            },
        );
        // SAFETY: same non-owning view as the hit arm; the cache keeps the owner.
        Some(unsafe { WeakTexture2D::from_raw(raw) })
    }
}

impl Default for RecolorCache {
    fn default() -> Self {
        Self::new()
    }
}

/// BTreeMap iterates in sorted-key order, so this hash is stable across
/// process restarts for identical content regardless of insertion order.
fn hash_swaps(map: &SwapMap) -> u64 {
    let mut h = DefaultHasher::new();
    for (k, v) in map {
        k.hash(&mut h);
        v.hash(&mut h);
    }
    h.finish()
}

fn hash_rect(sx: i32, sy: i32, sw: i32, sh: i32) -> u64 {
    let mut h = DefaultHasher::new();
    sx.hash(&mut h);
    sy.hash(&mut h);
    sw.hash(&mut h);
    sh.hash(&mut h);
    h.finish()
}

fn hash_str(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn hash_str_rect(name: &str, sx: i32, sy: i32, sw: i32, sh: i32) -> u64 {
    let mut h = DefaultHasher::new();
    name.hash(&mut h);
    sx.hash(&mut h);
    sy.hash(&mut h);
    sw.hash(&mut h);
    sh.hash(&mut h);
    h.finish()
}

#[allow(clippy::too_many_arguments)]
fn build_recolored(
    thread: &RaylibThread,
    src: &Pixels,
    sx: i32,
    sy: i32,
    sw: i32,
    sh: i32,
    swaps: &SwapMap,
    palette: &Palette,
) -> Option<Texture2D> {
    let byte_count = (sw * sh * 4) as u32;
    let mut tmp = vec![0u8; byte_count as usize];
    for y in 0..sh {
        for x in 0..sw {
            let px = src.get(sx + x, sy + y)?;
            let (r, g, b, a) = recolor_pixel(px, swaps, palette);
            let off = ((y * sw + x) * 4) as usize;
            tmp[off] = r;
            tmp[off + 1] = g;
            tmp[off + 2] = b;
            tmp[off + 3] = a;
        }
    }
    // raylib frees Image::data with RL_FREE, so the buffer must come from
    // raylib's allocator, not Rust's.
    let mem = unsafe {
        let ptr = ffi::MemAlloc(byte_count) as *mut u8;
        if ptr.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(tmp.as_ptr(), ptr, byte_count as usize);
        ptr
    };
    let raw_img = ffi::Image {
        data: mem as *mut std::ffi::c_void,
        width: sw,
        height: sh,
        mipmaps: 1,
        format: ffi::PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8A8 as i32,
    };
    let raw_tex = unsafe { ffi::LoadTextureFromImage(raw_img) };
    unsafe { ffi::UnloadImage(raw_img) };
    if raw_tex.id == 0 {
        return None;
    }
    // SAFETY: raw_tex came straight from LoadTextureFromImage and is checked
    // nonzero; this handle takes ownership, and the cache unloads it on eviction.
    let tex = unsafe { Texture2D::from_raw(raw_tex) };
    tex.set_texture_filter(thread, TextureFilter::TEXTURE_FILTER_POINT);
    Some(tex)
}

fn recolor_pixel(px: Color, swaps: &SwapMap, palette: &Palette) -> (u8, u8, u8, u8) {
    if px.a == 0 {
        return (px.r, px.g, px.b, px.a);
    }
    let Some(slot) = palette.index_of(px.r, px.g, px.b) else {
        return (px.r, px.g, px.b, px.a);
    };
    let target = swaps.get(&slot).copied().unwrap_or(slot);
    if target == slot {
        return (px.r, px.g, px.b, px.a);
    }
    let c = palette.lookup(target);
    (c.r, c.g, c.b, px.a)
}

/// Whole-palette theme re-bake (P2.13 `gfx.palette_*`). Resolves every
/// sheet/image pixel's RGB against the palette the art currently shows
/// (`old`) and re-emits the new palette's color at the same slot — the 1:1
/// index contract. Alpha-0 pixels and off-palette RGBs pass through; a slot
/// past the new palette's length keeps the old RGB (shorter themes degrade
/// instead of magenta-flooding the art). The CPU mirrors are rewritten in
/// place and the GPU textures updated with the same bytes, so `get_spr_px`
/// stays truthful about what will draw.
///
/// Runs from the palette switch hook — outside `_draw` (the Lua surface
/// refuses there), on the main thread, with the GL context current. Empty
/// assets are no-ops; a texture whose format `UpdateTexture` rejects (not
/// plain R8G8B8A8) is skipped with a warn rather than failing the switch.
pub fn apply_theme(
    sheet: &mut SpriteSheet,
    images: &mut SpriteLibrary,
    old: &Palette,
    new: &Palette,
) {
    if let (Some(pixels), Some(texture)) = (sheet.pixels.as_mut(), sheet.texture.as_mut()) {
        rebake_texture(pixels, texture, old, new, "sprites.png");
    }
    // Named images: the CPU mirrors re-map in place, then the atlas pages
    // recompose from those mirrors and push once per dirty page (v1.4).
    // UpdateTexture needs no new GL object, so no thread handle here.
    for asset in images.assets_mut() {
        let SpriteAsset { pixels, .. } = asset.1;
        rebake_pixels_only(pixels, old, new);
    }
    images.mark_all_pages_dirty();
    images.flush_rebaked_pages();
}

/// One asset: map the CPU mirror, push the new bytes to the GPU.
fn rebake_texture(
    pixels: &mut Pixels,
    texture: &mut Texture2D,
    old: &Palette,
    new: &Palette,
    name: &str,
) {
    rebake_pixels_only(pixels, old, new);
    let bytes = pixels.as_rgba_bytes();
    if let Err(e) = texture.update_texture(&bytes) {
        crate::msg::warn!("palette re-bake: {name}: {e}; texture keeps its previous colors");
    }
}

/// The pixel half of the re-bake: map the CPU mirror in place. Atlas members
/// flush to their page through `SpriteLibrary::flush_rebaked_pages` instead
/// of pushing their (sub-rect) bytes at a shared texture directly.
fn rebake_pixels_only(pixels: &mut Pixels, old: &Palette, new: &Palette) {
    pixels.map_in_place(|px| {
        if px.a == 0 {
            return px;
        }
        match old.index_of(px.r, px.g, px.b) {
            Some(slot) if (slot as usize) <= new.len() => {
                let c = new.lookup(slot);
                Color::new(c.r, c.g, c.b, px.a)
            }
            _ => px,
        }
    });
}

/// Wires the palette switch hook to this module's re-bake: every
/// `gfx.palette_use` / `palette_reset` / registry clear re-bakes the sheet
/// and named images old -> new, then drops the recolor cache (every cached
/// copy was built from the old palette's RGBs — the palette.png reload rule).
/// Installed once per gfx registration; the thread-local survives F5.
pub fn install_theme_hook(
    sheet: Rc<RefCell<SpriteSheet>>,
    images: Rc<RefCell<SpriteLibrary>>,
    recolor: Rc<RefCell<RecolorCache>>,
) {
    crate::core::palette::set_theme_hook(Box::new(move |old, new| {
        let mut sheet = sheet.borrow_mut();
        let mut images = images.borrow_mut();
        apply_theme(&mut sheet, &mut images, old, new);
        recolor.borrow_mut().clear();
    }));
}

#[cfg(test)]
mod tests;
