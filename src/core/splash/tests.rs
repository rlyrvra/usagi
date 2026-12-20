//! Phase-math tests for the boot splash. Pure logic — no window, no GPU.
//! Boundaries are asserted exactly because the choreography constants double
//! as the documented contract (README "Splash screen").

use super::*;

/// Helper: a splash advanced by `dt` steps.
fn advanced(steps: u32, dt: f32) -> Splash {
    let mut s = Splash::new();
    for _ in 0..steps {
        s.tick(dt);
    }
    s
}

#[test]
fn starts_active_at_zero() {
    let s = Splash::new();
    assert!(s.active());
    assert_eq!(s.t(), 0.0);
    assert_eq!(s.logo_alpha(), 0);
    assert_eq!(s.text_alpha(), 0);
    assert_eq!(s.hop_offset(), 0.0);
    assert_eq!(s.squash(), 1.0);
    assert_eq!(s.bob(), 0.0);
}

#[test]
fn logo_alpha_ramps_in_over_fade_in() {
    let mut s = Splash::new();
    let dt = Splash::FADE_IN / 4.0;
    let quarter = s.logo_alpha();
    s.tick(dt);
    let half = s.logo_alpha();
    assert!(quarter < half);
    assert!(half < 255);
    // Past the ramp (5 x 0.05 = 0.25 > FADE_IN): fully in.
    s.tick(dt);
    s.tick(dt);
    s.tick(dt);
    assert_eq!(s.logo_alpha(), 255);
}

#[test]
fn text_alpha_opens_exactly_at_text_start() {
    let mut s = Splash::new();
    s.tick(Splash::TEXT_START);
    assert_eq!(s.text_alpha(), 0);
    s.tick(0.01);
    assert!(s.text_alpha() > 0);
    // Fully in at TEXT_IN, holds until the fade.
    s.tick(Splash::TEXT_IN - Splash::TEXT_START);
    assert_eq!(s.text_alpha(), 255);
}

#[test]
fn fade_out_is_shared_and_exact() {
    let mut s = Splash::new();
    s.tick(Splash::FADE_START);
    // Exactly at FADE_START: nothing faded yet.
    assert_eq!(s.logo_alpha(), 255);
    assert_eq!(s.text_alpha(), 255);
    // Halfway through the out-phase: both halve together (round-half-up
    // at 127.5 gives 128).
    let half = (Splash::TOTAL - Splash::FADE_START) / 2.0;
    s.tick(half);
    assert_eq!(s.logo_alpha(), 128);
    assert_eq!(s.text_alpha(), 128);
    // At TOTAL: black, and the gate opens.
    s.tick(half);
    assert_eq!(s.logo_alpha(), 0);
    assert_eq!(s.text_alpha(), 0);
    assert!(!s.active());
}

#[test]
fn tick_past_total_deactivates_even_with_a_huge_frame() {
    let mut s = Splash::new();
    s.tick(10.0);
    assert!(!s.active());
    // Frozen: further ticks on an inactive splash are a no-op by contract
    // (the frame loop stops consulting it, but tick stays safe).
    s.tick(10.0);
    assert!(!s.active());
}

#[test]
fn hop_is_a_parabola_rest_to_rest_with_the_documented_peak() {
    let mut s = Splash::new();
    s.tick(Splash::HOP / 2.0);
    let peak = s.hop_offset();
    assert!((peak - (-Splash::HOP_HEIGHT)).abs() < 1e-4, "peak {peak}");
    s.tick(Splash::HOP / 2.0);
    assert_eq!(s.hop_offset(), 0.0, "lands back at rest");
    s.tick(0.5);
    assert_eq!(s.hop_offset(), 0.0, "stays at rest after landing");
}

#[test]
fn squash_dips_only_in_the_landing_window() {
    assert_eq!(Splash::new().squash(), 1.0);
    let mut s = Splash::new();
    s.tick(Splash::HOP + 0.075); // window midpoint
    let dipped = s.squash();
    assert!(
        (dipped - Splash::SQUASH_MIN).abs() < 1e-4,
        "midpoint should hit SQUASH_MIN, got {dipped}"
    );
    let mut s = Splash::new();
    s.tick(Splash::SQUASH_END);
    assert_eq!(s.squash(), 1.0, "recovered after the window");
    let mut s = Splash::new();
    s.tick(Splash::HOP);
    assert_eq!(s.squash(), 1.0, "window starts at the landing, not before");
}

#[test]
fn bob_starts_after_the_landing_and_is_small() {
    assert_eq!(Splash::new().bob(), 0.0);
    let mut s = Splash::new();
    s.tick(Splash::HOP + 0.3);
    assert!(
        s.bob().abs() <= 1.0 + 1e-4,
        "bob stays within 1 px, got {}",
        s.bob()
    );
}

#[test]
fn skip_jumps_to_the_fade_not_the_end() {
    let mut s = Splash::new();
    s.tick(0.1);
    s.skip();
    assert_eq!(s.t(), Splash::FADE_START, "skip lands exactly at the fade");
    assert!(s.active(), "the fade still plays after a skip");
    // The skipped splash then expires on schedule.
    s.tick(Splash::TOTAL - Splash::FADE_START);
    assert!(!s.active());
}

#[test]
fn skip_is_a_no_op_once_fading_or_done() {
    let mut s = Splash::new();
    s.tick(Splash::FADE_START + 0.1);
    let t = s.t();
    s.skip();
    assert_eq!(s.t(), t, "mid-fade skip must not rewind");
    s.tick(Splash::TOTAL);
    assert!(!s.active());
    s.skip();
    assert!(!s.active(), "skip cannot resurrect a finished splash");
}

#[test]
fn negative_dt_is_clamped() {
    let mut s = Splash::new();
    s.tick(-1.0);
    assert_eq!(s.t(), 0.0);
    assert!(s.active());
}

#[test]
fn default_matches_new() {
    assert_eq!(Splash::default().t(), Splash::new().t());
}

/// Silence the unused-helper lint when the helper is only used above.
#[test]
fn advanced_helper_smoke() {
    let s = advanced(10, 0.2);
    assert!(!s.active(), "10 x 0.2s crosses TOTAL");
}
