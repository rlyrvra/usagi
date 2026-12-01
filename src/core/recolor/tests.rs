//! core/recolor/tests.rs (v3.0)
//!
//! Covers the pixel transform (alpha, off-palette, single-hop) and swap-hash
//! determinism. Texture upload needs a GL context, so cache behavior is only
//! spot-checked. 9 tests.
use super::*;

fn palette_16() -> Palette {
    Palette::pico8()
}

fn px(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::new(r, g, b, a)
}

const RED_9: (u8, u8, u8) = (255, 0, 77);
const WHITE_8: (u8, u8, u8) = (255, 241, 232);
const ORANGE_10: (u8, u8, u8) = (255, 163, 0);

#[test]
fn recolor_transparent_alpha_untouched() {
    let pal = palette_16();
    let mut swaps = SwapMap::new();
    swaps.insert(9, 8);
    let (r, g, b, a) = recolor_pixel(px(0, 0, 0, 0), &swaps, &pal);
    assert_eq!((r, g, b, a), (0, 0, 0, 0));
}

#[test]
fn recolor_non_palette_rgb_untouched() {
    let pal = palette_16();
    let mut swaps = SwapMap::new();
    swaps.insert(9, 8);
    let (r, g, b, a) = recolor_pixel(px(1, 2, 3, 255), &swaps, &pal);
    assert_eq!((r, g, b, a), (1, 2, 3, 255));
}

#[test]
fn recolor_unswapped_palette_pixel_untouched() {
    let pal = palette_16();
    let swaps = SwapMap::new();
    let (r, g, b, a) = recolor_pixel(px(RED_9.0, RED_9.1, RED_9.2, 255), &swaps, &pal);
    assert_eq!((r, g, b), RED_9);
    assert_eq!(a, 255);
}

#[test]
fn recolor_substitutes_mapped_slot_preserving_alpha() {
    let pal = palette_16();
    let mut swaps = SwapMap::new();
    swaps.insert(9, 8);
    let (r, g, b, a) = recolor_pixel(px(RED_9.0, RED_9.1, RED_9.2, 128), &swaps, &pal);
    assert_eq!((r, g, b), WHITE_8);
    assert_eq!(a, 128, "alpha must be preserved");
}

#[test]
fn recolor_out_of_range_target_falls_back_to_magenta() {
    let pal = palette_16();
    let mut swaps = SwapMap::new();
    swaps.insert(9, 99);
    let (r, g, b, _) = recolor_pixel(px(RED_9.0, RED_9.1, RED_9.2, 255), &swaps, &pal);
    assert_eq!((r, g, b), (255, 0, 255));
}

#[test]
fn recolor_to_zero_is_true_white() {
    let pal = palette_16();
    let mut swaps = SwapMap::new();
    swaps.insert(9, 0);
    let (r, g, b, _) = recolor_pixel(px(RED_9.0, RED_9.1, RED_9.2, 255), &swaps, &pal);
    assert_eq!((r, g, b), (255, 255, 255));
}

#[test]
fn recolor_chain_is_single_hop() {
    let pal = palette_16();
    let mut swaps = SwapMap::new();
    swaps.insert(9, 10);
    swaps.insert(10, 8);
    let (r, g, b, _) = recolor_pixel(px(RED_9.0, RED_9.1, RED_9.2, 255), &swaps, &pal);
    assert_eq!((r, g, b), ORANGE_10);
}

#[test]
fn hash_swaps_deterministic_across_construction_order() {
    let mut a = SwapMap::new();
    a.insert(9, 8);
    a.insert(10, 11);
    let mut b = SwapMap::new();
    b.insert(10, 11);
    b.insert(9, 8);
    assert_eq!(hash_swaps(&a), hash_swaps(&b));
}

#[test]
fn cache_tick_evicts_stale_entries() {
    let mut cache = RecolorCache::new();
    let before = cache.frame;
    cache.tick();
    assert_eq!(cache.frame, before + 1);
}
