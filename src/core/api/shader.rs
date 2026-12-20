//! core/api/shader.rs (v1.1)
//!
//! `gfx.shader_set` / `gfx.shader_uniform` against the shared manager. Both
//! only enqueue; the session drains once per frame after `_draw`, where
//! `&mut RaylibHandle` is in scope. Registered once, so both work from `_init`.
//!
//! Uniforms accept a number or a 2/3/4-length table. Integer and float literals
//! both land as `ShaderValue::Float`; anything else raises a Lua error.

use crate::core::lua::wrap;
use crate::core::shader::{ShaderManager, ShaderValue};
use mlua::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub fn register_shader_api(lua: &Lua, mgr: &Rc<RefCell<ShaderManager>>) -> LuaResult<()> {
    let gfx: LuaTable = lua.globals().get("gfx")?;
    let m = Rc::clone(mgr);
    let shader_set = lua.create_function(move |_, name: Option<LuaString>| {
        // Lossy so a non-UTF-8 name can't error at the FFI boundary; an
        // unknown shader name is already a silent no-op downstream.
        let name = name.map(|s| s.to_string_lossy());
        m.borrow_mut().request_set(name);
        Ok(())
    })?;
    // `name` is optional (nil clears), so "any" lets mlua's Option conversion
    // sort it out.
    gfx.set(
        "shader_set",
        wrap(lua, shader_set, "gfx.shader_set", &["any"])?,
    )?;

    let m = Rc::clone(mgr);
    let shader_uniform = lua.create_function(
        move |_, (a, b, c): (LuaValue, LuaValue, Option<LuaValue>)| {
            // Two forms: (name, value) targets the active shader / pass;
            // (pass_name, name, value) routes a chain pass (P3.2). The
            // 3-arg form falls back to the single shader when the first
            // arg does not name a chain pass (documented additive form).
            match c {
                Some(pass_name_value) => {
                    let pass = a
                        .as_string()
                        .map(|s| s.to_string_lossy().to_string())
                        .ok_or_else(|| {
                            mlua::Error::external(
                                "gfx.shader_uniform: 3-arg form expects (pass, name, value)",
                            )
                        })?;
                    let name = b
                        .as_string()
                        .map(|s| s.to_string_lossy().to_string())
                        .ok_or_else(|| {
                            mlua::Error::external(
                                "gfx.shader_uniform: uniform name must be a string",
                            )
                        })?;
                    let v = parse_uniform(&pass_name_value).map_err(mlua::Error::external)?;
                    m.borrow_mut().queue_pass_uniform(&pass, name, v);
                }
                None => {
                    let name = a
                        .as_string()
                        .map(|s| s.to_string_lossy().to_string())
                        .ok_or_else(|| {
                            mlua::Error::external("gfx.shader_uniform: name must be a string")
                        })?;
                    let v = parse_uniform(&b).map_err(mlua::Error::external)?;
                    m.borrow_mut().queue_uniform(name, v);
                }
            }
            Ok(())
        },
    )?;
    gfx.set(
        "shader_uniform",
        wrap(
            lua,
            shader_uniform,
            "gfx.shader_uniform",
            &["any", "any", "any"],
        )?,
    )?;

    // gfx.shader_chain({ "crt", "bloom", ... } | nil) - P3.2.
    let m = Rc::clone(mgr);
    let shader_chain = lua.create_function(move |_, names: Option<LuaTable>| match names {
        Some(t) => {
            let mut list = Vec::new();
            for pair in t.sequence_values::<LuaString>() {
                list.push(pair?.to_string_lossy().to_string());
            }
            m.borrow_mut()
                .request_chain(Some(list))
                .map_err(mlua::Error::external)
        }
        None => m
            .borrow_mut()
            .request_chain(None)
            .map_err(mlua::Error::external),
    })?;
    gfx.set(
        "shader_chain",
        wrap(lua, shader_chain, "gfx.shader_chain", &["any"])?,
    )?;
    Ok(())
}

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
                "shader_uniform: table must have 2, 3, or 4 numbers, got {n}"
            )),
        };
    }
    Err("shader_uniform: value must be a number or 2/3/4-length table".to_string())
}

fn read_idx(t: &LuaTable, idx: usize) -> Result<f32, String> {
    let v: f64 = t
        .raw_get(idx)
        .map_err(|e| format!("shader_uniform: reading index {idx}: {e}"))?;
    Ok(v as f32)
}

#[cfg(test)]
mod tests;
