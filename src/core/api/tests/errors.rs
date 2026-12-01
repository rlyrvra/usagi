//! core/api/tests/errors.rs (v2.0)
//!
//! `record_err`: label prefixing, the Ok no-op, per-content dedupe, and
//! replacement when the message changes. 4 tests, moved verbatim from
//! core/api/tests.rs.

use crate::core::api::record_err;
use mlua::prelude::*;

#[test]
fn record_err_stores_and_prefixes_label() {
    let lua = Lua::new();
    let result: LuaResult<()> = lua.load("error('boom')").exec();
    let mut state = None;
    record_err(&mut state, "_update", result);
    let stored = state.expect("should have recorded");
    assert!(stored.starts_with("_update: "), "got: {stored}");
    assert!(stored.contains("boom"), "got: {stored}");
}

#[test]
fn record_err_leaves_state_alone_on_ok() {
    let mut state = Some("previous".to_string());
    record_err(&mut state, "_update", Ok(()));
    assert_eq!(state.as_deref(), Some("previous"));
}

/// Repeating the same error (the typical per-frame `_update` /
/// `_draw` failure) overwrites `state` with the same text but
/// must not change anything observable. The visible promise this
/// test stands behind is the `record_err` body's `as_deref()
/// != Some(...)` guard around the stderr write.
#[test]
fn record_err_is_idempotent_for_repeated_messages() {
    let mut state = None;
    record_err(&mut state, "_update", Err(mlua::Error::external("same")));
    let first = state.clone().expect("first should record");
    record_err(&mut state, "_update", Err(mlua::Error::external("same")));
    assert_eq!(state.as_deref(), Some(first.as_str()));
}

/// A new error message after an old one still records (and
/// would be logged): the dedupe is per-content, not "log only
/// once ever".
#[test]
fn record_err_records_new_message_after_old() {
    let mut state = None;
    record_err(&mut state, "_update", Err(mlua::Error::external("alpha")));
    record_err(&mut state, "_update", Err(mlua::Error::external("beta")));
    let stored = state.expect("second error should record");
    assert!(stored.contains("beta"), "got: {stored}");
    assert!(
        !stored.contains("alpha"),
        "old text should be replaced: {stored}"
    );
}
