//! Registry logic tests for the per-sprite shader pool (P3.3). Loads, the
//! binding, and the uniforms are window-only (the example's USAGI_SPRITE_SHADER_SMOKE
//! covers them); the headless surface locks validation, the re-queue rule,
//! the error routing, and the reset contract.

use super::*;

#[test]
fn queue_rejects_empty_names() {
    let mut reg = SpriteShaderRegistry::new();
    assert!(reg.queue_load("").is_err());
    assert!(reg.pending.is_empty(), "nothing queued on failure");
}

#[test]
fn duplicate_names_replace_the_pending_request() {
    let mut reg = SpriteShaderRegistry::new();
    reg.queue_load("wave").unwrap();
    reg.queue_load("crt").unwrap();
    reg.queue_load("wave").unwrap();
    assert_eq!(reg.pending.len(), 2, "one pending entry per distinct name");
    assert_eq!(
        reg.pending[0].name, "crt",
        "the wave re-queue dropped the old entry"
    );
    assert_eq!(reg.pending[1].name, "wave");
}

#[test]
fn set_active_names_the_load_first_rule() {
    let mut reg = SpriteShaderRegistry::new();
    let err = reg.set_active("wave").unwrap_err();
    assert!(
        err.contains("not loaded yet"),
        "the error must name the load-first rule, got: {err}"
    );
    assert_eq!(reg.active_name(), None, "nothing active on failure");
}

#[test]
fn clear_and_reset_are_safe_with_an_empty_pool() {
    let mut reg = SpriteShaderRegistry::new();
    reg.clear_active();
    reg.reset();
    assert_eq!(reg.active_name(), None);
}

#[test]
fn uniform_without_an_active_scope_names_the_rule() {
    let mut reg = SpriteShaderRegistry::new();
    let err = reg
        .set_uniform(None, "u_time", ShaderValue::Float(0.5))
        .unwrap_err();
    assert!(err.contains("no sprite shader is active"), "got: {err}");
}

#[test]
fn uniform_by_name_errors_on_unknown_shader() {
    let mut reg = SpriteShaderRegistry::new();
    let err = reg
        .set_uniform(Some("ghost"), "u_time", ShaderValue::Float(0.5))
        .unwrap_err();
    assert!(err.contains("no sprite shader 'ghost'"), "got: {err}");
}
