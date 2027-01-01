//! core/platform/render/tests.rs (v2.1)
//!
//! Word-wrap behavior with a fixed-width measurer, pixel-perfect scale
//! flooring, rotation-aware fit, and vector rotation round-trips. 15 tests,
//! moved verbatim from the inline module. v2.1 adds the fit golden matrix:
//! every engine-supported aspect pairing crossed with all three fit modes
//! (plus pixel-perfect and rotation), with exact golden numbers, so a fit
//! regression shows up as a specific wrong value instead of "looks wrong
//! on my device". The field row is the 16:10 Android 14 tablet case
//! (854x480 game, 1920x796 window) that motivated the regression lock.
use super::*;
use crate::config::{PixelPerfect as PP, ScreenFit as SF};

/// Fixed-width measurer: every char counts as 1 unit. Lets tests
/// use small integer widths and read the wrap behavior off the line
/// lengths directly.
fn ones(s: &str) -> f32 {
    s.chars().count() as f32
}

#[test]
fn wraps_at_word_boundary_when_line_fits() {
    let out = wrap_to_width(ones, "the quick brown fox", 10.0);
    assert_eq!(out, vec!["the quick", "brown fox"]);
}

#[test]
fn preserves_short_input_unchanged() {
    let out = wrap_to_width(ones, "hi there", 80.0);
    assert_eq!(out, vec!["hi there"]);
}

#[test]
fn hard_breaks_token_longer_than_max_width() {
    // The chunk-name shape that motivates this: a single path-like
    // token wider than the box. Has to break mid-token or the box
    // can't contain it.
    let out = wrap_to_width(ones, "/very/long/path/main.lua:42", 10.0);
    assert_eq!(out, vec!["/very/long", "/path/main", ".lua:42"]);
}

#[test]
fn long_token_after_short_word_starts_a_new_line_first() {
    // "ok " fits; the long token doesn't fit appended, so the short
    // word flushes first, then the long token hard-breaks on its own.
    let out = wrap_to_width(ones, "ok /very/long/path", 10.0);
    assert_eq!(out, vec!["ok", "/very/long", "/path"]);
}

#[test]
fn preserves_empty_input_lines_as_blank_output_lines() {
    let out = wrap_to_width(ones, "first\n\nsecond", 80.0);
    assert_eq!(out, vec!["first", "", "second"]);
}

#[test]
fn empty_input_produces_no_lines() {
    let out = wrap_to_width(ones, "", 80.0);
    assert!(out.is_empty());
}

#[test]
fn honors_each_input_line_independently() {
    // Wrap is per-input-line: a newline in the source is a hard
    // break regardless of how much room is left on the current line.
    let out = wrap_to_width(ones, "ab\ncd", 80.0);
    assert_eq!(out, vec!["ab", "cd"]);
}

#[test]
fn variable_width_measurer_drives_break_position() {
    // Mimic real fonts: 'm' is wider than 'i'. With max_w=4 and
    // i=1, m=3: "iiii" fits (4) but "iiiim" (4+3=7) doesn't, so
    // the wrap lands before the 'm'.
    let measure = |s: &str| {
        s.chars()
            .map(|c| if c == 'm' { 3.0 } else { 1.0 })
            .sum::<f32>()
    };
    let out = wrap_to_width(measure, "iiii m", 4.0);
    assert_eq!(out, vec!["iiii", "m"]);
}

const RES: Resolution = Resolution { w: 320.0, h: 180.0 };

#[test]
fn pixel_perfect_tolerates_fractional_rounding() {
    // 639px reported for a 640px 2x window (fractional scaling) must
    // still land on 2x, not floor 1.997 down to 1x.
    let vt = game_view_transform(639, 360, RES, PP::On, SF::Letterbox, 0);
    assert_eq!(vt.scale_x, 2.0);
    assert_eq!(vt.scale_y, 2.0);
}

#[test]
fn pixel_perfect_exact_multiple_is_integer() {
    let vt = game_view_transform(640, 360, RES, PP::On, SF::Letterbox, 0);
    assert_eq!(vt.scale_x, 2.0);
    assert_eq!(vt.scale_y, 2.0);
}

#[test]
fn pixel_perfect_does_not_overshoot_small_window() {
    // A genuinely ~1.5x window stays at 1x, not bumped to 2x.
    let vt = game_view_transform(500, 300, RES, PP::On, SF::Letterbox, 0);
    assert_eq!(vt.scale_x, 1.0);
    assert_eq!(vt.scale_y, 1.0);
}

#[test]
fn non_pixel_perfect_keeps_fractional_scale() {
    let vt = game_view_transform(640, 360, RES, PP::Off, SF::Letterbox, 0);
    assert_eq!(vt.scale_x, 2.0);
    assert_eq!(vt.scale_y, 2.0);
    let vt = game_view_transform(480, 270, RES, PP::Off, SF::Letterbox, 0);
    assert_eq!(vt.scale_x, 1.5);
    assert_eq!(vt.scale_y, 1.5);
}

#[test]
fn rotation_90_fits_against_swapped_footprint() {
    // A 320x180 game rotated 90deg has a 180x320 footprint. In a
    // 360x640 window that fits at 2x (360/180 and 640/320 both = 2),
    // where the unrotated fit would have been min(360/320,640/180)=1.125.
    let vt = game_view_transform(360, 640, RES, PP::Off, SF::Letterbox, 90);
    assert_eq!(vt.scale_x, 2.0);
    assert_eq!(vt.scale_y, 2.0);
    // Footprint is 360x640, exactly filling the window: top-left at 0,0.
    assert_eq!((vt.top_left_x, vt.top_left_y), (0.0, 0.0));
}

#[test]
fn rotation_180_matches_unrotated_fit() {
    let s0 = game_view_transform(640, 360, RES, PP::Off, SF::Letterbox, 0);
    let s180 = game_view_transform(640, 360, RES, PP::Off, SF::Letterbox, 180);
    assert_eq!(s0.scale_x, s180.scale_x);
}

#[test]
fn rotate_vec_turns_and_inverts() {
    // +x under 90deg CW (y-down) points down.
    assert_eq!(rotate_vec(1.0, 0.0, 90), (0.0, 1.0));
    assert_eq!(rotate_vec(1.0, 0.0, 180), (-1.0, 0.0));
    assert_eq!(rotate_vec(1.0, 0.0, 270), (0.0, -1.0));
    assert_eq!(rotate_vec(3.0, 4.0, 0), (3.0, 4.0));
    // Rotating then inverse-rotating restores the vector.
    let (x, y) = rotate_vec(3.0, 4.0, 90);
    assert_eq!(rotate_vec(x, y, 270), (3.0, 4.0));
}

// ---- v4.3 wave-2: screen_fit + pixel_perfect auto ---------------------------

#[test]
fn stretch_fills_the_window_per_axis() {
    // 640x720 window, 320x180 game: per-axis 2x and 4x, top-left pinned.
    let vt = game_view_transform(640, 720, RES, PP::Off, SF::Stretch, 0);
    assert_eq!(vt.scale_x, 2.0);
    assert_eq!(vt.scale_y, 4.0);
    assert_eq!((vt.top_left_x, vt.top_left_y), (0.0, 0.0));
    // Aspect ignored: the fractional axis keeps its fraction.
    let vt = game_view_transform(481, 270, RES, PP::Off, SF::Stretch, 0);
    assert!((vt.scale_x - 481.0 / 320.0).abs() < 1e-4);
    assert!((vt.scale_y - 1.5).abs() < 1e-4);
}

#[test]
fn cover_fills_with_crop_bars_become_overflow() {
    // Same 640x720 window: cover takes the MAX fit (4x), so the footprint
    // overflows horizontally — top-left goes negative.
    let vt = game_view_transform(640, 720, RES, PP::Off, SF::Cover, 0);
    assert_eq!(vt.scale_x, 4.0);
    assert_eq!(vt.scale_y, 4.0);
    assert_eq!(vt.top_left_x, -(320.0 * 4.0 - 640.0) / 2.0);
    assert_eq!(vt.top_left_y, 0.0);
}

#[test]
fn letterbox_takes_the_min_fit_with_bars() {
    // The historical behavior, for contrast with cover on the same window.
    let vt = game_view_transform(640, 720, RES, PP::Off, SF::Letterbox, 0);
    assert_eq!(vt.scale_x, 2.0);
    assert_eq!(vt.scale_y, 2.0);
    // Footprint is 640x360 in a 640x720 window: 180px bars, 90 each side.
    assert_eq!((vt.top_left_x, vt.top_left_y), (0.0, 180.0));
}

#[test]
fn auto_floors_only_within_the_15_percent_budget() {
    // 2.3x continuous: flooring to 2x loses 13% -> keep the integer scale.
    let vt = game_view_transform(
        (320.0 * 2.3) as i32,
        (180.0 * 2.3) as i32,
        RES,
        PP::Auto,
        SF::Letterbox,
        0,
    );
    assert_eq!(vt.scale_x, 2.0);
    // 2.6x continuous: flooring to 2x loses 23% -> keep the fractional fit.
    let vt = game_view_transform(
        (320.0 * 2.6) as i32,
        (180.0 * 2.6) as i32,
        RES,
        PP::Auto,
        SF::Letterbox,
        0,
    );
    assert!((vt.scale_x - 2.6).abs() < 0.02, "got {}", vt.scale_x);
    // On always floors regardless of waste.
    let vt = game_view_transform(
        (320.0 * 2.6) as i32,
        (180.0 * 2.6) as i32,
        RES,
        PP::On,
        SF::Letterbox,
        0,
    );
    assert_eq!(vt.scale_x, 2.0);
    // Off keeps the raw fraction.
    let vt = game_view_transform(
        (320.0 * 2.6) as i32,
        (180.0 * 2.6) as i32,
        RES,
        PP::Off,
        SF::Letterbox,
        0,
    );
    assert!((vt.scale_x - 2.6).abs() < 0.02);
}

// ---- v2.1: the fit golden matrix -------------------------------------------
//
// Golden numbers for every shape the engine must survive, crossed with the
// three fit modes. Each entry is (game w, game h, window w, window h):
//   16:9 game on 16:10 tablet  (the field report device, full + inset)
//   16:9 game on 16:9 window   (the trivial identity)
//   16:9 game at two more window sizes (BE THE BULLETFISH shapes)
//   portrait game in landscape + portrait windows
//   5:4 window (old desktop monitor), tall phone window, square game,
//   ultrawide phone window.
// The expected values were derived from the contract in game_view_transform:
// letterbox = uniform min-ratio fit with symmetric bars, cover = uniform
// max-ratio fit with overflow, stretch = per-axis fill with no clamp, and
// a sub-1.0 uniform fit clamps to 1.0 (the historical small-window
// behavior, locked here on purpose - see the clamp test below).
const SHAPES: [(f32, f32, i32, i32); 11] = [
    (854.0, 480.0, 1920, 1200), // 16:9 game, 16:10 tablet (field device)
    (854.0, 480.0, 1920, 796),  // same device after the inset settle
    (854.0, 480.0, 1920, 1080), // 16:9 game, 16:9 TV
    (320.0, 180.0, 1920, 1200), // 16:9 game, 16:10 tablet (BTB class)
    (320.0, 180.0, 608, 342),   // 16:9 game, exact 1.9x 16:9 window
    (480.0, 854.0, 1920, 1200), // portrait game, landscape tablet
    (480.0, 854.0, 1200, 1920), // portrait game, portrait tablet
    (960.0, 540.0, 1280, 1024), // 16:9 game, 5:4 desktop monitor
    (640.0, 360.0, 400, 800),   // 16:9 game, tall narrow phone window
    (400.0, 400.0, 1920, 1200), // square game, landscape tablet
    (480.0, 270.0, 2400, 1080), // 16:9 game, ultrawide phone window
];

fn res(w: f32, h: f32) -> Resolution {
    Resolution { w, h }
}

/// Letterbox: uniform min-ratio fit; a raw fit below 1.0 clamps to 1.0
/// (the historical small-window behavior). Bars are symmetric because the
/// top-left derives from the screen center minus half the footprint.
#[test]
fn golden_matrix_letterbox() {
    // (game, window, expected scale, expected top_left_x, expected top_left_y)
    #[allow(clippy::type_complexity)]
    const GOLDEN: [(&str, f32, f32, i32, i32, f32, f32, f32); 11] = [
        (
            "16:9@16:10",
            854.0,
            480.0,
            1920,
            1200,
            1920.0 / 854.0,
            960.0 - 854.0 * (1920.0 / 854.0) / 2.0,
            600.0 - 480.0 * (1920.0 / 854.0) / 2.0,
        ),
        (
            "16:9@inset",
            854.0,
            480.0,
            1920,
            796,
            796.0 / 480.0,
            960.0 - 854.0 * (796.0 / 480.0) / 2.0,
            398.0 - 480.0 * (796.0 / 480.0) / 2.0,
        ),
        (
            "16:9@16:9",
            854.0,
            480.0,
            1920,
            1080,
            1920.0 / 854.0,
            960.0 - 854.0 * (1920.0 / 854.0) / 2.0,
            540.0 - 480.0 * (1920.0 / 854.0) / 2.0,
        ),
        ("btb@16:10", 320.0, 180.0, 1920, 1200, 6.0, 0.0, 60.0),
        ("btb@1.9x", 320.0, 180.0, 608, 342, 1.9, 0.0, 0.0),
        (
            "portrait@land",
            480.0,
            854.0,
            1920,
            1200,
            1200.0 / 854.0,
            960.0 - 480.0 * (1200.0 / 854.0) / 2.0,
            600.0 - 854.0 * (1200.0 / 854.0) / 2.0,
        ),
        (
            "portrait@port",
            480.0,
            854.0,
            1200,
            1920,
            1920.0 / 854.0,
            600.0 - 480.0 * (1920.0 / 854.0) / 2.0,
            960.0 - 854.0 * (1920.0 / 854.0) / 2.0,
        ),
        (
            "16:9@5:4",
            960.0,
            540.0,
            1280,
            1024,
            1280.0 / 960.0,
            0.0,
            512.0 - 540.0 * (1280.0 / 960.0) / 2.0,
        ),
        (
            "tall phone",
            640.0,
            360.0,
            400,
            800,
            1.0,
            (400 / 2) as f32 - 640.0 / 2.0,
            (800 / 2) as f32 - 360.0 / 2.0,
        ),
        ("square@16:10", 400.0, 400.0, 1920, 1200, 3.0, 360.0, 0.0),
        ("ultrawide", 480.0, 270.0, 2400, 1080, 4.0, 240.0, 0.0),
    ];
    for (name, gw, gh, ww, wh, escale, etx, ety) in GOLDEN {
        let vt = game_view_transform(ww, wh, res(gw, gh), PP::Off, SF::Letterbox, 0);
        assert!(
            (vt.scale_x - escale).abs() < 1e-4 && (vt.scale_y - escale).abs() < 1e-4,
            "{name}: scale {}x{} != {} (letterbox must stay uniform)",
            vt.scale_x,
            vt.scale_y,
            escale
        );
        assert!(
            (vt.top_left_x - etx).abs() < 1e-4 && (vt.top_left_y - ety).abs() < 1e-4,
            "{name}: top_left {},{} != {},{}",
            vt.top_left_x,
            vt.top_left_y,
            etx,
            ety
        );
        // Letterbox never overflows unless the raw fit was below 1.0 (the
        // clamp row): with scale >= 1 the footprint fits with symmetric bars.
        let raw = (ww as f32 / gw).min(wh as f32 / gh);
        if raw >= 1.0 {
            assert!(
                etx >= -1e-3 && ety >= -1e-3,
                "{name}: letterbox with raw fit {raw} must not overflow (top_left {},{})",
                etx,
                ety
            );
        } else {
            assert!(
                etx < 0.0 || ety < 0.0,
                "{name}: clamped letterbox must overflow somewhere"
            );
        }
    }
    // The tall-phone shape is the only one whose raw letterbox fit (0.625)
    // sits below 1.0; assert the clamp is what produced the golden 1.0.
    let raw = game_view_transform(400, 800, res(640.0, 360.0), PP::Off, SF::Letterbox, 0);
    assert_eq!(raw.scale_x, 1.0, "sub-1.0 letterbox fit must clamp to 1.0");
}

/// Cover: uniform max-ratio fit; the footprint overflows the window on the
/// tighter axis (top-left negative) and never leaves bars.
#[test]
fn golden_matrix_cover() {
    #[allow(clippy::type_complexity)]
    const GOLDEN: [(&str, f32, f32, i32, i32, f32, f32, f32); 11] = [
        (
            "16:9@16:10",
            854.0,
            480.0,
            1920,
            1200,
            2.5,
            960.0 - 854.0 * 2.5 / 2.0,
            0.0,
        ),
        (
            "16:9@inset",
            854.0,
            480.0,
            1920,
            796,
            1920.0 / 854.0,
            960.0 - 854.0 * (1920.0 / 854.0) / 2.0,
            398.0 - 480.0 * (1920.0 / 854.0) / 2.0,
        ),
        (
            "16:9@16:9",
            854.0,
            480.0,
            1920,
            1080,
            2.25,
            960.0 - 854.0 * 2.25 / 2.0,
            0.0,
        ),
        (
            "btb@16:10",
            320.0,
            180.0,
            1920,
            1200,
            1200.0 / 180.0,
            960.0 - 320.0 * (1200.0 / 180.0) / 2.0,
            600.0 - 180.0 * (1200.0 / 180.0) / 2.0,
        ),
        ("btb@1.9x", 320.0, 180.0, 608, 342, 1.9, 0.0, 0.0),
        (
            "portrait@land",
            480.0,
            854.0,
            1920,
            1200,
            4.0,
            0.0,
            600.0 - 854.0 * 4.0 / 2.0,
        ),
        (
            "portrait@port",
            480.0,
            854.0,
            1200,
            1920,
            2.5,
            0.0,
            960.0 - 854.0 * 2.5 / 2.0,
        ),
        (
            "16:9@5:4",
            960.0,
            540.0,
            1280,
            1024,
            1024.0 / 540.0,
            640.0 - 960.0 * (1024.0 / 540.0) / 2.0,
            512.0 - 540.0 * (1024.0 / 540.0) / 2.0,
        ),
        (
            "tall phone",
            640.0,
            360.0,
            400,
            800,
            800.0 / 360.0,
            200.0 - 640.0 * (800.0 / 360.0) / 2.0,
            400.0 - 360.0 * (800.0 / 360.0) / 2.0,
        ),
        (
            "square@16:10",
            400.0,
            400.0,
            1920,
            1200,
            4.8,
            0.0,
            600.0 - 400.0 * 4.8 / 2.0,
        ),
        (
            "ultrawide",
            480.0,
            270.0,
            2400,
            1080,
            5.0,
            0.0,
            540.0 - 270.0 * 5.0 / 2.0,
        ),
    ];
    for (name, gw, gh, ww, wh, escale, etx, ety) in GOLDEN {
        let vt = game_view_transform(ww, wh, res(gw, gh), PP::Off, SF::Cover, 0);
        assert!(
            (vt.scale_x - escale).abs() < 1e-4 && (vt.scale_y - escale).abs() < 1e-4,
            "{name}: scale {}x{} != {} (cover must stay uniform)",
            vt.scale_x,
            vt.scale_y,
            escale
        );
        assert!(
            (vt.top_left_x - etx).abs() < 1e-4 && (vt.top_left_y - ety).abs() < 1e-4,
            "{name}: top_left {},{} != {},{}",
            vt.top_left_x,
            vt.top_left_y,
            etx,
            ety
        );
        // Cover never letterboxes: at least one axis exactly fills the
        // window (footprint >= window on both, == on one).
        let foot = footprint(res(gw, gh), escale, 0);
        assert!(
            foot.0 >= ww as f32 - 0.01 && foot.1 >= wh as f32 - 0.01,
            "{name}: cover must fill"
        );
    }
}

/// Stretch: per-axis fill, top-left pinned at (0,0), and no sub-1.0 clamp
/// (a small window legitimately shrinks the frame).
#[test]
fn golden_matrix_stretch() {
    #[allow(clippy::type_complexity)]
    const GOLDEN: [(&str, f32, f32, i32, i32, f32, f32); 11] = [
        ("16:9@16:10", 854.0, 480.0, 1920, 1200, 1920.0 / 854.0, 2.5),
        (
            "16:9@inset",
            854.0,
            480.0,
            1920,
            796,
            1920.0 / 854.0,
            796.0 / 480.0,
        ),
        ("16:9@16:9", 854.0, 480.0, 1920, 1080, 1920.0 / 854.0, 2.25),
        ("btb@16:10", 320.0, 180.0, 1920, 1200, 6.0, 1200.0 / 180.0),
        ("btb@1.9x", 320.0, 180.0, 608, 342, 1.9, 1.9),
        (
            "portrait@land",
            480.0,
            854.0,
            1920,
            1200,
            4.0,
            1200.0 / 854.0,
        ),
        (
            "portrait@port",
            480.0,
            854.0,
            1200,
            1920,
            2.5,
            1920.0 / 854.0,
        ),
        (
            "16:9@5:4",
            960.0,
            540.0,
            1280,
            1024,
            1280.0 / 960.0,
            1024.0 / 540.0,
        ),
        ("tall phone", 640.0, 360.0, 400, 800, 0.625, 800.0 / 360.0),
        ("square@16:10", 400.0, 400.0, 1920, 1200, 4.8, 3.0),
        ("ultrawide", 480.0, 270.0, 2400, 1080, 5.0, 4.0),
    ];
    for (name, gw, gh, ww, wh, esx, esy) in GOLDEN {
        let vt = game_view_transform(ww, wh, res(gw, gh), PP::Off, SF::Stretch, 0);
        assert!(
            (vt.scale_x - esx).abs() < 1e-4,
            "{name}: scale_x {} != {}",
            vt.scale_x,
            esx
        );
        assert!(
            (vt.scale_y - esy).abs() < 1e-4,
            "{name}: scale_y {} != {}",
            vt.scale_y,
            esy
        );
        assert_eq!(
            (vt.top_left_x, vt.top_left_y),
            (0.0, 0.0),
            "{name}: stretch pins the top-left"
        );
    }
    // The clamp must NOT touch stretch: the tall-phone shape keeps 0.625.
    let vt = game_view_transform(400, 800, res(640.0, 360.0), PP::Off, SF::Stretch, 0);
    assert!((vt.scale_x - 0.625).abs() < 1e-6, "stretch must not clamp");
}

/// Pixel-perfect floors the uniform fits to integer scales (Off keeps the
/// fraction, On always floors); after flooring the fit must STILL be
/// uniform and the footprint must still be whole-pixel aligned.
#[test]
fn golden_matrix_pixel_perfect() {
    for (gw, gh, ww, wh) in SHAPES {
        for fit in [SF::Letterbox, SF::Cover] {
            let raw = game_view_transform(ww, wh, res(gw, gh), PP::Off, fit, 0).scale_x;
            let vt = game_view_transform(ww, wh, res(gw, gh), PP::On, fit, 0);
            let expect = (raw + 0.02).floor().max(1.0);
            assert!(
                (vt.scale_x - expect).abs() < 1e-4 && vt.scale_x == vt.scale_y,
                "{}x{} in {}x{} {:?}: On scale {} != floor({})",
                gw,
                gh,
                ww,
                wh,
                fit,
                vt.scale_x,
                raw
            );
            assert!(
                vt.scale_x.fract() == 0.0,
                "{:?}: On must be an integer",
                fit
            );
            // Auto floors only within the 15% waste budget; at these window
            // sizes every shape either floors or keeps its raw fraction -
            // both outcomes keep the fit uniform, which is the invariant
            // that matters for the matrix.
            let vt = game_view_transform(ww, wh, res(gw, gh), PP::Auto, fit, 0);
            assert_eq!(vt.scale_x, vt.scale_y, "{:?}: Auto must stay uniform", fit);
        }
    }
}

/// The sub-1.0 clamp is a deliberate behavior (a 0.6x frame would render
/// the game unreadably small); lock its exact semantics for uniform fits:
/// scale 1.0, centered, overflow on the tight axis.
#[test]
fn windows_smaller_than_the_rt_clamp_to_one() {
    // Letterbox: 640x360 game in a 400x800 window clamps to 1.0.
    let vt = game_view_transform(400, 800, res(640.0, 360.0), PP::Off, SF::Letterbox, 0);
    assert_eq!(vt.scale_x, 1.0);
    assert_eq!((vt.top_left_x, vt.top_left_y), (-120.0, 220.0));
    // Cover in a smaller-than-RT window: max ratio still < 1, clamps to 1.0.
    let vt = game_view_transform(200, 150, res(320.0, 180.0), PP::Off, SF::Cover, 0);
    assert_eq!(vt.scale_x, 1.0);
    assert_eq!((vt.top_left_x, vt.top_left_y), (-60.0, -15.0));
    // Pixel-perfect On clamps the same way (floor(0.845)=0 -> max(1.0)).
    let vt = game_view_transform(200, 150, res(320.0, 180.0), PP::On, SF::Cover, 0);
    assert_eq!(vt.scale_x, 1.0);
}

/// The exact field-regression numbers: 854x480 game on the Android 14
/// tablet, before and after the inset settle. These are the values the
/// phone screenshot was pixel-solved against; any drift here is a
/// regression of the 16:10 fix itself.
#[test]
fn field_regression_16_9_game_on_16_10_tablet() {
    // Full display 1920x1200, cover: scale 2.5, x-overflow, no y-bar.
    let vt = game_view_transform(1920, 1200, res(854.0, 480.0), PP::Off, SF::Cover, 0);
    assert!((vt.scale_x - 2.5).abs() < 1e-6);
    assert!((vt.top_left_x - (960.0 - 854.0 * 2.5 / 2.0)).abs() < 1e-4);
    assert_eq!(vt.top_left_y, 0.0);
    // Inset-settled window 1920x796, cover: uniform 1920/854 with the top
    // 141.58 game-rows above the screen and the RT bottom at 937.5.
    let scale = 1920.0f32 / 854.0;
    let foot_h = 480.0 * scale; // 1079.155 (NOT 1080 - the 796 inset cuts it)
    let vt = game_view_transform(1920, 796, res(854.0, 480.0), PP::Off, SF::Cover, 0);
    assert!((vt.scale_x - scale).abs() < 1e-5, "got {}", vt.scale_x);
    assert!((vt.scale_y - scale).abs() < 1e-5);
    assert!((vt.top_left_x - (960.0 - 854.0 * scale / 2.0)).abs() < 1e-5); // ~0, x fills exactly
    assert!(
        (vt.top_left_y - (398.0 - foot_h / 2.0)).abs() < 1e-5,
        "got {}",
        vt.top_left_y
    );
    // The letterbox numbers on the same window (bars on x, none on y).
    let vt = game_view_transform(1920, 796, res(854.0, 480.0), PP::Off, SF::Letterbox, 0);
    assert!((vt.scale_x - 796.0 / 480.0).abs() < 1e-5);
    assert!((vt.top_left_y - (398.0 - 480.0 * (796.0 / 480.0) / 2.0)).abs() < 1e-5);
    assert!((vt.top_left_x - (960.0 - 854.0 * (796.0 / 480.0) / 2.0)).abs() < 1e-5);
}

/// Rotation must swap the fit footprint exactly as if the game resolution
/// itself were swapped: vt(rot=90) == vt(res swapped, rot=0) for every
/// shape and every uniform fit.
#[test]
fn golden_matrix_rotation_90_swaps_the_fit_footprint() {
    for (gw, gh, ww, wh) in SHAPES {
        for fit in [SF::Letterbox, SF::Cover] {
            let rotated = game_view_transform(ww, wh, res(gw, gh), PP::Off, fit, 90);
            let swapped = game_view_transform(ww, wh, res(gh, gw), PP::Off, fit, 0);
            assert!(
                (rotated.scale_x - swapped.scale_x).abs() < 1e-5
                    && (rotated.scale_y - swapped.scale_y).abs() < 1e-5,
                "{}x{} in {}x{} {:?}: rot90 scale {}x{} != swapped {}x{}",
                gw,
                gh,
                ww,
                wh,
                fit,
                rotated.scale_x,
                rotated.scale_y,
                swapped.scale_x,
                swapped.scale_y
            );
            // The rotated footprint matches the swapped-resolution footprint.
            let (frw, frh) = footprint(res(gw, gh), rotated.scale_x, 90);
            let (fsw, fsh) = footprint(res(gh, gw), swapped.scale_x, 0);
            assert!((frw - fsw).abs() < 1e-3 && (frh - fsh).abs() < 1e-3);
        }
        // Stretch is per-axis; the rotated fit divides each axis by the
        // swapped game dimension, which is exactly the swapped-resolution
        // unrotated fit (same axis, not crossed).
        let rotated = game_view_transform(ww, wh, res(gw, gh), PP::Off, SF::Stretch, 90);
        let swapped = game_view_transform(ww, wh, res(gh, gw), PP::Off, SF::Stretch, 0);
        assert!((rotated.scale_x - swapped.scale_x).abs() < 1e-5);
        assert!((rotated.scale_y - swapped.scale_y).abs() < 1e-5);
    }
}
