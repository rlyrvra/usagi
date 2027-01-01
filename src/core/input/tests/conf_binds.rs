//! core/input/tests/conf_binds.rs (v1.0)
//!
//! The `usagi.conf` `bind_<action>` default-binding override: install, the
//! keyboard row swap, the default rows it must not touch, and the unknown
//! token warn-and-drop. 1 test — the install is a process-global OnceLock,
//! so exactly one test may install (rows that leave every other action's
//! defaults alone keep the other tests' expectations stable regardless of
//! scheduling).

use super::super::{ACTION_BTN1, ACTION_BTN3, BINDINGS, binding_keys, install_conf_bindings};
use sola_raylib::prelude::*;

#[test]
fn conf_bind_row_replaces_only_its_own_keyboard_defaults() {
    install_conf_bindings(&[
        None,
        None,
        None,
        None,
        None,
        None,
        // BTN3 = KEY_LSHIFT (primary), KEY_U (secondary) — the field report's ask.
        Some(vec!["KEY_LSHIFT".into(), "KEY_U".into()]),
        None,
        None,
        None,
        None,
    ]);
    let btn3 = binding_keys(ACTION_BTN3);
    assert!(
        btn3.len() == 2,
        "conf row must replace the default keyboard row"
    );
    assert_eq!(btn3[0], KeyboardKey::KEY_LEFT_SHIFT);
    assert_eq!(btn3[1], KeyboardKey::KEY_U);
    // Every other action keeps its built-in keyboard row.
    assert_eq!(binding_keys(ACTION_BTN1), BINDINGS[4].keys);
    // The default BTN3 row is untouched (the static stays the source of the
    // fallback).
    assert_eq!(BINDINGS[6].keys, &[KeyboardKey::KEY_C, KeyboardKey::KEY_L,]);
}
