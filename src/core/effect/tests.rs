//! core/effect/tests.rs (v3.0)
//!
//! Locks the stacking rule (longest duration / latest magnitude), linear decay,
//! and clamping. 13 tests, moved verbatim from the inline module.
use super::*;

#[test]
fn defaults_are_inert() {
    let e = Effects::new();
    assert!(!e.frozen());
    assert_eq!(e.time_scale(), 1.0);
    assert_eq!(e.flash_overlay(), None);
}

#[test]
fn hitstop_freezes_until_tick_drains_it() {
    let mut e = Effects::new();
    e.hitstop(0.05);
    assert!(e.frozen());
    e.tick(0.02);
    assert!(e.frozen());
    e.tick(0.05);
    assert!(!e.frozen());
}

#[test]
fn hitstop_takes_max_of_concurrent_calls() {
    let mut e = Effects::new();
    e.hitstop(0.1);
    e.hitstop(0.05);
    e.tick(0.06);
    assert!(e.frozen());
}

#[test]
fn shake_offset_zero_when_inactive() {
    let mut e = Effects::new();
    assert_eq!(e.shake_offset(), (0.0, 0.0));
}

#[test]
fn shake_offset_bounded_by_intensity_and_decays() {
    let mut e = Effects::new();
    e.screen_shake(1.0, 4.0);
    let (x, y) = e.shake_offset();
    let mag = (x * x + y * y).sqrt();
    assert!(mag <= 4.0 + 1e-4, "expected |offset| <= 4, got {mag}");
    e.tick(0.5);
    let (x, y) = e.shake_offset();
    let mag = (x * x + y * y).sqrt();
    assert!(
        mag <= 2.0 + 1e-4,
        "expected decayed |offset| <= 2, got {mag}"
    );
}

#[test]
fn shake_takes_max_duration_latest_intensity() {
    let mut e = Effects::new();
    e.screen_shake(0.1, 2.0);
    e.screen_shake(0.5, 4.0);
    e.tick(0.2);
    // 0.3 left of 0.5 at intensity 4 -> max mag 2.4.
    let (x, y) = e.shake_offset();
    let mag = (x * x + y * y).sqrt();
    assert!(mag <= 2.4 + 1e-4, "got {mag}");

    let mut e = Effects::new();
    e.screen_shake(1.0, 4.0);
    e.screen_shake(0.1, 2.0);
    let (x, y) = e.shake_offset();
    let mag = (x * x + y * y).sqrt();
    assert!(mag <= 2.0 + 1e-4, "latest intensity should win, got {mag}");
}

#[test]
fn flash_overlay_decays_linearly_then_clears() {
    let mut e = Effects::new();
    e.flash(0.4, 7);
    let (c, a) = e.flash_overlay().unwrap();
    assert_eq!(c, 7);
    assert_eq!(a, 255);
    e.tick(0.2);
    let (_, a) = e.flash_overlay().unwrap();
    assert!((120..=135).contains(&a), "got {a}");
    e.tick(0.3);
    assert_eq!(e.flash_overlay(), None);
}

#[test]
fn flash_takes_max_duration_latest_color() {
    let mut e = Effects::new();
    e.flash(0.5, 8);
    e.flash(0.2, 11);
    let (c, _) = e.flash_overlay().unwrap();
    assert_eq!(c, 11, "latest color should win");
}

#[test]
fn slow_mo_scales_dt_until_expiry() {
    let mut e = Effects::new();
    assert_eq!(e.time_scale(), 1.0);
    e.slow_mo(0.5, 0.25);
    assert_eq!(e.time_scale(), 0.25);
    e.tick(0.4);
    assert_eq!(e.time_scale(), 0.25);
    e.tick(0.2);
    assert_eq!(e.time_scale(), 1.0);
}

#[test]
fn slow_mo_takes_max_duration_latest_scale() {
    let mut e = Effects::new();
    e.slow_mo(0.5, 0.5);
    e.slow_mo(0.1, 0.1);
    assert_eq!(e.time_scale(), 0.1);
    e.tick(0.3);
    assert_eq!(e.time_scale(), 0.1);
    e.tick(0.3);
    assert_eq!(e.time_scale(), 1.0);
}

#[test]
fn negative_inputs_are_clamped_to_zero() {
    let mut e = Effects::new();
    e.hitstop(-1.0);
    e.screen_shake(-0.1, -2.0);
    e.flash(-0.5, 4);
    e.slow_mo(-1.0, -0.5);
    assert!(!e.frozen());
    assert_eq!(e.shake_offset(), (0.0, 0.0));
    assert_eq!(e.flash_overlay(), None);
    assert_eq!(e.time_scale(), 1.0);
}

#[test]
fn zero_duration_is_a_no_op() {
    let mut e = Effects::new();
    e.hitstop(0.0);
    e.screen_shake(0.0, 4.0);
    assert!(!e.frozen());
    assert_eq!(e.shake_offset(), (0.0, 0.0));
}

#[test]
fn reset_clears_every_active_timer() {
    let mut e = Effects::new();
    e.hitstop(100.0);
    e.screen_shake(5.0, 8.0);
    e.flash(2.0, 3);
    e.slow_mo(1.0, 0.25);
    assert!(e.frozen());
    e.reset();
    assert!(!e.frozen());
    assert_eq!(e.time_scale(), 1.0);
    assert_eq!(e.flash_overlay(), None);
    assert_eq!(e.shake_offset(), (0.0, 0.0));
}

// ==================== Transition (v4.1) ====================

#[test]
fn transition_phase_math_fade() {
    let mut e = Effects::new();
    e.start_transition(TransitionKind::Fade, 8, 0.5, 0.2, None);
    // In-phase: alpha ramps 0 -> 255 across 0.5 s.
    e.tick(0.25);
    let Some(TransitionOverlay::Fade { alpha, .. }) = e.transition_overlay(320.0, 180.0) else {
        panic!("expected fade overlay");
    };
    assert_eq!(alpha, 128, "halfway through the in-phase ramp");
    e.tick(0.25);
    // Hold window: fully covered.
    assert!(e.transition_covered());
    let Some(TransitionOverlay::Fade { alpha, .. }) = e.transition_overlay(320.0, 180.0) else {
        panic!("expected fade overlay");
    };
    assert_eq!(alpha, 255);
    // Out-phase: at t = 0.8 (0.5 in + 0.2 hold + 0.1 out) the ramp is 20%
    // down. Note covered() stays true THROUGH the exact hold end (the
    // epsilon exists for boundary-frame polls), so the out-phase assert
    // lands strictly past it.
    e.tick(0.3);
    assert!(!e.transition_covered(), "out-phase is not covered");
    let Some(TransitionOverlay::Fade { alpha, .. }) = e.transition_overlay(320.0, 180.0) else {
        panic!("expected fade overlay");
    };
    assert_eq!(alpha, 204, "out-phase at 20%: 255 * 0.8");
    e.tick(1.0);
    assert!(
        e.transition_overlay(320.0, 180.0).is_none(),
        "transition ended"
    );
}

#[test]
fn transition_covered_window_is_exact() {
    let mut e = Effects::new();
    e.start_transition(TransitionKind::Fade, 0, 0.5, 0.1, None);
    e.tick(0.4999);
    assert!(!e.transition_covered(), "in-phase is not covered");
    e.tick(0.0001);
    assert!(e.transition_covered(), "hold start is covered");
    e.tick(0.101);
    // Hold + EPSILON boundary: covered() allows the exact hold end frame,
    // but a tick past it is out-phase.
    assert!(
        !e.transition_covered(),
        "out-phase (past hold + epsilon) is not covered"
    );
}

#[test]
fn transition_wipe_geometry() {
    let mut e = Effects::new();
    // WipeLeft enters from the right edge moving left.
    e.start_transition(TransitionKind::WipeLeft, 9, 1.0, 0.0, None);
    e.tick(0.5);
    let Some(TransitionOverlay::Wipe { rect, .. }) = e.transition_overlay(320.0, 180.0) else {
        panic!("expected wipe overlay");
    };
    assert_eq!(
        rect,
        (160.0, 0.0, 160.0, 180.0),
        "half the screen, right side"
    );
    e.tick(0.5);
    // In-phase complete (phase 1.0, hold 0): full coverage.
    let Some(TransitionOverlay::Wipe { rect, .. }) = e.transition_overlay(320.0, 180.0) else {
        panic!("expected wipe overlay");
    };
    assert_eq!(
        rect,
        (0.0, 0.0, 320.0, 180.0),
        "fully covered at the phase end"
    );
    // Out-phase: the edge continues leftward, revealing from the left.
    e.tick(0.5);
    let Some(TransitionOverlay::Wipe { rect, .. }) = e.transition_overlay(320.0, 180.0) else {
        panic!("expected wipe overlay");
    };
    assert_eq!(rect, (160.0, 0.0, 160.0, 180.0), "half revealed");
    e.tick(0.5);
    assert!(
        e.transition_overlay(320.0, 180.0).is_none(),
        "total = 2.0 s: the transition ends, nothing covered"
    );

    // WipeUp enters from the bottom edge moving up.
    let mut e = Effects::new();
    e.start_transition(TransitionKind::WipeUp, 9, 1.0, 0.0, None);
    e.tick(0.25);
    let Some(TransitionOverlay::Wipe { rect, .. }) = e.transition_overlay(320.0, 180.0) else {
        panic!("expected wipe overlay");
    };
    assert_eq!(rect, (0.0, 135.0, 320.0, 45.0), "bottom quarter covered");
}

#[test]
fn transition_iris_geometry() {
    let mut e = Effects::new();
    e.start_transition(TransitionKind::Iris, 0, 1.0, 0.0, Some((160.0, 90.0)));
    e.tick(0.0);
    // Coverage 0: the ring's inner radius must reach the farthest corner.
    let Some(TransitionOverlay::Iris {
        center, inner_r, ..
    }) = e.transition_overlay(320.0, 180.0)
    else {
        panic!("expected iris overlay");
    };
    assert_eq!(center, (160.0, 90.0));
    let expected_r = ((160.0_f32).powi(2) + (90.0_f32).powi(2)).sqrt();
    assert!((inner_r - expected_r).abs() < 0.01, "inner_r = {inner_r}");
    e.tick(1.0);
    // Fully covered: degenerated to a full rect.
    let Some(TransitionOverlay::Wipe { rect, .. }) = e.transition_overlay(320.0, 180.0) else {
        panic!("expected the full-cover rect");
    };
    assert_eq!(rect, (0.0, 0.0, 320.0, 180.0));
}

#[test]
fn transition_iris_defaults_to_screen_center() {
    let mut e = Effects::new();
    e.start_transition(TransitionKind::Iris, 0, 1.0, 0.0, None);
    e.tick(0.0);
    let Some(TransitionOverlay::Iris { center, .. }) = e.transition_overlay(320.0, 180.0) else {
        panic!("expected iris overlay");
    };
    assert_eq!(center, (160.0, 90.0), "no iris arg = screen center");
}

#[test]
fn transition_replace_cancel_and_stop() {
    let mut e = Effects::new();
    e.start_transition(TransitionKind::Fade, 0, 10.0, 0.0, None);
    // A new transition replaces the in-flight one (scene switches are
    // intentional, not additive).
    e.start_transition(TransitionKind::WipeLeft, 9, 0.5, 0.0, None);
    e.tick(0.5);
    e.tick(0.5);
    assert!(
        e.transition_overlay(320.0, 180.0).is_none(),
        "replaced one ended on its own"
    );
    e.start_transition(TransitionKind::Fade, 0, 10.0, 0.0, None);
    e.cancel_transition();
    assert!(e.transition_overlay(320.0, 180.0).is_none());
    e.start_transition(TransitionKind::Fade, 0, 10.0, 0.0, None);
    e.reset();
    assert!(
        e.transition_overlay(320.0, 180.0).is_none(),
        "reset clears it"
    );
}

#[test]
fn transition_kind_parse_names_the_valid_set() {
    assert_eq!(TransitionKind::parse("fade"), Ok(TransitionKind::Fade));
    assert_eq!(
        TransitionKind::parse("wipe_left"),
        Ok(TransitionKind::WipeLeft)
    );
    assert_eq!(TransitionKind::parse("iris"), Ok(TransitionKind::Iris));
    let err = TransitionKind::parse("spin").unwrap_err();
    assert!(
        err.contains("fade, wipe_left, wipe_right, wipe_up, wipe_down, iris"),
        "got: {err}"
    );
}

#[test]
fn transition_survives_slow_mo_real_time() {
    // The transition decays with REAL dt (effects.tick gets real dt), so a
    // slow-mo scene switch still finishes on schedule: total = phases + hold
    // regardless of time_scale.
    let mut e = Effects::new();
    e.start_transition(TransitionKind::Fade, 0, 0.5, 0.0, None);
    e.slow_mo(10.0, 0.1);
    e.tick(0.5);
    e.tick(0.5);
    assert!(
        e.transition_overlay(320.0, 180.0).is_none(),
        "real-time decay finishes the transition"
    );
}
