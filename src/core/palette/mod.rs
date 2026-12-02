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
    /// `pico8`, `from_image_bytes`, and the tests all route through here, so
    /// the reverse-index invariant cannot drift between construction paths.
    pub(super) fn from_colors(colors: Vec<Color>) -> Self {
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
}

pub fn set_active(palette: Palette) {
    ACTIVE.with(|p| *p.borrow_mut() = palette);
}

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
