//! core/palette/tests.rs (v2.1)
//!
//! Slot lookups, sentinel behavior, true-white slot 0, reverse lookup,
//! and active-palette replacement. Each test resets the thread-local
//! first because other tests install custom palettes. 14 tests.

use super::*;

fn assert_rgb(c: Color, r: u8, g: u8, b: u8) {
    assert_eq!((c.r, c.g, c.b, c.a), (r, g, b, 255));
}

fn reset() {
    set_active(Palette::pico8());
}

#[test]
fn black() {
    reset();
    assert_rgb(color(1), 0, 0, 0);
}

#[test]
fn white() {
    reset();
    assert_rgb(color(8), 255, 241, 232);
}

#[test]
fn red() {
    reset();
    assert_rgb(color(9), 255, 0, 77);
}

#[test]
fn peach() {
    reset();
    assert_rgb(color(16), 255, 204, 170);
}

#[test]
fn every_palette_index_is_opaque() {
    reset();
    for i in 1..=16 {
        assert_eq!(color(i).a, 255, "index {i} should be fully opaque");
    }
}

#[test]
fn unknown_indices_return_magenta() {
    reset();
    let magenta = Color::new(255, 0, 255, 255);
    for i in [-1, 17, 99, i32::MAX, i32::MIN] {
        let c = color(i);
        assert_eq!(
            (c.r, c.g, c.b, c.a),
            (magenta.r, magenta.g, magenta.b, magenta.a),
            "index {i} should return magenta"
        );
    }
}

#[test]
fn slot_zero_is_true_white() {
    reset();
    assert_rgb(color(0), 255, 255, 255);
}

#[test]
fn slot_zero_is_true_white_under_custom_palette() {
    let custom = Palette::from_colors(vec![
        Color::new(10, 20, 30, 255),
        Color::new(40, 50, 60, 255),
    ]);
    set_active(custom);
    assert_rgb(color(0), 255, 255, 255);
    reset();
}

#[test]
fn pico8_palette_has_16_colors() {
    assert_eq!(Palette::pico8().len(), 16);
}

#[test]
fn index_of_returns_one_based_slot_for_every_pico8_color() {
    reset();
    for slot in 1..=16i32 {
        let c = color(slot);
        assert_eq!(
            index_of(c.r, c.g, c.b),
            Some(slot),
            "slot {slot}'s RGB should round-trip"
        );
    }
}

#[test]
fn index_of_returns_none_for_off_palette_rgb() {
    reset();
    assert!(index_of(1, 1, 1).is_none());
    assert!(index_of(255, 0, 0).is_none());
}

#[test]
fn index_of_ignores_alpha() {
    reset();
    let black = color(1);
    assert_eq!(index_of(black.r, black.g, black.b), Some(1));
}

#[test]
fn index_of_uses_active_palette() {
    let custom = Palette::from_colors(vec![
        Color::new(10, 20, 30, 255),
        Color::new(40, 50, 60, 255),
    ]);
    set_active(custom);
    assert_eq!(index_of(10, 20, 30), Some(1));
    assert_eq!(index_of(40, 50, 60), Some(2));
    assert!(index_of(0, 0, 0).is_none());
    reset();
}

#[test]
fn custom_palette_replaces_lookups() {
    let custom = Palette::from_colors(vec![
        Color::new(10, 20, 30, 255),
        Color::new(40, 50, 60, 255),
    ]);
    set_active(custom);
    assert_rgb(color(1), 10, 20, 30);
    assert_rgb(color(2), 40, 50, 60);
    let c3 = color(3);
    assert_eq!((c3.r, c3.g, c3.b), (255, 0, 255));
    reset();
}
