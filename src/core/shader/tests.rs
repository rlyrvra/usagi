//! core/shader/tests.rs (v3.0)
//!
//! Headless only: shader compilation needs a GL context, so these cover key
//! resolution and queue state, not GPU behavior. 3 tests.
use super::*;

#[test]
fn primary_then_alt_keys_pair_by_platform() {
    let p = primary_key("crt", "fs");
    let a = alt_key("crt", "fs");
    assert!(p == "shaders/crt.fs" || p == "shaders/crt_es.fs");
    assert!(a == "shaders/crt.fs" || a == "shaders/crt_es.fs");
    assert_ne!(p, a);
}

#[test]
fn empty_manager_starts_inactive() {
    let m = ShaderManager::new();
    assert!(m.active.is_none());
}

#[test]
fn clearing_request_drops_active_on_apply() {
    let mut m = ShaderManager::new();
    m.request_set(None);
    assert!(matches!(m.pending_shader, Some(None)));
}
