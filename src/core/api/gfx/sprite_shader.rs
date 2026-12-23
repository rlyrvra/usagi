//! core/api/gfx/sprite_shader.rs (v1.0)
//!
//! The `gfx.sprite_shader_*` Lua surface (docs/0003 P3.3) against the shared
//! registry. Loading queues (the frame loop drains with `&mut rl`, the
//! target_new discipline); set/uniform work immediately.
//!
//! ```lua
//! gfx.sprite_shader_load("wave")          -- queued; ready next frame
//! gfx.sprite_shader_set("wave")           -- scope begins (or from _init:
//!                                         -- binds at the next scope entry)
//! gfx.spr(1, 40, 40)                      -- drawn through "wave"
//! gfx.sprite_shader_uniform("u_time", t)  -- against the ACTIVE shader
//! gfx.sprite_shader_uniform("wave", "u_time", t)  -- by name (additive form)
//! gfx.sprite_shader_set(nil)              -- scope ends
//! gfx.sprite_shader_active()              -- "wave" or nil
//! ```
//!
//! Shader files follow the post-shader convention: `shaders/<name>.fs` with
//! the `_es` platform fallback, optional `.vs`. Custom shaders name their
//! sampler `texture0` (raylib's batch convention) and may declare
//! `uniform mat4 mvp` (the vb fast path sets it; raylib's own flush sets it
//! for immediate draws). Scope rules: the binding persists across frames and
//! survives target switches (GL program state), the DrawScope drop resets the
//! GL binding for the engine overlays, and F5 clears the scope entirely.

use crate::core::api::wrap;
use crate::core::shader::ShaderValue;
use crate::core::sprite_shaders::SpriteShaderRegistry;
use mlua::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) type SharedSpriteShaders = Rc<RefCell<SpriteShaderRegistry>>;

/// Registers the four `sprite_shader_*` closures onto the gfx table.
pub(crate) fn register_sprite_shaders(
    lua: &Lua,
    gfx_tbl: &LuaTable,
    registry: &SharedSpriteShaders,
) -> LuaResult<()> {
    // gfx.sprite_shader_load(name) - validate + queue; applied next frame.
    let reg = Rc::clone(registry);
    let load_fn = lua.create_function(move |_, name: String| {
        reg.borrow_mut()
            .queue_load(&name)
            .map_err(mlua::Error::external)
    })?;
    gfx_tbl.set(
        "sprite_shader_load",
        wrap(lua, load_fn, "gfx.sprite_shader_load", &["string"])?,
    )?;

    // gfx.sprite_shader_set(name | nil) - activate / clear the scope.
    let reg = Rc::clone(registry);
    let set_fn = lua.create_function(move |_, name: Option<LuaString>| {
        let mut reg = reg.borrow_mut();
        match name {
            Some(s) => {
                let name = s.to_string_lossy().to_string();
                reg.set_active(&name).map_err(mlua::Error::external)
            }
            None => {
                reg.clear_active();
                Ok(())
            }
        }
    })?;
    gfx_tbl.set(
        "sprite_shader_set",
        wrap(lua, set_fn, "gfx.sprite_shader_set", &["any"])?,
    )?;

    // gfx.sprite_shader_uniform(name, value) - against the ACTIVE shader;
    // (shader_name, name, value) targets a loaded shader by name (the same
    // additive routing the post chain's shader_uniform uses).
    let reg = Rc::clone(registry);
    let uniform_fn = lua.create_function(
        move |_,
              (a, b, c): (LuaValue, LuaValue, Option<LuaValue>)| {
            match c {
                Some(value) => {
                    let shader_name = a
                        .as_string()
                        .map(|s| s.to_string_lossy().to_string())
                        .ok_or_else(|| {
                            mlua::Error::external(
                                "gfx.sprite_shader_uniform: 3-arg form expects (shader_name, name, value)",
                            )
                        })?;
                    let name = b
                        .as_string()
                        .map(|s| s.to_string_lossy().to_string())
                        .ok_or_else(|| {
                            mlua::Error::external(
                                "gfx.sprite_shader_uniform: uniform name must be a string",
                            )
                        })?;
                    let v = parse_uniform(&value).map_err(mlua::Error::external)?;
                    reg.borrow_mut()
                        .set_uniform(Some(&shader_name), &name, v)
                        .map_err(mlua::Error::external)
                }
                None => {
                    let name = a
                        .as_string()
                        .map(|s| s.to_string_lossy().to_string())
                        .ok_or_else(|| {
                            mlua::Error::external(
                                "gfx.sprite_shader_uniform: name must be a string",
                            )
                        })?;
                    let v = parse_uniform(&b).map_err(mlua::Error::external)?;
                    reg.borrow_mut()
                        .set_uniform(None, &name, v)
                        .map_err(mlua::Error::external)
                }
            }
        },
    )?;
    gfx_tbl.set(
        "sprite_shader_uniform",
        wrap(
            lua,
            uniform_fn,
            "gfx.sprite_shader_uniform",
            &["any", "any", "any"],
        )?,
    )?;

    // gfx.sprite_shader_active() - the active name or nil (read-back).
    let reg = Rc::clone(registry);
    let active_fn =
        lua.create_function(move |_, ()| Ok(reg.borrow().active_name().map(str::to_owned)))?;
    gfx_tbl.set(
        "sprite_shader_active",
        wrap(lua, active_fn, "gfx.sprite_shader_active", &[])?,
    )?;

    Ok(())
}

/// Same value shape as the post shader's `gfx.shader_uniform`: a number or a
/// 2/3/4-length number table.
fn parse_uniform(value: &LuaValue) -> Result<ShaderValue, String> {
    if let Some(n) = value.as_f64() {
        return Ok(ShaderValue::Float(n as f32));
    }
    if let Some(n) = value.as_integer() {
        return Ok(ShaderValue::Float(n as f32));
    }
    if let LuaValue::Table(t) = value {
        let len = t.raw_len();
        return match len {
            2 => Ok(ShaderValue::Vec2([read_idx(t, 1)?, read_idx(t, 2)?])),
            3 => Ok(ShaderValue::Vec3([
                read_idx(t, 1)?,
                read_idx(t, 2)?,
                read_idx(t, 3)?,
            ])),
            4 => Ok(ShaderValue::Vec4([
                read_idx(t, 1)?,
                read_idx(t, 2)?,
                read_idx(t, 3)?,
                read_idx(t, 4)?,
            ])),
            n => Err(format!(
                "sprite_shader_uniform: table must have 2, 3, or 4 numbers, got {n}"
            )),
        };
    }
    Err("sprite_shader_uniform: value must be a number or 2/3/4-length table".to_string())
}

fn read_idx(t: &LuaTable, idx: usize) -> Result<f32, String> {
    let v: f64 = t
        .raw_get(idx)
        .map_err(|e| format!("sprite_shader_uniform: reading index {idx}: {e}"))?;
    Ok(v as f32)
}

#[cfg(test)]
mod tests;
