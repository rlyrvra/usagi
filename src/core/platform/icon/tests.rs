//! core/platform/icon/tests.rs (v2.0)
//!
//! Nearest-neighbor scaling and ICNS container validity. Both subjects are
//! native-only, so both tests are gated to match. 2 tests.

use super::*;

#[cfg(not(target_os = "emscripten"))]
#[test]
fn scale_nearest_doubles_a_2x2_to_4x4() {
    // r g
    // b w
    #[rustfmt::skip]
    let src: Vec<u8> = vec![
        255, 0, 0, 255,   0, 255, 0, 255,
        0, 0, 255, 255,   255, 255, 255, 255,
    ];
    let dst = scale_nearest(&src, 2, 2, 4, 4);
    assert_eq!(dst.len(), 4 * 4 * 4);
    for y in 0..2 {
        for x in 0..2 {
            let i = (y * 4 + x) * 4;
            assert_eq!(&dst[i..i + 4], &[255, 0, 0, 255]);
        }
    }
    for y in 2..4 {
        for x in 2..4 {
            let i = (y * 4 + x) * 4;
            assert_eq!(&dst[i..i + 4], &[255, 255, 255, 255]);
        }
    }
}

#[cfg(not(target_os = "emscripten"))]
#[test]
fn image_to_icns_returns_a_well_formed_container() {
    let src = Image::load_image_from_mem(".png", ICON_PNG).expect("decode embedded icon");
    let icns_bytes = image_to_icns(&src).expect("encode icns");
    assert!(icns_bytes.len() > 8, "icns output too small");
    assert_eq!(&icns_bytes[..4], b"icns", "missing icns magic header");
    let family = icns::IconFamily::read(std::io::Cursor::new(&icns_bytes)).expect("re-read icns");
    let icons = family.available_icons();
    assert!(
        icons.len() >= 3,
        "expected at least 3 icon entries, got {}",
        icons.len()
    );
}
