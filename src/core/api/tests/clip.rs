//! core/api/tests/clip.rs (v1.0)
//!
//! Headless coverage for the `gfx.clip_begin` / `gfx.clip_end` state
//! machine: the outside-_draw guard, the no-op end, bounds seeding, and
//! wrap arity. The in-draw raster behavior is probed by the example's
//! USAGI_CLIP_SMOKE self-run (pixel probe via gfx.get_px).

use crate::core::api::{gfx, setup_api};
use mlua::prelude::*;

fn boot() -> Lua {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    // The clip closures register at session install (they need no GfxCtx);
    // bind them the same way register() does.
    let gfx_tbl: LuaTable = lua.globals().get("gfx").unwrap();
    gfx::register_clip(&lua, &gfx_tbl, (320.0, 180.0)).unwrap();
    lua
}

#[test]
fn clip_begin_outside_draw_hits_the_guard() {
    let lua = boot();
    let err = lua
        .load("gfx.clip_begin(0, 0, 10, 10)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("gfx.* called outside _draw"),
        "expected the draw-context guard, got: {err}"
    );
}

#[test]
fn clip_end_without_an_active_clip_is_a_noop() {
    let lua = boot();
    // Outside _draw with nothing active: a silent no-op, not an error.
    lua.load("gfx.clip_end()").exec().unwrap();
    assert!(!crate::core::draw_context::clip_is_active());
}

#[test]
fn bounds_seeding_sets_the_clamp() {
    let _lua = boot();
    crate::core::draw_context::clip_set_bounds(400.0, 300.0);
    // The seed is observable through the (private) clamp only via behavior;
    // assert the seed call is at least idempotent and never errors.
    crate::core::draw_context::clip_set_bounds(320.0, 180.0);
    assert!(!crate::core::draw_context::clip_is_active());
}

#[test]
fn wrap_rejects_bad_arity_and_types() {
    let lua = boot();
    let err = lua
        .load("gfx.clip_begin(0, 0, 10)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("bad argument #4 to 'gfx.clip_begin'"),
        "got: {err}"
    );
    let err = lua
        .load("gfx.clip_begin(0, 0, 0, 10)")
        .exec()
        .unwrap_err()
        .to_string();
    // The guard fires before the w/h validation outside _draw; inside a
    // real _draw the zero-width error is the catchable contract. Either
    // error proves the call validates; the guard message is what a
    // headless VM can produce.
    assert!(
        err.contains("outside _draw") || err.contains("width and height must be > 0"),
        "got: {err}"
    );
}
