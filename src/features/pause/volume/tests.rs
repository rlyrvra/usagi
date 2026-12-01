//! features/pause/volume/tests.rs (v2.0)
//!
//! Six-level walk, off-grid snap, and bar-count mapping. 3 tests.

use super::*;

#[test]
fn step_volume_walks_six_levels() {
    let mut v = 0.0;
    for expected in [0.2, 0.4, 0.6, 0.8, 1.0, 1.0] {
        v = step_volume(v, 1);
        assert!((v - expected).abs() < 1e-5, "got {v} expected {expected}");
    }
    for expected in [0.8, 0.6, 0.4, 0.2, 0.0, 0.0] {
        v = step_volume(v, -1);
        assert!((v - expected).abs() < 1e-5, "got {v} expected {expected}");
    }
}

#[test]
fn step_volume_snaps_offgrid_value() {
    // 0.55 snaps to 0.6 before stepping; +1 -> 0.8.
    let v = step_volume(0.55, 1);
    assert!((v - 0.8).abs() < 1e-5);
}

#[test]
fn volume_bars_filled_maps_each_step() {
    assert_eq!(volume_bars_filled(0.0), 0);
    assert_eq!(volume_bars_filled(0.2), 1);
    assert_eq!(volume_bars_filled(0.4), 2);
    assert_eq!(volume_bars_filled(0.6), 3);
    assert_eq!(volume_bars_filled(0.8), 4);
    assert_eq!(volume_bars_filled(1.0), 5);
}
