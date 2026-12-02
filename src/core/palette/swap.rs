//! core/palette/swap.rs (v1.1)
//!
//! Slot lookup and reverse lookup used by draws and palette-swap recoloring.
//! `Palette` lives in the parent; these impls read its private slots.

use super::Palette;
use sola_raylib::prelude::*;

const MAGENTA_SENTINEL: Color = Color::new(255, 0, 255, 255);

impl Palette {
    /// Reverse lookup against this palette's natural RGBs (not any swap
    /// remap). 1-based slot of an exact match, or `None`. Alpha ignored.
    /// O(1) via the reverse index in the parent; first match wins on
    /// duplicate RGBs, matching the previous linear scan.
    pub fn index_of(&self, r: u8, g: u8, b: u8) -> Option<i32> {
        self.reverse.get(&super::pack_rgb(r, g, b)).copied()
    }

    pub fn lookup(&self, idx: i32) -> Color {
        if idx == 0 {
            return Color::WHITE;
        }
        if idx < 0 {
            return MAGENTA_SENTINEL;
        }
        self.colors
            .get((idx - 1) as usize)
            .copied()
            .unwrap_or(MAGENTA_SENTINEL)
    }
}
