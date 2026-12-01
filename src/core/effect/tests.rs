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
