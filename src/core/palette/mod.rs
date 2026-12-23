//! core/palette/mod.rs (v4.4)
//!
//! Active color palette. Games override the Pico-8 default with `palette.png`
//! (row-major, any rectangular size).
//!
//! Slot rules: 1-based; slot 0 is true white; negative/past-end is magenta.
//! Engine UI uses `engine_color` (built-in Pico-8) so custom palettes cannot
//! break menu legibility. Slot lookup / reverse lookup live in `swap.rs`.

mod swap;

use sola_raylib::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;

/// Typed slot index for engine-side callers. Names key to the Pico-8 default
/// ordering; a custom palette resolves the same index to the user's RGB.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Pal {
    Black = 1,
    DarkBlue = 2,
    DarkPurple = 3,
    DarkGreen = 4,
    Brown = 5,
    DarkGray = 6,
    LightGray = 7,
    White = 8,
    Red = 9,
    Orange = 10,
    Yellow = 11,
    Green = 12,
    Blue = 13,
    Indigo = 14,
    Pink = 15,
    Peach = 16,
}

impl From<Pal> for i32 {
    #[inline]
    fn from(p: Pal) -> i32 {
        p as i32
    }
}

const PICO8_COLORS: [(u8, u8, u8); 16] = [
    (0, 0, 0),
    (29, 43, 83),
    (126, 37, 83),
    (0, 135, 81),
    (171, 82, 54),
    (95, 87, 79),
    (194, 195, 199),
    (255, 241, 232),
    (255, 0, 77),
    (255, 163, 0),
    (255, 236, 39),
    (0, 228, 54),
    (41, 173, 255),
    (131, 118, 156),
    (255, 119, 168),
    (255, 204, 170),
];

#[derive(Clone, Debug)]
pub struct Palette {
    colors: Vec<Color>,
    /// Packed `(r<<16)|(g<<8)|b` → first 1-based slot with that RGB. Built on
    /// construction so `index_of` is O(1) instead of a per-pixel linear scan
    /// over `colors`; the recolor cache hits this for every pixel in every
    /// rebuilt sprite, which is where the old scan dominated.
    reverse: HashMap<u32, i32>,
}

/// Pack an RGB triple into a single u32 key. Alpha is ignored by contract;
/// `index_of`'s semantics are unchanged from the previous linear scan.
pub(super) fn pack_rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

/// First-slot-wins: a later duplicate RGB does not overwrite an earlier slot,
/// matching the old `.position()` first-match behavior that callers rely on.
fn build_reverse(colors: &[Color]) -> HashMap<u32, i32> {
    let mut reverse = HashMap::with_capacity(colors.len());
    for (i, c) in colors.iter().enumerate() {
        reverse
            .entry(pack_rgb(c.r, c.g, c.b))
            .or_insert((i + 1) as i32);
    }
    reverse
}

impl Palette {
    pub fn pico8() -> Self {
        Self::from_colors(
            PICO8_COLORS
                .iter()
                .map(|&(r, g, b)| Color::new(r, g, b, 255))
                .collect(),
        )
    }

    /// Canonical constructor: builds the reverse index from a color vec.
    /// `pico8`, `from_image_bytes`, the theme registry, and the tests all
    /// route through here, so the reverse-index invariant cannot drift
    /// between construction paths.
    pub(crate) fn from_colors(colors: Vec<Color>) -> Self {
        let reverse = build_reverse(&colors);
        Self { colors, reverse }
    }

    pub fn is_empty(&self) -> bool {
        self.colors.is_empty()
    }

    /// Reads pixels row-major. Any rectangular shape works (16x1 strip,
    /// 16x2 grid, 4x4). Use 1px-cell exports, not cell-block exports.
    pub fn from_image_bytes(bytes: &[u8]) -> Result<Self, String> {
        let image = Image::load_image_from_mem(".png", bytes)
            .map_err(|e| format!("decoding palette.png: {e}"))?;
        let w = image.width as usize;
        let h = image.height as usize;
        if w == 0 || h == 0 {
            return Err("palette.png is empty".to_owned());
        }
        let pixels = image.get_image_data();
        let colors: Vec<Color> = pixels
            .iter()
            .take(w * h)
            .map(|c| Color::new(c.r, c.g, c.b, c.a))
            .collect();
        if colors.is_empty() {
            return Err("palette.png decoded to zero pixels".to_owned());
        }
        Ok(Self::from_colors(colors))
    }

    pub fn len(&self) -> usize {
        self.colors.len()
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self::pico8()
    }
}

thread_local! {
    /// raylib is single-threaded, so thread-local is effectively process-global.
    static ACTIVE: RefCell<Palette> = RefCell::new(Palette::pico8());
    /// Named theme palettes (P2.13 `gfx.palette_define`), keyed by name.
    /// Re-defining a name replaces its palette 1:1.
    static THEMES: RefCell<HashMap<String, Palette>> = RefCell::new(HashMap::new());
    /// Name of the palette installed by the last `gfx.palette_use`, or `None`
    /// when the boot palette (Pico-8 or `palette.png`) is active.
    static ACTIVE_NAME: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The palette the project's art was authored against: Pico-8 unless a
    /// `palette.png` loaded at boot (or its disk reload). `palette_reset`
    /// returns here.
    static BASE: RefCell<Palette> = RefCell::new(Palette::pico8());
    /// Installed by the session (core/recolor `install_theme_hook`): runs on
    /// every active-palette switch so the sprite sheet and named images re-bake
    /// their textures to the new palette 1:1 by slot. Headless (no window) it
    /// stays unset and a switch is state-only.
    static THEME_HOOK: RefCell<Option<ThemeHook>> = const { RefCell::new(None) };
}

pub fn set_active(palette: Palette) {
    ACTIVE.with(|p| *p.borrow_mut() = palette);
}

/// Pins the boot palette for `palette_reset`. Called after `palette.png`
/// loads (and on its disk removal back to Pico-8) — see `session/helpers`.
pub fn set_base(palette: Palette) {
    BASE.with(|p| *p.borrow_mut() = palette);
}

pub fn base_snapshot() -> Palette {
    BASE.with(|p| p.borrow().clone())
}

/// Registers (or replaces) a named theme palette. Caller validated the name
/// and parsed the colors; engine state stays atomic on the error path.
pub fn define_theme(name: &str, palette: Palette) {
    THEMES.with(|t| {
        t.borrow_mut().insert(name.to_owned(), palette);
    });
}

pub fn theme(name: &str) -> Option<Palette> {
    THEMES.with(|t| t.borrow().get(name).cloned())
}

pub fn theme_names() -> Vec<String> {
    let mut names: Vec<String> = THEMES.with(|t| t.borrow().keys().cloned().collect());
    names.sort();
    names
}

pub fn active_name() -> Option<String> {
    ACTIVE_NAME.with(|n| n.borrow().clone())
}

/// Switches the active palette to a named theme and runs the re-bake hook
/// (old -> new, 1:1 by slot). Errors are the Lua layer's to raise; nothing
/// mutates on the miss path. The hook only touches asset textures and the
/// recolor cache — it never re-enters this module — so holding the
/// `THEME_HOOK` borrow across the call is safe.
pub fn use_theme(name: &str) -> Result<(), String> {
    let new = theme(name).ok_or_else(|| format!("unknown palette \"{name}\""))?;
    let old = active_snapshot();
    set_active(new.clone());
    ACTIVE_NAME.with(|n| *n.borrow_mut() = Some(name.to_owned()));
    THEME_HOOK.with(|h| {
        if let Some(hook) = h.borrow().as_ref() {
            hook(&old, &new);
        }
    });
    Ok(())
}

/// Back to the boot palette (Pico-8 or `palette.png`). Same re-bake contract
/// as `use_theme`.
pub fn reset_theme() -> Result<(), String> {
    let base = base_snapshot();
    let old = active_snapshot();
    set_active(base.clone());
    ACTIVE_NAME.with(|n| *n.borrow_mut() = None);
    THEME_HOOK.with(|h| {
        if let Some(hook) = h.borrow().as_ref() {
            hook(&old, &base);
        }
    });
    Ok(())
}

/// Installs the texture re-bake hook. The session does this once per
/// registration; the closure lives on the thread-local, so it survives F5.
pub fn set_theme_hook(hook: ThemeHook) {
    THEME_HOOK.with(|h| *h.borrow_mut() = Some(hook));
}

/// Wipes the named-palette registry and restores the boot palette. The hook
/// runs on the restore so art textures re-bake back to base colors — a hard
/// reset (F5) must not leave the previous run's theme baked into the sheet
/// while the fresh `_init` sees a default palette state.
pub fn clear_registry() {
    THEMES.with(|t| t.borrow_mut().clear());
    let base = base_snapshot();
    let old = active_snapshot();
    set_active(base.clone());
    ACTIVE_NAME.with(|n| *n.borrow_mut() = None);
    THEME_HOOK.with(|h| {
        if let Some(hook) = h.borrow().as_ref() {
            hook(&old, &base);
        }
    });
}

/// The texture re-bake callback: `(palette the art currently shows, palette
/// to re-bake it to)`. Factored out of the thread-local so the complex type
/// has one name.
pub type ThemeHook = Box<dyn Fn(&Palette, &Palette)>;

/// Clone of the active palette, so per-pixel loops (recolor cache) don't
/// repeatedly borrow the thread-local.
pub fn active_snapshot() -> Palette {
    ACTIVE.with(|p| p.borrow().clone())
}

/// Maps a palette index through the active palette. Slot 0 = true white;
/// out-of-range = magenta.
pub fn color(c: impl Into<i32>) -> Color {
    let idx = c.into();
    ACTIVE.with(|p| p.borrow().lookup(idx))
}

/// Resolves through the built-in Pico-8 palette regardless of the active one,
/// so a custom `palette.png` can't remap engine UI colors.
pub fn engine_color(c: impl Into<i32>) -> Color {
    thread_local! {
        static ENGINE: Palette = Palette::pico8();
    }
    ENGINE.with(|p| p.lookup(c.into()))
}

/// 1-based slot of the active palette's exact RGB match, or `None`.
/// Alpha ignored.
pub fn index_of(r: u8, g: u8, b: u8) -> Option<i32> {
    ACTIVE.with(|p| p.borrow().index_of(r, g, b))
}

#[cfg(test)]
mod tests;
