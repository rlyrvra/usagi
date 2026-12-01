//! core/pixels/tests.rs (v3.0)
//!
//! Coordinate sampling, bounds, and alpha-keyed sprite/image reads. 8 tests.

use super::*;

fn buf(width: i32, height: i32, pixels: Vec<Color>) -> Pixels {
    assert_eq!(pixels.len(), (width * height) as usize);
    Pixels {
        width,
        height,
        data: pixels,
    }
}

#[test]
fn get_returns_color_at_coordinates() {
    let red = Color::new(255, 0, 0, 255);
    let green = Color::new(0, 255, 0, 255);
    let blue = Color::new(0, 0, 255, 255);
    let white = Color::new(255, 255, 255, 255);
    let p = buf(2, 2, vec![red, green, blue, white]);
    assert_eq!(p.get(0, 0).map(|c| (c.r, c.g, c.b)), Some((255, 0, 0)));
    assert_eq!(p.get(1, 0).map(|c| (c.r, c.g, c.b)), Some((0, 255, 0)));
    assert_eq!(p.get(0, 1).map(|c| (c.r, c.g, c.b)), Some((0, 0, 255)));
    assert_eq!(p.get(1, 1).map(|c| (c.r, c.g, c.b)), Some((255, 255, 255)));
}

#[test]
fn get_returns_none_for_negative_coords() {
    let p = buf(2, 2, vec![Color::WHITE; 4]);
    assert!(p.get(-1, 0).is_none());
    assert!(p.get(0, -1).is_none());
    assert!(p.get(-1, -1).is_none());
}

#[test]
fn read_sprite_returns_nils_for_fully_transparent_pixel() {
    let transparent_black = Color::new(0, 0, 0, 0);
    let opaque_white = Color::new(255, 255, 255, 255);
    let sheet = Pixels {
        width: 2,
        height: 2,
        data: vec![transparent_black, opaque_white, opaque_white, opaque_white],
    };
    let (r, g, b, idx) = read_sprite(Some(&sheet), 2, 1, 0.0, 0.0);
    assert!(r.is_none() && g.is_none() && b.is_none() && idx.is_none());
    let (r2, _, _, _) = read_sprite(Some(&sheet), 2, 1, 1.0, 0.0);
    assert_eq!(r2, Some(255));
}

#[test]
fn get_returns_none_outside_width_or_height() {
    let p = buf(2, 2, vec![Color::WHITE; 4]);
    assert!(p.get(2, 0).is_none(), "x == width is out of bounds");
    assert!(p.get(0, 2).is_none(), "y == height is out of bounds");
    assert!(p.get(99, 99).is_none());
}

/// `read_image_px` shares `read_sprite`'s alpha-key and bounds contract but
/// samples a whole image instead of a sheet cell. The palette is pinned so the
/// slot assertion doesn't depend on test ordering.
#[test]
fn read_image_px_returns_rgb_and_palette_slot() {
    crate::core::palette::set_active(crate::palette::Palette::pico8());
    let red = Color::new(255, 0, 77, 255); // Pico-8 slot 9
    let img = buf(1, 1, vec![red]);
    assert_eq!(
        read_image_px(Some(&img), 0.0, 0.0),
        (Some(255), Some(0), Some(77), Some(9))
    );
}

#[test]
fn read_image_px_returns_nils_for_fully_transparent_pixel() {
    let img = buf(
        2,
        1,
        vec![Color::new(0, 0, 0, 0), Color::new(255, 255, 255, 255)],
    );
    let (r, g, b, idx) = read_image_px(Some(&img), 0.0, 0.0);
    assert!(r.is_none() && g.is_none() && b.is_none() && idx.is_none());
    let (r2, _, _, _) = read_image_px(Some(&img), 1.0, 0.0);
    assert_eq!(r2, Some(255));
}

#[test]
fn read_image_px_returns_nils_without_pixels_or_outside_bounds() {
    assert_eq!(read_image_px(None, 0.0, 0.0), NIL_PIXEL);
    let img = buf(2, 2, vec![Color::WHITE; 4]);
    assert_eq!(read_image_px(Some(&img), -1.0, 0.0), NIL_PIXEL);
    assert_eq!(read_image_px(Some(&img), 0.0, -1.0), NIL_PIXEL);
    assert_eq!(read_image_px(Some(&img), 2.0, 0.0), NIL_PIXEL);
    assert_eq!(read_image_px(Some(&img), 0.0, 2.0), NIL_PIXEL);
}

#[test]
fn read_image_px_rounds_float_coords_to_nearest_pixel() {
    let img = buf(
        2,
        2,
        vec![
            Color::new(255, 0, 0, 255),
            Color::new(0, 255, 0, 255),
            Color::new(0, 0, 255, 255),
            Color::new(255, 255, 255, 255),
        ],
    );
    // (0.6, 0.4) -> (1, 0) = green; (0.4, 0.6) -> (0, 1) = blue.
    let (r, g, b, _) = read_image_px(Some(&img), 0.6, 0.4);
    assert_eq!((r, g, b), (Some(0), Some(255), Some(0)));
    let (r, g, b, _) = read_image_px(Some(&img), 0.4, 0.6);
    assert_eq!((r, g, b), (Some(0), Some(0), Some(255)));
}
