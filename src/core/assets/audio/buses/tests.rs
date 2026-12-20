//! Pure logic tests for the bus levels and the duck ramp. The libraries'
//! multiply chains are covered by their own unit tests (the `apply_bus`
//! fields); the Lua surface drives these through `core/api/tests/audio.rs`.

use super::*;

#[test]
fn defaults_are_full_open() {
    let b = Buses::new();
    assert_eq!(b.level(Bus::Sfx), 1.0);
    assert_eq!(b.level(Bus::Music), 1.0);
    assert!(!b.ducking(Bus::Sfx));
}

#[test]
fn set_clamps_into_the_unit_range() {
    let mut b = Buses::new();
    b.set(Bus::Sfx, 1.7);
    assert_eq!(b.level(Bus::Sfx), 1.0);
    b.set(Bus::Sfx, -0.2);
    assert_eq!(b.level(Bus::Sfx), 0.0);
    b.set(Bus::Sfx, 0.4);
    assert_eq!(b.level(Bus::Sfx), 0.4);
}

#[test]
fn bus_parse_names_the_valid_set() {
    assert_eq!(Bus::parse("sfx"), Ok(Bus::Sfx));
    assert_eq!(Bus::parse("music"), Ok(Bus::Music));
    let err = Bus::parse("voice").unwrap_err();
    assert!(err.contains("sfx") && err.contains("music"), "{err}");
}

#[test]
fn duck_ramp_reaches_the_target_exactly() {
    let mut b = Buses::new();
    b.duck(Bus::Music, 0.2, 1.0);
    assert!(b.ducking(Bus::Music));
    // Halfway through the ramp: linear between 1.0 and 0.2.
    b.tick(0.5);
    assert!(
        (b.level(Bus::Music) - 0.6).abs() < 1e-5,
        "{}",
        b.level(Bus::Music)
    );
    // Past the end: lands exactly on target and the duck is done.
    b.tick(0.6);
    assert_eq!(b.level(Bus::Music), 0.2);
    assert!(!b.ducking(Bus::Music));
    // Ticking a finished duck is inert.
    assert!(!b.tick(1.0));
    assert_eq!(b.level(Bus::Music), 0.2);
}

#[test]
fn duck_from_a_reduced_level_and_restart_from_current() {
    let mut b = Buses::new();
    b.set(Bus::Sfx, 0.5);
    b.duck(Bus::Sfx, 0.0, 0.5);
    b.tick(0.25);
    assert!((b.level(Bus::Sfx) - 0.25).abs() < 1e-5);
    // A new duck restarts from the CURRENT level, not the original.
    b.duck(Bus::Sfx, 1.0, 0.5);
    b.tick(0.5);
    assert_eq!(b.level(Bus::Sfx), 1.0);
}

#[test]
fn instant_duck_when_seconds_is_zero() {
    let mut b = Buses::new();
    b.duck(Bus::Music, 0.0, 0.0);
    assert_eq!(b.level(Bus::Music), 0.0);
    assert!(!b.ducking(Bus::Music), "a zero-length duck does not linger");
}

#[test]
fn set_cancels_an_in_flight_duck_on_that_bus_only() {
    let mut b = Buses::new();
    b.duck(Bus::Sfx, 0.0, 1.0);
    b.duck(Bus::Music, 0.0, 1.0);
    b.set(Bus::Sfx, 0.7);
    assert!(!b.ducking(Bus::Sfx), "hand set cancels the sfx duck");
    assert!(b.ducking(Bus::Music), "the music duck survives");
    assert_eq!(b.level(Bus::Sfx), 0.7);
}

#[test]
fn duck_targets_clamp() {
    let mut b = Buses::new();
    b.duck(Bus::Sfx, 5.0, 0.1);
    b.tick(0.2);
    assert_eq!(b.level(Bus::Sfx), 1.0, "target clamped to 1");
}

#[test]
fn mute_persists_until_unmute_and_restores() {
    let mut b = Buses::new();
    b.set(Bus::Sfx, 0.6);
    b.mute(Bus::Sfx);
    assert_eq!(b.level(Bus::Sfx), 0.0);
    // A stray tick does not unmute.
    b.tick(1.0);
    assert_eq!(b.level(Bus::Sfx), 0.0);
    b.unmute(Bus::Sfx);
    assert_eq!(b.level(Bus::Sfx), 0.6, "unmute restores the pre-mute level");
}

#[test]
fn double_mute_keeps_the_first_restoration_point() {
    let mut b = Buses::new();
    b.set(Bus::Music, 0.4);
    b.mute(Bus::Music);
    b.set(Bus::Music, 0.0); // already muted; the memory stays 0.4
    b.mute(Bus::Music);
    b.unmute(Bus::Music);
    assert_eq!(b.level(Bus::Music), 0.4);
}

#[test]
fn unmute_without_a_mute_is_full_open() {
    let mut b = Buses::new();
    b.set(Bus::Music, 0.3);
    b.unmute(Bus::Music);
    assert_eq!(b.level(Bus::Music), 1.0);
}

#[test]
fn mute_on_one_bus_leaves_the_other() {
    let mut b = Buses::new();
    b.mute(Bus::Sfx);
    assert_eq!(b.level(Bus::Music), 1.0);
    b.unmute(Bus::Music); // no mute remembered: full open
    assert_eq!(b.level(Bus::Music), 1.0);
}

#[test]
fn tick_reports_changes_only_while_moving() {
    let mut b = Buses::new();
    assert!(!b.tick(0.1), "no duck: no change");
    b.duck(Bus::Music, 0.5, 0.2);
    assert!(b.tick(0.1), "ramping: changed");
    assert!(b.tick(0.1), "landing tick: changed");
    assert!(!b.tick(0.1), "landed: no change");
}
