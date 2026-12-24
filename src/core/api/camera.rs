//! core/api/camera.rs (v1.0)
//!
//! The engine half of the `camera` global (P2.1). runtime/camera.lua owns the
//! follow/bounds math and the public surface; this file registers the four
//! `native_*` closures onto the same table — the only bridge between Lua view
//! state and the engine's modelview apply (core/draw_context.rs). Kept
//! separate from the runtime file so headless tests can drive both halves.

use mlua::prelude::*;

/// Registers `native_set` / `native_push` / `native_pop` / `native_offset`
/// onto the `camera` table produced by runtime/camera.lua.
pub(crate) fn register(lua: &Lua, cam_tbl: &LuaTable) -> LuaResult<()> {
    let native_set = lua.create_function(|_, (x, y): (f64, f64)| {
        crate::core::draw_context::cam_set(x as f32, y as f32);
        Ok(())
    })?;
    cam_tbl.set("native_set", native_set)?;

    let native_push = lua.create_function(|_, ()| {
        crate::core::draw_context::cam_push();
        Ok(())
    })?;
    cam_tbl.set("native_push", native_push)?;

    let native_pop = lua.create_function(|_, ()| crate::core::draw_context::cam_pop())?;
    cam_tbl.set("native_pop", native_pop)?;

    let native_offset = lua.create_function(|_, ()| {
        let cam = crate::core::draw_context::cam_offset();
        Ok((cam.x, cam.y))
    })?;
    cam_tbl.set("native_offset", native_offset)?;

    let native_set_zoom = lua.create_function(|_, z: f64| {
        crate::core::draw_context::cam_set_zoom(z as f32);
        Ok(())
    })?;
    cam_tbl.set("native_set_zoom", native_set_zoom)?;

    let native_zoom = lua.create_function(|_, ()| {
        Ok(crate::core::draw_context::cam_zoom())
    })?;
    cam_tbl.set("native_zoom", native_zoom)?;
    Ok(())
}
