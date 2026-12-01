//! core/platform/render/tests.rs (v2.0)
//!
//! Word-wrap behavior with a fixed-width measurer, pixel-perfect scale
//! flooring, rotation-aware fit, and vector rotation round-trips. 15 tests,
//! moved verbatim from the inline module.
use super::*;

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
    let (scale, _, _) = game_view_transform(639, 360, RES, true, 0);
    assert_eq!(scale, 2.0);
}

#[test]
fn pixel_perfect_exact_multiple_is_integer() {
    let (scale, _, _) = game_view_transform(640, 360, RES, true, 0);
    assert_eq!(scale, 2.0);
}

#[test]
fn pixel_perfect_does_not_overshoot_small_window() {
    // A genuinely ~1.5x window stays at 1x, not bumped to 2x.
    let (scale, _, _) = game_view_transform(500, 300, RES, true, 0);
    assert_eq!(scale, 1.0);
}

#[test]
fn non_pixel_perfect_keeps_fractional_scale() {
    let (scale, _, _) = game_view_transform(640, 360, RES, false, 0);
    assert_eq!(scale, 2.0);
    let (scale, _, _) = game_view_transform(480, 270, RES, false, 0);
    assert_eq!(scale, 1.5);
}

#[test]
fn rotation_90_fits_against_swapped_footprint() {
    // A 320x180 game rotated 90deg has a 180x320 footprint. In a
    // 360x640 window that fits at 2x (360/180 and 640/320 both = 2),
    // where the unrotated fit would have been min(360/320,640/180)=1.125.
    let (scale, tlx, tly) = game_view_transform(360, 640, RES, false, 90);
    assert_eq!(scale, 2.0);
    // Footprint is 360x640, exactly filling the window: top-left at 0,0.
    assert_eq!((tlx, tly), (0.0, 0.0));
}

#[test]
fn rotation_180_matches_unrotated_fit() {
    let (s0, _, _) = game_view_transform(640, 360, RES, false, 0);
    let (s180, _, _) = game_view_transform(640, 360, RES, false, 180);
    assert_eq!(s0, s180);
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
