//! core/assets/sprite/library.rs (v1.4)
//!
//! Named `sprites/<name>.png` images, each at its own native dimensions rather
//! than the sheet's fixed grid. Reload is incremental: only changed mtimes
//! rebuild, and deleted files drop out.
//!
//! v1.4 — the atlas. "Having many named images drops fps": every named image
//! used to be its own GL texture, so a frame that touches N archetypes pays N
//! texture binds + N draw calls (the baked-particles field report: 134 dfx
//! textures, each a bind per sprite group — the pre-bake path drew the same
//! pixels as ~5 untextured batch calls, the baked path as ~60+ textured ones,
//! and on Android's driver that is the regression). The library now packs the
//! images into 2048x2048 atlas pages at load: the GPU sees a handful of page
//! textures instead of one texture per image, `SpriteAsset::atlas` carries the
//! page-local rect, and every draw site offsets its source rect into the page
//! (point filtering — the engine texture filter — makes the remap exact, and
//! the 1px pad per packed image keeps the edge texels away from the neighbors).
//! Images that cannot fit a page stay standalone (`atlas: None`), the g3d
//! repeat-wrap paths get a lazy standalone texture (3D UVs tile 0..1 across
//! the WHOLE image — an atlas page would tile the page), and the CPU mirrors
//! (`pixels`) stay per-image so every pixel API and the palette re-bake keep
//! working unchanged. Boot drops from N texture uploads to page-count + the
//! standalones.

use super::{DecodedImage, decode_png};
use crate::core::assets::threading::decode_parallel;
use crate::core::pixels::Pixels;
use crate::core::vfs::VirtualFs;
use sola_raylib::prelude::*;
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::time::SystemTime;

/// Atlas page size. GLES3 guarantees >= 2048; RGBA8 makes a page 16MB GPU.
/// Fewer, larger pages mean fewer texture binds; 2048 keeps fragmentation and
/// mobile-compat bounded.
pub(crate) const ATLAS_PAGE: i32 = 2048;
/// 1px transparent pad right+bottom per packed image: the nearest-sample at
/// the source-rect edge must never touch the next image's texels.
const ATLAS_PAD: i32 = 1;

/// One named image's place inside its atlas page (page-local pixel rect).
/// A `None` atlas = the asset's texture IS the image (oversize standalone).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasSlot {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub page: u16,
}

pub struct SpriteAsset {
    /// The texture 2D draws sample from: the atlas page (atlas members) or
    /// the image's own texture (standalone). Members share one page texture
    /// across many assets, so the wrapper is NON-OWNING for them (never
    /// dropped; the library's `pages` vec owns the canonical texture) and
    /// OWNING for standalones (dropped by the `Drop` impl below).
    pub texture: ManuallyDrop<Texture2D>,
    /// CPU mirror — every pixel API (`get_img_px`, recolor, img_outline)
    /// samples this, so the atlas is invisible to it.
    pub pixels: Pixels,
    /// Page-local rect when the texture is a shared atlas page.
    pub atlas: Option<AtlasSlot>,
    /// Lazily-uploaded standalone texture for the 3D paths (`g3d.floor`,
    /// `g3d.terrain`, `g3d.planet`, `g3d.billboard`): they tile UVs 0..1 with
    /// REPEAT wrap across the whole image, which only a full-size texture of
    /// the image itself can deliver. Built on first 3D use, held for the
    /// session.
    pub g3d_texture: Option<Texture2D>,
}

impl Drop for SpriteAsset {
    fn drop(&mut self) {
        // Only a standalone texture is owned here; atlas members share the
        // page wrapper, which `SpriteLibrary::pages` unloads exactly once.
        if self.atlas.is_none() {
            // SAFETY: a standalone texture is owned exclusively by this
            // asset; this is its only unload.
            unsafe { ManuallyDrop::drop(&mut self.texture) };
        }
    }
}

impl SpriteAsset {
    /// Native image width in pixels (what `gfx.img_size` has always returned).
    pub fn width(&self) -> i32 {
        match self.atlas {
            Some(slot) => slot.w,
            None => self.texture.width,
        }
    }

    /// Native image height in pixels.
    pub fn height(&self) -> i32 {
        match self.atlas {
            Some(slot) => slot.h,
            None => self.texture.height,
        }
    }

    /// The page-space origin every 2D source rect must offset by: the atlas
    /// rect's top-left, or (0, 0) for a standalone texture.
    pub fn src_origin(&self) -> (f32, f32) {
        match self.atlas {
            Some(slot) => (slot.x as f32, slot.y as f32),
            None => (0.0, 0.0),
        }
    }

    /// Native (w, h) as f32 for source-rect math.
    pub fn src_size(&self) -> (f32, f32) {
        (self.width() as f32, self.height() as f32)
    }
}

pub struct SpriteLibrary {
    sprites: HashMap<String, SpriteAsset>,
    manifest: HashMap<String, SystemTime>,
    /// The atlas pages' GPU textures, in pack order. Empty when the atlas is
    /// disabled (`sprite_atlas = false`) or every image went standalone.
    pages: Vec<Texture2D>,
    /// The load-time atlas switch (kept so a reload packs the same way).
    atlas_enabled: bool,
    /// Pages whose members' `pixels` changed after a palette re-bake and need
    /// a recompose + `UpdateTexture` flush (see `flush_rebaked_pages`).
    dirty_pages: Vec<u16>,
}

/// One shelf row inside a page being packed.
struct Shelf {
    y: i32,
    h: i32,
    x: i32,
}

/// Pure packer: places (w, h) rects into ATLAS_PAGE-sized pages, tallest
/// first, shelf-packed left to right, `ATLAS_PAD` px between items and at the
/// page edges. Returns one slot per input (None = does not fit any page —
/// the caller uploads that image standalone). Deterministic: the caller sorts
/// by (height desc, width desc, name) and this only walks in order.
fn pack_shelves(sizes: &[(i32, i32)]) -> Vec<Option<AtlasSlot>> {
    let mut slots = Vec::with_capacity(sizes.len());
    let mut page: u16 = 0;
    let mut shelves: Vec<Shelf> = Vec::new();
    'item: for &(w, h) in sizes {
        let pw = w + ATLAS_PAD;
        let ph = h + ATLAS_PAD;
        if pw > ATLAS_PAGE || ph > ATLAS_PAGE {
            slots.push(None);
            continue;
        }
        // Try existing shelves on this page, top to bottom.
        for (si, s) in shelves.iter().enumerate() {
            if ph <= s.h && s.x + pw <= ATLAS_PAGE {
                slots.push(Some(AtlasSlot {
                    x: s.x,
                    y: s.y,
                    w,
                    h,
                    page,
                }));
                shelves[si].x += pw;
                continue 'item;
            }
        }
        // New shelf on this page if it still fits vertically.
        let used: i32 = shelves.iter().map(|s| s.h).sum();
        if used + ph <= ATLAS_PAGE {
            let y = used;
            shelves.push(Shelf { y, h: ph, x: pw });
            slots.push(Some(AtlasSlot {
                x: 0,
                y,
                w,
                h,
                page,
            }));
            continue 'item;
        }
        // Page full: start the next page.
        page += 1;
        shelves.clear();
        shelves.push(Shelf { y: 0, h: ph, x: pw });
        slots.push(Some(AtlasSlot {
            x: 0,
            y: 0,
            w,
            h,
            page,
        }));
    }
    slots
}

/// Pure compositor: copies each member's RGBA rows into a zeroed page buffer
/// at its slot rect. `members` are (slot, rgba_bytes, native_w) — rows are
/// `native_w * 4` bytes apart.
fn compose_page(page_w: i32, members: &[(AtlasSlot, &[u8], i32)]) -> Vec<u8> {
    let stride = (page_w * 4) as usize;
    let mut buf = vec![0u8; stride * ATLAS_PAGE as usize];
    for (slot, rgba, native_w) in members {
        let src_stride = (*native_w as usize) * 4;
        for row in 0..slot.h as usize {
            let dst = (slot.y as usize + row) * stride + (slot.x as usize) * 4;
            let src = row * src_stride;
            let len = (slot.w as usize) * 4;
            buf[dst..dst + len].copy_from_slice(&rgba[src..src + len]);
        }
    }
    buf
}

impl SpriteLibrary {
    pub fn empty() -> Self {
        Self {
            sprites: HashMap::new(),
            manifest: HashMap::new(),
            pages: Vec::new(),
            atlas_enabled: true,
            dirty_pages: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.sprites.is_empty()
    }

    /// Decodes every sprite across the worker pool, mirrors the pixels on the
    /// CPU, then uploads the GPU side as atlas pages (see the module header).
    pub fn load(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn VirtualFs,
        atlas_enabled: bool,
    ) -> Self {
        // Read every sprite's bytes on the main thread, decode them across
        // the worker pool (`threading.rs`), then mirror on the main thread.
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
        let mut mirrored: Vec<(String, Pixels)> = Vec::with_capacity(decoded.len());
        for (stem, decoded) in decoded {
            match decoded {
                Ok(decoded) => {
                    // SAFETY: first and only rebuild of this carrier, on
                    // the main thread that drained the pool.
                    let image = unsafe { decoded.into_image() };
                    super::warn_oversize(&stem, &image);
                    mirrored.push((stem, Pixels::from_image(&image)));
                    // The decoded image drops here: the pixels are mirrored,
                    // the atlas composes from them, no per-image GL upload.
                }
                Err(e) => crate::msg::err!("{e}"),
            }
        }
        let (sprites, pages) = pack_and_upload(rl, thread, mirrored, HashMap::new(), atlas_enabled);
        Self {
            sprites,
            manifest: vfs.sprite_manifest(),
            pages,
            atlas_enabled,
            dirty_pages: Vec::new(),
        }
    }

    /// Incremental: only rebuilds sprites whose mtime changed, and drops
    /// sprites whose files were deleted. Changed sprites decode across the
    /// worker pool (`threading.rs`), then the atlas pages recompose from the
    /// CPU mirrors and re-upload once — same split as `load`.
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
                        // re-own and mirror.
                        let image = decode_png(&bytes).map(|img| DecodedImage(img.to_raw()));
                        (stem, image)
                    }
                })
                .collect(),
        );
        // Disassemble the current map: pixels move into the repack, the
        // standalone textures of UNCHANGED members survive (nothing about
        // them changed), everything else (pages, changed standalones, cached
        // g3d textures of changed members) unloads. The asset Drop handles
        // owned standalones; the g3d cache and kept standalones are taken
        // out first, then the shell is forgotten (no remaining owned fields).
        let old = std::mem::take(&mut self.sprites);
        let old_pages = std::mem::take(&mut self.pages);
        self.dirty_pages.clear();
        let changed_set: std::collections::HashSet<&str> =
            decoded.iter().map(|(s, _)| s.as_str()).collect();
        let mut mirrored: Vec<(String, Pixels)> = Vec::with_capacity(old.len());
        let mut keep_standalone: HashMap<String, Texture2D> = HashMap::new();
        let mut unload: Vec<Texture2D> = Vec::new();
        for (stem, mut asset) in old {
            let was_changed = changed_set.contains(stem.as_str());
            // The g3d cache rebuilds lazily in every case: either the pixels
            // changed (stale) or the SpriteAsset is rebuilt wholesale by the
            // repack. Taking it out and dropping it unloads it.
            if let Some(t) = asset.g3d_texture.take() {
                unload.push(t);
            }
            let pixels = std::mem::replace(&mut asset.pixels, Pixels::empty());
            match asset.atlas {
                None => {
                    // Standalone: keep its full-size texture only when the
                    // pixels are unchanged; a changed mirror's texture is
                    // unloaded by the Drop below.
                    if was_changed {
                        drop(asset);
                    } else {
                        // SAFETY: this texture moves into `keep_standalone`
                        // and back into the rebuilt asset; the shell is
                        // forgotten without running its Drop (which would
                        // double-unload). The pixels and the g3d cache are
                        // already out.
                        let tex = unsafe { ManuallyDrop::take(&mut asset.texture) };
                        std::mem::forget(asset);
                        keep_standalone.insert(stem.clone(), tex);
                    }
                }
                Some(_) => {
                    // Atlas member: the page recompose rebuilds the GPU side
                    // from the pixels; the page textures unload via
                    // `old_pages` below, and the member wrapper is
                    // non-owning (Drop skips it).
                    drop(asset);
                }
            }
            mirrored.push((stem, pixels));
        }
        // Apply the decoded replacements (changed members' new mirrors).
        for (stem, decoded) in decoded {
            match decoded {
                Ok(decoded) => {
                    // SAFETY: first and only rebuild of this carrier, on
                    // the main thread that drained the pool.
                    let image = unsafe { decoded.into_image() };
                    super::warn_oversize(&stem, &image);
                    let px = Pixels::from_image(&image);
                    match mirrored.iter_mut().find(|(s, _)| s == &stem) {
                        Some(entry) => entry.1 = px,
                        None => mirrored.push((stem, px)), // a brand-new sprite
                    }
                }
                Err(e) => crate::msg::err!("{e}"),
            }
        }
        let (sprites, pages) =
            pack_and_upload(rl, thread, mirrored, keep_standalone, self.atlas_enabled);
        self.sprites = sprites;
        self.pages = pages;
        // Dropping the old page textures unloads them (one canonical wrapper
        // per page); the taken g3d caches unload with them.
        drop(old_pages);
        drop(unload);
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

    /// Marks every page dirty after a re-bake pass mutated the CPU mirrors
    /// (the re-bake walks `assets_mut`; the atlas page pixels are the
    /// composition of those mirrors).
    pub fn mark_all_pages_dirty(&mut self) {
        let n = self.pages.len() as u16;
        self.dirty_pages.extend(0..n);
        self.dirty_pages.sort_unstable();
        self.dirty_pages.dedup();
    }

    /// Recomposes every dirty page from the members' CPU mirrors and pushes
    /// the bytes to the GPU (`UpdateTexture` — no new GL objects, so no
    /// thread handle). The palette re-bake funnels here.
    pub fn flush_rebaked_pages(&mut self) {
        if self.dirty_pages.is_empty() || self.pages.is_empty() {
            self.dirty_pages.clear();
            return;
        }
        for page in std::mem::take(&mut self.dirty_pages) {
            if page as usize >= self.pages.len() {
                continue;
            }
            let members: Vec<(AtlasSlot, Vec<u8>, i32)> = self
                .sprites
                .values()
                .filter_map(|a| {
                    a.atlas
                        .filter(|s| s.page == page)
                        .map(|s| (s, a.pixels.as_rgba_bytes(), a.pixels.width))
                })
                .collect();
            let refs: Vec<(AtlasSlot, &[u8], i32)> = members
                .iter()
                .map(|(s, b, w)| (*s, b.as_slice(), *w))
                .collect();
            let buf = compose_page(ATLAS_PAGE, &refs);
            if let Err(e) = self.pages[page as usize].update_texture(&buf) {
                crate::msg::warn!("atlas page {page} re-bake flush failed: {e}");
            }
        }
    }

    /// The 3D paths' standalone texture (full image, REPEAT-wrap-compatible,
    /// 0..1 UVs). Built on first use from the CPU mirror; held for the
    /// session. The upload goes through the raw path (the draw closures hold
    /// no `rl` handle; the GL context is already current inside the draw
    /// pass). One GL object per image actually used in 3D.
    pub fn ensure_g3d_texture(&mut self, name: &str) -> Option<&Texture2D> {
        let asset = self.sprites.get_mut(name)?;
        if asset.g3d_texture.is_none() {
            let bytes = asset.pixels.as_rgba_bytes();
            // SAFETY: inside a live draw pass — the GL context is current
            // (the caller runs under `with_draw`); the raw texture's
            // ownership moves into the wrapper, whose Drop unloads it.
            let tex = unsafe {
                super::upload_page_rgba_raw(asset.pixels.width, asset.pixels.height, &bytes)?
            };
            asset.g3d_texture = Some(unsafe { Texture2D::from_raw(tex) });
        }
        asset.g3d_texture.as_ref()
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

/// One pack + upload pass over the mirrored sprites. `keep_standalone` hands
/// unchanged standalone textures back (a reload's no-op members); everything
/// else uploads fresh: one texture per atlas page, one per oversize
/// standalone. Returns the sprite map and the page textures.
fn pack_and_upload(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    mut mirrored: Vec<(String, Pixels)>,
    mut keep_standalone: HashMap<String, Texture2D>,
    atlas_enabled: bool,
) -> (HashMap<String, SpriteAsset>, Vec<Texture2D>) {
    // Deterministic pack order: tallest first, then widest, then name.
    mirrored.sort_by(|a, b| {
        let (aw, ah) = (a.1.width, a.1.height);
        let (bw, bh) = (b.1.width, b.1.height);
        bh.cmp(&ah).then(bw.cmp(&aw)).then(a.0.cmp(&b.0))
    });
    let sizes: Vec<(i32, i32)> = mirrored
        .iter()
        .map(|(_, px)| (px.width, px.height))
        .collect();
    let mut slots = pack_shelves(&sizes);
    if !atlas_enabled {
        // The kill switch: every image uploads as its own texture, exactly
        // the pre-atlas GPU shape.
        for s in slots.iter_mut() {
            *s = None;
        }
    }
    let page_count = slots
        .iter()
        .flatten()
        .map(|s| s.page as usize + 1)
        .max()
        .unwrap_or(0);
    // Compose + upload each page once.
    let mut pages: Vec<Texture2D> = Vec::with_capacity(page_count);
    for pi in 0..page_count {
        let members: Vec<(AtlasSlot, Vec<u8>, i32)> = mirrored
            .iter()
            .zip(slots.iter())
            .filter_map(|((_, px), s)| {
                s.filter(|s| s.page as usize == pi)
                    .map(|s| (s, px.as_rgba_bytes(), px.width))
            })
            .collect();
        let refs: Vec<(AtlasSlot, &[u8], i32)> = members
            .iter()
            .map(|(s, b, w)| (*s, b.as_slice(), *w))
            .collect();
        let buf = compose_page(ATLAS_PAGE, &refs);
        match super::upload_page_rgba(rl, thread, ATLAS_PAGE, ATLAS_PAGE, &buf) {
            Some(tex) => pages.push(tex),
            None => {
                crate::msg::err!("failed to upload atlas page {pi}; its sprites go standalone");
                // Mark that page's members standalone by clearing their slots.
                for s in slots.iter_mut().flatten() {
                    if s.page as usize == pi {
                        s.page = u16::MAX;
                    }
                }
            }
        }
    }
    // Build the map: atlas members share their page's texture through a
    // NON-OWNING wrapper copy (`pages` owns the canonical texture — exactly
    // one unload per page at reload/session end), oversize images upload (or
    // reuse) their own owning texture.
    let mut sprites = HashMap::with_capacity(mirrored.len());
    for (i, (stem, px)) in mirrored.into_iter().enumerate() {
        let asset = match slots[i] {
            Some(slot) if slot.page != u16::MAX => {
                // SAFETY: `ptr::read` copies the wrapper bits without
                // running its Drop; the copy is wrapped in `ManuallyDrop`
                // so it never unloads. `pages[pi]` stays the sole owner.
                let tex = ManuallyDrop::new(unsafe { std::ptr::read(&pages[slot.page as usize]) });
                SpriteAsset {
                    texture: tex,
                    pixels: px,
                    atlas: Some(slot),
                    g3d_texture: None,
                }
            }
            _ => {
                let texture = match keep_standalone.remove(&stem) {
                    Some(tex) => tex,
                    None => {
                        match super::upload_page_rgba(
                            rl,
                            thread,
                            px.width,
                            px.height,
                            &px.as_rgba_bytes(),
                        ) {
                            Some(tex) => tex,
                            None => {
                                crate::msg::err!("failed to upload sprite '{stem}'");
                                continue;
                            }
                        }
                    }
                };
                SpriteAsset {
                    texture: ManuallyDrop::new(texture),
                    pixels: px,
                    atlas: None,
                    g3d_texture: None,
                }
            }
        };
        sprites.insert(stem, asset);
    }
    (sprites, pages)
}

/// Pure packer/compositor unit tests (no GL): fit, determinism, padding,
/// oversize-standalone, and the compositor's rect placement.
#[cfg(test)]
mod tests {
    use super::*;

    fn slot(x: i32, y: i32, w: i32, h: i32, page: u16) -> Option<AtlasSlot> {
        Some(AtlasSlot { x, y, w, h, page })
    }

    #[test]
    fn packer_places_small_images_without_overlap() {
        // 3 tiny images: tallest first, left to right, pad between.
        let slots = pack_shelves(&[(10, 30), (20, 20), (10, 10)]);
        assert_eq!(slots[0], slot(0, 0, 10, 30, 0)); // tallest first
        assert_eq!(slots[1], slot(11, 0, 20, 20, 0)); // 1px pad to the right
        assert_eq!(slots[2], slot(32, 0, 10, 10, 0));
    }

    #[test]
    fn packer_starts_a_shelf_when_the_row_is_full() {
        let slots = pack_shelves(&[(800, 10), (800, 10), (800, 10)]);
        assert_eq!(slots[0], slot(0, 0, 800, 10, 0));
        assert_eq!(slots[1], slot(801, 0, 800, 10, 0));
        // Third starts a new shelf (y = 0 + 10 + 1 pad).
        assert_eq!(slots[2], slot(0, 11, 800, 10, 0));
    }

    #[test]
    fn packer_places_same_height_items_side_by_side() {
        // Same-height items share one shelf row.
        let slots = pack_shelves(&[(100, 1024), (100, 1024), (100, 1024)]);
        assert_eq!(slots[0], slot(0, 0, 100, 1024, 0));
        assert_eq!(slots[1], slot(101, 0, 100, 1024, 0));
        assert_eq!(slots[2], slot(202, 0, 100, 1024, 0));
    }

    #[test]
    fn packer_starts_a_new_page_when_full() {
        // Three 1500-wide shelves: two cannot share a row, and a second row
        // would overflow the page height, so each takes its own page.
        let slots = pack_shelves(&[(1500, 1024), (1500, 1024), (1500, 1024)]);
        assert_eq!(slots[0], slot(0, 0, 1500, 1024, 0));
        assert_eq!(slots[1], slot(0, 0, 1500, 1024, 1));
        assert_eq!(slots[2], slot(0, 0, 1500, 1024, 2));
    }

    #[test]
    fn packer_marks_oversize_images_standalone() {
        let slots = pack_shelves(&[(3000, 10), (10, 10)]);
        assert_eq!(slots[0], None); // wider than the page
        assert_eq!(slots[1], slot(0, 0, 10, 10, 0));
        // Exactly page-sized + pad overflows.
        let slots = pack_shelves(&[(ATLAS_PAGE, 10)]);
        assert_eq!(slots[0], None);
    }

    #[test]
    fn packer_is_deterministic_for_a_fixed_order() {
        let sizes: Vec<(i32, i32)> = (0..64).map(|i| (100 + i * 3, 40 + (i % 7) * 10)).collect();
        let a = pack_shelves(&sizes);
        let b = pack_shelves(&sizes);
        assert_eq!(a, b);
    }

    #[test]
    fn compositor_places_rows_at_the_slot_rect() {
        let page = compose_page(
            ATLAS_PAGE,
            &[(
                AtlasSlot {
                    x: 4,
                    y: 8,
                    w: 2,
                    h: 2,
                    page: 0,
                },
                &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
                2,
            )],
        );
        let stride = (ATLAS_PAGE * 4) as usize;
        // Row 0 of the image lands at y=8: bytes [1..5) at x=4.
        let base = 8 * stride + 4 * 4;
        assert_eq!(&page[base..base + 4], &[1, 2, 3, 4]);
        assert_eq!(&page[base + 4..base + 8], &[5, 6, 7, 8]);
        // Row 1 at y=9.
        let base = 9 * stride + 4 * 4;
        assert_eq!(&page[base..base + 4], &[9, 10, 11, 12]);
        // Everything else transparent.
        assert_eq!(page[0..4], [0, 0, 0, 0]);
        let filled: usize = page.chunks(4).filter(|c| c[3] != 0).count();
        assert_eq!(filled, 4);
    }

    #[test]
    fn compositor_keeps_members_out_of_each_others_rows() {
        let first = vec![10u8; 8 * 4]; // 8 wide, 1 tall
        let second = vec![20u8; 4 * 4]; // 4 wide, 1 tall
        let page = compose_page(
            ATLAS_PAGE,
            &[
                (
                    AtlasSlot {
                        x: 0,
                        y: 0,
                        w: 8,
                        h: 1,
                        page: 0,
                    },
                    &first,
                    8,
                ),
                (
                    AtlasSlot {
                        x: 0,
                        y: 4,
                        w: 4,
                        h: 1,
                        page: 0,
                    },
                    &second,
                    4,
                ),
            ],
        );
        let stride = (ATLAS_PAGE * 4) as usize;
        assert_eq!(page[0], 10);
        assert_eq!(page[8 * 4], 0); // the pad column right of the first image
        assert_eq!(page[4 * stride], 20);
        assert_eq!(page[5 * stride], 0);
    }
}
