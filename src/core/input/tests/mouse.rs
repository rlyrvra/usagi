//! core/input/tests/mouse.rs (v2.0)
//!
//! Mouse constant alignment, the screen-to-game inversion across scales and
//! rotation, game-area bounds, and the scroll field. 9 tests.
//! Phase 5 target: core/input/mouse.rs.

use crate::config::Resolution;
use crate::input::{
    InputState, MOUSE_LEFT, MOUSE_MIDDLE, MOUSE_RIGHT, mouse_button_from_u32, point_in_game_area,
    screen_to_game,
};
use sola_raylib::prelude::MouseButton;

#[test]
fn mouse_constants_match_raylib_enum() {
    assert_eq!(MOUSE_LEFT, MouseButton::MOUSE_BUTTON_LEFT as u32);
    assert_eq!(MOUSE_RIGHT, MouseButton::MOUSE_BUTTON_RIGHT as u32);
    assert_eq!(MOUSE_MIDDLE, MouseButton::MOUSE_BUTTON_MIDDLE as u32);
}

/// raylib also defines SIDE/EXTRA/FORWARD/BACK at 3..=6; Usagi exposes only
/// the three core buttons, so anything past those must miss.
#[test]
fn unknown_mouse_buttons_map_to_none() {
    assert!(mouse_button_from_u32(3).is_none());
    assert!(mouse_button_from_u32(99).is_none());
}

#[test]
fn screen_to_game_at_clean_4x_scale() {
    let (sw, sh) = (1280, 720);
    let res = Resolution::DEFAULT;
    assert_eq!(
        screen_to_game(
            640.0,
            360.0,
            sw,
            sh,
            res,
            crate::config::PixelPerfect::Off,
            crate::config::ScreenFit::Letterbox,
            0
        ),
        (160, 90)
    );
    assert_eq!(
        screen_to_game(
            0.0,
            0.0,
            sw,
            sh,
            res,
            crate::config::PixelPerfect::Off,
            crate::config::ScreenFit::Letterbox,
            0
        ),
        (0, 0)
    );
    assert_eq!(
        screen_to_game(
            1280.0,
            720.0,
            sw,
            sh,
            res,
            crate::config::PixelPerfect::Off,
            crate::config::ScreenFit::Letterbox,
            0
        ),
        (320, 180),
        "should return out-of-range, not clamp"
    );
}

/// 800x600: width-limited scale 2.5, scaled height 450, so 75px bars top and
/// bottom. A click on the top bar must yield negative y.
#[test]
fn screen_to_game_letterbox_yields_out_of_range() {
    let (sw, sh) = (800, 600);
    let res = Resolution::DEFAULT;
    let (cx, cy) = screen_to_game(
        400.0,
        300.0,
        sw,
        sh,
        res,
        crate::config::PixelPerfect::Off,
        crate::config::ScreenFit::Letterbox,
        0,
    );
    assert_eq!((cx, cy), (160, 90));
    let (_, top_y) = screen_to_game(
        400.0,
        10.0,
        sw,
        sh,
        res,
        crate::config::PixelPerfect::Off,
        crate::config::ScreenFit::Letterbox,
        0,
    );
    assert!(top_y < 0, "expected negative y for top bar, got {top_y}");
}

#[test]
fn screen_to_game_pixel_perfect_floors_scale() {
    let (sw, sh) = (800, 600);
    let res = Resolution::DEFAULT;
    let (free, _) = screen_to_game(
        400.0,
        300.0,
        sw,
        sh,
        res,
        crate::config::PixelPerfect::Off,
        crate::config::ScreenFit::Letterbox,
        0,
    );
    let (pp, _) = screen_to_game(
        400.0,
        300.0,
        sw,
        sh,
        res,
        crate::config::PixelPerfect::On,
        crate::config::ScreenFit::Letterbox,
        0,
    );
    assert_eq!(free, 160);
    assert_eq!(pp, 160, "center stays mapped to game center either way");
    // Free scale 2.5 vs pp scale 2.0: a 100px window offset maps differently.
    let (free_x, _) = screen_to_game(
        500.0,
        300.0,
        sw,
        sh,
        res,
        crate::config::PixelPerfect::Off,
        crate::config::ScreenFit::Letterbox,
        0,
    );
    let (pp_x, _) = screen_to_game(
        500.0,
        300.0,
        sw,
        sh,
        res,
        crate::config::PixelPerfect::On,
        crate::config::ScreenFit::Letterbox,
        0,
    );
    assert_eq!(free_x, 200);
    assert_eq!(pp_x, 210);
}

#[test]
fn screen_to_game_at_custom_resolution() {
    let (sw, sh) = (1920, 1080);
    let res = Resolution { w: 480.0, h: 270.0 };
    assert_eq!(
        screen_to_game(
            960.0,
            540.0,
            sw,
            sh,
            res,
            crate::config::PixelPerfect::Off,
            crate::config::ScreenFit::Letterbox,
            0
        ),
        (240, 135)
    );
}

/// Under 90deg the game's (0,0) blits to the window's top-right, so the
/// inverse must map that screen point back to (0,0).
#[test]
fn screen_to_game_inverts_90deg_rotation() {
    let (sw, sh) = (360, 640);
    let res = Resolution::DEFAULT;
    assert_eq!(
        screen_to_game(
            180.0,
            320.0,
            sw,
            sh,
            res,
            crate::config::PixelPerfect::Off,
            crate::config::ScreenFit::Letterbox,
            90
        ),
        (160, 90)
    );
    assert_eq!(
        screen_to_game(
            360.0,
            0.0,
            sw,
            sh,
            res,
            crate::config::PixelPerfect::Off,
            crate::config::ScreenFit::Letterbox,
            90
        ),
        (0, 0)
    );
}

#[test]
fn point_in_game_area_bounds() {
    let res = Resolution { w: 320.0, h: 180.0 };
    assert!(point_in_game_area(0, 0, res));
    assert!(point_in_game_area(319, 179, res));
    assert!(point_in_game_area(160, 90, res));
    assert!(!point_in_game_area(-1, 90, res));
    assert!(!point_in_game_area(90, -1, res));
    assert!(!point_in_game_area(320, 90, res));
    assert!(!point_in_game_area(90, 180, res));
}

#[test]
fn mouse_scroll_returns_sampled_value() {
    let state = InputState {
        mouse_scroll: 1.5,
        ..InputState::default()
    };
    assert_eq!(state.mouse_scroll(), 1.5);
    let state = InputState {
        mouse_scroll: -2.0,
        ..InputState::default()
    };
    assert_eq!(state.mouse_scroll(), -2.0);
    assert_eq!(InputState::default().mouse_scroll(), 0.0);
}
