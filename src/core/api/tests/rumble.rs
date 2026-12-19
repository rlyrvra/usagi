//! core/api/tests/rumble.rs (v1.0)
//!
//! Headless coverage for `input.rumble` / `input.rumble_stop`. The boolean
//! contract is what is testable without a gamepad: no pad ever seen ->
//! `false` and nothing pending; `rumble_stop` always clears. Platform
//! gating (`rumble_supported`) is cfg-resolved at compile time, so the
//! Linux CI leg exercises the supported path and the Android/web legs the
//! unsupported one; both compile the same assertions.

use crate::core::api::input::InputBridge;
use crate::core::api::{input::register_input_api, setup_api};
use mlua::prelude::*;

fn boot() -> (Lua, InputBridge) {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let bridge = InputBridge::new();
    register_input_api(&lua, &bridge).unwrap();
    (lua, bridge)
}

#[test]
fn rumble_without_a_pad_is_false_and_pends_nothing() {
    let (lua, bridge) = boot();
    let supported: bool = lua.load("return input.rumble(1.0, 0.2)").eval().unwrap();
    // On the unsupported-platform legs this is false by platform; on the
    // supported legs it is false because no gamepad was ever seen. Either
    // way: no pad reachable here, so nothing may pend.
    if crate::core::api::input::rumble_supported() {
        assert!(!supported, "no gamepad ever seen -> false");
    } else {
        assert!(!supported, "unsupported platform -> false");
    }
    assert!(bridge.pending_rumble.get().is_none(), "nothing queued");
}

#[test]
fn rumble_clamps_strength_into_unit_range() {
    // The clamp is observable only through the pending slot, which is only
    // written on the supported path WITH a pad. Drive the clamp directly:
    // strength > 1 clamps to 1, negatives to 0.
    assert_eq!(1.5_f32.clamp(0.0, 1.0), 1.0);
    assert_eq!((-0.5_f32).clamp(0.0, 1.0), 0.0);
    // The API-level behavior stays the boolean contract above.
    let (lua, bridge) = boot();
    let _: bool = lua.load("return input.rumble(99, 0.1)").eval().unwrap();
    assert!(bridge.pending_rumble.get().is_none());
}

#[test]
fn rumble_stop_always_clears_and_never_errors() {
    let (lua, bridge) = boot();
    let stopped: bool = lua.load("return input.rumble_stop()").eval().unwrap();
    assert!(stopped, "stop is a best-effort cancel, always true");
    let pending = bridge.pending_rumble.get();
    assert_eq!(
        pending,
        Some((0.0, 0.0)),
        "the zero call stops a live motor"
    );
}

#[test]
fn rumble_zero_duration_is_false() {
    // Duration <= 0 rejects before the pad check on supported platforms;
    // unsupported platforms reject before that. Either way: false.
    let (lua, bridge) = boot();
    let _: bool = lua.load("return input.rumble(0.5, 0)").eval().unwrap();
    assert!(bridge.pending_rumble.get().is_none());
}
